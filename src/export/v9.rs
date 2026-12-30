//! Native LVGL 9.6 export. Project class names remain independent of the C ABI.
use super::*;
#[path = "v9_containers.rs"]
mod containers;
use std::io::{BufWriter, Write as IoWrite};
pub(super) const HEADER: &str = include_str!("v9.h");

pub(super) fn images(project: &Project, dir: &Path, uiflow: bool) -> Result<assets::Images> {
    let mut f = BufWriter::new(fs::File::create(dir.join("images.c"))?);
    writeln!(f, "#include \"lvgl.h\"\n#include <string.h>")?;
    let mut images = assets::Images::new();
    let mut table = String::new();
    let mut frames = String::new();
    for (i, spec) in array(&project.manifest, "images")?.iter().enumerate() {
        let name = field(spec, "name")?;
        let path = project.resource_path(field(spec, "filename")?)?;
        let reader = image::ImageReader::open(&path)?.with_guessed_format()?;
        let gif = reader.format() == Some(image::ImageFormat::Gif);
        ensure!(
            images.insert(name.to_owned(), gif).is_none(),
            "duplicate image {name:?}"
        );
        let bitmap = reader.decode()?.into_rgba8();
        let (w, h) = bitmap.dimensions();
        ensure!(
            w > 0 && w <= u16::MAX as u32 / 4 && h > 0 && h <= u16::MAX.into(),
            "image {name:?} exceeds LVGL descriptor limits"
        );
        let mut pixels = bitmap.into_raw();
        for p in pixels.chunks_exact_mut(4) {
            p.swap(0, 2);
        }
        let frame = if uiflow {
            firmware::resource_symbol(name)
        } else {
            format!("frame_{i}")
        };
        for (suffix, format, stride, data) in std::iter::once(("frame", "ARGB8888", w * 4, pixels))
            .chain(if gif {
                Some(("gif", "RAW", 0, fs::read(&path)?))
            } else {
                None
            })
        {
            writeln!(
                f,
                "static const LV_ATTRIBUTE_MEM_ALIGN uint8_t data_{i}_{suffix}[] ="
            )?;
            assets::bytes(&mut f, &data)?;
            let (storage, symbol) = if suffix == "frame" {
                (if uiflow { "" } else { "static " }, frame.clone())
            } else {
                ("static ", format!("gif_{i}"))
            };
            writeln!(
                f,
                ";\n{storage}const lv_image_dsc_t {symbol} = {{ .header = {{ .magic = LV_IMAGE_HEADER_MAGIC, .cf = LV_COLOR_FORMAT_{format}, .w = {w}, .h = {h}, .stride = {stride} }}, .data_size = sizeof(data_{i}_{suffix})-1, .data = data_{i}_{suffix} }};"
            )?;
        }
        let key = literal(name)?;
        writeln!(frames, "    if (!strcmp(name, {key})) return &{frame};")?;
        writeln!(
            table,
            "    if (!strcmp(name, {key})) return &{};",
            if gif { format!("gif_{i}") } else { frame }
        )?;
    }
    for (func, body) in [("image", table), ("button_frame", frames)] {
        writeln!(
            f,
            "const lv_image_dsc_t *builder_{func}(const char *name) {{\n    if (!name) return NULL;\n{body}    return NULL;\n}}"
        )?;
    }
    f.flush()?;
    Ok(images)
}

fn rgb(v: &Value) -> Result<String> {
    widgets::color(v, &Default::default())
}

fn part(class: &str, n: i32) -> Option<&'static str> {
    Some(match (class, n) {
        (_, 0) => "MAIN",
        ("lv_scale", 1) => "ITEMS",
        ("lv_scale", 2) => "INDICATOR",
        ("lv_chart", 2) => "ITEMS",
        ("lv_chart", 3) => "CURSOR",
        ("lv_chart", 4) => "INDICATOR",
        ("lv_tileview", 1) => "SCROLLBAR",
        ("lv_bar" | "lv_slider" | "lv_arc" | "lv_spinner" | "lv_switch", 1)
        | ("lv_checkbox", 64) => "INDICATOR",
        ("lv_slider" | "lv_arc" | "lv_switch", 2) => "KNOB",
        ("lv_roller", 3) => "SELECTED",
        ("lv_btnmatrix" | "lv_table" | "lv_kb", 1) => "ITEMS",
        ("lv_textarea" | "lv_page" | "lv_list", 1) => "SCROLLBAR",
        ("lv_textarea" | "lv_spinbox", 3) => "CURSOR",
        ("lv_textarea", 4) => "TEXTAREA_PLACEHOLDER",
        _ => return None,
    })
}
pub(super) fn style_target(class: &str, id: i32) -> Option<(&'static str, &'static str)> {
    match (class, id) {
        ("lv_page", 64) => Some(("", "MAIN")),
        ("lv_win", 64) => Some(("lv_win_get_header", "MAIN")),
        ("lv_win", 65) => Some(("lv_win_get_content", "MAIN")),
        ("lv_win", 66) => Some(("lv_win_get_content", "SCROLLBAR")),
        ("lv_tabview", 64) => Some(("lv_tabview_get_content", "MAIN")),
        ("lv_tabview", 65) => Some(("lv_tabview_get_tab_bar", "MAIN")),
        ("lv_dropdown", 64) => Some(("lv_dropdown_get_list", "MAIN")),
        ("lv_dropdown", 65) => Some(("lv_dropdown_get_list", "SCROLLBAR")),
        ("lv_dropdown", 66) => Some(("lv_dropdown_get_list", "SELECTED")),
        ("lv_calendar", 3) => Some(("lv_calendar_get_btnmatrix", "ITEMS")),
        _ => part(class, id).map(|name| ("", name)),
    }
}
#[derive(Default)]
struct PageStyles {
    declarations: String,
    initialization: String,
}

fn styles(
    w: &Value,
    obj: &str,
    notes: &mut BTreeSet<String>,
    c: &mut String,
    page_content: Option<&str>,
    mut shared: Option<&mut PageStyles>,
    images: &assets::Images,
) -> Result<()> {
    let uiflow = shared.is_some();
    let class = field(w, "class")?;
    for (index, style) in array(w, "styles")?.iter().enumerate() {
        let part_id = number(style, "part")?;
        let state = usize::try_from(number(style, "state")?)?;
        let state = [
            "DEFAULT", "CHECKED", "FOCUSED", "EDITED", "HOVERED", "PRESSED", "DISABLED",
        ]
        .get(state)
        .context("invalid style state")?;
        let symbol = format!("{obj}_p{part_id}_{}_{}", state.to_ascii_lowercase(), index);
        let mut initialized = false;
        for (group, props) in style.as_object().context("invalid style")? {
            if matches!(group.as_str(), "part" | "state") {
                continue;
            }
            for (key, v) in props.as_object().context("invalid style properties")? {
                if group == "Background" && key == "preview_blur" {
                    continue;
                }
                let Some((getter, part)) = style_target(class, part_id)
                    .filter(|_| class != "lv_page" || part_id != 64 || page_content.is_some())
                else {
                    notes.insert(format!(
                        "Skipped LVGL 7 style part {part_id} on {} ({key})",
                        field(w, "name")?
                    ));
                    continue;
                };
                let target;
                let obj = if class == "lv_page"
                    && part_id == 64
                    && let Some(content) = page_content
                {
                    content
                } else if !getter.is_empty() {
                    target = format!("{getter}({obj})");
                    &target
                } else {
                    obj
                };
                let selector = format!("LV_PART_{part} | LV_STATE_{state}");
                let setter = match key.as_str() {
                    "pattern_image" => "bg_image_src",
                    "pattern_repeat" => "bg_image_tiled",
                    "pattern_opa" => "bg_image_opa",
                    "pattern_recolor" => "bg_image_recolor",
                    "pattern_recolor_opa" => "bg_image_recolor_opa",
                    "value_font" if uiflow => "text_font",
                    "value_color" if uiflow => "text_color",
                    "line_width" if uiflow && class == "lv_spinner" => "arc_width",
                    "line_color" if uiflow && class == "lv_spinner" => "arc_color",
                    "opa_scale" => "opa",
                    "shadow_ofs_x" => "shadow_offset_x",
                    "shadow_ofs_y" => "shadow_offset_y",
                    "transform_angle" => "transform_rotation",
                    "transform_zoom" => "transform_scale",
                    s => s,
                };
                let val = match setter {
                    "bg_image_src" => {
                        let name = v.as_str().context("invalid pattern image")?;
                        if name.is_empty() {
                            "NULL".into()
                        } else {
                            ensure!(images.contains_key(name), "unknown pattern image {name:?}");
                            images.image_ref(name, true)?
                        }
                    }
                    "bg_image_opa" | "bg_image_recolor_opa" => number(props, key)?.to_string(),
                    "bg_image_tiled" => v
                        .as_bool()
                        .or_else(|| v.as_i64().map(|n| n != 0))
                        .context("invalid pattern repeat")?
                        .to_string(),
                    "bg_image_recolor" | "bg_color" | "bg_grad_color" | "border_color"
                    | "outline_color" | "shadow_color" | "text_color" | "line_color"
                    | "image_recolor" | "arc_color" => rgb(v)?,
                    "pad_inner" | "radius" | "opa" | "bg_opa" | "bg_grad_dir" | "bg_main_stop"
                    | "bg_grad_stop" | "border_width" | "border_side" | "border_opa"
                    | "outline_width" | "outline_pad" | "outline_opa" | "shadow_width"
                    | "shadow_offset_x" | "shadow_offset_y" | "shadow_spread" | "shadow_opa"
                    | "text_letter_space" | "text_line_space" | "text_decor" | "text_opa"
                    | "line_width" | "line_opa" | "line_dash_width" | "line_dash_gap"
                    | "image_opa" | "image_recolor_opa" | "pad_left" | "pad_right" | "pad_top"
                    | "pad_bottom" | "margin_left" | "margin_right" | "margin_top"
                    | "margin_bottom" | "transform_width" | "transform_height"
                    | "transform_scale" | "transform_rotation" | "arc_width" | "arc_opa"
                    | "anim_duration" | "length" => {
                        v.as_i64().context("invalid numeric style")?.to_string()
                    }
                    "clip_corner" | "line_rounded" | "arc_rounded" | "border_post" => v
                        .as_bool()
                        .or_else(|| v.as_i64().map(|i| i != 0))
                        .context("invalid style flag")?
                        .to_string(),
                    "text_font" if uiflow => {
                        images.font_ref(v.as_str().context("invalid font")?, "NULL")?
                    }
                    "text_font" => {
                        writeln!(
                            c,
                            "    {{\n        const lv_font_t *font = builder_font({}, hooks);\n        if (font) lv_obj_set_style_text_font({obj}, font, {selector});\n    }}",
                            literal(v.as_str().context("invalid font")?)?
                        )?;
                        continue;
                    }
                    _ => {
                        notes.insert(format!(
                            "Skipped LVGL 7 style {}.{group}.{key}",
                            field(w, "name")?
                        ));
                        continue;
                    }
                };
                let properties = match setter {
                    "pad_inner" => &["pad_row", "pad_column"][..],
                    "transform_scale" => &["transform_scale_x", "transform_scale_y"][..],
                    _ => std::slice::from_ref(&setter),
                };
                for &property in properties {
                    if let Some(page) = shared.as_deref_mut() {
                        if !initialized {
                            writeln!(page.declarations, "static lv_style_t {symbol};")?;
                            writeln!(page.initialization, "\n    lv_style_init(&{symbol});")?;
                            writeln!(c, "    lv_obj_add_style({obj}, &{symbol}, {selector});")?;
                            initialized = true;
                        }
                        writeln!(
                            page.initialization,
                            "    lv_style_set_{property}(&{symbol}, {val});"
                        )?;
                        // Geometry, constructors or widget properties can set local values first.
                        writeln!(
                            c,
                            "    lv_obj_remove_local_style_prop({obj}, LV_STYLE_{}, {selector});",
                            property.to_ascii_uppercase()
                        )?;
                        if !images.native_page && property == "text_font" {
                            writeln!(
                                c,
                                "    if (hooks && hooks->font) lv_obj_set_style_text_font({obj}, builder_font({}, hooks), {selector});",
                                literal(v.as_str().context("invalid font")?)?
                            )?;
                        }
                    } else {
                        writeln!(
                            c,
                            "    lv_obj_set_style_{property}({obj}, {val}, {selector});"
                        )?;
                    }
                }
            }
        }
    }
    Ok(())
}

struct Factory<'a> {
    images: &'a assets::Images,
    notes: &'a mut BTreeSet<String>,
    name: &'a str,
    count: usize,
    has_canvas: bool,
    has_drag: bool,
    uiflow: bool,
    body: String,
    bindings: String,
    native_bindings: String,
    page_styles: PageStyles,
    areas: std::collections::BTreeMap<String, String>,
    keyboards: Vec<(String, String)>,
}
impl Factory<'_> {
    fn bind(&mut self, w: &Value, obj: &str, name: Option<&str>) -> Result<()> {
        if self.uiflow {
            let code = &mut self.native_bindings;
            if let Some(cb) = firmware::event_callback(w) {
                writeln!(
                    code,
                    "        lv_obj_add_event_cb({obj}, {cb}, LV_EVENT_ALL, NULL);"
                )?;
            }
            if let Some(name) = name {
                let handle = firmware::handle(&uiflow::screen_symbol(self.name), name);
                writeln!(code, "        {handle} = {obj};")?;
                if w["class"] == "lv_label" {
                    writeln!(code, "        lv_plugin_label_allocate_ext_attr({obj});")?;
                    if let Some(id) = w["string id"].as_str().filter(|s| {
                        !s.is_empty()
                            && *s != "None"
                            && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    }) {
                        let id = id.to_ascii_uppercase();
                        writeln!(
                            code,
                            "#ifdef LV_PLUGIN_STRING_ID_{id}\n        lv_plugin_label_set_text({obj}, LV_PLUGIN_STRING_ID_{id});\n#endif"
                        )?;
                    }
                    if let Some(n) = w["font type"]
                        .as_str()
                        .and_then(|s| s.strip_prefix("Font_Type"))
                    {
                        let n: u16 = n.parse()?;
                        writeln!(
                            code,
                            "        lv_plugin_label_set_font_type({obj}, (LV_PLUGIN_LANGUAGE_FONT_TYPE){n});"
                        )?;
                    }
                }
            }
        }
        if self.images.native_page {
            return Ok(());
        }
        if let Some(cb) = w["event callback"].as_str().filter(|s| !s.is_empty()) {
            writeln!(
                self.bindings,
                "    if (hooks && hooks->event) {{\n        lv_event_cb_t cb = hooks->event({});\n        if (cb) lv_obj_add_event_cb({obj}, cb, LV_EVENT_ALL, NULL);\n    }}",
                literal(cb)?
            )?;
        }
        writeln!(
            self.bindings,
            "    if (hooks && hooks->created) hooks->created({}, {}, {obj});",
            literal(self.name)?,
            name.map(literal)
                .transpose()?
                .unwrap_or_else(|| "NULL".into())
        )?;
        Ok(())
    }
    fn widget(&mut self, w: &Value, parent: &str, existing: Option<&str>) -> Result<()> {
        let class = field(w, "class")?;
        let name = field(w, "name")?;
        self.count += 1;
        self.has_canvas |= class == "lv_canvas"
            || (class == "lv_lottie"
                && w["animation json"].as_str().is_some_and(|s| !s.is_empty()));
        let obj = if self.uiflow {
            self.body.push('\n');
            format!("widget_{}_{}", self.count, name.to_ascii_lowercase())
        } else {
            format!("w{}", self.count)
        };
        let mut ctor = crate::widget_catalog::lvgl96_constructor(class)
            .with_context(|| format!("{name}: unsupported LVGL 9.6 widget {class}"))?;
        if class == "lv_img" && w["source"].as_str().and_then(|s| self.images.get(s)) == Some(&true)
        {
            ctor = "lv_gif";
        }
        let c = &mut self.body;
        let constructor = match (self.images.native_page, class) {
            (true, "lv_page") => "UIFlow_CreatePage".into(),
            (true, "lv_cont") => "UIFlow_CreateContainer".into(),
            _ => format!("{ctor}_create"),
        };
        if let Some(page) = existing {
            writeln!(c, "    lv_obj_t *{obj} = {page};")?;
        } else {
            writeln!(
                c,
                "    lv_obj_t *{obj} = {constructor}({parent});\n    if (!{obj}) goto failed;"
            )?;
            let g = &w["geometry"];
            writeln!(
                c,
                "    lv_obj_set_pos({obj}, {}, {});\n    lv_obj_set_size({obj}, {}, {});",
                number(g, "x")?,
                number(g, "y")?,
                number(g, "width")?,
                number(g, "height")?
            )?;
        }
        if self.uiflow && !self.images.native_page && matches!(class, "lv_cont" | "lv_page") {
            writeln!(
                c,
                "    lv_obj_set_style_pad_all({obj}, 0, LV_PART_MAIN);\n    lv_obj_set_style_border_width({obj}, 0, LV_PART_MAIN);"
            )?;
        }
        let content = if self.uiflow && class == "lv_page" {
            let content = format!("{obj}_content");
            if self.images.native_page {
                writeln!(
                    c,
                    "    lv_obj_t *{content} = UIFlow_PageContent({obj});\n    if (!{content}) goto failed;"
                )?;
            } else {
                writeln!(
                    c,
                    "    lv_obj_t *{content} = lv_obj_create({obj});\n    if (!{content}) goto failed;\n    lv_obj_remove_style_all({content});\n    lv_obj_set_size({content}, LV_SIZE_CONTENT, LV_SIZE_CONTENT);\n    lv_obj_set_style_min_width({content}, lv_pct(100), LV_PART_MAIN);\n    lv_obj_set_style_min_height({content}, lv_pct(100), LV_PART_MAIN);\n    lv_obj_set_clickable({content}, false);"
                )?;
            }
            Some(content)
        } else {
            None
        };
        for (key, setter) in [
            ("hidden", "hidden"),
            ("click", "clickable"),
            ("checkable", "checkable"),
        ] {
            if let Some(value) = w.get(key) {
                let enabled = value.as_bool().context("invalid widget flag")?;
                writeln!(c, "    lv_obj_set_{setter}({obj}, {enabled});")?;
            }
        }
        if self.uiflow
            && !matches!(class, "lv_roller" | "lv_page")
            && let Some(drag) = w["drag"].as_bool()
        {
            writeln!(c, "    lv_obj_set_scrollable({obj}, {drag});")?;
        } else if !self.uiflow && w["drag"] == true {
            self.has_drag = true;
            writeln!(
                c,
                "    lv_obj_add_event_cb({obj}, builder_drag, LV_EVENT_PRESSING, NULL);"
            )?;
        }
        if class == "lv_textarea" {
            ensure!(
                self.areas.insert(name.into(), obj.clone()).is_none(),
                "duplicate text area {name}"
            );
        }
        if class == "lv_kb"
            && let Some(target) = w["assign text area"]
                .as_str()
                .filter(|s| !s.is_empty() && *s != "None")
        {
            self.keyboards.push((obj.clone(), target.into()));
        }
        props(w, &obj, ctor, self.images, self.notes, c)?;
        styles(
            w,
            &obj,
            self.notes,
            c,
            content.as_deref(),
            self.uiflow.then_some(&mut self.page_styles),
            self.images,
        )?;
        if self.images.native_page && class == "lv_roller" && w.get("visible rows").is_some() {
            writeln!(
                c,
                "    UIFlow_SetRollerRows({obj}, {});",
                number(w, "visible rows")?
            )?;
        }
        if existing.is_none() && w["fit image size"] == true {
            let g = &w["geometry"];
            writeln!(
                c,
                "    lv_obj_set_size({obj}, {}, {});",
                number(g, "width")?,
                number(g, "height")?
            )?;
        }
        if !self.images.native_page {
            bind_language_font(w, &obj, c)?;
        }
        self.bind(w, &obj, Some(name))?;
        self.children(w, content.as_deref().unwrap_or(&obj))?;
        Ok(())
    }
}

pub(super) fn screen(
    w: &Value,
    i: usize,
    images: &assets::Images,
    notes: &mut BTreeSet<String>,
    uiflow: bool,
) -> Result<(String, usize)> {
    let mut f = Factory {
        images,
        notes,
        name: field(w, "name")?,
        count: 0,
        has_canvas: false,
        has_drag: false,
        uiflow,
        body: if images.native_page {
            format!(
                "lv_obj_t *{}_create(void)\n{{\n    if (lv_plugin_prepare_resource(&lv_plugin_UIFlowLVGL_res) != LV_PLUG_SUCCESS) return NULL;\n    init_styles();\n    lv_obj_t *root = lv_plugin_scr_create();\n    if (!root) return NULL;\n    lv_obj_set_style_text_font(root, &sportcam_builtin_font, LV_PART_MAIN);\n",
                field(w, "name")?
            )
        } else if uiflow {
            String::from(
                "static lv_obj_t *create_widgets(lv_obj_t *root, const char *language, const builder_hooks_t *hooks, bool bind_plugin)\n{\n    (void)language;\n    if (!root) return NULL;\n    lv_obj_set_style_text_font(root, builder_font(\"montserrat 16 4bpp\", hooks), LV_PART_MAIN);\n",
            )
        } else {
            format!(
                "lv_obj_t *builder_screen_{i}(const char *language, const builder_hooks_t *hooks)\n{{\n    (void)language;\n    lv_obj_t *root = hooks && hooks->screen ? hooks->screen() : lv_obj_create(NULL);\n    if (!root) return NULL;\n    lv_obj_set_style_text_font(root, builder_font(\"montserrat 16 4bpp\", hooks), LV_PART_MAIN);\n"
            )
        },
        bindings: String::new(),
        native_bindings: String::new(),
        page_styles: PageStyles::default(),
        areas: Default::default(),
        keyboards: Vec::new(),
    };
    if let Some(color) = w.get("screen color") {
        writeln!(
            f.body,
            "    lv_obj_set_style_bg_color(root, {}, LV_PART_MAIN);",
            rgb(color)?
        )?;
    }
    if uiflow
        && w["screen color"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case("0x551f57"))
    {
        f.body
            .push_str("    lv_obj_set_style_bg_opa(root, LV_OPA_TRANSP, LV_PART_MAIN);\n");
    }
    f.bind(w, "root", None)?;
    for widget in array(w, "widgets")? {
        f.widget(widget, "root", None)?;
    }
    for (kb, target) in f.keyboards {
        writeln!(
            f.body,
            "    lv_keyboard_set_textarea({kb}, {});",
            f.areas
                .get(&target)
                .with_context(|| format!("unknown keyboard target {target}"))?
        )?;
    }
    if images.native_page {
        f.body.push_str(&f.native_bindings);
    } else if uiflow {
        f.body.push_str("    if (bind_plugin) {\n");
        f.body.push_str(&f.native_bindings);
        f.body.push_str("    } else {\n");
        for line in f.bindings.lines() {
            writeln!(f.body, "    {line}")?;
        }
        f.body.push_str("    }\n");
    } else {
        f.body.push_str(&f.bindings);
    }
    f.body.push_str("    return root;\n");
    if f.count > 0 {
        f.body
            .push_str("failed:\n    lv_obj_delete(root);\n    return NULL;\n");
    }
    f.body.push_str("}\n");
    let mut source = if images.native_page {
        String::new()
    } else {
        String::from("#include \"builder_ui.h\"\n\n")
    };
    if f.has_drag {
        source.push_str("static void builder_drag(lv_event_t *event) {\n    lv_indev_t *indev = lv_indev_active();\n    if (!indev) return;\n    lv_obj_t *obj = lv_event_get_current_target_obj(event);\n    lv_point_t delta;\n    lv_indev_get_vect(indev, &delta);\n    lv_obj_set_pos(obj, lv_obj_get_x(obj) + delta.x, lv_obj_get_y(obj) + delta.y);\n}\n");
    }
    if f.has_canvas {
        source.push_str("static void builder_free_canvas(lv_event_t *e)\n{\n    lv_draw_buf_destroy(lv_event_get_user_data(e));\n}\n");
    }
    if uiflow {
        source.push_str(&f.page_styles.declarations);
        writeln!(
            source,
            "\nstatic void init_styles(void)\n{{\n    static bool initialized;\n    if (initialized) return;\n    initialized = true;\n{}}}\n",
            f.page_styles.initialization
        )?;
    }
    source.push_str(&f.body);
    if uiflow && !images.native_page {
        writeln!(
            source,
            "\nlv_obj_t *builder_screen_{i}(const char *language, const builder_hooks_t *hooks)\n{{\n    init_styles();\n    lv_obj_t *root = hooks && hooks->screen ? hooks->screen() : lv_obj_create(NULL);\n    return create_widgets(root, language, hooks, false);\n}}"
        )?;
    }
    Ok((source, f.count))
}

fn bind_language_font(w: &Value, obj: &str, c: &mut String) -> Result<()> {
    if let Some(index) = w["font type"]
        .as_str()
        .filter(|s| !s.is_empty() && *s != "None")
    {
        let index = index
            .strip_prefix("Font_Type")
            .context("invalid font type")?
            .parse::<u16>()?;
        writeln!(
            c,
            "    {{\n        const lv_font_t *font = builder_font(builder_language_font(language, {}, {index}), hooks);\n        if (font) lv_obj_set_style_text_font({obj}, font, LV_PART_MAIN);\n    }}",
            literal(w["string id"].as_str().unwrap_or(""))?
        )?;
    }
    Ok(())
}

fn props(
    w: &Value,
    obj: &str,
    ctor: &str,
    images: &assets::Images,
    notes: &mut BTreeSet<String>,
    c: &mut String,
) -> Result<()> {
    use extra_widgets::{fields, range, scalar, token, validate_selection};
    let class = field(w, "class")?;
    let mut used = vec![
        "name",
        "widget",
        "class",
        "geometry",
        "children",
        "styles",
        "click",
        "hidden",
        "locked",
        "event callback",
        "checkable",
        "font type",
        "style",
    ];
    used.push("drag");
    used.push("fit image size");
    if let Some(layout) = w["layout"].as_str() {
        let (flow, main, cross) = match layout {
            "Off" => ("", "START", "START"),
            "Center" => ("COLUMN", "CENTER", "CENTER"),
            "Column Left" => ("COLUMN", "START", "START"),
            "Column Mid" => ("COLUMN", "START", "CENTER"),
            "Column Right" => ("COLUMN", "START", "END"),
            "Row Top" => ("ROW", "START", "START"),
            "Row Mid" => ("ROW", "START", "CENTER"),
            "Row Bottom" => ("ROW", "START", "END"),
            "Pretty Top" => ("ROW_WRAP", "SPACE_EVENLY", "START"),
            "Pretty Mid" => ("ROW_WRAP", "SPACE_EVENLY", "CENTER"),
            "Pretty Bottom" => ("ROW_WRAP", "SPACE_EVENLY", "END"),
            "Grid" => ("ROW_WRAP", "START", "START"),
            _ => bail!("unsupported layout {layout:?}"),
        };
        if !flow.is_empty() {
            writeln!(
                c,
                "    lv_obj_set_flex_flow({obj}, LV_FLEX_FLOW_{flow});\n    lv_obj_set_flex_align({obj}, LV_FLEX_ALIGN_{main}, LV_FLEX_ALIGN_{cross}, LV_FLEX_ALIGN_START);"
            )?;
        }
        if images.native_page && class == "lv_btn" && layout == "Off" {
            writeln!(c, "    lv_obj_set_layout({obj}, LV_LAYOUT_NONE);")?;
        }
        used.push("layout");
    }
    if let Some(fit) = w["fit"].as_str() {
        match fit {
            "Tight" => writeln!(
                c,
                "    lv_obj_set_size({obj}, LV_SIZE_CONTENT, LV_SIZE_CONTENT);"
            )?,
            "Parent" => writeln!(c, "    lv_obj_set_size({obj}, LV_PCT(100), LV_PCT(100));")?,
            "None" => {}
            _ => {
                notes.insert(format!("Skipped fit {fit:?} on {}", field(w, "name")?));
            }
        }
        used.push("fit");
    }
    // A project's scalar property names differ from the LVGL function names.
    if class == "lv_table" {
        for key in ["row count", "column count"] {
            if let Some(count) = w.get(key) {
                ensure!(
                    count.as_u64().is_some_and(|n| n <= u16::MAX.into()),
                    "Invalid table {key}"
                );
            }
        }
    }
    let setters: &[(&str, &str)] = match class {
        "lv_label" => &[("recolor", "lv_label_set_recolor")],
        "lv_textarea" => &[
            ("one line mode", "lv_textarea_set_one_line"),
            ("password mode", "lv_textarea_set_password_mode"),
            ("cursor click", "lv_textarea_set_cursor_click_pos"),
            ("password show ms", "lv_textarea_set_password_show_time"),
            ("max length", "lv_textarea_set_max_length"),
        ],
        "lv_table" => &[
            ("column count", "lv_table_set_column_count"),
            ("row count", "lv_table_set_row_count"),
        ],
        "lv_arc" => &[("rotation", "lv_arc_set_rotation")],
        "lv_btnmatrix" => &[("one check", "lv_buttonmatrix_set_one_checked")],
        "lv_line" => &[("inverty", "lv_line_set_y_invert")],
        "lv_kb" => &[("popovers", "lv_keyboard_set_popovers")],
        "lv_spinner" => &[
            ("arc length", "lv_spinner_set_arc_sweep"),
            ("spin time(ms)", "lv_spinner_set_anim_duration"),
        ],
        "lv_led" => &[("brightness", "lv_led_set_brightness")],
        _ => &[],
    };
    scalar(c, obj, w, setters)?;
    used.extend(setters.iter().map(|(key, _)| *key));
    for key in ["align", "text align"] {
        if let Some(align) = w[key].as_str() {
            let align = token(align, "LV_TEXT_ALIGN_", "LEFT|RIGHT|CENTER|AUTO")?;
            writeln!(
                c,
                "    lv_obj_set_style_text_align({obj}, {align}, LV_PART_MAIN);"
            )?;
            used.push(key);
        }
    }
    if let Some(mode) = w["scrollbars"].as_str() {
        let mode = match mode {
            "Drag" => "ACTIVE",
            "On" => "ON",
            "Off" | "Hide" => "OFF",
            "Auto" | "Unhide" => "AUTO",
            s => bail!("invalid scrollbar mode {s}"),
        };
        writeln!(
            c,
            "    lv_obj_set_scrollbar_mode({obj}, LV_SCROLLBAR_MODE_{mode});"
        )?;
        used.push("scrollbars");
    }
    if let Some(chain) = w["scroll propagation"].as_bool() {
        writeln!(c, "    lv_obj_set_scroll_chain({obj}, {chain});")?;
        used.push("scroll propagation");
    }
    let content = match class {
        "lv_label" => Some(("text", "lv_label_set_text")),
        "lv_textarea" => Some(("text", "lv_textarea_set_text")),
        "lv_checkbox" => Some(("text", "lv_checkbox_set_text")),
        "lv_msgbox" => Some(("content", "lv_msgbox_add_text")),
        _ => None,
    };
    if let Some((key, setter)) = content {
        if let Some(s) = widgets::display_text(w, key, images)? {
            writeln!(c, "    {setter}({obj}, {s});")?;
        }
        used.extend([key, "string id"]);
    }
    match class {
        "lv_label" => {
            if let Some(mode) = w["long mode"].as_str() {
                let mode = match mode {
                    "Break" | "Expand" => "WRAP",
                    "Roll" => "SCROLL",
                    "Roll Circularly" => "SCROLL_CIRCULAR",
                    "Dot" => "DOTS",
                    "Crop" => "CLIP",
                    s => bail!("invalid label long mode {s}"),
                };
                writeln!(
                    c,
                    "    lv_label_set_long_mode({obj}, LV_LABEL_LONG_MODE_{mode});"
                )?;
                if w["long mode"] == "Expand" {
                    writeln!(
                        c,
                        "    lv_obj_set_size({obj}, LV_SIZE_CONTENT, LV_SIZE_CONTENT);"
                    )?;
                }
            }
            used.push("long mode");
        }
        "lv_img" => {
            if let Some(src) = w["source"]
                .as_str()
                .filter(|s| !s.is_empty() && *s != "default")
            {
                ensure!(images.contains_key(src), "unknown image {src}");
                writeln!(
                    c,
                    "    {ctor}_set_src({obj}, {});",
                    images.image_ref(src, false)?
                )?;
                if w["auto size"] == true {
                    writeln!(
                        c,
                        "    lv_obj_set_size({obj}, LV_SIZE_CONTENT, LV_SIZE_CONTENT);"
                    )?;
                }
            }
            if let Some(off) = w.get("offset") {
                for (axis, key) in [("x", "X"), ("y", "Y")] {
                    writeln!(
                        c,
                        "    lv_image_set_offset_{axis}({obj}, {});",
                        number(off, key)?
                    )?;
                }
            }
            used.extend(["source", "offset", "auto size"]);
        }
        "lv_imgbtn" | "lv_btn" => {
            if class == "lv_imgbtn" {
                if let Some(ms) = w.get("press transition ms") {
                    let ms = u32::try_from(ms.as_i64().context("Invalid transition duration")?)?;

                    writeln!(
                        c,
                        "    static const lv_style_prop_t {obj}_props[] = {{LV_STYLE_TRANSFORM_WIDTH, LV_STYLE_IMAGE_RECOLOR_OPA, 0}};\n    static lv_style_transition_dsc_t {obj}_tr;\n    lv_style_transition_dsc_init(&{obj}_tr, {obj}_props, lv_anim_path_linear, {ms}, 0, NULL);\n    lv_obj_set_style_transition({obj}, &{obj}_tr, LV_STATE_DEFAULT);\n    lv_obj_set_style_image_recolor_opa({obj}, LV_OPA_30, LV_STATE_PRESSED);\n    lv_obj_set_style_image_recolor({obj}, lv_color_black(), LV_STATE_PRESSED);"
                    )?;
                }
                if w.get("pressed width growth").is_some() {
                    writeln!(
                        c,
                        "    lv_obj_set_style_transform_width({obj}, {}, LV_STATE_PRESSED);",
                        number(w, "pressed width growth")?
                    )?;
                }
                used.extend(["press transition ms", "pressed width growth"]);
            }
            for (key, suffix) in [
                ("source released", "RELEASED"),
                ("source pressed", "PRESSED"),
                ("source disabled", "DISABLED"),
                ("source checked pressed", "CHECKED_PRESSED"),
                ("source checked released", "CHECKED_RELEASED"),
                ("source checked disabled", "CHECKED_DISABLED"),
            ] {
                if class == "lv_imgbtn"
                    && let Some(src) = w[key].as_str().filter(|s| !s.is_empty() && *s != "default")
                {
                    ensure!(images.contains_key(src), "unknown button image {src}");
                    writeln!(
                        c,
                        "    lv_imagebutton_set_src({obj}, LV_IMAGEBUTTON_STATE_{suffix}, NULL, {}, NULL);",
                        images.image_ref(src, true)?
                    )?;
                }
                used.push(key);
            }
            if class == "lv_imgbtn" {
                for (key, side) in [("released left", "left"), ("released right", "right")] {
                    if let Some(name) = w[key].as_str().filter(|s| !s.is_empty() && *s != "default")
                    {
                        ensure!(
                            images.contains_key(name),
                            "Unknown image button resource {name}"
                        );
                        writeln!(
                            c,
                            "    lv_imagebutton_set_src_{side}({obj}, LV_IMAGEBUTTON_STATE_RELEASED, {});",
                            images.image_ref(name, true)?
                        )?;
                    }
                    used.push(key);
                }
            }
            if let Some(state) = w["state"].as_str() {
                for word in state.split_whitespace() {
                    let flag = match word.to_ascii_lowercase().as_str() {
                        "released" => continue,
                        "checked" => "CHECKED",
                        "pressed" => "PRESSED",
                        "disabled" => "DISABLED",
                        _ => bail!("invalid button state {state}"),
                    };
                    writeln!(c, "    lv_obj_add_state({obj}, LV_STATE_{flag});")?;
                }
            }
            used.push("state");
        }
        "lv_slider" | "lv_bar" => {
            if let Some(value) = w["orientation"].as_str() {
                let mode = token(
                    value,
                    if class == "lv_bar" {
                        "LV_BAR_ORIENTATION_"
                    } else {
                        "LV_SLIDER_ORIENTATION_"
                    },
                    "AUTO|HORIZONTAL|VERTICAL",
                )?;
                writeln!(c, "    {ctor}_set_orientation({obj}, {mode});")?;
            }
            used.extend(["orientation", "start value"]);
            range(c, obj, w, "range", &format!("{ctor}_set_range"))?;
            if let Some(mode) = w["type"].as_str() {
                let mode = token(
                    if mode == "Custom" { "Range" } else { mode },
                    if class == "lv_bar" {
                        "LV_BAR_MODE_"
                    } else {
                        "LV_SLIDER_MODE_"
                    },
                    "NORMAL|SYMMETRICAL|RANGE",
                )?;
                writeln!(c, "    {ctor}_set_mode({obj}, {mode});")?;
            }
            if let Some(n) = w["animation time"].as_u64() {
                writeln!(
                    c,
                    "    lv_obj_set_style_anim_duration({obj}, {n}, LV_PART_MAIN);"
                )?;
            }
            if w.get("value").is_some() {
                writeln!(
                    c,
                    "    {ctor}_set_value({obj}, {}, LV_ANIM_{});",
                    number(w, "value")?,
                    if w["animation state"] == "On" {
                        "ON"
                    } else {
                        "OFF"
                    }
                )?;
            }
            if w.get("start value").is_some()
                && matches!(w["type"].as_str(), Some("Custom" | "Range"))
            {
                writeln!(
                    c,
                    "    {ctor}_set_start_value({obj}, {}, LV_ANIM_OFF);",
                    number(w, "start value")?
                )?;
            }
            used.extend([
                "range",
                "type",
                "animation time",
                "animation state",
                "value",
            ]);
        }
        "lv_checkbox" | "lv_switch" => {
            for (key, flag) in [
                ("state", "CHECKED"),
                ("checked", "CHECKED"),
                ("disabled", "DISABLED"),
            ] {
                if let Some(v) = w[key].as_bool() {
                    writeln!(
                        c,
                        "    lv_obj_{}_state({obj}, LV_STATE_{flag});",
                        if v { "add" } else { "remove" }
                    )?;
                }
                used.push(key);
            }
        }
        "lv_dropdown" | "lv_roller" => {
            validate_selection(w)?;
            let roller = class == "lv_roller";
            if let Some(s) = w["options"].as_str() {
                writeln!(
                    c,
                    "    {ctor}_set_options({obj}, {}{});",
                    literal(s)?,
                    if roller {
                        if w["infinite"] == true {
                            ", LV_ROLLER_MODE_INFINITE"
                        } else {
                            ", LV_ROLLER_MODE_NORMAL"
                        }
                    } else {
                        ""
                    }
                )?;
            }
            if w.get("selected").is_some() {
                writeln!(
                    c,
                    "    {ctor}_set_selected({obj}, {}{});",
                    number(w, "selected")?,
                    if roller { ", LV_ANIM_OFF" } else { "" }
                )?;
            }
            if !roller && let Some(label) = w["button label"].as_str().filter(|s| !s.is_empty()) {
                writeln!(c, "    lv_dropdown_set_text({obj}, {});", literal(label)?)?;
            }
            used.extend(["infinite", "button label"]);
            if roller {
                if let Some(ms) = w["animation time"].as_u64() {
                    writeln!(
                        c,
                        "    lv_obj_set_style_anim_duration({obj}, {ms}, LV_PART_MAIN);"
                    )?;
                }
                used.push("animation time");
                if !images.native_page {
                    scalar(
                        c,
                        obj,
                        w,
                        &[("visible rows", "lv_roller_set_visible_row_count")],
                    )?;
                }
            } else {
                if let Some(symbol) = w["arrow"].as_str() {
                    let symbol = if symbol == "None" {
                        "NULL".to_string()
                    } else {
                        token(symbol, "LV_SYMBOL_", "UP|DOWN|LEFT|RIGHT")?
                    };
                    writeln!(c, "    lv_dropdown_set_symbol({obj}, {symbol});")?;
                }
                if let Some(h) = w["max height"].as_u64() {
                    writeln!(
                        c,
                        "    lv_obj_set_style_max_height(lv_dropdown_get_list({obj}), {h}, LV_PART_MAIN);"
                    )?;
                }
                used.extend(["arrow", "max height"]);
                if let Some(dir) = w["dir"].as_str() {
                    writeln!(
                        c,
                        "    lv_dropdown_set_dir({obj}, {});",
                        token(dir, "LV_DIR_", "TOP|BOTTOM|LEFT|RIGHT").or_else(|_| match dir {
                            "Down" => Ok("LV_DIR_BOTTOM".into()),
                            "Up" => Ok("LV_DIR_TOP".into()),
                            _ => bail!("invalid dropdown direction"),
                        })?
                    )?;
                }
                if w["open"] == true {
                    writeln!(c, "    lv_dropdown_open({obj});")?;
                }
            }
            used.extend(["options", "selected", "visible rows", "dir", "open"]);
        }
        "lv_table" => {
            for cell in array(w, "cells")? {
                let (row, col) = (number(cell, "row")?, number(cell, "column")?);
                ensure!(
                    (0..number(w, "row count")?).contains(&row)
                        && (0..number(w, "column count")?).contains(&col),
                    "Table cell outside the configured dimensions"
                );
                writeln!(
                    c,
                    "    lv_table_set_cell_value({obj}, {row}, {col}, {});",
                    literal(field(cell, "text")?)?
                )?;
            }
            used.push("cells");
            if let Some(n) = w["column count"].as_u64().filter(|n| *n > 0) {
                let width = u32::try_from(number(&w["geometry"], "width")?)?;
                writeln!(
                    c,
                    "    for (unsigned col=0; col<{n}; ++col) lv_table_set_column_width({obj}, col, {width}/{n} + (col < {width}%{n}));"
                )?;
            }
        }
        "lv_textarea" => {
            if let Some(chars) = w["accepted characters"].as_str().filter(|s| !s.is_empty()) {
                writeln!(
                    c,
                    "    lv_textarea_set_accepted_chars({obj}, {});",
                    literal(chars)?
                )?;
            }
            if let Some(ms) = w["cursor blink time"].as_u64() {
                writeln!(
                    c,
                    "    lv_obj_set_style_anim_duration({obj}, {ms}, LV_PART_CURSOR);"
                )?;
            }
            used.extend(["accepted characters", "cursor blink time"]);
            if let Some(s) = w["placeholder"].as_str() {
                writeln!(
                    c,
                    "    lv_textarea_set_placeholder_text({obj}, {});",
                    literal(s)?
                )?;
            }
            scalar(
                c,
                obj,
                w,
                &[("cursor position", "lv_textarea_set_cursor_pos")],
            )?;
            used.extend(["placeholder", "cursor position"]);
        }
        "lv_kb" => {
            if let Some(mode) = w["mode"].as_str() {
                writeln!(
                    c,
                    "    lv_keyboard_set_mode({obj}, {});",
                    token(
                        if mode == "Num" { "Number" } else { mode },
                        "LV_KEYBOARD_MODE_",
                        "TEXT_LOWER|TEXT_UPPER|SPECIAL|NUMBER"
                    )?
                )?;
            }
            used.extend(["mode", "assign text area"]);
        }
        "lv_spinbox" => {
            range(c, obj, w, "range", "lv_spinbox_set_range")?;
            if w.get("digits").is_some() {
                let digits = number(w, "digits")?;
                let sep = number(w, "separator position")?;
                ensure!(
                    (1..=10).contains(&digits) && (0..=digits).contains(&sep),
                    "invalid spinbox digit format"
                );
                writeln!(
                    c,
                    "    lv_spinbox_set_digit_format({obj}, {digits}, {sep});"
                )?;
            }
            scalar(
                c,
                obj,
                w,
                &[
                    ("rollover", "lv_spinbox_set_rollover"),
                    ("step", "lv_spinbox_set_step"),
                    ("value", "lv_spinbox_set_value"),
                ],
            )?;
            used.extend([
                "range",
                "digits",
                "separator position",
                "rollover",
                "step",
                "value",
            ]);
        }
        "lv_arc" => {
            for (key, setter) in [
                ("set angle", "lv_arc_set_angles"),
                ("set bg angle", "lv_arc_set_bg_angles"),
            ] {
                for v in array(w, key)? {
                    let a = fields(v, 2)?;
                    writeln!(
                        c,
                        "    {setter}({obj}, {}, {});",
                        a[0].parse::<u16>()?,
                        a[1].parse::<u16>()?
                    )?;
                }
                used.push(key);
            }
            if w["use value"] == true {
                range(c, obj, w, "range", "lv_arc_set_range")?;
                scalar(c, obj, w, &[("value", "lv_arc_set_value")])?;
            }
            used.extend(["value", "range", "use value"]);
        }
        "lv_led" => {
            if let Some(value) = w.get("led color") {
                writeln!(c, "    lv_led_set_color({obj}, {});", rgb(value)?)?;
            }
            used.push("led color");
            if w["switch"] == "Off" {
                writeln!(c, "    lv_led_off({obj});")?;
            }
            used.push("switch");
        }
        "lv_btnmatrix" => {
            if let Some(text) = w["button's text"].as_str() {
                let mut labels = text
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(literal)
                    .collect::<Result<Vec<_>>>()?;
                labels.push("\"\"".into());
                writeln!(
                    c,
                    "    static const char *const {obj}_map[] = {{ {} }};\n    lv_buttonmatrix_set_map({obj}, {obj}_map);",
                    labels.join(", ")
                )?;
            }
            if let Some(i) = w["focus"].as_u64() {
                writeln!(c, "    lv_buttonmatrix_set_selected_button({obj}, {i});")?;
            }
            for entry in array(w, "button's ctrl")? {
                let f = fields(entry, 2)?;
                let id = f[0].parse::<u16>()?;
                for flag in f[1].split(['|', ',']) {
                    let name = flag
                        .trim()
                        .strip_prefix("LV_BTNMATRIX_CTRL_")
                        .unwrap_or(flag.trim());
                    let ctrl = token(
                        if name == "CHECK_STATE" {
                            "CHECKED"
                        } else {
                            name
                        },
                        "LV_BUTTONMATRIX_CTRL_",
                        "HIDDEN|NO_REPEAT|DISABLED|CHECKABLE|CHECKED|CLICK_TRIG|POPOVER",
                    )?;
                    writeln!(
                        c,
                        "    lv_buttonmatrix_set_button_ctrl({obj}, {id}, {ctrl});"
                    )?;
                }
            }
            used.push("button's ctrl");
            for item in array(w, "button's width")? {
                let a = fields(item, 2)?;
                writeln!(
                    c,
                    "    lv_buttonmatrix_set_button_width({obj}, {}, {});",
                    a[0].parse::<u16>()?,
                    a[1].parse::<u8>()?
                )?;
            }
            used.extend(["button's text", "focus", "button's width"]);
        }
        "lv_msgbox" => {
            if let Some(title) = w["title"].as_str().filter(|s| !s.is_empty()) {
                writeln!(c, "    lv_msgbox_add_title({obj}, {});", literal(title)?)?;
            }
            if w["close button"] == true {
                writeln!(c, "    lv_msgbox_add_close_button({obj});")?;
            }
            used.extend(["title", "close button"]);
            if let Some(labels) = w["button's text"].as_str() {
                for s in labels.split(',').filter(|s| !s.is_empty()) {
                    writeln!(
                        c,
                        "    lv_msgbox_add_footer_button({obj}, {});",
                        literal(s)?
                    )?;
                }
            }
            used.push("button's text");
        }
        "lv_animimg" => {
            let frames = array(w, "frames")?;
            ensure!(
                frames.len() <= 127,
                "LVGL 9.6 supports at most 127 animation frames"
            );
            let duration = number(w, "duration ms")?;
            let count = number(w, "play count")?;
            ensure!(
                duration > 0 && count >= 0,
                "Invalid animation duration or play count"
            );
            if !frames.is_empty() {
                writeln!(c, "    static const void *{obj}_frames[{}];", frames.len())?;
                for (i, frame) in frames.iter().enumerate() {
                    let name = frame.as_str().context("Expected an image name")?;
                    ensure!(
                        images.contains_key(name),
                        "Unknown animation frame {name:?}"
                    );
                    writeln!(
                        c,
                        "    {obj}_frames[{i}] = {};",
                        images.image_ref(name, true)?
                    )?;
                }
                let repeat = if count == 0 {
                    "LV_ANIM_REPEAT_INFINITE".into()
                } else {
                    count.to_string()
                };
                writeln!(
                    c,
                    "    lv_animimg_set_src({obj}, {obj}_frames, {});\n    lv_animimg_set_duration({obj}, {duration});\n    lv_animimg_set_repeat_count({obj}, {repeat});\n    lv_animimg_start({obj});",
                    frames.len()
                )?;
            }
            used.extend(["frames", "duration ms", "play count"]);
        }
        "lv_lottie" => {
            let data = field(w, "animation json")?;
            if !data.is_empty() {
                crate::widget_catalog::validate_lottie(data)?;
                let width = number(&w["geometry"], "width")?;
                let height = number(&w["geometry"], "height")?;
                ensure!(
                    (1..=2047).contains(&width) && (1..=2047).contains(&height),
                    "Invalid Lottie buffer size"
                );
                let mut bytes = Vec::new();
                assets::bytes(&mut bytes, data.as_bytes())?;
                writeln!(
                    c,
                    "    static const uint8_t {obj}_json[] =\n{};\n    lv_draw_buf_t *{obj}_buf = lv_draw_buf_create({width}, {height}, LV_COLOR_FORMAT_ARGB8888, 0);\n    if (!{obj}_buf) goto failed;\n    if (!lv_obj_add_event_cb({obj}, builder_free_canvas, LV_EVENT_DELETE, {obj}_buf)) {{ lv_draw_buf_destroy({obj}_buf); goto failed; }}\n    lv_lottie_set_draw_buf({obj}, {obj}_buf);\n    lv_lottie_set_src_data({obj}, {obj}_json, sizeof({obj}_json)-1);",
                    std::str::from_utf8(&bytes)?
                )?;
            }
            used.extend(["animation json", "animation file"]);
        }
        "lv_span" => {
            if w["content height"] == true {
                writeln!(c, "    lv_obj_set_height({obj}, LV_SIZE_CONTENT);")?;
            }
            for (key, setter, min) in [("indent", "indent", 0), ("max lines", "max_lines", -1)] {
                if w.get(key).is_some() {
                    let value = number(w, key)?;
                    ensure!(value >= min, "Invalid span {key}");
                    writeln!(c, "    lv_spangroup_set_{setter}({obj}, {value});")?;
                }
            }
            if let Some(value) = w.get("overflow") {
                let mode = match value.as_str() {
                    Some("Clip") => "CLIP",
                    Some("Ellipsis") => "ELLIPSIS",
                    _ => anyhow::bail!("Invalid span overflow: {value}"),
                };
                writeln!(
                    c,
                    "    lv_spangroup_set_overflow({obj}, LV_SPAN_OVERFLOW_{mode});"
                )?;
            }
            for span in array(w, "spans")? {
                writeln!(
                    c,
                    "    {{\n        lv_span_t *span = lv_spangroup_add_span({obj});\n        if (!span) goto failed;\n        lv_span_set_text_static(span, {});",
                    literal(field(span, "text")?)?
                )?;
                if let Some(color) = span.get("text_color") {
                    writeln!(
                        c,
                        "        lv_style_set_text_color(lv_span_get_style(span), {});",
                        rgb(color)?
                    )?;
                }
                if let Some(value) = span.get("text_decor") {
                    let mode = match value.as_str() {
                        Some("Underline") => "UNDERLINE",
                        Some("Strikethrough") => "STRIKETHROUGH",
                        Some("None") => "NONE",
                        _ => anyhow::bail!("Invalid span decoration: {value}"),
                    };
                    writeln!(
                        c,
                        "        lv_style_set_text_decor(lv_span_get_style(span), LV_TEXT_DECOR_{mode});"
                    )?;
                }
                if let Some(font) = span.get("text_font") {
                    writeln!(
                        c,
                        "        const lv_font_t *font = {};\n        if (font) lv_style_set_text_font(lv_span_get_style(span), font);",
                        images.font_ref(font.as_str().context("Invalid span font")?, "hooks")?
                    )?;
                }
                writeln!(c, "    }}")?;
            }
            writeln!(c, "    lv_spangroup_refresh({obj});")?;
            used.extend(["spans", "content height", "indent", "max lines", "overflow"]);
        }
        "lv_line" => {
            let points = array(w, "points")?;
            if !points.is_empty() {
                writeln!(c, "    static const lv_point_precise_t {obj}_pts[] = {{")?;
                for p in points {
                    writeln!(c, "        {{ {}, {} }},", number(p, "x")?, number(p, "y")?)?;
                }
                writeln!(
                    c,
                    "    }};\n    lv_line_set_points({obj}, {obj}_pts, {});",
                    points.len()
                )?;
            }
            used.push("points");
        }
        "lv_list" => {
            for row in array(w, "items")? {
                if row["heading"] == true {
                    writeln!(
                        c,
                        "    lv_list_add_text({obj}, {});",
                        literal(field(row, "name")?)?
                    )?;
                    continue;
                }
                let src = extra_widgets::list_source(field(row, "img")?, images)?;
                writeln!(
                    c,
                    "    lv_list_add_button({obj}, {src}, {});",
                    literal(field(row, "name")?)?
                )?;
            }
            used.push("items");
        }
        _ => {
            used.extend(containers::props(w, obj, c)?);
        }
    }
    warn_fields(w, &used, field(w, "name")?, notes);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{editing, project::NewProjectOptions, widget_catalog};
    #[test]
    fn target_survives_both_formats_and_selects_native_export() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut p = Project::create_with_options(
            &tmp.path().join("Camera.sqlite"),
            "Camera",
            320,
            240,
            NewProjectOptions {
                lvgl_version: LvglVersion::V9_6,
                color_depth: 16,
                ..Default::default()
            },
        )?;
        let data = &mut p.screens[0].data;
        for &(class, _) in widget_catalog::WIDGETS
            .iter()
            .chain(widget_catalog::LVGL96_ONLY)
        {
            if widget_catalog::lvgl96_constructor(class).is_some() {
                editing::add(data, &[], class, 240)?;
            }
        }
        p.save()?;
        let dest = tmp.path().join("directory/Camera.lvglp");
        p.save_as(&dest)?;
        let p = Project::open(&dest)?;
        assert_eq!(p.lvgl_version()?, LvglVersion::V9_6);
        let output = tmp.path().join("out");
        assert!(export(&p, &output)?.starts_with("LVGL 9.6"));
        let code = fs::read_to_string(output.join("LVGL_SPORTCAM/UIFlowLVGL/Screen_1/Screen_1.c"))?;
        for symbol in [
            "lv_button_create(root)",
            "lv_scale_set_total_tick_count",
            "lv_menu_set_page",
            "lv_table_set_column_count",
            "lv_canvas_set_draw_buf",
            "lv_tileview_set_tile_by_index",
        ] {
            assert!(code.contains(symbol), "{symbol}");
        }
        assert!(!output.join("firmware").exists());
        // Original directory manifests have a format version but no target version.
        let mut manifest: Value = serde_json::from_slice(&fs::read(&dest)?)?;
        manifest["project"]
            .as_object_mut()
            .unwrap()
            .remove("lvgl version");
        fs::write(&dest, serde_json::to_vec(&manifest)?)?;
        assert_eq!(Project::open(&dest)?.lvgl_version()?, LvglVersion::V7);
        manifest["project"]["lvgl version"] = "9.5".into();
        fs::write(&dest, serde_json::to_vec(&manifest)?)?;
        assert!(Project::open(&dest).is_err());
        Ok(())
    }
}
