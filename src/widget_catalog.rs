//! Builder 2.00.6 creation defaults plus controls and parts from the Novatek LVGL 7 SDK.
use serde_json::{Value, json};

// The Novatek LVGL 7 SDK sets LV_TABLE_COL_MAX to 12 and rejects counts >= 12.
pub const TABLE_MAX_COLUMNS: u16 = 11;
// This SDK stores the flat cell index in a uint16_t.
pub const TABLE_MAX_CELLS: u16 = u16::MAX;

pub const TRANSITION_PATHS: &[&str] = &[
    "Linear",
    "Ease in",
    "Ease out",
    "Ease in out",
    "Overshoot",
    "Bounce",
    "Step",
];

pub const WIDGETS: &[(&str, &str)] = &[
    ("lv_btn", "Button"),
    ("lv_btnmatrix", "Button Matrix"),
    ("lv_imgbtn", "Image button"),
    ("lv_arc", "Arc"),
    ("lv_bar", "Bar"),
    ("lv_img", "Image"),
    ("lv_led", "LED"),
    ("lv_label", "Label"),
    ("lv_msgbox", "Message box"),
    ("lv_page", "Page"),
    ("lv_table", "Table"),
    ("lv_tabview", "Tabview"),
    ("lv_textarea", "Text area"),
    ("lv_calendar", "Calendar"),
    ("lv_chart", "Chart"),
    ("lv_checkbox", "Check box"),
    ("lv_cpicker", "Color picker"),
    ("lv_cont", "Container"),
    ("lv_dropdown", "Dropdown"),
    ("lv_gauge", "Gauge"),
    ("lv_kb", "Keyboard"),
    ("lv_line", "Line"),
    ("lv_lmeter", "Line meter"),
    ("lv_list", "List"),
    ("lv_roller", "Roller"),
    ("lv_slider", "Slider"),
    ("lv_spinbox", "Spinbox"),
    ("lv_spinner", "Spinner"),
    ("lv_switch", "Switch"),
    ("lv_canvas", "Canvas"),
    ("lv_tileview", "Tile view"),
    ("lv_win", "Window"),
];

pub const LVGL96_ONLY: &[(&str, &str)] = &[
    ("lv_animimg", "Animation Image"),
    ("lv_lottie", "Lottie"),
    ("lv_menu", "Menu"),
    ("lv_scale", "Scale"),
    ("lv_span", "Span"),
];

/// Widgets for which the editor can emit a native LVGL 9.6 object.
pub fn lvgl96_constructor(class: &str) -> Option<&'static str> {
    Some(match class {
        "lv_obj" | "lv_cont" | "lv_page" => "lv_obj",
        "lv_btn" => "lv_button",
        "lv_img" => "lv_image",
        "lv_imgbtn" => "lv_imagebutton",
        "lv_kb" => "lv_keyboard",
        "lv_btnmatrix" => "lv_buttonmatrix",
        "lv_label" => "lv_label",
        "lv_table" => "lv_table",
        "lv_bar" => "lv_bar",
        "lv_slider" => "lv_slider",
        "lv_switch" => "lv_switch",
        "lv_checkbox" => "lv_checkbox",
        "lv_led" => "lv_led",
        "lv_arc" => "lv_arc",
        "lv_dropdown" => "lv_dropdown",
        "lv_roller" => "lv_roller",
        "lv_textarea" => "lv_textarea",
        "lv_spinbox" => "lv_spinbox",
        "lv_spinner" => "lv_spinner",
        "lv_msgbox" => "lv_msgbox",
        "lv_list" => "lv_list",
        "lv_line" => "lv_line",
        "lv_animimg" => "lv_animimg",
        "lv_lottie" => "lv_lottie",
        "lv_span" => "lv_spangroup",
        "lv_menu" => "lv_menu",
        "lv_scale" => "lv_scale",
        "lv_win" => "lv_win",
        "lv_canvas" => "lv_canvas",
        "lv_calendar" => "lv_calendar",
        "lv_chart" => "lv_chart",
        "lv_tabview" => "lv_tabview",
        "lv_tileview" => "lv_tileview",

        _ => return None,
    })
}

/// Optional LVGL 9.6 properties. Inspecting an older project must not materialize defaults.
pub fn lvgl96_options(class: &str) -> Value {
    match class {
        "lv_arc" => json!({"use value":false,"range":{"min":0,"max":100},"value":0}),
        "lv_bar" | "lv_slider" => json!({"orientation":"Auto","start value":0}),
        "lv_calendar" => json!({"calendar header":"None"}),
        "lv_canvas" => json!({"rectangles":[]}),
        "lv_chart" => {
            json!({"point count":0,"secondary y range":{"min":0,"max":100}})
        }
        "lv_dropdown" => json!({"button label":""}),
        "lv_imgbtn" => {
            json!({"released left":"default","released right":"default","press transition ms":0,"pressed width growth":0})
        }
        "lv_kb" => json!({"popovers":false}),
        "lv_textarea" => {
            json!({"accepted characters":"","password show ms":1500,"cursor click":true})
        }
        "lv_led" => json!({"led color":"0xff0000"}),
        "lv_menu" => json!({"menu entries":[]}),
        "lv_msgbox" => json!({"title":"","close button":false}),
        "lv_roller" => json!({"infinite":false}),
        "lv_switch" => json!({"disabled":false}),
        "lv_table" => json!({"cells":[]}),
        "lv_tileview" => json!({"tiles":[]}),
        "lv_win" => json!({"toolbar":[]}),
        _ => Value::Null,
    }
}

/// Native projects store chart series as id@color@csv@. New 9.6 series can also name their Y axis.
pub fn chart_series(row: &Value) -> Option<(&str, &str, &str)> {
    if let Some(record) = row.as_str() {
        let mut parts = record.strip_suffix('@').unwrap_or(record).splitn(3, '@');
        let color = parts.nth(1)?;
        return Some(("Primary", color, parts.next()?));
    }
    Some((
        row["axis"].as_str()?,
        row["color"].as_str()?,
        row["values"].as_str()?,
    ))
}

pub fn entry_default(key: &str) -> Option<Value> {
    Some(match key {
        "cells" => json!({"row":0,"column":0,"text":"Text"}),
        "tiles" => json!({"x":0,"y":0,"directions":"All"}),
        "menu entries" => json!({"text":"Item","detail":""}),
        "toolbar" => json!({"icon":"LEFT","width":40,"before title":false}),
        "rectangles" => {
            json!({"x":0,"y":0,"width":20,"height":20,"radius":0,"fill color":"0xff0000","border color":"0x000000","border width":0,"outline color":"0x000000","outline width":0,"outline pad":0,"outline opacity":255})
        }
        "items" => json!({"name":"Item","img":"","heading":false}),
        "points" => json!({"x":0,"y":0}),
        "add series" => json!("1@0x2196f3@10,20,30@"),
        _ => return None,
    })
}

/// Use the reference screen height if the caller has no display configuration.
pub fn properties(class: &str) -> Option<Value> {
    properties_for_display(class, 600)
}

/// Native part IDs stored by the project for each supported widget.
pub fn style_parts(class: &str) -> &'static [u8] {
    match class {
        "lv_animimg" | "lv_lottie" | "lv_span" | "lv_menu" | "lv_btn" | "lv_imgbtn"
        | "lv_canvas" | "lv_img" | "lv_led" | "lv_label" | "lv_cont" | "lv_line" | "lv_lmeter" => {
            &[0]
        }
        "lv_scale" | "lv_tileview" | "lv_arc" | "lv_gauge" | "lv_slider" | "lv_switch" => {
            &[0, 1, 2]
        }
        "lv_btnmatrix" | "lv_bar" | "lv_cpicker" | "lv_kb" | "lv_spinner" => &[0, 1],
        "lv_win" | "lv_dropdown" => &[0, 64, 65, 66],
        "lv_msgbox" => &[0, 64, 65],
        "lv_page" => &[0, 64, 1, 2],
        "lv_table" | "lv_textarea" => &[0, 1, 2, 3, 4],
        "lv_tabview" => &[0, 64, 65, 66, 67],
        "lv_calendar" | "lv_chart" => &[0, 1, 2, 3],
        "lv_checkbox" => &[0, 64],
        "lv_list" => &[0, 1, 64, 2],
        "lv_roller" | "lv_spinbox" => &[0, 3],
        _ => &[],
    }
}

/// XY is assigned by the insertion action. The drop-down height follows LVGL
/// 7's 3/4-display-height rule. Other sizes are the builder's initial geometry.
pub fn properties_for_display(class: &str, display_height: u32) -> Option<Value> {
    let (width, height, default_font_parts, mut widget_properties): (u32, u32, &[u8], Value) =
        match class {
            "lv_animimg" => (
                96,
                96,
                &[],
                json!({"frames":[],"duration ms":1000,"play count":0}),
            ),
            "lv_lottie" => (
                120,
                120,
                &[],
                json!({"animation json":"","animation file":""}),
            ),
            "lv_span" => (180, 64, &[], json!({"spans":[{"text":"Text"}]})),
            "lv_menu" => (200, 160, &[], json!({"title":"Menu","click":true})),
            "lv_scale" => (
                180,
                100,
                &[],
                json!({"mode":"Horizontal Bottom","range":{"min":0,"max":100},"ticks":11,"major tick every":5,"show labels":true,"click":false}),
            ),
            "lv_btn" => (
                100,
                35,
                &[],
                json!({
                    "checkable": false,
                    "click": true,
                    "fit": "None",
                    "layout": "Center",
                    "state": "Released",
                    "style": "Custome Style"
                }),
            ),
            "lv_btnmatrix" => (
                150,
                100,
                &[],
                json!({
                    "button's ctrl": [],
                    "button's text": "Btn1,Btn2,Btn3,\n,Btn4,Btn5",
                    "button's width": [],
                    "click": true,
                    "focus": -1,
                    "one check": false,
                    "text align": "Left",
                    "text recolor": false
                }),
            ),
            "lv_imgbtn" => (
                100,
                35,
                &[],
                json!({
                    "checkable": false,
                    "click": true,
                    "layout": "Center",
                    "source checked disabled": "default",
                    "source checked pressed": "default",
                    "source checked released": "default",
                    "source disabled": "default",
                    "source pressed": "default",
                    "source released": "default",
                    "state": "Released"
                }),
            ),
            "lv_canvas" => (120, 80, &[], json!({"fill color":"0x306070","click":false})),
            "lv_win" => (
                220,
                150,
                &[],
                json!({"title":"Window","header height":32,"scrollbars":"Auto","click":true}),
            ),
            "lv_tileview" => (
                160,
                100,
                &[],
                json!({"tile columns":2,"tile rows":1,"active x":0,"active y":0,"animation time":300,"edge flash":false,"click":true}),
            ),
            "lv_arc" => (
                75,
                75,
                &[],
                json!({
                    "click": true,
                    "adjustable": false,
                    "rotation": 0,
                    "set angle": ["135@135@"],
                    "set bg angle": ["135@45@"],
                    "style": "Custome Style"
                }),
            ),
            "lv_bar" => (
                200,
                30,
                &[],
                json!({
                    "animation state": "On",
                    "animation time": 200,
                    "click": false,
                    "range": {"max": 100, "min": 0},
                    "style": "Custome Style",
                    "type": "Normal",
                    "value": 0
                }),
            ),
            "lv_img" => (
                60,
                60,
                &[],
                json!({
                    "auto size": true,
                    "click": false,
                    "offset": {"X": 0, "Y": 0},
                    "source": "default"
                }),
            ),
            "lv_led" => (
                43,
                43,
                &[],
                json!({
                    "brightness": 255,
                    "click": true,
                    "switch": "On"
                }),
            ),
            "lv_label" => (
                29,
                16,
                &[],
                json!({
                    "align": "Left",
                    "click": false,
                    "font type": "Font_Type0",
                    "long mode": "Expand",
                    "recolor": false,
                    "string id": "None",
                    "text": "Text"
                }),
            ),
            "lv_msgbox" => (
                200,
                46,
                &[0],
                json!({
                    "add buttons": [],
                    "animation time": 200,
                    "button's text": "",
                    "click": true,
                    "content": "Message",
                    "font type(bg)": "Font_Type0",
                    "font type(btn)": "Font_Type0",
                    "font type(btn_bg)": "Font_Type0",
                    "recolor": false,
                    "string id": "None"
                }),
            ),
            "lv_page" => (
                100,
                35,
                &[0],
                json!({
                    "click": true,
                    "edge flash": false,
                    "scroll height": 7,
                    "scroll propagation": false,
                    "scroll width": 72,
                    "scrollbars": "Auto"
                }),
            ),
            "lv_table" => (
                289,
                197,
                &[0],
                json!({
                    "click": true,
                    "row count": 3,
                    "column count": 3
                }),
            ),
            "lv_tabview" => (
                100,
                150,
                &[66],
                json!({
                    "add tabs": [],
                    "click": true,
                    "current tab": 65535,
                    "scrollbars": "Auto",
                    "style": "Custome Style",
                    "tab position": "Top",
                    "tab width zoom": 100
                }),
            ),
            "lv_textarea" => (
                100,
                30,
                &[],
                json!({
                    "click": true,
                    "cursor blink time": 400,
                    "cursor position": 0,
                    "edge flash": false,
                    "max length": 0,
                    "one line mode": false,
                    "password mode": false,
                    "placeholder": "",
                    "scroll propagation": false,
                    "scrollbars": "Drag",
                    "text": "Text area",
                    "text align": "Left"
                }),
            ),
            "lv_calendar" => (
                250,
                200,
                &[1, 2, 3],
                json!({
                    "click": true,
                    "current date": "2020-01-01",
                    "day names": ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"],
                    "month names": ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
                    "shown date": "2020-01-01"
                }),
            ),
            "lv_chart" => (
                200,
                150,
                &[0],
                json!({
                    "add series": [],
                    "click": true,
                    "type": "Line",
                    "x division lines": 5,
                    "y division lines": 3,
                    "y range": {"max": 100, "min": 0}
                }),
            ),
            "lv_checkbox" => (
                116,
                22,
                &[0],
                json!({
                    "checked": false,
                    "click": true,
                    "disabled": false,
                    "text": "Check box"
                }),
            ),
            "lv_cpicker" => (
                100,
                100,
                &[],
                json!({
                    "click": true,
                    "color": {"alpha": 255, "blue": 0, "green": 0, "red": 255},
                    "color mode": "Hue",
                    "hue": 0,
                    "knob colored": true,
                    "saturation": 100,
                    "type": "Disc",
                    "value": true
                }),
            ),
            "lv_cont" => (
                100,
                100,
                &[],
                json!({
                    "click": true,
                    "layout": "Off"
                }),
            ),
            "lv_dropdown" => (
                100,
                34,
                &[0, 64, 66],
                json!({
                    "arrow": "Down",
                    "selected": 0,
                    "click": true,
                    "dir": "Down",
                    "max height": (u64::from(display_height) * 3 / 4),
                    "open": false,
                    "options": "Option 1\nOption 2\nOption 3"
                }),
            ),
            "lv_gauge" => (
                100,
                100,
                &[0],
                json!({
                    "click": true,
                    "critical value": 79,
                    "range": {"max": 100, "min": 0},
                    "scale": {"angle": 270, "labels": 6, "lines": 21},
                    "value": 0
                }),
            ),
            "lv_kb" => (
                200,
                80,
                &[1],
                json!({
                    "assign text area": "None",
                    "click": true,
                    "cursor manager": false,
                    "mode": "Text Lower"
                }),
            ),
            "lv_line" => (
                200,
                30,
                &[],
                json!({
                    "auto size": true,
                    "click": false,
                    "inverty": false,
                    "points": []
                }),
            ),
            "lv_lmeter" => (
                100,
                100,
                &[],
                json!({
                    "angle": 0,
                    "click": true,
                    "range": {"max": 100, "min": 0},
                    "scale": {"angle": 240, "lines": 18},
                    "value": 0
                }),
            ),
            "lv_list" => (
                75,
                60,
                &[0],
                json!({
                    "click": true,
                    "edge flash": false,
                    "items": [],
                    "scroll propagation": false
                }),
            ),
            "lv_roller" => (
                99,
                100,
                &[0, 3],
                json!({
                    "align": "Center",
                    "animation time": 200,
                    "auto fit": true,
                    "click": true,
                    "options": "Option 1\nOption 2\nOption 3\nOption 4\nOption 5",
                    "selected": 0,
                    "visible rows": 3
                }),
            ),
            "lv_slider" => (
                150,
                25,
                &[],
                json!({
                    "animation state": "On",
                    "animation time": 200,
                    "click": true,
                    "range": {"max": 100, "min": 0},
                    "style": "Custome Style",
                    "type": "Normal",
                    "value": 0
                }),
            ),
            "lv_spinbox" => (
                80,
                34,
                &[0, 3],
                json!({
                    "range":{"min":-99999,"max":99999}, "value":0, "digits":5,
                    "separator position":0, "step":1, "rollover":false,
                    "click": true
                }),
            ),
            "lv_spinner" => (
                100,
                100,
                &[],
                json!({
                    "arc length": 60,
                    "click": true,
                    "spin dir": "Forward",
                    "spin time(ms)": 1000,
                    "spin type": "Spinning"
                }),
            ),
            "lv_switch" => (
                70,
                35,
                &[],
                json!({
                    "click": true,
                    "state": false,
                    "style": "Custome Style"
                }),
            ),
            _ => return None,
        };
    let parts = style_parts(class);
    let mut styles = Vec::with_capacity(parts.len() * 7);
    for &part in parts {
        for state in 0..7 {
            let mut style = json!({"part":part,"state":state});
            if state == 0 {
                if default_font_parts.contains(&part) {
                    style["Text"] = json!({"text_font":"montserrat 16 4bpp"});
                }
                if part == 0 && class == "lv_tabview" {
                    style["Background"] = json!({"bg_color":"0xeaeff3"});
                }
                if part == 0 && class == "lv_bar" {
                    style["Background"] = json!({"bg_color":"0xe8e8e8"});
                }
            }
            styles.push(style);
        }
    }
    widget_properties["styles"] = Value::Array(styles);
    widget_properties["geometry"] = json!({"x":0,"y":0,"width":width,"height":height});
    Some(widget_properties)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_exposed_classes_have_geometry_and_seven_states_per_part() {
        let mut seen = std::collections::HashSet::new();
        for (class, _) in WIDGETS {
            assert!(seen.insert(class));
            let defaults = properties(class).unwrap();
            let size = &defaults["geometry"];
            assert!(size["width"].as_u64().unwrap() > 0 && size["height"].as_u64().unwrap() > 0);
            let styles = defaults["styles"].as_array().unwrap();
            assert_eq!(styles.len() % 7, 0);
            for states in styles.as_chunks::<7>().0 {
                for (state, style) in states.iter().enumerate() {
                    assert_eq!(style["state"], state);
                    assert_eq!(style["part"], states[0]["part"]);
                }
            }
        }
        assert_eq!(seen.len(), 32);
        assert!(properties("lv_obj").is_none());
    }

    #[test]
    fn dropdown_and_keyboard_use_current_builder_parts_and_class_names() {
        let dropdown = properties_for_display("lv_dropdown", 640).unwrap();
        assert_eq!(dropdown["max height"], 480);
        assert_eq!(dropdown["styles"][7]["part"], 64);
        assert_eq!(
            dropdown["styles"][21]["Text"]["text_font"],
            "montserrat 16 4bpp"
        );
        assert_eq!(properties("lv_kb").unwrap()["mode"], "Text Lower");
        assert_eq!(properties("lv_lmeter").unwrap()["scale"]["lines"], 18);
    }
}

/// Both project formats embed the original JSON. External image paths would
/// cease to resolve when the document is loaded from firmware memory.
pub fn validate_lottie(data: &str) -> anyhow::Result<()> {
    let v: Value = serde_json::from_str(data)?;
    anyhow::ensure!(
        v["layers"].is_array()
            && v["w"].as_u64().is_some_and(|n| n > 0)
            && v["h"].as_u64().is_some_and(|n| n > 0)
            && v["fr"].as_f64().is_some_and(|n| n > 0.)
            && v["ip"]
                .as_f64()
                .zip(v["op"].as_f64())
                .is_some_and(|(a, b)| b > a),
        "Invalid Lottie dimensions, timeline or layers"
    );
    for asset in v["assets"].as_array().into_iter().flatten() {
        if let Some(path) = asset["p"].as_str() {
            anyhow::ensure!(
                path.starts_with("data:"),
                "Embed the image asset {path} in the Lottie JSON before importing"
            );
        }
    }
    Ok(())
}
