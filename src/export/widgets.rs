use super::*;

const STATES: &[&str] = &[
    "DEFAULT", "CHECKED", "FOCUSED", "EDITED", "HOVERED", "PRESSED", "DISABLED",
];
const BTN_STATES: &str =
    "Released|Pressed|Disabled|Checked Released|Checked Pressed|Checked Disabled";
const LAYOUTS: &str = "Off|Center|Column Left|Column Mid|Column Right|Row Top|Row Mid|Row Bottom|Pretty Top|Pretty Mid|Pretty Bottom|Grid";

pub(super) fn color(value: &Value, palette: &assets::Palette) -> Result<String> {
    let raw = value.as_str().context("expected hexadecimal RGB color")?;
    let hex = raw
        .strip_prefix("0x")
        .or_else(|| raw.strip_prefix('#'))
        .unwrap_or(raw);
    ensure!(
        hex.len() == 6 && hex.bytes().all(|c| c.is_ascii_hexdigit()),
        "invalid color {raw:?}"
    );
    if palette.is_empty() {
        return Ok(format!("lv_color_hex(0x{hex})"));
    }
    let [_, r, g, b] = u32::from_str_radix(hex, 16)?.to_be_bytes();
    Ok(format!(
        "BUILDER_STYLE_COLOR({}, 0x{hex})",
        assets::nearest(palette, [r, g, b])
    ))
}

fn boolean(w: &Value, key: &str) -> Result<bool> {
    w[key]
        .as_bool()
        .with_context(|| format!("expected a boolean in {key:?}"))
}

// Match before rendering C tokens. Input strings can contain arbitrary project text.
fn enumeration(w: &Value, key: &str, allowed: &str) -> Result<String> {
    let value = field(w, key)?;
    let choice = allowed
        .split('|')
        .find(|s| s.eq_ignore_ascii_case(value))
        .with_context(|| format!("unsupported {key} = {value:?}"))?;
    Ok(choice.to_ascii_uppercase().replace(' ', "_"))
}

fn styles(
    w: &Value,
    obj: &str,
    path: &str,
    c: &mut String,
    notes: &mut BTreeSet<String>,
    palette: &assets::Palette,
    images: &assets::Images,
) -> Result<()> {
    for style in array(w, "styles")? {
        let part = u8::try_from(number(style, "part")?)?;
        let state = usize::try_from(number(style, "state")?)?;
        let state = STATES
            .get(state)
            .context("unsupported widget state index")?;
        let mut setters = String::new();
        for (group, props) in style.as_object().context("invalid style object")? {
            if matches!(group.as_str(), "part" | "state") {
                continue;
            }
            for (key, v) in props
                .as_object()
                .with_context(|| format!("invalid style group {group}"))?
            {
                if group == "Background" && key == "preview_blur" {
                    continue;
                }
                let name = if key == "mix_size" {
                    "size"
                } else {
                    key.as_str()
                };
                let args = format!("{obj}, {part}, LV_STATE_{state}");
                let value = match name {
                    "bg_color" | "bg_grad_color" | "border_color" | "outline_color"
                    | "shadow_color" | "value_color" | "text_color" | "text_sel_color"
                    | "text_sel_bg_color" | "line_color" | "image_recolor" | "pattern_recolor"
                    | "scale_grad_color" | "scale_end_color" => color(v, palette)?,
                    "radius"
                    | "size"
                    | "transform_width"
                    | "transform_height"
                    | "transform_angle"
                    | "transform_zoom"
                    | "pad_top"
                    | "pad_bottom"
                    | "pad_left"
                    | "pad_right"
                    | "pad_inner"
                    | "margin_top"
                    | "margin_bottom"
                    | "margin_left"
                    | "margin_right"
                    | "bg_blend_mode"
                    | "bg_main_stop"
                    | "bg_grad_stop"
                    | "bg_grad_dir"
                    | "border_width"
                    | "border_side"
                    | "border_blend_mode"
                    | "outline_width"
                    | "outline_pad"
                    | "outline_blend_mode"
                    | "shadow_width"
                    | "shadow_ofs_x"
                    | "shadow_ofs_y"
                    | "shadow_spread"
                    | "shadow_blend_mode"
                    | "pattern_blend_mode"
                    | "value_letter_space"
                    | "value_line_space"
                    | "value_blend_mode"
                    | "value_ofs_x"
                    | "value_ofs_y"
                    | "value_align"
                    | "text_letter_space"
                    | "text_line_space"
                    | "text_decor"
                    | "text_blend_mode"
                    | "line_width"
                    | "line_blend_mode"
                    | "line_dash_width"
                    | "line_dash_gap"
                    | "image_blend_mode"
                    | "transition_time"
                    | "transition_delay"
                    | "transition_prop_1"
                    | "transition_prop_2"
                    | "transition_prop_3"
                    | "transition_prop_4"
                    | "transition_prop_5"
                    | "transition_prop_6"
                    | "scale_width"
                    | "scale_border_width"
                    | "scale_end_border_width"
                    | "scale_end_line_width" => {
                        i16::try_from(v.as_i64().with_context(|| format!("invalid {name}"))?)?
                            .to_string()
                    }
                    "opa_scale"
                    | "bg_opa"
                    | "border_opa"
                    | "outline_opa"
                    | "shadow_opa"
                    | "value_opa"
                    | "text_opa"
                    | "line_opa"
                    | "image_opa"
                    | "image_recolor_opa"
                    | "pattern_opa"
                    | "pattern_recolor_opa" => {
                        u8::try_from(v.as_u64().with_context(|| format!("invalid opacity {v}"))?)?
                            .to_string()
                    }
                    "clip_corner" | "line_rounded" | "pattern_repeat" | "border_post" => v
                        .as_bool()
                        .or_else(|| v.as_i64().map(|n| n != 0))
                        .context("invalid style boolean")?
                        .to_string(),
                    "value_font" | "text_font" => {
                        writeln!(
                            setters,
                            "    {{ const lv_font_t *f = {}; if (f) lv_obj_set_style_local_{name}({args}, f); }}",
                            images
                                .font_ref(v.as_str().context("invalid font reference")?, "hooks")?
                        )?;
                        continue;
                    }
                    "pattern_image" => {
                        let name = v.as_str().context("invalid pattern image")?;
                        if name.is_empty() {
                            "NULL".into()
                        } else {
                            ensure!(images.contains_key(name), "unknown pattern image {name:?}");
                            images.image_ref(name, true)?
                        }
                    }
                    "transition_path" => {
                        let curve = crate::widget_catalog::TRANSITION_PATHS
                            .iter()
                            .find(|&&s| v.as_str() == Some(s))
                            .context("unknown transition path")?
                            .to_lowercase()
                            .replace(' ', "_");
                        writeln!(
                            setters,
                            "    {{ static const lv_anim_path_t curve = {{ .cb = lv_anim_path_{curve} }}; lv_obj_set_style_local_transition_path({args}, &curve); }}"
                        )?;
                        continue;
                    }
                    "value_str" => literal(v.as_str().context("invalid value text")?)?,
                    _ => {
                        notes.insert(format!("Skipped style {path}.{group}.{name}"));
                        continue;
                    }
                };
                writeln!(
                    setters,
                    "    lv_obj_set_style_local_{name}({args}, {value});"
                )?;
            }
        }
        if !setters.is_empty() {
            // Optional parts such as the msgbox button matrix are constructed
            // lazily. LVGL 7 local style setters assume the part already exists.
            writeln!(c, "    if (lv_obj_get_style_list({obj}, {part})) {{")?;
            for line in setters.lines() {
                writeln!(c, "    {line}")?;
            }
            c.push_str("    }\n");
        }
    }
    Ok(())
}

fn props(
    c: &mut String,
    w: &Value,
    obj: &str,
    cls: &str,
    images: &assets::Images,
    palette: &assets::Palette,
) -> Result<&'static [&'static str]> {
    match cls {
        "lv_obj" => Ok(&[]),
        "lv_canvas" => {
            let width = number(&w["geometry"], "width")?;
            let height = number(&w["geometry"], "height")?;
            ensure!(
                (1..=2047).contains(&width) && (1..=2047).contains(&height),
                "Canvas dimensions must be 1..2047"
            );
            let fill = color(&w["fill color"], palette)?;
            writeln!(
                c,
                "    if (!builder_canvas_init({obj}, {width}, {height}, {fill})) goto failed;"
            )?;
            Ok(&["fill color"])
        }
        "lv_img" => {
            if let Some(name) = w.get("source").and_then(Value::as_str)
                && name != "default"
                && !name.is_empty()
            {
                let gif = images
                    .get(name)
                    .with_context(|| format!("unknown image {name:?}"))?;
                if *gif {
                    writeln!(
                        c,
                        "    lv_gif_set_src({obj}, {});",
                        images.image_ref(name, false)?
                    )?;
                } else {
                    if w.get("auto size").is_some() {
                        writeln!(
                            c,
                            "    lv_img_set_auto_size({obj}, {});",
                            boolean(w, "auto size")?
                        )?;
                    }
                    writeln!(
                        c,
                        "    lv_img_set_src({obj}, {});",
                        images.image_ref(name, false)?
                    )?;
                }
            }
            if let Some(offset) = w.get("offset") {
                for (key, axis) in [("X", "x"), ("Y", "y")] {
                    writeln!(
                        c,
                        "    lv_img_set_offset_{axis}({obj}, {});",
                        number(offset, key)?
                    )?;
                }
            }
            Ok(&["auto size", "source", "offset"])
        }
        "lv_label" => {
            if let Some(v) = w.get("long mode") {
                let mode = match v.as_str().unwrap_or("") {
                    "Roll" => "SROLL",
                    "Roll Circularly" => "SROLL_CIRC",
                    "Break" => "BREAK",
                    "Crop" => "CROP",
                    "Expand" => "EXPAND",
                    "Dot" => "DOT",
                    _ => bail!("unsupported label long mode {v}"),
                };
                writeln!(
                    c,
                    "    lv_label_set_long_mode({obj}, LV_LABEL_LONG_{mode});"
                )?;
            }
            if w.get("align").is_some() {
                writeln!(
                    c,
                    "    lv_label_set_align({obj}, LV_LABEL_ALIGN_{});",
                    enumeration(w, "align", "Left|Center|Right|Auto")?
                )?;
            }
            if w.get("recolor").is_some() {
                writeln!(
                    c,
                    "    lv_label_set_recolor({obj}, {});",
                    boolean(w, "recolor")?
                )?;
            }
            if let Some(text) = display_text(w, "text", images)? {
                writeln!(c, "    lv_label_set_text({obj}, {text});")?;
            }
            Ok(&[
                "align",
                "long mode",
                "text",
                "string id",
                "font type",
                "recolor",
            ])
        }
        "lv_cont" => {
            if w.get("layout").is_some() {
                writeln!(
                    c,
                    "    lv_cont_set_layout({obj}, LV_LAYOUT_{});",
                    enumeration(w, "layout", LAYOUTS)?
                )?;
            }
            Ok(&["layout"])
        }
        "lv_btn" | "lv_imgbtn" => {
            if w.get("layout").is_some() {
                writeln!(
                    c,
                    "    lv_btn_set_layout({obj}, LV_LAYOUT_{});",
                    enumeration(w, "layout", LAYOUTS)?
                )?;
            }
            if w.get("fit").is_some() {
                writeln!(
                    c,
                    "    lv_btn_set_fit({obj}, LV_FIT_{});",
                    enumeration(w, "fit", "None|Tight|Parent|Max")?
                )?;
            }
            if w.get("state").is_some() {
                writeln!(
                    c,
                    "    {cls}_set_state({obj}, LV_BTN_STATE_{});",
                    enumeration(w, "state", BTN_STATES)?
                )?;
            }
            if w.get("checkable").is_some() {
                writeln!(
                    c,
                    "    {cls}_set_checkable({obj}, {});",
                    boolean(w, "checkable")?
                )?;
            }
            if cls == "lv_imgbtn" {
                for state in BTN_STATES.split('|') {
                    let key = format!("source {}", state.to_ascii_lowercase());
                    if let Some(v) = w.get(&key) {
                        let source = v.as_str().context("invalid image button resource name")?;
                        if source.is_empty() || source == "default" {
                            continue;
                        }
                        let gif = images
                            .get(source)
                            .with_context(|| format!("unknown image {source:?}"))?;
                        writeln!(
                            c,
                            "    lv_imgbtn_set_src({obj}, LV_BTN_STATE_{}, {});",
                            state.to_uppercase().replace(' ', "_"),
                            images.image_ref(source, *gif)?
                        )?;
                    }
                }
            }
            Ok(&[
                "checkable",
                "fit",
                "layout",
                "state",
                "source released",
                "source pressed",
                "source disabled",
                "source checked released",
                "source checked pressed",
                "source checked disabled",
            ])
        }
        "lv_bar" | "lv_slider" => {
            if let Some(range) = w.get("range") {
                let min = i16::try_from(number(range, "min")?)?;
                let max = i16::try_from(number(range, "max")?)?;
                ensure!(min < max, "invalid {cls} range {min}..{max}");
                writeln!(c, "    {cls}_set_range({obj}, {min}, {max});")?;
            }
            if w.get("type").is_some() {
                let choices = if cls == "lv_bar" {
                    "Normal|Symmetrical|Custom"
                } else {
                    "Normal|Symmetrical|Range"
                };
                writeln!(
                    c,
                    "    {cls}_set_type({obj}, {}_TYPE_{});",
                    cls.to_ascii_uppercase(),
                    enumeration(w, "type", choices)?
                )?;
            }
            if w.get("animation time").is_some() {
                writeln!(
                    c,
                    "    {cls}_set_anim_time({obj}, {});",
                    u16::try_from(number(w, "animation time")?)?
                )?;
            }
            if w.get("value").is_some() {
                let anim = if w.get("animation state").is_some() {
                    enumeration(w, "animation state", "On|Off")?
                } else {
                    "OFF".into()
                };
                writeln!(
                    c,
                    "    {cls}_set_value({obj}, {}, LV_ANIM_{anim});",
                    i16::try_from(number(w, "value")?)?
                )?;
            }
            Ok(&[
                "type",
                "range",
                "animation state",
                "animation time",
                "value",
            ])
        }
        "lv_spinner" => {
            if w.get("arc length").is_some() {
                writeln!(
                    c,
                    "    lv_spinner_set_arc_length({obj}, {});",
                    number(w, "arc length")?
                )?;
            }
            if w.get("spin time(ms)").is_some() {
                writeln!(
                    c,
                    "    lv_spinner_set_spin_time({obj}, {});",
                    u16::try_from(number(w, "spin time(ms)")?)?
                )?;
            }
            if w.get("spin dir").is_some() {
                writeln!(
                    c,
                    "    lv_spinner_set_dir({obj}, LV_SPINNER_DIR_{});",
                    enumeration(w, "spin dir", "Forward|Backward")?
                )?;
            }
            if w.get("spin type").is_some() {
                let kind = match field(w, "spin type")? {
                    "Fill Spin" => "FILLSPIN",
                    "Spinning" => "SPINNING",
                    "Constant" => "CONSTANT",
                    other => bail!("unsupported spinner type {other}"),
                };
                writeln!(
                    c,
                    "    lv_spinner_set_type({obj}, LV_SPINNER_TYPE_{kind}_ARC);"
                )?;
            }
            Ok(&["arc length", "spin time(ms)", "spin type", "spin dir"])
        }
        "lv_line" => {
            // v2.00.6 leaves LVGL's default auto-sizing enabled when assigning
            // the points, even for lines stored with "auto size": false.
            if w.get("inverty").is_some() {
                writeln!(
                    c,
                    "    lv_line_set_y_invert({obj}, {});",
                    boolean(w, "inverty")?
                )?;
            }
            let points = array(w, "points")?;
            if !points.is_empty() {
                writeln!(c, "    static const lv_point_t {obj}_points[] = {{")?;
                for p in points {
                    writeln!(c, "        {{ {}, {} }},", number(p, "x")?, number(p, "y")?)?;
                }
                writeln!(
                    c,
                    "    }};\n    lv_line_set_points({obj}, {obj}_points, {});",
                    u16::try_from(points.len())?
                )?;
            }
            Ok(&["points", "auto size", "inverty"])
        }
        "lv_msgbox" => {
            if let Some(text) = display_text(w, "content", images)? {
                writeln!(c, "    lv_msgbox_set_text({obj}, {text});")?;
            }
            if let Some(text) = w.get("button's text") {
                let text = text.as_str().context("invalid message box button text")?;
                let labels: Vec<_> = text
                    .trim_end_matches(',')
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(literal)
                    .collect::<Result<_>>()?;
                if !labels.is_empty() {
                    writeln!(
                        c,
                        "    static const char *{obj}_buttons[] = {{ {}, \"\" }};\n    lv_msgbox_add_btns({obj}, {obj}_buttons);",
                        labels.join(", ")
                    )?;
                }
            }
            if w.get("animation time").is_some() {
                writeln!(
                    c,
                    "    lv_msgbox_set_anim_time({obj}, {});",
                    u16::try_from(number(w, "animation time")?)?
                )?;
            }
            if w.get("recolor").is_some() {
                writeln!(
                    c,
                    "    lv_msgbox_set_recolor({obj}, {});",
                    boolean(w, "recolor")?
                )?;
            }
            Ok(&[
                "content",
                "string id",
                "font type(bg)",
                "font type(btn)",
                "font type(btn_bg)",
                "button's text",
                "animation time",
                "recolor",
            ])
        }
        _ => super::extra_widgets::properties(c, w, obj, cls, images),
    }
}

pub(super) fn display_text(
    w: &Value,
    key: &str,
    images: &assets::Images,
) -> Result<Option<String>> {
    if images.native_page {
        return w[key].as_str().map(literal).transpose();
    }
    localized_text(w, key)
}

pub(super) fn localized_text(w: &Value, key: &str) -> Result<Option<String>> {
    let text = w.get(key).and_then(Value::as_str);
    if let Some(id) = w["string id"]
        .as_str()
        .filter(|id| !id.is_empty() && *id != "None")
    {
        Ok(Some(format!(
            "builder_text(language, {}, {})",
            literal(id)?,
            literal(text.unwrap_or(""))?
        )))
    } else {
        text.map(literal).transpose()
    }
}

fn bind_font_type(w: &Value, obj: &str, key: &str, part: &str, c: &mut String) -> Result<()> {
    let Some(t) = w.get(key) else {
        return Ok(());
    };
    let s = t.as_str().context("expected language font type")?;
    if s == "None" || s.is_empty() {
        return Ok(());
    }
    let index = s
        .strip_prefix("Font_Type")
        .context("invalid language font type")?
        .parse::<u16>()?;
    let id = literal(w.get("string id").and_then(Value::as_str).unwrap_or(""))?;
    writeln!(
        c,
        "    if (language && lv_obj_get_style_list({obj}, {part})) {{ const lv_font_t *f = builder_font(builder_language_font(language, {id}, {index}), hooks); if (f) lv_obj_set_style_local_text_font({obj}, {part}, LV_STATE_DEFAULT, f); }}"
    )?;
    Ok(())
}

struct ScreenCode<'a> {
    images: &'a assets::Images,
    palette: &'a assets::Palette,
    notes: &'a mut BTreeSet<String>,
    name: &'a str,
    count: usize,
    init: String,
    bindings: String,
    has_canvas: bool,
    text_areas: std::collections::BTreeMap<String, String>,
    keyboards: Vec<(String, String)>,
}

fn bind_v7(w: &Value, obj: &str, c: &mut String) -> Result<()> {
    let kind = match w["class"].as_str() {
        Some("lv_label") => "label",
        Some("lv_msgbox") => "msgbox",
        _ => return Ok(()),
    };
    writeln!(c, "    lv_plugin_{kind}_allocate_ext_attr({obj});")?;
    if let Some(id) = w["string id"]
        .as_str()
        .filter(|s| !s.is_empty() && *s != "None")
    {
        ensure!(
            id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
            "invalid SDK string ID {id:?}"
        );
        writeln!(
            c,
            "#ifdef LV_PLUGIN_STRING_ID_{0}\n    lv_plugin_{kind}_set_text({obj}, LV_PLUGIN_STRING_ID_{0});\n#endif",
            id.to_ascii_uppercase()
        )?;
    }
    for (field, part) in [
        ("font type", ""),
        ("font type(bg)", ", LV_MSGBOX_PART_BG"),
        ("font type(btn)", ", LV_MSGBOX_PART_BTN"),
        ("font type(btn_bg)", ", LV_MSGBOX_PART_BTN_BG"),
    ] {
        if let Some(index) = w[field].as_str().and_then(|s| s.strip_prefix("Font_Type")) {
            let index: u8 = index.parse()?;
            writeln!(
                c,
                "    lv_plugin_{kind}_set_font_type({obj}, (LV_PLUGIN_LANGUAGE_FONT_TYPE){index}{part});"
            )?;
        }
    }
    Ok(())
}

impl ScreenCode<'_> {
    fn bind(&mut self, w: &Value, obj: &str, is_root: bool) -> Result<()> {
        if self.images.native_page {
            if let Some(cb) = firmware::event_callback(w) {
                writeln!(self.bindings, "    lv_obj_set_event_cb({obj}, {cb});")?;
            }
            if !is_root {
                let handle = firmware::handle(self.name, field(w, "name")?);
                writeln!(self.bindings, "    {handle} = {obj};")?;
                bind_v7(w, obj, &mut self.bindings)?;
            }
            return Ok(());
        }
        if let Some(cb) = w
            .get("event callback")
            .and_then(Value::as_str)
            .filter(|cb| !cb.is_empty())
        {
            writeln!(
                self.bindings,
                "    if (hooks && hooks->event) {{ lv_event_cb_t cb = hooks->event({}); if (cb) lv_obj_set_event_cb({obj}, cb); }}",
                literal(cb)?
            )?;
        }
        let name = if is_root {
            "NULL".into()
        } else {
            literal(field(w, "name")?)?
        };
        writeln!(
            self.bindings,
            "    if (hooks && hooks->created) hooks->created({}, {name}, {obj});",
            literal(self.name)?
        )?;
        Ok(())
    }

    fn widget(
        &mut self,
        w: &Value,
        parent: &str,
        tab: Option<(u16, Option<&Value>)>,
    ) -> Result<()> {
        let cls = field(w, "class")?;
        let name = field(w, "name")?;
        let path = format!("{}.{name}", self.name);
        self.has_canvas |= cls == "lv_canvas";
        self.count += 1;
        let obj = if self.images.native_page {
            format!("widget_{}_{}", self.count, name.to_ascii_lowercase())
        } else {
            format!("w{}", self.count)
        };
        let known = matches!(
            cls,
            "lv_obj"
                | "lv_label"
                | "lv_img"
                | "lv_imgbtn"
                | "lv_btn"
                | "lv_cont"
                | "lv_line"
                | "lv_msgbox"
                | "lv_spinner"
                | "lv_slider"
                | "lv_bar"
        );
        ensure!(
            known || super::extra_widgets::supports(cls),
            "unsupported class {cls:?} in {path}"
        );
        let c = &mut self.init;
        let gif = cls == "lv_img"
            && w["source"]
                .as_str()
                .and_then(|s| self.images.get(s))
                .copied()
                == Some(true);
        if let Some((index, _)) = tab {
            writeln!(
                c,
                "    lv_obj_t *{obj} = lv_tabview_get_tab({parent}, {index});"
            )?;
        } else if gif {
            writeln!(
                c,
                "#if !LV_USE_GIF\n#error Enable_Novatek_LV_USE_GIF_to_use_this_screen\n#endif\n    lv_obj_t *{obj} = lv_gif_create({parent});"
            )?;
        } else {
            let constructor = match cls {
                "lv_kb" => "lv_keyboard",
                "lv_lmeter" => "lv_linemeter",
                other => other,
            };
            writeln!(
                c,
                "    lv_obj_t *{obj} = {constructor}_create({parent}, NULL);"
            )?;
        }
        writeln!(c, "    if (!{obj}) goto failed;")?;
        for prop in ["hidden", "click", "drag"] {
            if w.get(prop).is_some() {
                writeln!(c, "    lv_obj_set_{prop}({obj}, {});", boolean(w, prop)?)?;
            }
        }
        if cls == "lv_textarea" {
            ensure!(
                self.text_areas
                    .insert(name.to_owned(), obj.clone())
                    .is_none(),
                "duplicate text area {name:?}"
            );
        }
        if cls == "lv_kb"
            && let Some(target) = w["assign text area"]
                .as_str()
                .filter(|s| !s.is_empty() && *s != "None")
        {
            self.keyboards.push((obj.clone(), target.to_owned()));
        }
        let geom = &w["geometry"];
        let geometry = format!(
            "    lv_obj_set_pos({obj}, {}, {});\n    lv_obj_set_size({obj}, {}, {});\n",
            number(geom, "x")?,
            number(geom, "y")?,
            number(geom, "width")?,
            number(geom, "height")?
        );
        if cls != "lv_label" && tab.is_none() {
            c.push_str(&geometry);
        }
        // A tab page is owned and sized by the tabview. Its serialized scroll
        // dimensions reflect the last editor layout and would break relayout.
        let mut page_props = Value::Object(Default::default());
        let prop_source = if let Some((_, scrollbars)) = tab {
            for key in ["edge flash", "scroll propagation", "scrollbars"] {
                if let Some(value) = w.get(key) {
                    page_props[key] = value.clone();
                }
            }
            if let Some(mode) = scrollbars {
                page_props["scrollbars"] = mode.clone();
            }
            &page_props
        } else {
            w
        };
        let specific = props(c, prop_source, &obj, cls, self.images, self.palette)
            .with_context(|| path.clone())?;
        if cls == "lv_label" {
            c.push_str(&geometry);
        }
        styles(w, &obj, &path, c, self.notes, self.palette, self.images)?;
        if tab.is_none() && w["fit image size"] == true {
            let g = &w["geometry"];
            writeln!(
                c,
                "    lv_obj_set_size({obj}, {}, {});",
                number(g, "width")?,
                number(g, "height")?
            )?;
        }
        if !self.images.native_page && cls == "lv_label" {
            bind_font_type(w, &obj, "font type", "0", c)?;
        }
        if !self.images.native_page && cls == "lv_msgbox" {
            for (key, part) in [
                ("font type(bg)", "LV_MSGBOX_PART_BG"),
                ("font type(btn)", "LV_MSGBOX_PART_BTN"),
                ("font type(btn_bg)", "LV_MSGBOX_PART_BTN_BG"),
            ] {
                bind_font_type(w, &obj, key, part, c)?;
            }
        }
        let mut accepted = vec![
            "class",
            "widget",
            "name",
            "geometry",
            "hidden",
            "click",
            "drag",
            "locked",
            "children",
            "styles",
            "event callback",
        ];
        accepted.extend(specific);
        accepted.push("fit image size");
        if tab.is_some() {
            accepted.push("index");
        }
        if w["style"] == "Custome Style" {
            accepted.push("style");
        }
        if cls == "lv_msgbox" && w.get("button's text").is_some() {
            accepted.push("add buttons");
        }
        warn_fields(w, &accepted, &path, self.notes);
        self.bind(w, &obj, false)?;
        let mut pages = std::collections::BTreeMap::new();
        if cls == "lv_tabview" {
            for (position, entry) in array(w, "add tabs")?.iter().enumerate() {
                let encoded = entry.as_str().context("expected tab name")?;
                let id = match encoded.split_once('@') {
                    Some((id, _)) => id.parse::<u64>().context("invalid tab ID")?,
                    None => u64::try_from(position)? + 1,
                };
                ensure!(
                    pages.insert(id, u16::try_from(position)?).is_none(),
                    "duplicate tab ID {id} in {path}"
                );
            }
        }
        for child in array(w, "children")? {
            let linked = if cls == "lv_tabview"
                && child["class"] == "lv_page"
                && child.get("index").is_some()
            {
                let id = child["index"].as_u64().context("invalid tab page index")?;
                let index = pages
                    .remove(&id)
                    .with_context(|| format!("no matching tab for page index {id} in {path}"))?;
                Some((index, w.get("scrollbars")))
            } else {
                None
            };
            let child_id = self.count + 1;
            self.widget(child, &obj, linked)?;
            if cls == "lv_tileview" {
                writeln!(
                    self.init,
                    "    lv_tileview_add_element({obj}, w{child_id});"
                )?;
            }
        }
        Ok(())
    }
}

pub(super) fn screen(
    data: &Value,
    i: usize,
    images: &assets::Images,
    notes: &mut BTreeSet<String>,
    palette: &assets::Palette,
) -> Result<(String, usize)> {
    let name = field(data, "name")?;
    warn_fields(
        data,
        &["name", "widgets", "event callback", "screen color"],
        name,
        notes,
    );
    let mut s = ScreenCode {
        images,
        palette,
        notes,
        name,
        count: 0,
        init: String::new(),
        bindings: String::new(),
        has_canvas: false,
        text_areas: Default::default(),
        keyboards: Vec::new(),
    };
    if images.native_page {
        writeln!(
            s.init,
            "lv_obj_t *{name}_create(void)\n{{\n    lv_obj_t *root = lv_plugin_scr_create();\n    if (!root) return NULL;\n    lv_obj_set_style_local_text_font(root, 0, LV_STATE_DEFAULT, &sportcam_builtin_font);"
        )?;
    } else {
        writeln!(
            s.init,
            "lv_obj_t *builder_screen_{i}(const char *language, const builder_hooks_t *hooks) {{\n    (void)language;\n    lv_obj_t *root = (hooks && hooks->screen) ? hooks->screen() : lv_obj_create(NULL, NULL);\n    if (!root) return NULL;\n    lv_obj_set_style_local_text_font(root, 0, LV_STATE_DEFAULT, builder_font(\"montserrat 16 4bpp\", hooks));"
        )?;
    }
    if let Some(col) = data.get("screen color") {
        writeln!(
            s.init,
            "    lv_color_t background = {};\n    lv_obj_set_style_local_bg_color(root, 0, LV_STATE_DEFAULT, background);\n    if (background.full == LV_COLOR_TRANSP.full) lv_obj_set_style_local_bg_opa(root, 0, LV_STATE_DEFAULT, 0);",
            color(col, palette)?
        )?;
    }
    s.bind(data, "root", true)?;
    for w in array(data, "widgets")? {
        s.widget(w, "root", None)?;
    }
    for (kb, target) in &s.keyboards {
        let area = s
            .text_areas
            .get(target)
            .with_context(|| format!("keyboard target text area {target:?} not found on {name}"))?;
        writeln!(s.init, "    lv_keyboard_set_textarea({kb}, {area});")?;
    }
    s.init.push_str(&s.bindings);
    s.init.push_str("    return root;\n");
    if s.count != 0 {
        s.init
            .push_str("failed:\n    lv_obj_del(root);\n    return NULL;\n");
    }
    s.init.push_str("}\n");
    let mut source = if images.native_page {
        String::new()
    } else {
        String::from("#include \"builder_ui.h\"\n\n")
    };
    if s.has_canvas {
        source.push_str(include_str!("canvas_buffer.c"));
        source.push('\n');
    }
    source.push_str(&s.init);
    Ok((source, s.count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn catalog_widgets_roundtrip_and_export_real_parts() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Camera/Camera.lvglp");
        let mut project = crate::project::Project::create(&path, "Camera", 320, 240)?;
        let data = &mut project.screens[0].data;
        for (class, _) in crate::widget_catalog::WIDGETS {
            crate::editing::add(data, &[], class, 240)?;
        }
        let win = data["widgets"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|w| w["class"] == "lv_win")
            .unwrap();
        win["styles"][7]["Transition"] = json!({"transition_path":"Ease in out"});
        win["styles"][7]["Patter"] = json!({"pattern_image":"grid"});
        project.save()?;
        let loaded = crate::project::Project::open(&path)?;
        assert_eq!(loaded.screens[0].data, project.screens[0].data);
        let mut notes = BTreeSet::new();
        let mut images = assets::Images::new();
        images.insert("grid".into(), false);
        let (c, n) = screen(
            &loaded.screens[0].data,
            0,
            &images,
            &mut notes,
            &assets::Palette::new(),
        )?;
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(n, 32);
        for call in [
            "builder_canvas_init(w",
            "lv_tileview_set_valid_positions",
            "lv_win_set_header_height",
            "lv_anim_path_ease_in_out",
            "builder_button_frame(\"grid\")",
            "lv_dropdown_set_selected",
            "lv_spinbox_set_digit_format",
            "lv_roller_set_selected",
        ] {
            assert!(c.contains(call), "{call}");
        }
        Ok(())
    }

    #[test]
    fn table_counts_export_and_legacy_tables_keep_constructor_defaults() -> Result<()> {
        let mut data = json!({"name":"grid","widgets":[{"name":"table","class":"lv_table",
            "geometry":{"x":10,"y":20,"width":181,"height":96}}]});
        let render = |data: &Value| {
            screen(
                data,
                0,
                &assets::Images::new(),
                &mut BTreeSet::new(),
                &assets::Palette::new(),
            )
        };
        assert!(!render(&data)?.0.contains("lv_table_set_"));
        data["widgets"][0]["row count"] = 4.into();
        data["widgets"][0]["column count"] = 3.into();
        let code = render(&data)?.0;
        assert!(code.contains("lv_table_set_row_cnt(w1, 4);"));
        assert!(code.contains("lv_table_set_col_cnt(w1, 3);"));
        assert!(code.contains("lv_table_set_col_width(w1, 0, 61);"));
        assert!(code.contains("lv_table_set_col_width(w1, 2, 60);"));
        data["widgets"][0]["column count"] = 12.into();
        assert!(render(&data).is_err());
        Ok(())
    }

    #[test]
    fn missing_and_explicitly_empty_text_export_differently() -> Result<()> {
        for key in ["text", "content"] {
            let mut widget = json!({"string id":"None"});
            assert_eq!(localized_text(&widget, key)?, None);
            widget[key] = json!("");
            assert_eq!(localized_text(&widget, key)?.as_deref(), Some("\"\""));
            widget["string id"] = json!("STRID_NULL_");
            assert!(
                localized_text(&widget, key)?
                    .unwrap()
                    .contains("builder_text(")
            );
        }
        Ok(())
    }

    #[test]
    fn tab_pages_use_their_existing_lvgl_page_and_parent_scrollbar_mode() -> Result<()> {
        let geom = json!({"x":0,"y":0,"width":100,"height":70});
        let data = json!({"name":"dialog","widgets":[{"name":"tabs","class":"lv_tabview","geometry":geom,
            "add tabs":["1@First@","2@Second@"],"scrollbars":"On","children":[
            {"class":"lv_page","name":"second","index":2,"geometry":geom,"scrollbars":"Off","scroll width":15,
             "children":[{"class":"lv_label","name":"inside","text":"Hi","geometry":geom}]}]}]});
        let (code, _) = screen(
            &data,
            0,
            &assets::Images::new(),
            &mut BTreeSet::new(),
            &assets::Palette::new(),
        )?;
        assert!(code.contains("w2 = lv_tabview_get_tab(w1, 1)"));
        assert!(code.contains("lv_page_set_scrollbar_mode(w2, LV_SCROLLBAR_MODE_ON)"));
        assert!(code.contains("lv_label_create(w2, NULL)"));
        assert!(
            !code.contains("lv_page_create(")
                && !code.contains("lv_obj_set_size(w2,")
                && !code.contains("lv_page_set_scrl_width(w2,")
        );
        Ok(())
    }

    #[test]
    fn empty_msgbox_checks_for_button_parts_before_writing_styles() -> Result<()> {
        let data = json!({"name":"dialog","widgets":[{"class":"lv_msgbox","name":"notice","content":"ok",
            "geometry":{"x":0,"y":0,"width":100,"height":40},"button's text":"",
            "font type(btn)":"Font_Type0","styles":[{"part":65,"state":0,"Border":{"border_width":2}}]}]});
        let (code, _) = screen(
            &data,
            0,
            &assets::Images::new(),
            &mut BTreeSet::new(),
            &assets::Palette::new(),
        )?;
        assert!(code.contains(
            "if (lv_obj_get_style_list(w1, 65)) {\n        lv_obj_set_style_local_border_width"
        ));
        assert!(code.contains("if (language && lv_obj_get_style_list(w1, LV_MSGBOX_PART_BTN))"));
        Ok(())
    }
}
