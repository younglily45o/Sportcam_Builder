//! LVGL 7 property mappings for the controls outside the SPORTCAM sample.
//! Class IDs and property names come from a screen saved by Builder 2.00.6.
use super::{assets::Images, field, literal, number};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::fmt::Write;

pub(super) fn supports(cls: &str) -> bool {
    matches!(
        cls,
        "lv_btnmatrix"
            | "lv_canvas"
            | "lv_win"
            | "lv_tileview"
            | "lv_arc"
            | "lv_led"
            | "lv_page"
            | "lv_table"
            | "lv_tabview"
            | "lv_textarea"
            | "lv_calendar"
            | "lv_chart"
            | "lv_checkbox"
            | "lv_cpicker"
            | "lv_dropdown"
            | "lv_gauge"
            | "lv_kb"
            | "lv_lmeter"
            | "lv_list"
            | "lv_roller"
            | "lv_spinbox"
            | "lv_switch"
    )
}

pub(super) fn token(value: &str, prefix: &str, allowed: &str) -> Result<String> {
    let s = value.replace([' ', '-'], "_").to_ascii_uppercase();
    ensure!(
        allowed.split('|').any(|v| s == v),
        "Unsupported enum value {value:?}"
    );
    Ok(format!("{prefix}{s}"))
}
pub(super) fn scalar(c: &mut String, obj: &str, w: &Value, fields: &[(&str, &str)]) -> Result<()> {
    for &(key, setter) in fields {
        if let Some(v) = w.get(key) {
            ensure!(
                v.is_boolean() || v.as_i64().is_some(),
                "Expected integer or boolean for {key}"
            );
            writeln!(c, "    {setter}({obj}, {v});")?;
        }
    }
    Ok(())
}
fn choices(
    c: &mut String,
    obj: &str,
    w: &Value,
    fields: &[(&str, &str, &str, &str)],
) -> Result<()> {
    for &(key, setter, prefix, allowed) in fields {
        if let Some(v) = w.get(key) {
            let t = token(v.as_str().context("Expected enum string")?, prefix, allowed)?;
            writeln!(c, "    {setter}({obj}, {t});")?;
        }
    }
    Ok(())
}
fn text(c: &mut String, obj: &str, w: &Value, key: &str, setter: &str) -> Result<()> {
    if let Some(v) = w.get(key) {
        writeln!(
            c,
            "    {setter}({obj}, {});",
            literal(v.as_str().context("Expected text")?)?
        )?;
    }
    Ok(())
}
fn date(c: &mut String, obj: &str, w: &Value, key: &str, tag: &str, setter: &str) -> Result<()> {
    if let Some(v) = w.get(key) {
        let parts = v
            .as_str()
            .context("Expected YYYY-MM-DD")?
            .split('-')
            .map(str::parse::<u16>)
            .collect::<std::result::Result<Vec<_>, _>>()?;
        ensure!(
            parts.len() == 3 && (1..=12).contains(&parts[1]) && (1..=31).contains(&parts[2]),
            "Invalid {key}"
        );
        writeln!(
            c,
            "    lv_calendar_date_t {obj}_{tag} = {{ .year = {}, .month = {}, .day = {} }};",
            parts[0], parts[1], parts[2]
        )?;
        writeln!(c, "    {setter}({obj}, &{obj}_{tag});")?;
    }
    Ok(())
}
pub(super) fn range(c: &mut String, obj: &str, w: &Value, key: &str, func: &str) -> Result<()> {
    if let Some(r) = w.get(key) {
        let (a, b) = (number(r, "min")?, number(r, "max")?);
        ensure!(a < b, "Expected increasing {key}");
        writeln!(c, "    {func}({obj}, {a}, {b});")?;
    }
    Ok(())
}
fn records<'a>(w: &'a Value, key: &str) -> Result<&'a [Value]> {
    match w.get(key) {
        None => Ok(&[]),
        Some(v) => Ok(v
            .as_array()
            .with_context(|| format!("Expected array in {key}"))?),
    }
}

pub(super) fn fields(row: &Value, count: usize) -> Result<Vec<&str>> {
    let text = row.as_str().context("Expected @-separated entry")?;
    let values: Vec<_> = text
        .strip_suffix('@')
        .unwrap_or(text)
        .splitn(count, '@')
        .collect();
    ensure!(values.len() == count, "Malformed widget entry {text:?}");
    Ok(values)
}

pub(super) fn list_source(name: &str, images: &Images) -> Result<String> {
    if name.is_empty() || name == "None" {
        return Ok("NULL".into());
    }
    if images.contains_key(name) {
        return Ok(format!("builder_image({})", literal(name)?));
    }
    let symbol = name.strip_prefix("LV_SYMBOL_").unwrap_or(name);
    token(
        symbol,
        "LV_SYMBOL_",
        "AUDIO|VIDEO|LIST|OK|CLOSE|POWER|SETTINGS|HOME|DOWNLOAD|DRIVE|REFRESH|MUTE|VOLUME_MID|VOLUME_MAX|IMAGE|EDIT|PREV|PLAY|PAUSE|STOP|NEXT|EJECT|LEFT|RIGHT|PLUS|MINUS|EYE_OPEN|EYE_CLOSE|WARNING|SHUFFLE|UP|DOWN|LOOP|DIRECTORY|UPLOAD|CALL|CUT|COPY|SAVE|CHARGE|PASTE|BELL|KEYBOARD|GPS|FILE|WIFI|BATTERY_FULL|BATTERY_3|BATTERY_2|BATTERY_1|BATTERY_EMPTY|USB|BLUETOOTH|TRASH|BACKSPACE|SD_CARD|NEW_LINE|DUMMY|BULLET",
    )
}
pub(super) fn validate_selection(w: &Value) -> Result<()> {
    if w.get("selected").is_some() {
        let i = u16::try_from(number(w, "selected")?).context("Invalid option index")?;
        if let Some(options) = w["options"].as_str() {
            ensure!(
                usize::from(i) < options.split('\n').count(),
                "Selected option outside list"
            );
        }
    }
    Ok(())
}

const ALIGN: &str = "LEFT|CENTER|RIGHT|AUTO";
const SCROLL: &str = "OFF|ON|DRAG|AUTO|HIDE|UNHIDE";

pub(super) fn properties(
    c: &mut String,
    w: &Value,
    obj: &str,
    cls: &str,
    images: &Images,
) -> Result<&'static [&'static str]> {
    match cls {
        "lv_btnmatrix" => {
            if let Some(txt) = w.get("button's text") {
                let mut labels = txt
                    .as_str()
                    .context("Expected button text")?
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(literal)
                    .collect::<Result<Vec<_>>>()?;
                labels.push("\"\"".into());
                writeln!(
                    c,
                    "    static const char *{obj}_map[] = {{ {} }};\n    lv_btnmatrix_set_map({obj}, {obj}_map);",
                    labels.join(", ")
                )?;
            }
            scalar(
                c,
                obj,
                w,
                &[
                    ("one check", "lv_btnmatrix_set_one_check"),
                    ("text recolor", "lv_btnmatrix_set_recolor"),
                ],
            )?;
            if let Some(f) = w["focus"].as_i64().filter(|&n| n >= 0) {
                writeln!(c, "    lv_btnmatrix_set_focused_btn({obj}, {f});")?;
            }
            choices(
                c,
                obj,
                w,
                &[(
                    "text align",
                    "lv_btnmatrix_set_align",
                    "LV_LABEL_ALIGN_",
                    ALIGN,
                )],
            )?;
            for v in records(w, "button's ctrl")? {
                let parts = fields(v, 2)?;
                let button = parts[0].parse::<u16>()?;
                for flag in parts[1].split(['|', ',']) {
                    let flag = flag
                        .trim()
                        .strip_prefix("LV_BTNMATRIX_CTRL_")
                        .context("Invalid button control")?;
                    let ctrl = token(
                        flag,
                        "LV_BTNMATRIX_CTRL_",
                        "HIDDEN|NO_REPEAT|DISABLED|CHECKABLE|CHECK_STATE|CLICK_TRIG",
                    )?;
                    writeln!(c, "    lv_btnmatrix_set_btn_ctrl({obj}, {button}, {ctrl});")?;
                }
            }
            for v in records(w, "button's width")? {
                let parts = fields(v, 2)?;
                let button = parts[0].parse::<u16>()?;
                let width = parts[1].parse::<u8>()?;
                ensure!(
                    (1..=7).contains(&width),
                    "Unexpected matrix button width {width}"
                );
                writeln!(
                    c,
                    "    lv_btnmatrix_set_btn_width({obj}, {button}, {width});"
                )?;
            }
            Ok(&[
                "button's text",
                "one check",
                "text recolor",
                "focus",
                "text align",
                "button's ctrl",
                "button's width",
            ])
        }
        "lv_arc" => {
            for (key, setter) in [
                ("set angle", "lv_arc_set_angles"),
                ("set bg angle", "lv_arc_set_bg_angles"),
            ] {
                if let Some(vals) = w.get(key) {
                    for val in vals.as_array().context("Expected angle pairs")? {
                        let fields: Vec<_> = val
                            .as_str()
                            .context("Expected angle pair")?
                            .split('@')
                            .filter(|v| !v.is_empty())
                            .map(str::parse::<u16>)
                            .collect::<std::result::Result<_, _>>()?;
                        ensure!(fields.len() == 2, "Invalid arc angle pair");
                        writeln!(c, "    {setter}({obj}, {}, {});", fields[0], fields[1])?;
                    }
                }
            }
            scalar(
                c,
                obj,
                w,
                &[
                    ("adjustable", "lv_arc_set_adjustable"),
                    ("rotation", "lv_arc_set_rotation"),
                ],
            )?;
            Ok(&["set angle", "set bg angle", "rotation", "adjustable"])
        }
        "lv_led" => {
            if let Some(v) = w.get("switch") {
                match v.as_str() {
                    Some("On") => writeln!(c, "    lv_led_on({obj});")?,
                    Some("Off") => writeln!(c, "    lv_led_off({obj});")?,
                    _ => bail!("Unknown LED switch state"),
                }
            }
            if w["switch"] != "Off" {
                scalar(c, obj, w, &[("brightness", "lv_led_set_bright")])?;
            }
            Ok(&["brightness", "switch"])
        }
        "lv_page" => {
            scalar(
                c,
                obj,
                w,
                &[
                    ("edge flash", "lv_page_set_edge_flash"),
                    ("scroll propagation", "lv_page_set_scroll_propagation"),
                    ("scroll width", "lv_page_set_scrl_width"),
                    ("scroll height", "lv_page_set_scrl_height"),
                ],
            )?;
            choices(
                c,
                obj,
                w,
                &[(
                    "scrollbars",
                    "lv_page_set_scrollbar_mode",
                    "LV_SCROLLBAR_MODE_",
                    SCROLL,
                )],
            )?;
            Ok(&[
                "edge flash",
                "scroll propagation",
                "scroll width",
                "scroll height",
                "scrollbars",
            ])
        }
        "lv_table" => {
            use crate::widget_catalog::{TABLE_MAX_CELLS, TABLE_MAX_COLUMNS};
            if w.get("row count").is_some() || w.get("column count").is_some() {
                let count = |key: &str| -> Result<u16> {
                    match w.get(key) {
                        Some(_) => Ok(u16::try_from(number(w, key)?)
                            .with_context(|| format!("Invalid {key}"))?),
                        None => Ok(0),
                    }
                };
                let rows = count("row count")?;
                let cols = count("column count")?;
                ensure!(
                    cols <= TABLE_MAX_COLUMNS,
                    "Table supports up to {TABLE_MAX_COLUMNS} columns"
                );
                ensure!(
                    u32::from(rows) * u32::from(cols) <= u32::from(TABLE_MAX_CELLS),
                    "Too many table cells"
                );
                writeln!(c, "    lv_table_set_col_cnt({obj}, {cols});")?;
                if cols > 0 {
                    let width = number(&w["geometry"], "width")?.max(i32::from(cols));
                    for col in 0..i32::from(cols) {
                        let col_width =
                            width / i32::from(cols) + i32::from(col < width % i32::from(cols));
                        writeln!(c, "    lv_table_set_col_width({obj}, {col}, {col_width});")?;
                    }
                }
                writeln!(c, "    lv_table_set_row_cnt({obj}, {rows});")?;
            }
            Ok(&["row count", "column count"])
        }
        "lv_win" => {
            text(c, obj, w, "title", "lv_win_set_title")?;
            let header = number(w, "header height")?;
            ensure!(
                (1..=31768).contains(&header),
                "Invalid window header height"
            );
            writeln!(c, "    lv_win_set_header_height({obj}, {header});")?;
            choices(
                c,
                obj,
                w,
                &[(
                    "scrollbars",
                    "lv_win_set_scrollbar_mode",
                    "LV_SCROLLBAR_MODE_",
                    SCROLL,
                )],
            )?;
            Ok(&["title", "header height", "scrollbars"])
        }
        "lv_tileview" => {
            let cols = number(w, "tile columns")?;
            let rows = number(w, "tile rows")?;
            let x = number(w, "active x")?;
            let y = number(w, "active y")?;
            let width = number(&w["geometry"], "width")?;
            let height = number(&w["geometry"], "height")?;
            let extent =
                |n: i32, size: i32| n > 0 && size > 0 && i64::from(n) * i64::from(size) <= 31768;
            ensure!(
                extent(cols, width)
                    && extent(rows, height)
                    && i64::from(cols) * i64::from(rows) <= 65535,
                "Tile grid exceeds LVGL coordinate or tile count limit"
            );
            ensure!(
                (0..cols).contains(&x) && (0..rows).contains(&y),
                "Active tile outside grid"
            );
            writeln!(c, "    static const lv_point_t {obj}_tiles[] = {{")?;
            for j in 0..rows {
                c.push_str("        ");
                for i in 0..cols {
                    write!(c, "{{{i},{j}}},")?;
                }
                c.push('\n');
            }
            writeln!(
                c,
                "    }};\n    lv_page_set_scrollable_fit({obj}, LV_FIT_NONE);\n    lv_obj_set_size(lv_page_get_scrollable({obj}), {}, {});",
                cols * width,
                rows * height
            )?;
            writeln!(
                c,
                "    lv_tileview_set_valid_positions({obj}, {obj}_tiles, {});",
                cols * rows
            )?;
            writeln!(
                c,
                "    lv_tileview_set_tile_act({obj}, {x}, {y}, LV_ANIM_OFF);"
            )?;
            u16::try_from(number(w, "animation time")?).context("Invalid animation time")?;
            scalar(
                c,
                obj,
                w,
                &[
                    ("animation time", "lv_tileview_set_anim_time"),
                    ("edge flash", "lv_tileview_set_edge_flash"),
                ],
            )?;
            Ok(&[
                "tile columns",
                "tile rows",
                "active x",
                "active y",
                "animation time",
                "edge flash",
            ])
        }
        "lv_spinbox" => {
            let digits = w
                .get("digits")
                .map(|_| number(w, "digits"))
                .transpose()?
                .unwrap_or(5);
            let sep = w
                .get("separator position")
                .map(|_| number(w, "separator position"))
                .transpose()?
                .unwrap_or(0);
            ensure!(
                (1..=10).contains(&digits) && (0..digits).contains(&sep),
                "Invalid spinbox digit format"
            );
            if let Some(limits) = w.get("range") {
                let lo = number(limits, "min")?;
                let hi = number(limits, "max")?;
                ensure!(lo <= hi && lo > i32::MIN, "Invalid spinbox range");
                range(c, obj, w, "range", "lv_spinbox_set_range")?;
            }
            if w.get("digits").is_some() || w.get("separator position").is_some() {
                writeln!(
                    c,
                    "    lv_spinbox_set_digit_format({obj}, {digits}, {sep});"
                )?;
            }
            if w.get("value").is_some() {
                number(w, "value")?;
            }
            if w.get("step").is_some() {
                ensure!(number(w, "step")? > 0, "Spinbox step must be positive");
            }
            scalar(
                c,
                obj,
                w,
                &[
                    ("value", "lv_spinbox_set_value"),
                    ("step", "lv_spinbox_set_step"),
                    ("rollover", "lv_spinbox_set_rollover"),
                ],
            )?;
            Ok(&[
                "range",
                "value",
                "digits",
                "separator position",
                "step",
                "rollover",
            ])
        }
        "lv_tabview" => {
            if let Some(tabs) = w["add tabs"].as_array() {
                for tab in tabs {
                    let val = tab.as_str().context("Expected tab name")?;
                    let name = val.split('@').nth(1).unwrap_or(val);
                    writeln!(
                        c,
                        "    (void) lv_tabview_add_tab({obj}, {});",
                        literal(name)?
                    )?;
                }
                if let Some(i) = w["current tab"].as_u64().filter(|n| *n < tabs.len() as u64) {
                    writeln!(c, "    lv_tabview_set_tab_act({obj}, {i}, LV_ANIM_OFF);")?;
                }
            }
            choices(
                c,
                obj,
                w,
                &[(
                    "tab position",
                    "lv_tabview_set_btns_pos",
                    "LV_TABVIEW_TAB_POS_",
                    "TOP|BOTTOM|LEFT|RIGHT|NONE",
                )],
            )?;
            if let Some(mode) = w["scrollbars"].as_str() {
                let mode = token(mode, "LV_SCROLLBAR_MODE_", SCROLL)?;
                writeln!(
                    c,
                    "    for (uint16_t i = 0; i < lv_tabview_get_tab_count({obj}); ++i) lv_page_set_scrollbar_mode(lv_tabview_get_tab({obj}, i), {mode});"
                )?;
            }
            // Width zoom is an editor setting. Builder serializes it but emits no C setter.
            Ok(&[
                "add tabs",
                "current tab",
                "tab position",
                "scrollbars",
                "tab width zoom",
            ])
        }
        "lv_textarea" => {
            text(c, obj, w, "text", "lv_textarea_set_text")?;
            text(c, obj, w, "placeholder", "lv_textarea_set_placeholder_text")?;
            scalar(
                c,
                obj,
                w,
                &[
                    ("cursor blink time", "lv_textarea_set_cursor_blink_time"),
                    ("one line mode", "lv_textarea_set_one_line"),
                    ("password mode", "lv_textarea_set_pwd_mode"),
                    ("max length", "lv_textarea_set_max_length"),
                    ("cursor position", "lv_textarea_set_cursor_pos"),
                    ("scroll propagation", "lv_textarea_set_scroll_propagation"),
                    ("edge flash", "lv_textarea_set_edge_flash"),
                ],
            )?;
            choices(
                c,
                obj,
                w,
                &[
                    (
                        "text align",
                        "lv_textarea_set_text_align",
                        "LV_LABEL_ALIGN_",
                        ALIGN,
                    ),
                    (
                        "scrollbars",
                        "lv_textarea_set_scrollbar_mode",
                        "LV_SCROLLBAR_MODE_",
                        SCROLL,
                    ),
                ],
            )?;
            Ok(&[
                "text",
                "placeholder",
                "cursor blink time",
                "cursor position",
                "one line mode",
                "password mode",
                "max length",
                "text align",
                "scrollbars",
                "scroll propagation",
                "edge flash",
            ])
        }
        "lv_calendar" => {
            date(
                c,
                obj,
                w,
                "current date",
                "today",
                "lv_calendar_set_today_date",
            )?;
            date(
                c,
                obj,
                w,
                "shown date",
                "shown",
                "lv_calendar_set_showed_date",
            )?;
            for (key, suffix, len) in [
                ("day names", "day_names", 7),
                ("month names", "month_names", 12),
            ] {
                if let Some(values) = w.get(key) {
                    let names = values.as_array().context("Expected names")?;
                    ensure!(names.len() == len, "Invalid {key} array");
                    let fields = names
                        .iter()
                        .map(|n| literal(n.as_str().context("Expected name")?))
                        .collect::<Result<Vec<_>>>()?;
                    writeln!(
                        c,
                        "    static const char *{obj}_{suffix}[] = {{ {} }};\n    lv_calendar_set_{suffix}({obj}, {obj}_{suffix});",
                        fields.join(", ")
                    )?;
                }
            }
            Ok(&["current date", "shown date", "day names", "month names"])
        }
        "lv_chart" => {
            choices(
                c,
                obj,
                w,
                &[(
                    "type",
                    "lv_chart_set_type",
                    "LV_CHART_TYPE_",
                    "NONE|LINE|COLUMN",
                )],
            )?;
            if let Some(r) = w.get("y range") {
                writeln!(
                    c,
                    "    lv_chart_set_y_range({obj}, LV_CHART_AXIS_PRIMARY_Y, {}, {});",
                    number(r, "min")?,
                    number(r, "max")?
                )?;
            }
            if w.get("x division lines").is_some() && w.get("y division lines").is_some() {
                writeln!(
                    c,
                    "    lv_chart_set_div_line_count({obj}, {}, {});",
                    number(w, "y division lines")?,
                    number(w, "x division lines")?
                )?;
            }
            let mut series = Vec::new();
            for row in records(w, "add series")? {
                let parts = fields(row, 3)?;
                let hex = parts[1]
                    .strip_prefix('#')
                    .or_else(|| parts[1].strip_prefix("0x"))
                    .context("Expected chart color")?;
                ensure!(hex.len() == 6, "Expected RGB chart color");
                let rgb = u32::from_str_radix(hex, 16)?;
                let points = parts[2]
                    .split(',')
                    .filter(|v| !v.trim().is_empty())
                    .map(|v| v.trim().parse::<i16>())
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                series.push((rgb, points));
            }
            if let Some(count) = series.iter().map(|(_, v)| v.len()).max().filter(|&n| n > 0) {
                ensure!(count <= u16::MAX as usize, "Too many chart points");
                writeln!(
                    c,
                    "    if (lv_chart_get_point_count({obj}) < {count}) lv_chart_set_point_count({obj}, {count});"
                )?;
            }
            for (index, (rgb, points)) in series.iter().enumerate() {
                writeln!(
                    c,
                    "    lv_chart_series_t *{obj}_series_{index} = lv_chart_add_series({obj}, lv_color_hex(0x{rgb:06x}));"
                )?;
                writeln!(c, "    if (!{obj}_series_{index}) goto failed;")?;
                for (i, point) in points.iter().enumerate() {
                    writeln!(
                        c,
                        "    lv_chart_set_point_id({obj}, {obj}_series_{index}, {point}, {i});"
                    )?;
                }
            }
            Ok(&[
                "type",
                "y range",
                "x division lines",
                "y division lines",
                "add series",
            ])
        }
        "lv_checkbox" => {
            text(c, obj, w, "text", "lv_checkbox_set_text")?;
            scalar(c, obj, w, &[("checked", "lv_checkbox_set_checked")])?;
            if w["disabled"] == true {
                writeln!(c, "    lv_checkbox_set_disabled({obj});")?;
            }
            Ok(&["text", "checked", "disabled"])
        }
        "lv_cpicker" => {
            choices(
                c,
                obj,
                w,
                &[
                    (
                        "type",
                        "lv_cpicker_set_type",
                        "LV_CPICKER_TYPE_",
                        "DISC|RECT",
                    ),
                    (
                        "color mode",
                        "lv_cpicker_set_color_mode",
                        "LV_CPICKER_COLOR_MODE_",
                        "HUE|SATURATION|VALUE",
                    ),
                ],
            )?;
            scalar(
                c,
                obj,
                w,
                &[
                    ("hue", "lv_cpicker_set_hue"),
                    ("saturation", "lv_cpicker_set_saturation"),
                    ("value", "lv_cpicker_set_value"),
                    ("knob colored", "lv_cpicker_set_knob_colored"),
                ],
            )?;
            if let Some(v) = w.get("color") {
                writeln!(
                    c,
                    "    lv_cpicker_set_color({obj}, LV_COLOR_MAKE({}, {}, {}));",
                    number(v, "red")?,
                    number(v, "green")?,
                    number(v, "blue")?
                )?;
            }
            Ok(&[
                "type",
                "color mode",
                "hue",
                "saturation",
                "value",
                "color",
                "knob colored",
            ])
        }
        "lv_dropdown" => {
            validate_selection(w)?;
            text(c, obj, w, "options", "lv_dropdown_set_options")?;
            scalar(
                c,
                obj,
                w,
                &[
                    ("selected", "lv_dropdown_set_selected"),
                    ("max height", "lv_dropdown_set_max_height"),
                ],
            )?;
            choices(
                c,
                obj,
                w,
                &[(
                    "dir",
                    "lv_dropdown_set_dir",
                    "LV_DROPDOWN_DIR_",
                    "UP|DOWN|LEFT|RIGHT",
                )],
            )?;
            if let Some(v) = w.get("arrow") {
                let symbol = match v.as_str() {
                    Some("None") => "NULL".into(),
                    Some(v) => token(v, "LV_SYMBOL_", "UP|DOWN|LEFT|RIGHT")?,
                    _ => bail!("Expected arrow direction"),
                };
                writeln!(c, "    lv_dropdown_set_symbol({obj}, {symbol});")?;
            }
            if w["open"] == true {
                writeln!(c, "    lv_dropdown_open({obj});")?;
            }
            Ok(&["options", "selected", "max height", "dir", "arrow", "open"])
        }
        "lv_gauge" | "lv_lmeter" => {
            if cls == "lv_gauge" {
                range(c, obj, w, "range", "lv_gauge_set_range")?;
                if let Some(s) = w.get("scale") {
                    writeln!(
                        c,
                        "    lv_gauge_set_scale({obj}, {}, {}, {});",
                        number(s, "angle")?,
                        number(s, "lines")?,
                        number(s, "labels")?
                    )?;
                }
                scalar(
                    c,
                    obj,
                    w,
                    &[("critical value", "lv_gauge_set_critical_value")],
                )?;
                if let Some(v) = w.get("value") {
                    let n = v.as_i64().context("Expected gauge value")?;
                    writeln!(c, "    lv_gauge_set_value({obj}, 0, {n});")?;
                }
                Ok(&["range", "scale", "critical value", "value"])
            } else {
                range(c, obj, w, "range", "lv_linemeter_set_range")?;
                if let Some(s) = w.get("scale") {
                    writeln!(
                        c,
                        "    lv_linemeter_set_scale({obj}, {}, {});",
                        number(s, "angle")?,
                        number(s, "lines")?
                    )?;
                }
                scalar(
                    c,
                    obj,
                    w,
                    &[
                        ("value", "lv_linemeter_set_value"),
                        ("angle", "lv_linemeter_set_angle_offset"),
                    ],
                )?;
                Ok(&["range", "scale", "value", "angle"])
            }
        }
        "lv_kb" => {
            choices(
                c,
                obj,
                w,
                &[(
                    "mode",
                    "lv_keyboard_set_mode",
                    "LV_KEYBOARD_MODE_",
                    "TEXT_LOWER|TEXT_UPPER|SPECIAL|NUM",
                )],
            )?;
            scalar(
                c,
                obj,
                w,
                &[("cursor manager", "lv_keyboard_set_cursor_manage")],
            )?;
            Ok(&["mode", "cursor manager", "assign text area"])
        }
        "lv_list" => {
            scalar(
                c,
                obj,
                w,
                &[
                    ("edge flash", "lv_list_set_edge_flash"),
                    ("scroll propagation", "lv_list_set_scroll_propagation"),
                ],
            )?;
            for v in records(w, "items")? {
                let src = list_source(field(v, "img")?, images)?;
                writeln!(
                    c,
                    "    lv_list_add_btn({obj}, {src}, {});",
                    literal(field(v, "name")?)?
                )?;
            }
            Ok(&["items", "edge flash", "scroll propagation"])
        }
        "lv_roller" => {
            validate_selection(w)?;
            if w.get("options").is_some() {
                writeln!(
                    c,
                    "    lv_roller_set_options({obj}, {}, LV_ROLLER_MODE_NORMAL);",
                    literal(field(w, "options")?)?
                )?;
            }
            choices(
                c,
                obj,
                w,
                &[("align", "lv_roller_set_align", "LV_LABEL_ALIGN_", ALIGN)],
            )?;
            scalar(
                c,
                obj,
                w,
                &[
                    ("auto fit", "lv_roller_set_auto_fit"),
                    ("animation time", "lv_roller_set_anim_time"),
                    ("visible rows", "lv_roller_set_visible_row_count"),
                ],
            )?;
            if let Some(i) = w.get("selected") {
                writeln!(c, "    lv_roller_set_selected({obj}, {i}, LV_ANIM_OFF);")?;
            }
            Ok(&[
                "options",
                "selected",
                "align",
                "auto fit",
                "animation time",
                "visible rows",
            ])
        }
        "lv_switch" => {
            if let Some(v) = w.get("state") {
                let cmd = if v.as_bool().context("Expected switch state")? {
                    "on"
                } else {
                    "off"
                };
                writeln!(c, "    lv_switch_{cmd}({obj}, LV_ANIM_OFF);")?;
            }
            Ok(&["state"])
        }
        _ => bail!("Unsupported widget {cls}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn changed_controls_use_native_saved_records() {
        let mut out = String::new();
        let matrices =
            json!({"button's ctrl":["0@LV_BTNMATRIX_CTRL_HIDDEN@"],"button's width":["0@2@"]});
        properties(&mut out, &matrices, "m", "lv_btnmatrix", &Images::new()).unwrap();
        assert!(out.contains("lv_btnmatrix_set_btn_width(m, 0, 2)"));
        let chart = json!({"add series":["1@#FF0000@0,20,80,100@"]});
        properties(&mut out, &chart, "c", "lv_chart", &Images::new()).unwrap();
        assert!(out.contains("lv_chart_set_point_id(c, c_series_0, 100, 3)"));
        let list = json!({"items":[{"name":"New item","img":"None"}]});
        properties(&mut out, &list, "l", "lv_list", &Images::new()).unwrap();
        assert!(out.contains("lv_list_add_btn(l, NULL, \"New item\")"));
    }
}
