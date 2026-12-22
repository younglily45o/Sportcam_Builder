use super::*;

pub(super) fn props(w: &Value, obj: &str, c: &mut String) -> Result<&'static [&'static str]> {
    Ok(match field(w, "class")? {
        "lv_menu" => {
            writeln!(
                c,
                "    lv_obj_t *{obj}_page = lv_menu_page_create({obj}, {});\n    if (!{obj}_page) goto failed;\n    lv_menu_set_page({obj}, {obj}_page);",
                literal(w["title"].as_str().unwrap_or(""))?
            )?;
            &["title"]
        }
        "lv_scale" => {
            let mode = extra_widgets::token(
                field(w, "mode")?,
                "LV_SCALE_MODE_",
                "HORIZONTAL_TOP|HORIZONTAL_BOTTOM|VERTICAL_LEFT|VERTICAL_RIGHT|ROUND_INNER|ROUND_OUTER",
            )?;
            writeln!(c, "    lv_scale_set_mode({obj}, {mode});")?;
            extra_widgets::range(c, obj, w, "range", "lv_scale_set_range")?;
            ensure!(
                (2..=u16::MAX.into()).contains(&number(w, "ticks")?)
                    && number(w, "major tick every")? > 0,
                "invalid scale tick interval"
            );
            extra_widgets::scalar(
                c,
                obj,
                w,
                &[
                    ("ticks", "lv_scale_set_total_tick_count"),
                    ("major tick every", "lv_scale_set_major_tick_every"),
                    ("show labels", "lv_scale_set_label_show"),
                ],
            )?;
            &["mode", "range", "ticks", "major tick every", "show labels"]
        }
        "lv_win" => {
            if let Some(title) = w["title"].as_str() {
                writeln!(c, "    lv_win_add_title({obj}, {});", literal(title)?)?;
            }
            if let Some(h) = w["header height"].as_u64() {
                writeln!(c, "    lv_obj_set_height(lv_win_get_header({obj}), {h});")?;
            }
            &["title", "header height"]
        }
        "lv_canvas" => {
            let (wd, ht) = (
                number(&w["geometry"], "width")?,
                number(&w["geometry"], "height")?,
            );
            ensure!(
                (1..=2047).contains(&wd) && (1..=2047).contains(&ht),
                "invalid canvas dimensions"
            );
            writeln!(
                c,
                "    lv_draw_buf_t *{obj}_buf = lv_draw_buf_create({wd}, {ht}, LV_COLOR_FORMAT_ARGB8888, 0);\n    if (!{obj}_buf) goto failed;\n    if (!lv_obj_add_event_cb({obj}, builder_free_canvas, LV_EVENT_DELETE, {obj}_buf)) {{ lv_draw_buf_destroy({obj}_buf); goto failed; }}\n    lv_canvas_set_draw_buf({obj}, {obj}_buf);\n    lv_canvas_fill_bg({obj}, {}, LV_OPA_COVER);",
                rgb(&w["fill color"])?
            )?;
            &["fill color"]
        }
        "lv_calendar" => {
            for (key, setter) in [
                ("current date", "lv_calendar_set_today_date"),
                ("shown date", "lv_calendar_set_month_shown"),
            ] {
                if let Some(s) = w[key].as_str() {
                    let d = s
                        .split('-')
                        .map(str::parse::<u16>)
                        .collect::<std::result::Result<Vec<_>, _>>()?;
                    ensure!(
                        d.len() == 3 && (1..=12).contains(&d[1]) && (1..=31).contains(&d[2]),
                        "invalid calendar date"
                    );
                    if key == "shown date" {
                        writeln!(c, "    {setter}({obj}, {}, {});", d[0], d[1])?;
                    } else {
                        writeln!(c, "    {setter}({obj}, {}, {}, {});", d[0], d[1], d[2])?;
                    }
                }
            }
            if w.get("day names").is_some() {
                let names = array(w, "day names")?
                    .iter()
                    .map(|v| literal(v.as_str().context("invalid weekday")?))
                    .collect::<Result<Vec<_>>>()?;
                ensure!(names.len() == 7, "calendar requires seven weekday names");
                writeln!(
                    c,
                    "    static const char *{obj}_days[] = {{ {} }};\n    lv_calendar_set_day_names({obj}, {obj}_days);",
                    names.join(", ")
                )?;
            }
            &["current date", "shown date", "day names"]
        }
        "lv_chart" => {
            if let Some(kind) = w["type"].as_str() {
                let kind = extra_widgets::token(
                    if kind == "Column" { "Bar" } else { kind },
                    "LV_CHART_TYPE_",
                    "NONE|LINE|BAR",
                )?;
                writeln!(c, "    lv_chart_set_type({obj}, {kind});")?;
            }
            if let Some(r) = w.get("y range") {
                writeln!(
                    c,
                    "    lv_chart_set_axis_range({obj}, LV_CHART_AXIS_PRIMARY_Y, {}, {});",
                    number(r, "min")?,
                    number(r, "max")?
                )?;
            }
            if w.get("x division lines").is_some() {
                writeln!(
                    c,
                    "    lv_chart_set_div_line_count({obj}, {}, {});",
                    number(w, "y division lines")?,
                    number(w, "x division lines")?
                )?;
            }
            let mut series = Vec::new();
            for row in array(w, "add series")? {
                let fields = extra_widgets::fields(row, 3)?;
                let points = fields[2]
                    .split(',')
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.trim().parse::<i32>())
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                series.push((rgb(&Value::from(fields[1]))?, points));
            }
            if let Some(n) = series.iter().map(|(_, v)| v.len()).max().filter(|n| *n > 0) {
                writeln!(
                    c,
                    "    if (lv_chart_get_point_count({obj}) < {n}) lv_chart_set_point_count({obj}, {n});"
                )?;
            }
            for (i, (color, points)) in series.iter().enumerate() {
                writeln!(
                    c,
                    "    lv_chart_series_t *{obj}_ser{i} = lv_chart_add_series({obj}, {color}, LV_CHART_AXIS_PRIMARY_Y);\n    if (!{obj}_ser{i}) goto failed;"
                )?;
                for (j, val) in points.iter().enumerate() {
                    writeln!(
                        c,
                        "    lv_chart_set_series_value_by_id({obj}, {obj}_ser{i}, {j}, {val});"
                    )?;
                }
            }
            &[
                "type",
                "y range",
                "x division lines",
                "y division lines",
                "add series",
            ]
        }
        "lv_tabview" => {
            if let Some(pos) = w["tab position"].as_str() {
                if pos == "None" {
                    writeln!(
                        c,
                        "    lv_obj_set_hidden(lv_tabview_get_tab_bar({obj}), true);"
                    )?;
                } else {
                    let dir = extra_widgets::token(pos, "LV_DIR_", "TOP|BOTTOM|LEFT|RIGHT")?;
                    writeln!(c, "    lv_tabview_set_tab_bar_position({obj}, {dir});")?;
                }
            }
            &["add tabs", "current tab", "tab position"]
        }
        "lv_tileview" => &["tile columns", "tile rows", "active x", "active y"],
        _ => &[],
    })
}

impl Factory<'_> {
    pub(super) fn children(&mut self, w: &Value, obj: &str) -> Result<()> {
        let children = array(w, "children")?;
        match field(w, "class")? {
            "lv_tabview" => {
                let mut tabs = std::collections::BTreeMap::new();
                for (idx, v) in array(w, "add tabs")?.iter().enumerate() {
                    let val = v.as_str().context("invalid tab")?;
                    let (id, title) = if let Some((id, title)) = val.split_once('@') {
                        (id.parse::<u64>()?, title.trim_end_matches('@'))
                    } else {
                        (idx as u64 + 1, val)
                    };
                    ensure!(tabs.insert(id, idx).is_none(), "duplicate tab id");
                    writeln!(
                        self.body,
                        "    if (!lv_tabview_add_tab({obj}, {})) goto failed;",
                        literal(title)?
                    )?;
                }
                if let Some(i) = w["current tab"].as_u64().filter(|n| *n < tabs.len() as u64) {
                    writeln!(
                        self.body,
                        "    lv_tabview_set_active({obj}, {i}, LV_ANIM_OFF);"
                    )?;
                }
                for ch in children {
                    if ch["class"] == "lv_page"
                        && let Some(id) = ch["index"].as_u64()
                    {
                        let idx = tabs.remove(&id).context("missing tab id")?;
                        self.widget(
                            ch,
                            obj,
                            Some(&format!(
                                "lv_obj_get_child(lv_tabview_get_content({obj}), {idx})"
                            )),
                        )?;
                    } else {
                        self.widget(ch, obj, None)?;
                    }
                }
            }
            "lv_tileview" => {
                let (cols, rows) = (number(w, "tile columns")?, number(w, "tile rows")?);
                let (x, y) = (number(w, "active x")?, number(w, "active y")?);
                let (width, height) = (
                    number(&w["geometry"], "width")?,
                    number(&w["geometry"], "height")?,
                );
                ensure!(
                    (1..=256).contains(&cols)
                        && (1..=256).contains(&rows)
                        && (0..cols).contains(&x)
                        && (0..rows).contains(&y)
                        && width > 0
                        && height > 0,
                    "invalid tile grid"
                );
                writeln!(
                    self.body,
                    "    for (unsigned y=0; y<{rows}; ++y) for (unsigned x=0; x<{cols}; ++x) if (!lv_tileview_add_tile({obj}, x, y, LV_DIR_ALL)) goto failed;\n    lv_tileview_set_tile_by_index({obj}, {x}, {y}, LV_ANIM_OFF);"
                )?;
                for child in children {
                    let mut child = child.clone();
                    let g = &mut child["geometry"];
                    let (px, py) = (number(g, "x")?, number(g, "y")?);
                    let (tx, ty) = (
                        (px / width).clamp(0, cols - 1),
                        (py / height).clamp(0, rows - 1),
                    );
                    g["x"] = (px - tx * width).into();
                    g["y"] = (py - ty * height).into();
                    self.widget(
                        &child,
                        &format!("lv_obj_get_child({obj}, {})", ty * cols + tx),
                        None,
                    )?;
                }
            }
            class => {
                let parent = match class {
                    "lv_menu" => format!("{obj}_page"),
                    "lv_win" => format!("lv_win_get_content({obj})"),
                    _ => obj.into(),
                };
                for child in children {
                    self.widget(child, &parent, None)?;
                }
            }
        }
        Ok(())
    }
}
