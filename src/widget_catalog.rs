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

pub const LVGL96_ONLY: &[(&str, &str)] = &[("lv_menu", "Menu"), ("lv_scale", "Scale")];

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

/// Use the reference screen height if the caller has no display configuration.
pub fn properties(class: &str) -> Option<Value> {
    properties_for_display(class, 600)
}

/// XY is assigned by the insertion action. The drop-down height follows LVGL
/// 7's 3/4-display-height rule. Other sizes are the builder's initial geometry.
pub fn properties_for_display(class: &str, display_height: u32) -> Option<Value> {
    let (width, height, parts, font_parts, mut values): (u32, u32, &[u8], &[u8], Value) =
        match class {
            "lv_menu" => (200, 160, &[0], &[], json!({"title":"Menu","click":true})),
            "lv_scale" => (
                180,
                100,
                &[0, 1, 2],
                &[],
                json!({"mode":"Horizontal Bottom","range":{"min":0,"max":100},"ticks":11,"major tick every":5,"show labels":true,"click":false}),
            ),
            "lv_btn" => (
                100,
                35,
                &[0],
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
                &[0, 1],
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
                &[0],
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
            "lv_canvas" => (
                120,
                80,
                &[0],
                &[],
                json!({"fill color":"0x306070","click":false}),
            ),
            "lv_win" => (
                220,
                150,
                &[0, 64, 65, 66],
                &[],
                json!({"title":"Window","header height":32,"scrollbars":"Auto","click":true}),
            ),
            "lv_tileview" => (
                160,
                100,
                &[0, 1, 2],
                &[],
                json!({"tile columns":2,"tile rows":1,"active x":0,"active y":0,"animation time":300,"edge flash":false,"click":true}),
            ),
            "lv_arc" => (
                75,
                75,
                &[0, 1, 2],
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
                &[0, 1],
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
                &[0],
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
                &[0],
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
                &[0],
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
                &[0, 64, 65],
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
                &[0, 64, 1, 2],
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
                &[0, 1, 2, 3, 4],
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
                &[0, 64, 65, 66, 67],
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
                &[0, 1, 2, 3, 4],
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
                &[0, 1, 2, 3],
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
                &[0, 1, 2, 3],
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
                &[0, 64],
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
                &[0, 1],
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
                &[0],
                &[],
                json!({
                    "click": true,
                    "layout": "Off"
                }),
            ),
            "lv_dropdown" => (
                100,
                34,
                &[0, 64, 65, 66],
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
                &[0, 1, 2],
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
                &[0, 1],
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
                &[0],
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
                &[0],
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
                &[0, 1, 64, 2],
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
                &[0, 1, 2],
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
                &[0, 1],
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
                &[0, 1, 2],
                &[],
                json!({
                    "click": true,
                    "state": false,
                    "style": "Custome Style"
                }),
            ),
            _ => return None,
        };
    let mut styles = Vec::with_capacity(parts.len() * 7);
    for &part in parts {
        for state in 0..7 {
            let mut style = json!({"part":part,"state":state});
            if state == 0 {
                if font_parts.contains(&part) {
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
    values["styles"] = Value::Array(styles);
    values["geometry"] = json!({"x":0,"y":0,"width":width,"height":height});
    Some(values)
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
