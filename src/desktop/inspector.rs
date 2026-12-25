use cpui::{Color, IconName, Sizing, Ui};
use serde_json::{Value, json};
use sportcam_builder::interface_language::translator;

const STYLE_GROUPS: &[(&str, &[&str])] = &[
    (
        "Mix",
        &[
            "radius",
            "opa_scale",
            "clip_corner",
            "mix_size",
            "transform_width",
            "transform_height",
            "transform_angle",
            "transform_zoom",
        ],
    ),
    (
        "Padding",
        &[
            "pad_top",
            "pad_bottom",
            "pad_left",
            "pad_right",
            "pad_inner",
        ],
    ),
    (
        "Margin",
        &["margin_top", "margin_bottom", "margin_left", "margin_right"],
    ),
    (
        "Background",
        &[
            "bg_color",
            "bg_opa",
            "bg_grad_color",
            "bg_grad_dir",
            "bg_main_stop",
            "bg_grad_stop",
            "bg_blend_mode",
        ],
    ),
    (
        "Border",
        &[
            "border_width",
            "border_color",
            "border_opa",
            "border_side",
            "border_post",
            "border_blend_mode",
        ],
    ),
    (
        "Outline",
        &[
            "outline_width",
            "outline_color",
            "outline_opa",
            "outline_pad",
            "outline_blend_mode",
        ],
    ),
    (
        "Shadow",
        &[
            "shadow_width",
            "shadow_color",
            "shadow_opa",
            "shadow_ofs_x",
            "shadow_ofs_y",
            "shadow_spread",
            "shadow_blend_mode",
        ],
    ),
    (
        "Patter",
        &[
            "pattern_image",
            "pattern_opa",
            "pattern_recolor",
            "pattern_recolor_opa",
            "pattern_repeat",
            "pattern_blend_mode",
        ],
    ),
    (
        "Value",
        &[
            "value_str",
            "value_blend_mode",
            "value_color",
            "value_font",
            "value_opa",
            "value_letter_space",
            "value_line_space",
            "value_ofs_x",
            "value_ofs_y",
            "value_align",
        ],
    ),
    (
        "Text",
        &[
            "text_color",
            "text_opa",
            "text_font",
            "text_letter_space",
            "text_line_space",
            "text_decor",
            "text_sel_color",
            "text_sel_bg_color",
            "text_blend_mode",
        ],
    ),
    (
        "Line",
        &[
            "line_color",
            "line_width",
            "line_opa",
            "line_dash_width",
            "line_dash_gap",
            "line_rounded",
            "line_blend_mode",
        ],
    ),
    (
        "Image",
        &[
            "image_opa",
            "image_recolor",
            "image_recolor_opa",
            "image_blend_mode",
        ],
    ),
    (
        "Transition",
        &[
            "transition_path",
            "transition_time",
            "transition_delay",
            "transition_prop_1",
            "transition_prop_2",
            "transition_prop_3",
            "transition_prop_4",
            "transition_prop_5",
            "transition_prop_6",
        ],
    ),
    (
        "Scale",
        &[
            "scale_width",
            "scale_border_width",
            "scale_end_border_width",
            "scale_end_line_width",
            "scale_grad_color",
            "scale_end_color",
        ],
    ),
];

pub(super) fn row<R>(ui: &mut Ui<'_>, label: &str, value: impl FnOnce(&mut Ui<'_>) -> R) -> R {
    let tr = translator(ui);
    ui.row()
        .w_fill()
        .px(5)
        .gap(4)
        .items_center()
        .children(|ui| {
            ui.text(tr(label))
                .w(Sizing::Percent(0.43))
                .truncate()
                .tooltip(tr(label));
            value(ui)
        })
}

pub(super) fn heading(ui: &mut Ui<'_>) {
    let tr = translator(ui);
    let theme = ui.theme();
    ui.row()
        .w_fill()
        .items_center()
        .bg(theme.muted)
        .rounded_sm()
        .px(5)
        .py(4)
        .gap(4)
        .children(|ui| {
            ui.text(tr("Property"))
                .w(Sizing::Percent(0.43))
                .text_sm()
                .font_semibold();
            ui.text(tr("Value")).text_sm().font_semibold();
        });
}

fn scalar(ui: &mut Ui<'_>, key: &str, v: &mut Value) -> bool {
    match v {
        Value::Null => {
            ui.text("null").muted();
            false
        }
        Value::Bool(b) => ui.checkbox(b, "").aria_label(key).changed(),
        Value::Number(n) => {
            if let Some(mut x) = n.as_i64() {
                if ui
                    .number_input(&mut x, i64::MIN..=i64::MAX)
                    .small()
                    .w_fill()
                    .aria_label(key)
                    .changed()
                {
                    *n = x.into();
                    return true;
                }
            } else if let Some(mut x) = n.as_u64() {
                if ui
                    .number_input(&mut x, u64::MIN..=u64::MAX)
                    .small()
                    .w_fill()
                    .aria_label(key)
                    .changed()
                {
                    *n = x.into();
                    return true;
                }
            } else if let Some(mut x) = n.as_f64()
                && ui
                    .number_input(&mut x, f64::MIN..=f64::MAX)
                    .small()
                    .w_fill()
                    .aria_label(key)
                    .changed()
                && let Some(value) = serde_json::Number::from_f64(x)
            {
                *n = value;
                return true;
            }
            false
        }
        Value::String(s) => {
            if (key.contains("color") || key.ends_with("recolor"))
                && let Some(rgb) = s
                    .strip_prefix("0x")
                    .filter(|hex| hex.len() == 6)
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            {
                let mut color = Color::hex(rgb);
                let tr = translator(ui);
                if ui.color_picker(&mut color).aria_label(tr(key)).changed() {
                    let byte = |c: f32| (c.clamp(0., 1.) * 255.).round() as u8;
                    *s = format!(
                        "0x{:02x}{:02x}{:02x}",
                        byte(color.r),
                        byte(color.g),
                        byte(color.b)
                    );
                    return true;
                }
                return false;
            }
            ui.key("text-value", |ui| {
                if s.contains('\n') {
                    ui.textarea(s).aria_label(key).changed()
                } else {
                    ui.text_input(s).small().w_fill().aria_label(key).changed()
                }
            })
        }
        _ => false,
    }
}

pub(super) fn editor(ui: &mut Ui<'_>, key: &str, v: &mut Value) -> bool {
    edit_field(ui, key, v, false)
}

fn edit_field(ui: &mut Ui<'_>, key: &str, v: &mut Value, modern_widget: bool) -> bool {
    let tr = translator(ui);
    ui.key(key, |ui| match v {
        Value::Object(map) => {
            let mut changed = false;
            ui.collapsible(tr(key)).children(|ui| {
                for (name, item) in map {
                    changed |= editor(ui, name, item);
                }
            });
            changed
        }
        Value::Array(items) => {
            let mut changed = false;
            ui.collapsible(format_args!("{} ({})", tr(key), items.len()))
                .children(|ui| {
                    let mut remove = None;
                    for (i, item) in items.iter_mut().enumerate() {
                        ui.key(i, |ui| {
                            changed |= editor(ui, &format!("[{i}]"), item);
                            if ui.button(tr("Remove entry")).small().clicked() {
                                remove = Some(i);
                            }
                        });
                    }
                    if let Some(i) = remove {
                        items.remove(i);
                        changed = true;
                    }
                    if ui.button(tr("Add entry")).small().clicked() {
                        items.push(
                            modern_widget
                                .then(|| sportcam_builder::widget_catalog::entry_default(key))
                                .flatten()
                                .or_else(|| items.last().cloned())
                                .unwrap_or(Value::String(String::new())),
                        );
                        changed = true;
                    }
                });
            changed
        }
        Value::String(value) if key == "directions" => {
            // The project stores a mask as pipe-separated LVGL direction names.
            const DIRECTIONS: [&str; 16] = [
                "All",
                "None",
                "Top",
                "Bottom",
                "Left",
                "Right",
                "Top|Bottom",
                "Left|Right",
                "Top|Left",
                "Top|Right",
                "Bottom|Left",
                "Bottom|Right",
                "Top|Bottom|Left",
                "Top|Bottom|Right",
                "Top|Left|Right",
                "Bottom|Left|Right",
            ];
            let labels =
                DIRECTIONS.map(|mask| mask.split('|').map(tr).collect::<Vec<_>>().join(" + "));
            select_choices(
                ui,
                key,
                value,
                DIRECTIONS
                    .into_iter()
                    .zip(labels.iter().map(String::as_str))
                    .collect(),
            )
        }
        value => row(ui, key, |ui| scalar(ui, key, value)),
    })
}

pub(super) fn select_string<'a>(
    ui: &mut Ui<'_>,
    label: &str,
    value: &mut String,
    choices: impl IntoIterator<Item = &'a str>,
) -> bool {
    select_choices(
        ui,
        label,
        value,
        choices.into_iter().map(|s| (s, s)).collect(),
    )
}

fn select_enum(ui: &mut Ui<'_>, label: &str, value: &mut String, choices: &str) -> bool {
    let tr = translator(ui);
    select_choices(
        ui,
        label,
        value,
        choices.split('|').map(|s| (s, tr(s))).collect(),
    )
}

fn select_choices(
    ui: &mut Ui<'_>,
    label: &str,
    value: &mut String,
    choices: Vec<(&str, &str)>,
) -> bool {
    let tr = translator(ui);
    ui.key(label, |ui| {
        row(ui, label, |ui| {
            let mut selected = value.as_str();
            let mut options = choices;
            // Keep values from other project versions visible until the user replaces them.
            if !options.iter().any(|&(s, _)| s == selected) {
                options.push((selected, selected));
            }
            if ui
                .select(&mut selected, &options)
                .w_fill()
                .aria_label(tr(label))
                .changed()
            {
                *value = selected.to_owned();
                return true;
            }
            false
        })
    })
}

pub(super) fn properties(
    ui: &mut Ui<'_>,
    node: &mut Value,
    font_type_count: u64,
    modern: bool,
    images: &Value,
) -> bool {
    let mut changed = false;
    ui.column().w_fill().gap(3).children(|ui| {
        let class = node["class"].as_str().unwrap_or_default().to_owned();
        if class == "lv_table" {
            use sportcam_builder::widget_catalog::{TABLE_MAX_CELLS, TABLE_MAX_COLUMNS};
            for (key, label, other, limit) in [
                ("row count", "Rows", "column count", TABLE_MAX_CELLS),
                ("column count", "Columns", "row count", if modern {TABLE_MAX_CELLS} else { TABLE_MAX_COLUMNS }),
            ] {
                // Older projects leave the table empty until a count is set.
                let mut count = node[key].as_i64().unwrap_or(0);
                let other_count = node[other].as_i64().unwrap_or(0).max(1);
                let max = i64::from(limit).min(i64::from(TABLE_MAX_CELLS) / other_count);
                if row(ui, label, |ui| {
                    ui.number_input(&mut count, 0..=max)
                        .small()
                        .w_fill()
                        .aria_label(label)
                        .changed()
                }) {
                    node[key] = count.into();
                    if modern && let Some(cells) = node.get_mut("cells").and_then(Value::as_array_mut) {
                        let coordinate = if key == "row count" { "row" } else { "column" };
                        cells.retain(|c| c[coordinate].as_i64().is_some_and(|n| (0..count).contains(&n)));
                    }
                    changed = true;
                }
            }
        }
        // Supply newly exposed fields for old projects without changing them on inspection.
        let extra: &[&str] = match class.as_str() {
            "lv_spinbox" => &[
                "range",
                "value",
                "digits",
                "separator position",
                "step",
                "rollover",
            ],
            "lv_dropdown" | "lv_roller" => &["selected"],
            "lv_arc" => &["adjustable"],
            "lv_tileview" => &[
                "tile columns",
                "tile rows",
                "active x",
                "active y",
                "animation time",
            ],
            "lv_win" => &["header height"],
            _ => &[],
        };
        if !extra.is_empty() {
            static DEFAULTS: std::sync::LazyLock<std::collections::HashMap<&str, Value>> =
                std::sync::LazyLock::new(|| {
                    [
                        "lv_spinbox",
                        "lv_dropdown",
                        "lv_roller",
                        "lv_arc",
                        "lv_win",
                        "lv_tileview",
                    ]
                    .into_iter()
                    .map(|c| (c, sportcam_builder::widget_catalog::properties(c).unwrap()))
                    .collect()
                });
            for &key in extra {
                let mut value = node
                    .get(key)
                    .unwrap_or(&DEFAULTS[class.as_str()][key])
                    .clone();
                let limit = match key {
                    "digits" => Some(1..=10),
                    "separator position" => {
                        Some(0..=node["digits"].as_i64().unwrap_or(5).clamp(1, 10) - 1)
                    }
                    "selected" => Some(
                        0..=node["options"].as_str().map_or(0, |s| {
                            s.bytes().filter(|&b| b == b'\n').count().min(65535) as i64
                        }),
                    ),
                    "active x" | "active y" => Some(
                        0..=node[if key == "active x" {
                            "tile columns"
                        } else {
                            "tile rows"
                        }]
                        .as_i64()
                        .unwrap_or(1)
                        .clamp(1, 31768)
                            - 1,
                    ),
                    "tile columns" | "tile rows" => {
                        let size = if key == "tile columns" {
                            "width"
                        } else {
                            "height"
                        };
                        let other = if key == "tile columns" {
                            "tile rows"
                        } else {
                            "tile columns"
                        };
                        let max = (31768 / node["geometry"][size].as_i64().unwrap_or(1).max(1))
                            .min(65535 / node[other].as_i64().unwrap_or(1).max(1));
                        Some(1..=max.max(1))
                    }
                    "step" => Some(1..=i64::from(i32::MAX)),
                    "header height" => Some(1..=31768),
                    "animation time" => Some(0..=65535),
                    _ => None,
                };
                let edited = if let (Some(bounds), Some(mut n)) = (limit, value.as_i64()) {
                    let response = row(ui, key, |ui| {
                        ui.number_input(&mut n, bounds)
                            .aria_label(key)
                            .w_fill()
                            .small()
                            .changed()
                    });
                    if response {
                        value = n.into();
                    }
                    response
                } else {
                    editor(ui, key, &mut value)
                };
                if edited {
                    node[key] = value;
                    if let Some(dependent) = match key {
                        "tile columns" => Some("active x"),
                        "tile rows" => Some("active y"),
                        "digits" => Some("separator position"),
                        _ => None,
                    } {
                        let count = node[key].as_i64().unwrap_or(1);
                        if node[dependent].as_i64().is_some_and(|v| v >= count) {
                            node[dependent] = (count - 1).into();
                        }
                    }
                    changed = true;
                }
            }
        }
        let modern_options = if modern {
            sportcam_builder::widget_catalog::lvgl96_options(&class)
        } else {
            Value::Null
        };
        if let Some(defaults) = modern_options.as_object() {
            for (key, default) in defaults {
                let mut value = node.get(key).unwrap_or(default).clone();
                let edited = match (key.as_str(), &mut value) {
                    ("released left" | "released right", Value::String(name)) => {
                        let names = images.as_array().into_iter().flatten().filter_map(|image| image["name"].as_str());
                        select_string(ui, key, name, std::iter::once("default").chain(names))
                    }
                    (_, Value::String(name)) if options(&class, key).is_some() => {
                        select_enum(ui, key, name, options(&class, key).unwrap())
                    }
                    _ => edit_field(ui, key, &mut value, true),
                };
                if edited {
                    node[key] = value;
                    changed = true;
                }
            }
        }
        let Some(fields) = node.as_object_mut() else {
            return;
        };
        for (k, v) in fields {
            if k == "fit image size" || (class == "lv_img" && k == "auto size") || modern_options.get(k).is_some() || extra.contains(&k.as_str())
                || (modern && matches!((class.as_str(),k.as_str()),("lv_animimg","frames"|"duration ms"|"play count")|("lv_span","spans"|"indent"|"max lines"|"overflow"|"content height")|("lv_lottie","animation file"|"animation json")))
                || (class == "lv_table" && matches!(k.as_str(), "row count" | "column count"))
            {
                continue;
            }
            if !matches!(
                k.as_str(),
                "class"
                    | "widget"
                    | "styles"
                    | "geometry"
                    | "children"
                    | "name"
                    | "event callback"
                    | "text"
                    | "string id"
                    | "hidden"
                    | "locked"
                    | "click"
                    | "drag"
            ) {
                changed |= match (class.as_str(), k.as_str(), v) {
                    ("lv_label" | "lv_roller", "align", Value::String(s)) => {
                        select_enum(ui, "Align", s, "Left|Center|Right|Auto")
                    }
                    (
                        "lv_label" | "lv_msgbox",
                        "font type" | "font type(bg)" | "font type(btn)" | "font type(btn_bg)",
                        Value::String(s),
                    ) => {
                        let fonts: Vec<_> = (0..font_type_count)
                            .map(|i| format!("Font_Type{i}"))
                            .collect();
                        select_string(
                            ui,
                            if k == "font type" { "Font Type" } else { k },
                            s,
                            fonts.iter().map(String::as_str),
                        )
                    }
                    ("lv_chart","add series",Value::Array(series)) if modern => chart_series_editor(ui,series),
                    ("lv_scale", "mode", Value::String(s)) => select_enum(ui, "Mode", s, "Horizontal Top|Horizontal Bottom|Vertical Left|Vertical Right|Round Inner|Round Outer"),
                    ("lv_label", "long mode", Value::String(s)) => select_enum(
                        ui,
                        "Long mode",
                        s,
                        "Expand|Break|Dot|Roll|Roll Circularly|Crop",
                    ),
                    ("lv_img" | "lv_imgbtn", key, Value::String(s))
                        if key == "source" || key.starts_with("source ") =>
                    {
                        let names = images
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|i| i["name"].as_str());
                        select_string(
                            ui,
                            key,
                            s,
                            std::iter::once("default").chain(names.filter(|n| *n != "default")),
                        )
                    }
                    (class, key, Value::String(s)) if options(class, key).is_some() => {
                        select_enum(ui, key, s, options(class, key).unwrap())
                    }
                    (_, _, value) => edit_field(ui, k, value, modern),
                };
            }
        }
        if changed
            && matches!(class.as_str(), "lv_dropdown" | "lv_roller")
            && let Some(options) = node["options"].as_str()
        {
            let last = options.bytes().filter(|&b| b == b'\n').count() as u64;
            if node["selected"].as_u64().is_some_and(|i| i > last) {
                node["selected"] = last.into();
            }
        }
    });
    changed
}

fn chart_series_editor(ui: &mut Ui<'_>, series: &mut Vec<Value>) -> bool {
    let tr = translator(ui);
    let mut changed = false;
    ui.collapsible(format!("{} ({})", tr("Chart series"), series.len()))
        .children(|ui| {
            let mut remove = None;
            for (index, item) in series.iter_mut().enumerate() {
                ui.key(index, |ui| {
                    if let Some((axis, color, values)) =
                        sportcam_builder::widget_catalog::chart_series(item)
                    {
                        let mut axis = axis.to_owned();
                        let mut color = Value::from(color);
                        let mut values = Value::from(values);
                        let edited = select_enum(ui, "Y axis", &mut axis, "Primary|Secondary");
                        let edited = editor(ui, "Series color", &mut color) || edited;
                        let edited = editor(ui, "Values (comma-separated)", &mut values) || edited;
                        if edited {
                            *item = json!({"axis":axis,"color":color,"values":values});
                            changed = true;
                        }
                    } else {
                        changed |= editor(ui, "Series", item);
                    }
                    if ui.button(tr("Remove entry")).small().clicked() {
                        remove = Some(index);
                    }
                });
            }
            if let Some(index) = remove {
                series.remove(index);
                changed = true;
            }
            if ui.button(tr("Add series")).small().clicked() {
                series.push(json!({"axis":"Primary","color":"0x2196f3","values":"10,20,30"}));
                changed = true;
            }
        });
    changed
}

fn options(class: &str, key: &str) -> Option<&'static str> {
    Some(match (class, key) {
        (_, "orientation") => "Auto|Horizontal|Vertical",
        ("lv_calendar", "calendar header") => "None|Arrow|Dropdown",
        (_, "text align") => "Left|Center|Right|Auto",
        (_, "layout") => {
            "Off|Center|Column Left|Column Mid|Column Right|Row Top|Row Mid|Row Bottom|Pretty Top|Pretty Mid|Pretty Bottom|Grid"
        }
        (_, "fit") => "None|Tight|Parent|Max",
        ("lv_btn" | "lv_imgbtn", "state") => {
            "Released|Pressed|Disabled|Checked Released|Checked Pressed|Checked Disabled"
        }
        (_, "animation state" | "switch") => "On|Off",
        (_, "scrollbars") => "Off|On|Drag|Auto|Hide|Unhide",
        ("lv_bar", "type") => "Normal|Symmetrical|Custom",
        ("lv_slider", "type") => "Normal|Symmetrical|Range",
        ("lv_chart", "type") => "None|Line|Column",
        ("lv_cpicker", "type") => "Disc|Rect",
        ("lv_cpicker", "color mode") => "Hue|Saturation|Value",
        (_, "spin dir") => "Forward|Backward",
        (_, "spin type") => "Spinning|Fill Spin|Constant",
        (_, "tab position") => "Top|Bottom|Left|Right|None",
        ("lv_dropdown", "dir") => "Up|Down|Left|Right",
        ("lv_dropdown", "arrow") => "None|Up|Down|Left|Right",
        ("lv_kb", "mode") => "Text Lower|Text Upper|Special|Num",
        _ => return None,
    })
}

fn applicable_group(class: &str, part: u64, modern: bool, group: &str) -> bool {
    let arc = matches!(class, "lv_arc" | "lv_spinner") && part <= 1;
    let scale = class == "lv_scale";
    let text = matches!(
        (class, part),
        ("lv_label" | "lv_span" | "lv_checkbox" | "lv_menu", 0)
            | (
                "lv_btn" | "lv_cont" | "lv_obj" | "lv_page" | "lv_list" | "lv_tileview",
                0 | 64
            )
            | ("lv_table", 0..=16)
            | ("lv_btnmatrix" | "lv_kb", 0 | 1)
            | ("lv_dropdown", 0 | 64 | 66)
            | ("lv_textarea", 0 | 3 | 4)
            | ("lv_spinbox" | "lv_roller", 0 | 3)
            | ("lv_msgbox", 0 | 64 | 65)
            | ("lv_calendar", 0..=3)
            | ("lv_win", 0 | 64 | 65)
            | ("lv_tabview", 0 | 64..=66)
            | ("lv_gauge", 0 | 1)
            | ("lv_scale", 0 | 2)
            | ("lv_chart", 0)
    );
    let line = matches!(
        (class, part),
        ("lv_line", 0)
            | ("lv_chart", 0..=3)
            | ("lv_lmeter", 0)
            | ("lv_gauge", 0..=2)
            | ("lv_scale", 0..=2)
    );
    match group {
        "Text" => text,
        "Value" => !modern && !arc,
        "Line" => line || (arc && !modern),
        "Arc" => modern && arc,
        "Ticks" => modern && scale && matches!(part, 1 | 2),
        "Scale" => !modern && matches!(class, "lv_lmeter" | "lv_gauge"),
        "Image" => {
            part == 0
                && matches!(
                    class,
                    "lv_img"
                        | "lv_imgbtn"
                        | "lv_animimg"
                        | "lv_lottie"
                        | "lv_canvas"
                        | "lv_list"
                        | "lv_dropdown"
                )
        }
        "Transition" => !modern,
        "Mix" | "Margin" if arc && part == 1 => false,
        // These parts draw a stroke or text rather than a styled rectangle.
        "Background" | "Border" | "Outline" | "Shadow" | "Patter" => {
            !(arc && part == 1 || scale && part != 0 || class == "lv_textarea" && part == 4)
        }
        _ => true,
    }
}

fn applicable_key(class: &str, part: u64, modern: bool, key: &str) -> bool {
    if matches!(class, "lv_arc" | "lv_spinner")
        && part <= 1
        && (key.starts_with("line_dash_") || key == "pad_inner")
    {
        return false;
    }
    if class == "lv_spinner" && part == 0 && matches!(key, "line_rounded" | "arc_rounded") {
        return false; // The track is a complete circle.
    }
    if matches!(key, "text_sel_color" | "text_sel_bg_color") {
        return !modern && part == 0 && matches!(class, "lv_textarea" | "lv_label");
    }
    if !modern {
        return true;
    }
    // These LVGL 7 setters have no equivalent in the editor's 9.6 exporter.
    !key.ends_with("_blend_mode")
        && !matches!(key, "mix_size" | "pattern_recolor" | "pattern_recolor_opa")
}

#[derive(Clone, Default)]
pub(super) struct InspectorView {
    pub offsets: [[f32; 2]; 2],
    pub active: Option<(bool, bool)>,
    groups: std::collections::BTreeMap<(u64, u64, String), bool>,
}

pub(super) fn scroll_body(
    ui: &mut Ui<'_>,
    pinned: bool,
    area: &mut Option<cpui::Response>,
    body: impl FnOnce(&mut Ui<'_>),
) {
    if pinned {
        *area = Some(ui.scroll().fill().gap(6).children_with_response(body).1);
    } else {
        body(ui);
    }
}

pub(super) fn styles(
    ui: &mut Ui<'_>,
    modern: bool,
    node: &mut Value,
    selector: &mut Option<(u64, u64)>,
    fonts: &Value,
    images: &Value,
    pinned: bool,
    area: &mut Option<cpui::Response>,
    view: &mut InspectorView,
    footer: &mut impl FnMut(&mut Ui<'_>),
) -> bool {
    let tr = translator(ui);
    let class = node["class"].as_str().unwrap_or_default().to_owned();
    let supported_part = |part: u8| {
        !modern || sportcam_builder::export::lvgl96_style_part(&class, part.into()).is_some()
    };
    let parts = sportcam_builder::widget_catalog::style_parts(&class);
    let existing = node["styles"].as_array();
    let mut states_by_part = [0u8; 256];
    for style in existing.into_iter().flatten() {
        if let Some(id) = style["part"].as_u64().and_then(|n| u8::try_from(n).ok())
            && let Some(state @ 0..=6) = style["state"].as_u64()
        {
            states_by_part[usize::from(id)] |= 1 << state;
        }
    }
    let mut additions = Vec::new();
    for part in parts
        .iter()
        .copied()
        .chain((modern && class == "lv_chart").then_some(4))
        .filter(|p| supported_part(*p))
    {
        for state in 0..7 {
            if states_by_part[usize::from(part)] & (1 << state) == 0 {
                additions.push(json!({"part":part,"state":state}));
            }
        }
    }
    let mut expanded;
    let temporary = !additions.is_empty();
    let styles = if temporary {
        expanded = existing.cloned().unwrap_or_default();
        expanded.extend(additions);
        &mut expanded
    } else if let Some(styles) = node.get_mut("styles").and_then(Value::as_array_mut) {
        styles
    } else {
        scroll_body(ui, pinned, area, footer);
        return false;
    };
    if styles.is_empty() {
        scroll_body(ui, pinned, area, footer);
        return false;
    }

    let mut parts = Vec::new();
    for s in styles.iter() {
        let Some(id) = s["part"].as_u64().and_then(|n| u8::try_from(n).ok()) else {
            continue;
        };
        if supported_part(id) && !parts.iter().any(|(p, _)| p == &s["part"]) {
            let label = if modern {
                let selector =
                    sportcam_builder::export::lvgl96_style_part(&class, id.into()).unwrap();
                // Subobjects such as the dropdown list can share a selector with the main widget.
                if id >= 64 || (class == "lv_calendar" && id == 3) {
                    format!("{} (LV_PART_{selector})", part_name(&class, &s["part"]))
                } else {
                    format!("LV_PART_{selector}")
                }
            } else {
                part_name(&class, &s["part"])
            };
            parts.push((s["part"].clone(), label));
        }
    }
    let Some((first, _)) = parts.first() else {
        scroll_body(ui, pinned, area, footer);
        return false;
    };
    let mut index = selector
        .and_then(|(p, state)| {
            styles.iter().position(|s| {
                s["part"] == p
                    && s["state"] == state
                    && parts.iter().any(|(part, _)| part == &s["part"])
            })
        })
        .or_else(|| {
            styles
                .iter()
                .position(|s| s["part"] == 0 && s["state"] == 0)
        })
        .unwrap_or_else(|| styles.iter().position(|s| &s["part"] == first).unwrap());
    let mut part = styles[index]["part"].clone();
    let state = styles[index]["state"].clone();
    row(ui, "Part", |ui| {
        ui.select(&mut part, &parts)
            .small()
            .w_fill()
            .aria_label(tr("Style part"))
            .response()
    });
    let states: Vec<_> = styles
        .iter()
        .enumerate()
        .filter(|(_, s)| s["part"] == part)
        .map(|(i, s)| {
            let label = match s["state"].as_u64() {
                Some(n @ 0..=6) => [
                    "DEFAULT", "CHECKED", "FOCUSED", "EDITED", "HOVERED", "PRESSED", "DISABLED",
                ][n as usize]
                    .to_owned(),
                _ => s["state"].to_string(),
            };
            (i, format!("LV_STATE_{label}"))
        })
        .collect();
    if styles[index]["part"] != part {
        index = states
            .iter()
            .find(|(i, _)| styles[*i]["state"] == state)
            .unwrap_or(&states[0])
            .0;
    }
    row(ui, "State", |ui| {
        ui.select(&mut index, &states)
            .small()
            .w_fill()
            .aria_label(tr("Style state"))
            .response()
    });
    *selector = part.as_u64().zip(styles[index]["state"].as_u64());
    let mut add = None;
    let mut background_color_edited = false;
    let styles_state = styles[index]["state"].as_u64().unwrap_or_default();
    let Some(style) = styles[index].as_object_mut() else {
        scroll_body(ui, pinned, area, footer);
        return false;
    };
    heading(ui);
    let mut changed = false;
    scroll_body(ui, pinned, area, |ui| {
        let mut groups: Vec<_> = STYLE_GROUPS
            .iter()
            .map(|(name, _)| name.to_string())
            .collect();
        let special_group = if modern {
            match class.as_str() {
                "lv_arc" | "lv_spinner" => Some((
                    "Arc",
                    &["arc_color", "arc_width", "arc_opa", "arc_rounded"][..],
                )),
                "lv_scale" => Some(("Ticks", &["length"][..])),
                _ => None,
            }
        } else {
            None
        };
        if let Some((name, _)) = special_group {
            groups.push(name.into());
        }
        groups.extend(
            style
                .iter()
                .filter(|(g, v)| {
                    v.is_object()
                        && !STYLE_GROUPS.iter().any(|(name, _)| name == g)
                        && special_group.is_none_or(|(name, _)| name != *g)
                })
                .map(|(g, _)| g.clone()),
        );
        for group in groups {
            let id = part.as_u64().unwrap_or(0);
            if !applicable_group(&class, id, modern, &group) {
                continue;
            }
            let mut keys: Vec<_> = STYLE_GROUPS
                .iter()
                .find(|(g, _)| *g == group)
                .into_iter()
                .flat_map(|(_, keys)| keys.iter().map(|k| k.to_string()))
                .collect();
            if let Some((_, props)) = special_group.filter(|(name, _)| name == &group) {
                keys.extend(props.iter().map(|s| s.to_string()));
            }
            if let Some(existing) = style.get(&group) {
                let Some(fields) = existing.as_object() else {
                    continue;
                };
                for key in fields.keys() {
                    if !keys.contains(key) {
                        keys.push(key.clone());
                    }
                }
            }
            keys.retain(|key| applicable_key(&class, id, modern, key));
            if keys.is_empty() {
                continue;
            }
            ui.key((index, &group), |ui| {
                ui.collapsible(tr(if group == "Patter" { "Pattern" } else { &group }))
                    .open(
                        view.groups
                            .entry((
                                part.as_u64().unwrap_or_default(),
                                styles_state,
                                group.clone(),
                            ))
                            .or_insert_with(|| style.contains_key(&group)),
                    )
                    .children(|ui| {
                        ui.column().w_fill().gap(2).children(|ui| {
                            for key in keys {
                                ui.key(&key, |ui| {
                                    let value = style.get_mut(&group).and_then(|g| g.get_mut(&key));
                                    if let Some(v) = value {
                                        let reset = row(ui, &key, |ui| {
                                            if style_editor(ui, &key, v, fonts, images) {
                                                changed = true;
                                                background_color_edited |=
                                                    key == "bg_color" && group == "Background";
                                            }
                                            ui.button(format_args!("{} {key}", tr("Reset")))
                                                .icon(IconName::Undo)
                                                .icon_only()
                                                .small()
                                                .tooltip(format_args!("{} {key}", tr("Reset")))
                                                .clicked()
                                        });
                                        if reset {
                                            let fields = style
                                                .get_mut(&group)
                                                .unwrap()
                                                .as_object_mut()
                                                .unwrap();
                                            fields.remove(&key);
                                            if fields.is_empty() {
                                                style.remove(&group);
                                            }
                                            changed = true;
                                        }
                                    } else if row(ui, &key, |ui| {
                                        ui.button(tr("Inherited"))
                                            .small()
                                            .ghost()
                                            .w_fill()
                                            .aria_label(format_args!("{} {key}", tr("Set")))
                                            .tooltip(format_args!(
                                                "Set {key} for this part and state"
                                            ))
                                            .clicked()
                                    }) {
                                        add = Some((group.clone(), key.clone()));
                                    }
                                });
                            }
                        });
                    });
            });
        }
        footer(ui);
    });
    if let Some((group, key)) = add {
        let value = styles
            .iter()
            .find(|s| s["part"] == part && s["state"] == 0)
            .and_then(|s| s.get(&group)?.get(&key))
            .cloned()
            .unwrap_or_else(|| initial_style_value(&key));
        background_color_edited |= key == "bg_color" && group == "Background";
        styles[index][&group][&key] = value;
        changed = true;
    }
    if background_color_edited
        && styles[index]["Background"]["bg_opa"].is_null()
        && !styles
            .iter()
            .any(|s| s["part"] == part && s["state"] == 0 && !s["Background"]["bg_opa"].is_null())
    {
        styles[index]["Background"]["bg_opa"] = 255.into();
    }
    if changed && temporary {
        node["styles"] = Value::Array(std::mem::take(styles));
    }
    changed
}

fn style_editor(
    ui: &mut Ui<'_>,
    key: &str,
    value: &mut Value,
    fonts: &Value,
    images: &Value,
) -> bool {
    if let Value::String(selected) = value {
        if key == "transition_path" {
            let options: Vec<_> = sportcam_builder::widget_catalog::TRANSITION_PATHS
                .iter()
                .map(|&name| (name, name))
                .collect();
            let mut picked = selected.as_str();
            if ui
                .select(&mut picked, &options)
                .small()
                .w_fill()
                .aria_label(key)
                .changed()
            {
                *selected = picked.to_owned();
                return true;
            }
            return false;
        }
        if key == "pattern_image" {
            let mut choices: Vec<_> = vec![("", "None")];
            choices.extend(
                images
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|i| i["name"].as_str())
                    .map(|name| (name, name)),
            );
            if !choices.iter().any(|(name, _)| *name == selected) {
                choices.push((selected.as_str(), selected.as_str()));
            }
            let mut picked = selected.as_str();
            if ui
                .select(&mut picked, &choices)
                .small()
                .w_fill()
                .aria_label(key)
                .changed()
            {
                *selected = picked.to_owned();
                return true;
            }
            return false;
        }
    }
    if let Value::String(font) = value
        && key.ends_with("_font")
    {
        let mut names: Vec<String> = (8..=48)
            .step_by(2)
            .map(|size| format!("montserrat {size} 4bpp"))
            .collect();
        for f in fonts.as_array().into_iter().flatten() {
            if let (Some(name), Some(size), Some(bpp)) =
                (f["name"].as_str(), f["size"].as_u64(), f["bpp"].as_u64())
            {
                names.push(format!(
                    "{name} {size} {bpp}bpp{}",
                    if f["compressed"] == true {
                        " compressed"
                    } else {
                        ""
                    }
                ));
            }
        }
        if !names.contains(font) {
            names.push(font.clone());
        }
        let options: Vec<_> = names.iter().map(|s| (s.as_str(), s.as_str())).collect();
        let mut picked = font.as_str();
        if ui
            .select(&mut picked, &options)
            .small()
            .w_fill()
            .aria_label(key)
            .changed()
        {
            *font = picked.to_owned();
            return true;
        }
        return false;
    }
    if let Some(mut n) = value.as_i64() {
        let labels: &[&str] = match key {
            "bg_grad_dir" => &["None", "Vertical", "Horizontal"],
            "text_decor" => &[
                "None",
                "Underline",
                "Strikethrough",
                "Underline + strikethrough",
            ],
            "clip_corner" | "border_post" | "line_rounded" | "arc_rounded" | "pattern_repeat" => {
                &["Off", "On"]
            }
            k if k.ends_with("_blend_mode") => &["Normal", "Additive", "Subtractive"],
            _ => &[],
        };
        if !labels.is_empty() {
            let mut options: Vec<_> = labels
                .iter()
                .enumerate()
                .map(|(i, s)| (i as i64, s.to_string()))
                .collect();
            if !options.iter().any(|(v, _)| *v == n) {
                options.push((n, n.to_string()));
            }
            if ui
                .select(&mut n, &options)
                .small()
                .w_fill()
                .aria_label(key)
                .changed()
            {
                *value = n.into();
                return true;
            }
            return false;
        }
        let range = if key.ends_with("_opa")
            || matches!(key, "opa_scale" | "bg_main_stop" | "bg_grad_stop")
        {
            0..=255
        } else {
            i16::MIN as i64..=i16::MAX as i64
        };
        if ui
            .number_input(&mut n, range)
            .small()
            .w_fill()
            .aria_label(key)
            .changed()
        {
            *value = n.into();
            return true;
        }
        return false;
    }
    if value.is_array() || value.is_object() {
        editor(ui, key, value)
    } else {
        scalar(ui, key, value)
    }
}

fn initial_style_value(key: &str) -> Value {
    if key.ends_with("color") {
        json!("0xffffff")
    } else if key.ends_with("font") {
        json!("montserrat 16 4bpp")
    } else if key == "transition_path" {
        json!("Linear")
    } else if matches!(key, "value_str" | "pattern_image") {
        json!("")
    } else if key.ends_with("opa") || key == "opa_scale" || key == "bg_grad_stop" {
        json!(255)
    } else if key == "transform_zoom" {
        json!(256)
    } else {
        json!(0)
    }
}

fn part_name(class: &str, part: &Value) -> String {
    let id = part.as_u64().unwrap_or(u64::MAX);
    let name = match (class, id) {
        ("lv_page" | "lv_list" | "lv_textarea" | "lv_tileview", 1) => "SCROLLBAR",
        ("lv_page" | "lv_list" | "lv_textarea" | "lv_tileview", 2) => "EDGE_FLASH",
        ("lv_page" | "lv_list", 64) => "SCROLLABLE",
        ("lv_win", 64) => "HEADER",
        ("lv_win", 65) => "CONTENT_SCROLLABLE",
        ("lv_win", 66) => "SCROLLBAR",
        ("lv_canvas", 0) => "MAIN",
        ("lv_scale", 1) => "ITEMS",
        ("lv_scale", 2) => "INDICATOR",
        ("lv_dropdown", 64) => "LIST",
        ("lv_dropdown", 65) => "SCROLLBAR",
        ("lv_dropdown", 66) => "SELECTED",
        ("lv_tabview", 64) => "BG_SCROLLABLE",
        ("lv_tabview", 65) => "TAB_BG",
        ("lv_tabview", 66) => "TAB_BTN",
        ("lv_tabview", 67) => "INDIC",
        ("lv_msgbox", 64) => "BTN_BG",
        ("lv_msgbox", 65) => "BTN",
        ("lv_textarea" | "lv_spinbox", 3) => "CURSOR",
        ("lv_textarea", 4) => "PLACEHOLDER",
        ("lv_roller", 3) => "SELECTED",
        ("lv_table", n @ 1..=16) => return format!("TABLE_PART_CELL{n}"),
        ("lv_arc" | "lv_bar" | "lv_slider" | "lv_spinner" | "lv_switch", 1) => "INDIC",
        ("lv_slider" | "lv_switch" | "lv_arc", 2) | ("lv_cpicker", 1) => "KNOB",
        ("lv_gauge", 1) => "MAJOR",
        ("lv_gauge", 2) => "NEEDLE",
        ("lv_calendar", 1) => "HEADER",
        ("lv_calendar", 2) => "DAY_NAMES",
        ("lv_calendar", 3) => "DATE",
        ("lv_chart", 1) => "SERIES_BG",
        ("lv_chart", 2) => "SERIES",
        ("lv_chart", 3) => "CURSOR",
        ("lv_btnmatrix" | "lv_kb", 1) => "BTN",
        ("lv_checkbox", 64) => "BULLET",
        (
            "lv_label" | "lv_img" | "lv_btn" | "lv_imgbtn" | "lv_cpicker" | "lv_cont" | "lv_line"
            | "lv_lmeter" | "lv_led" | "lv_gauge" | "lv_dropdown",
            0,
        ) => "MAIN",
        (_, 0) => "BG",
        _ => return format!("Part {part}"),
    };
    let class = match class {
        "lv_kb" => "keyboard",
        "lv_lmeter" => "linemeter",
        other => other.trim_start_matches("lv_"),
    };
    format!("{}_PART_{name}", class.to_uppercase())
}

pub(super) fn media_properties(
    ui: &mut Ui,
    node: &mut Value,
    images: &Value,
    fonts: &Value,
) -> anyhow::Result<bool> {
    let tr = translator(ui);
    let animation = match node["class"].as_str() {
        Some("lv_lottie") => {
            let filename = node["animation file"].as_str().unwrap_or("");
            if !filename.is_empty() {
                ui.text(filename).selectable();
            }
            let files =
                super::library::panel_files(ui, "lottie-json", "Import Lottie JSON…", || {
                    cpui::FileDialog::open_file().filter("Lottie JSON", &["json"])
                })?;
            if let Some(path) = files.first() {
                let data = std::fs::read_to_string(path)?;
                sportcam_builder::widget_catalog::validate_lottie(&data)?;
                node["animation file"] = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
                    .into();
                node["animation json"] = data.into();
                return Ok(true);
            }
            return Ok(false);
        }
        Some("lv_animimg") => true,
        Some("lv_span") => false,
        _ => return Ok(false),
    };
    let mut changed = false;
    if animation {
        for (key, label, min) in [
            ("duration ms", "Duration (ms)", 1),
            ("play count", "Play count (0 = loop)", 0),
        ] {
            let mut n = node[key].as_i64().unwrap_or(min);
            if row(ui, label, |ui| {
                ui.number_input(&mut n, min..=i32::MAX as i64)
                    .small()
                    .w_fill()
                    .aria_label(tr(label))
                    .changed()
            }) {
                node[key] = n.into();
                changed = true;
            }
        }
    }
    if !animation {
        for (key, label, min, default) in [
            ("indent", "First line indent", 0, 0),
            ("max lines", "Maximum lines", -1, -1),
        ] {
            let mut value = node[key].as_i64().unwrap_or(default);
            if row(ui, label, |ui| {
                ui.number_input(&mut value, min..=32767)
                    .small()
                    .w_fill()
                    .aria_label(tr(label))
                    .changed()
            }) {
                node[key] = value.into();
                changed = true;
            }
        }
        let mut overflow = node["overflow"].as_str().unwrap_or("Clip").to_owned();
        if select_enum(ui, "Overflow", &mut overflow, "Clip|Ellipsis") {
            node["overflow"] = overflow.into();
            changed = true;
        }
        let mut automatic = node["content height"].as_bool().unwrap_or(false);
        if ui.checkbox(&mut automatic, tr("Content height")).changed() {
            node["content height"] = automatic.into();
            changed = true;
        }
    }
    let key = if animation { "frames" } else { "spans" };
    let Some(rows) = node[key].as_array_mut() else {
        anyhow::bail!("Invalid {key} list")
    };
    let names: Vec<_> = images
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|im| im["name"].as_str())
        .collect();
    anyhow::ensure!(
        rows.iter().all(|v| if animation {
            v.is_string()
        } else {
            v.is_object()
        }),
        "Invalid {key} entry"
    );
    let count = rows.len();
    let mut action = None;
    for (i, item) in rows.iter_mut().enumerate() {
        ui.key((key, i), |ui| {
            ui.row().items_center().gap(4).children(|ui| {
                ui.text(format!(
                    "{} {}",
                    tr(if animation { "Frame" } else { "Text run" }),
                    i + 1
                ));
                for (label, enabled, offset) in
                    [("↑", i > 0, -1), ("↓", i + 1 < count, 1), ("×", true, 0)]
                {
                    let operation = tr(match offset {
                        -1 => "Move up",
                        1 => "Move down",
                        _ => "Remove entry",
                    });
                    if ui
                        .button(label)
                        .small()
                        .disabled(!enabled)
                        .aria_label(format!("{operation} {}", i + 1))
                        .tooltip(operation)
                        .clicked()
                    {
                        action = Some((i, offset));
                    }
                }
            });
            if animation {
                if let Value::String(name) = item {
                    changed |= select_string(ui, "Image", name, names.iter().copied());
                }
            } else {
                changed |= editor(ui, "text", &mut item["text"]);
                let mut decor = item["text_decor"].as_str().unwrap_or("None").to_owned();
                if select_enum(
                    ui,
                    "Text decoration",
                    &mut decor,
                    "None|Underline|Strikethrough",
                ) {
                    item["text_decor"] = decor.into();
                    changed = true;
                }
                for (key, label, default) in [
                    ("text_color", "Text color", "0xffffff"),
                    ("text_font", "Text font", "montserrat 16 4bpp"),
                ] {
                    row(ui, label, |ui| {
                        if let Some(value) = item.get_mut(key) {
                            changed |= if key == "text_font" {
                                style_editor(ui, key, value, fonts, images)
                            } else {
                                scalar(ui, key, value)
                            };
                            if ui.button(tr("Reset")).small().clicked() {
                                item.as_object_mut().unwrap().remove(key);
                                changed = true;
                            }
                        } else if ui.button(tr("Inherited")).small().clicked() {
                            item[key] = default.into();
                            changed = true;
                        }
                    });
                }
            }
        });
    }
    if let Some((i, offset)) = action {
        if offset == 0 {
            rows.remove(i);
        } else {
            rows.swap(i, (i as isize + offset) as usize);
        }
        changed = true;
    }
    if ui
        .button(tr(if animation {
            "Add frame"
        } else {
            "Add text run"
        }))
        .small()
        .disabled(animation && (names.is_empty() || rows.len() >= 127))
        .clicked()
    {
        rows.push(if animation {
            json!(names[0])
        } else {
            json!({"text":"Text"})
        });
        changed = true;
    }
    if animation && names.is_empty() {
        ui.text(tr("Import images in Resources to add frames."))
            .muted();
    }
    Ok(changed)
}

#[cfg(test)]
mod style_tests {
    use super::*;
    use cpui_test::{Harness, Role, Setup};

    struct Inspector {
        node: Value,
        modern: bool,
        index: Option<(u64, u64)>,
        view: InspectorView,
    }
    impl cpui::App for Inspector {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            styles(
                ui,
                self.modern,
                &mut self.node,
                &mut self.index,
                &Value::Null,
                &Value::Null,
                false,
                &mut None,
                &mut self.view,
                &mut |_| {},
            );
        }
    }

    #[test]
    fn spinner_offers_editable_stroke_on_missing_indicator_and_preserves_old_text() {
        for modern in [false, true] {
            let old = json!({"class":"lv_spinner","styles":[{"part":0,"state":0,"Text":{"text_color":"0xff0000"}}]});
            let mut h = Harness::with(
                Setup::new().size(860, 1200),
                Inspector {
                    node: old.clone(),
                    modern,
                    index: None,
                    view: Default::default(),
                },
            );
            assert!(h.find(Role::Button, "Text").is_none());
            h.click(Role::ComboBox, "Style part");
            h.settle();
            h.click(
                Role::ListBoxOption,
                if modern {
                    "LV_PART_INDICATOR"
                } else {
                    "SPINNER_PART_INDIC"
                },
            );
            h.settle();
            assert_eq!(h.app.node, old);
            let (group, key) = if modern {
                ("Arc", "arc_color")
            } else {
                ("Line", "line_color")
            };
            h.click(Role::Button, group);
            h.settle();
            h.click(Role::Button, &format!("Set {key}"));
            assert_eq!(h.app.node["styles"][0], old["styles"][0]);
            assert_eq!(
                h.app.node["styles"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|s| s["part"] == 1 && s["state"] == 0)
                    .unwrap()[group][key],
                "0xffffff"
            );
        }
    }

    #[test]
    fn style_groups_distinguish_widget_parts_and_versions() {
        for modern in [false, true] {
            for class in [
                "lv_img",
                "lv_imgbtn",
                "lv_bar",
                "lv_switch",
                "lv_slider",
                "lv_led",
                "lv_line",
            ] {
                assert!(!applicable_group(class, 0, modern, "Text"), "{class}");
            }
            assert!(applicable_group("lv_dropdown", 66, modern, "Text"));
            assert!(!applicable_group("lv_dropdown", 65, modern, "Text"));
            assert!(applicable_group("lv_checkbox", 0, modern, "Text"));
            assert!(!applicable_group("lv_checkbox", 64, modern, "Text"));
            assert!(applicable_group("lv_table", 1, modern, "Text"));
            assert_eq!(applicable_group("lv_spinner", 1, modern, "Arc"), modern);
            assert_eq!(applicable_group("lv_spinner", 1, modern, "Line"), !modern);
            assert!(!applicable_group("lv_spinner", 1, modern, "Background"));
            assert_eq!(
                applicable_key("lv_label", 0, modern, "bg_blend_mode"),
                !modern
            );
        }
    }
}

#[cfg(test)]
mod tile_direction_tests {
    use super::*;
    use cpui_test::{Harness, Role, Setup};

    struct Tile(Value);
    impl cpui::App for Tile {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            edit_field(ui, "tiles", &mut self.0, true);
        }
    }

    #[test]
    fn nested_tile_direction_picker_edits_a_combined_mask() {
        let mut h = Harness::with(
            Setup::new().size(680, 800),
            Tile(json!([
                {"x":0, "y":0, "directions":"Top|Right"}
            ])),
        );
        h.click(Role::Button, "tiles (1)");
        h.click(Role::Button, "[0]");
        h.click(Role::ComboBox, "directions");
        h.settle();
        h.click(Role::ListBoxOption, "Left + Right");
        assert_eq!(h.app.0[0]["directions"], "Left|Right");
    }
}
