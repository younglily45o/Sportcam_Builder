use super::*;

pub(super) fn props(w: &Value, obj: &str, c: &mut String) -> Result<&'static [&'static str]> {
    Ok(match field(w, "class")? {
        "lv_menu" => {
            writeln!(
                c,
                "    lv_obj_t *{obj}_page = lv_menu_page_create({obj}, {});\n    if (!{obj}_page) goto failed;\n    lv_menu_set_page({obj}, {obj}_page);",
                literal(w["title"].as_str().unwrap_or(""))?
            )?;
            for (idx, entry) in array(w, "menu entries")?.iter().enumerate() {
                writeln!(
                    c,
                    "    lv_obj_t *{obj}_row{idx} = lv_menu_cont_create({obj}_page);\n    if (!{obj}_row{idx}) goto failed;\n    lv_label_set_text(lv_label_create({obj}_row{idx}), {});",
                    literal(field(entry, "text")?)?
                )?;
                if let Some(detail) = entry["detail"].as_str().filter(|s| !s.is_empty()) {
                    writeln!(
                        c,
                        "    lv_obj_t *{obj}_sub{idx} = lv_menu_page_create({obj}, NULL);\n    if (!{obj}_sub{idx}) goto failed;\n    lv_label_set_text(lv_label_create({obj}_sub{idx}), {});\n    lv_menu_set_load_page_event({obj}, {obj}_row{idx}, {obj}_sub{idx});",
                        literal(detail)?
                    )?;
                }
            }
            &["title", "menu entries"]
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
            let toolbar = array(w, "toolbar")?;
            let buttons = |c: &mut String, before: bool| -> Result<()> {
                for item in toolbar
                    .iter()
                    .filter(|item| item["before title"].as_bool().unwrap_or(false) == before)
                {
                    let icon =
                        extra_widgets::list_source(field(item, "icon")?, &Default::default())?;
                    let width = number(item, "width")?;
                    ensure!(width > 0, "Invalid toolbar button width");
                    writeln!(c, "    lv_win_add_button({obj}, {icon}, {width});")?;
                }
                Ok(())
            };
            buttons(c, true)?;
            if let Some(title) = w["title"].as_str() {
                writeln!(c, "    lv_win_add_title({obj}, {});", literal(title)?)?;
            }
            buttons(c, false)?;
            if let Some(h) = w["header height"].as_u64() {
                writeln!(c, "    lv_obj_set_height(lv_win_get_header({obj}), {h});")?;
            }
            &["title", "header height", "toolbar"]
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
            for rect in array(w, "rectangles")? {
                let (x, y, width, height) = (
                    number(rect, "x")?,
                    number(rect, "y")?,
                    number(rect, "width")?,
                    number(rect, "height")?,
                );
                ensure!(width > 0 && height > 0, "Invalid rectangle dimensions");
                let (right, bottom) = (
                    x.checked_add(width - 1).context("Rectangle too wide")?,
                    y.checked_add(height - 1).context("Rectangle too tall")?,
                );
                writeln!(
                    c,
                    "    {{ lv_layer_t layer; lv_canvas_init_layer({obj}, &layer);\n        lv_draw_rect_dsc_t r; lv_draw_rect_dsc_init(&r);"
                )?;
                for (field, key) in [
                    ("bg_color", "fill color"),
                    ("border_color", "border color"),
                    ("outline_color", "outline color"),
                ] {
                    writeln!(c, "        r.{field} = {};", rgb(&rect[key])?)?;
                }
                for (field, key) in [
                    ("radius", "radius"),
                    ("border_width", "border width"),
                    ("outline_width", "outline width"),
                    ("outline_pad", "outline pad"),
                    ("outline_opa", "outline opacity"),
                ] {
                    writeln!(c, "        r.{field} = {};", number(rect, key)?)?;
                }
                writeln!(
                    c,
                    "        lv_area_t area = {{ {x}, {y}, {right}, {bottom} }};\n        lv_draw_rect(&layer, &r, &area); lv_canvas_finish_layer({obj}, &layer); }}"
                )?;
            }
            &["fill color", "rectangles"]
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
            match w["calendar header"].as_str() {
                None | Some("None") => {}
                Some("Arrow") => writeln!(c, "    lv_calendar_add_header_arrow({obj});")?,
                Some("Dropdown") => writeln!(c, "    lv_calendar_add_header_dropdown({obj});")?,
                _ => bail!("Unknown calendar header"),
            }
            &["current date", "shown date", "day names", "calendar header"]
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
                let (axis, color, values) =
                    crate::widget_catalog::chart_series(row).context("Invalid chart series")?;
                let axis =
                    extra_widgets::token(axis, "LV_CHART_AXIS_", "PRIMARY|SECONDARY")? + "_Y";
                let points = values
                    .split(',')
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.trim().parse::<i32>())
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                series.push((axis, rgb(&Value::from(color))?, points));
            }
            if let Some(range) = w.get("secondary y range") {
                let (lo, hi) = (number(range, "min")?, number(range, "max")?);
                ensure!(lo < hi, "Invalid secondary chart range");
                writeln!(
                    c,
                    "    lv_chart_set_axis_range({obj}, LV_CHART_AXIS_SECONDARY_Y, {lo}, {hi});"
                )?;
            }
            if w["point count"].as_u64().is_some_and(|n| n > 0) {
                let n = number(w, "point count")?;
                ensure!(
                    n <= 65535 && series.iter().all(|(_, _, v)| v.len() <= n as usize),
                    "Invalid chart point count"
                );
                writeln!(c, "    lv_chart_set_point_count({obj}, {n});")?;
            } else if let Some(n) = series
                .iter()
                .map(|(_, _, v)| v.len())
                .max()
                .filter(|n| *n > 0)
            {
                writeln!(
                    c,
                    "    if (lv_chart_get_point_count({obj}) < {n}) lv_chart_set_point_count({obj}, {n});"
                )?;
            }
            for (i, (axis, color, points)) in series.iter().enumerate() {
                writeln!(
                    c,
                    "    lv_chart_series_t *{obj}_ser{i} = lv_chart_add_series({obj}, {color}, {axis});\n    if (!{obj}_ser{i}) goto failed;"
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
                "point count",
                "secondary y range",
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
        "lv_tileview" => &["tile columns", "tile rows", "active x", "active y", "tiles"],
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
                let tiles = array(w, "tiles")?;
                let mut indices = std::collections::BTreeMap::new();
                if tiles.is_empty() {
                    writeln!(
                        self.body,
                        "    for (unsigned y=0; y<{rows}; ++y) for (unsigned x=0; x<{cols}; ++x) if (!lv_tileview_add_tile({obj}, x, y, LV_DIR_ALL)) goto failed;"
                    )?;
                } else {
                    for (i, t) in tiles.iter().enumerate() {
                        let (tx, ty) = (number(t, "x")?, number(t, "y")?);
                        ensure!(
                            (0..cols).contains(&tx)
                                && (0..rows).contains(&ty)
                                && indices.insert((tx, ty), i).is_none(),
                            "Invalid tile coordinate"
                        );
                        let dirs = field(t, "directions")?
                            .split('|')
                            .map(|v| {
                                extra_widgets::token(
                                    v.trim(),
                                    "LV_DIR_",
                                    "TOP|BOTTOM|LEFT|RIGHT|ALL|NONE",
                                )
                            })
                            .collect::<Result<Vec<_>>>()?
                            .join(" | ");
                        writeln!(
                            self.body,
                            "    if (!lv_tileview_add_tile({obj}, {tx}, {ty}, (lv_dir_t)({dirs}))) goto failed;"
                        )?;
                    }
                    ensure!(indices.contains_key(&(x, y)), "Active tile is absent");
                }
                writeln!(
                    self.body,
                    "    lv_tileview_set_tile_by_index({obj}, {x}, {y}, LV_ANIM_OFF);"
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
                    let index = if tiles.is_empty() {
                        (ty * cols + tx) as usize
                    } else {
                        *indices
                            .get(&(tx, ty))
                            .context("Child belongs to an absent tile")?
                    };
                    self.widget(&child, &format!("lv_obj_get_child({obj}, {index})"), None)?;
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
