//! Optional integration with the Novatek resource/plugin ABI. The plugin
//! implementation comes from the target firmware.
use super::*;
use std::collections::BTreeMap;

pub(super) fn resource_symbol(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect()
}

pub(super) fn identifier(s: &str) -> bool {
    !s.is_empty() && s.as_bytes()[0].is_ascii_alphabetic() && s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_') &&
    !("auto break case char const continue default do double else enum extern float for goto if inline int long register restrict return short signed sizeof static struct switch typedef union unsigned void volatile while bool true false NULL".split_ascii_whitespace().any(|k|k==s))
}

fn widgets<'a>(value: &'a Value, out: &mut Vec<&'a Value>) -> Result<()> {
    out.push(value);
    for child in array(value, "children")? {
        widgets(child, out)?;
    }
    Ok(())
}

pub(super) fn all_widgets(screen: &Value) -> Result<Vec<&Value>> {
    let mut out = Vec::new();
    for w in array(screen, "widgets")? {
        widgets(w, &mut out)?;
    }
    Ok(out)
}

pub(super) fn handle(screen: &str, widget: &str) -> String {
    format!(
        "{}_scr_{}",
        widget.to_ascii_lowercase(),
        screen.to_ascii_lowercase()
    )
}

pub(super) fn portable_component(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    identifier(s)
        && !matches!(lower.as_str(), "con" | "prn" | "aux" | "nul")
        && !(lower.len() == 4
            && (lower.starts_with("com") || lower.starts_with("lpt"))
            && lower.as_bytes()[3].is_ascii_digit())
}

pub(super) fn font_key(spec: &Value) -> Result<String> {
    Ok(format!(
        "{} {} {}bpp{}",
        field(spec, "name")?,
        number(spec, "size")?,
        number(spec, "bpp")?,
        if spec["compressed"] == true {
            " compressed"
        } else {
            ""
        }
    ))
}

pub(super) fn validate(p: &Project, project: &str, modern: bool) -> Result<()> {
    ensure!(
        portable_component(project),
        "invalid firmware project identifier {project:?}"
    );
    let mut symbols = BTreeSet::from([project.to_owned()]);
    let mut paths = BTreeSet::from([project.to_ascii_lowercase()]);
    let mut callbacks = BTreeSet::new();
    for screen in &p.screens {
        let raw = field(&screen.data, "name")?;
        let symbol = if modern {
            uiflow::screen_symbol(raw)
        } else {
            raw.to_owned()
        };
        let s = symbol.as_str();
        ensure!(
            portable_component(s)
                && paths.insert(s.to_ascii_lowercase())
                && symbols.insert(s.to_owned())
                && symbols.insert(format!("{s}_create")),
            "invalid or colliding firmware screen {s:?}"
        );
        let widgets = all_widgets(&screen.data)?;
        for v in std::iter::once(&screen.data).chain(widgets.iter().copied()) {
            if let Some(name) = v["event callback"].as_str().filter(|n| !n.is_empty()) {
                ensure!(
                    identifier(name),
                    "callback name {name:?} is not a C identifier"
                );
                callbacks.insert(name);
            }
        }
        for w in widgets {
            let name = field(w, "name")?;
            let symbol = handle(s, name);
            ensure!(
                identifier(&symbol) && symbols.insert(symbol),
                "invalid or colliding firmware widget handle {s}.{name}"
            );
        }
    }
    for item in array(&p.manifest, "images")? {
        let name = resource_symbol(field(item, "name")?);
        ensure!(
            identifier(&name) && !name.starts_with("builder_") && symbols.insert(name.clone()),
            "invalid or colliding image symbol {name:?}"
        );
    }
    for spec in array(&p.manifest, "fonts")? {
        let name = resource_symbol(&font_key(spec)?);
        ensure!(
            identifier(&name) && symbols.insert(name.clone()),
            "invalid or colliding font symbol {name:?}"
        );
    }
    for name in callbacks {
        ensure!(
            symbols.insert(name.to_owned()),
            "duplicate global symbol {name}"
        );
    }
    if let Some(lang) = &p.language {
        for (k, category) in [("languages", "language"), ("string id", "translation")] {
            let mut names = BTreeSet::new();
            for v in array(lang, k)? {
                let s = if k == "languages" {
                    v.as_object()
                        .and_then(|m| m.keys().next())
                        .map(String::as_str)
                } else {
                    v.as_str()
                }
                .context("invalid language record")?;
                let id = s.to_ascii_uppercase();
                // The shipped project includes one language with an empty code.
                ensure!(
                    id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') && names.insert(id),
                    "invalid or colliding {category} ID {s:?}"
                );
            }
        }
    }
    Ok(())
}

pub(super) fn event_callback(widget: &Value) -> Option<&str> {
    widget["event callback"].as_str().filter(|v| !v.is_empty())
}

fn callback_template(
    screen: &str,
    root: Option<&str>,
    events: &BTreeSet<&str>,
    root_events: &BTreeSet<&str>,
    emitted: &mut BTreeSet<String>,
    dir: &Path,
) -> Result<()> {
    let mut body = String::new();
    for &cb in events {
        // A callback shared by a widget and a screen belongs with the screen.
        if (root_events.contains(cb) && Some(cb) != root) || !emitted.insert(cb.to_owned()) {
            continue;
        }
        writeln!(
            body,
            "\nvoid {cb}(lv_obj_t *object, lv_event_t event) {{\n    (void)object;"
        )?;
        if Some(cb) == root {
            body.push_str("    if (event == LV_EVENT_KEY) {\n        const uint32_t *key = lv_event_get_data();\n        lv_indev_t *input = lv_indev_get_act();\n        if (key && *key != LV_KEY_ENTER && input) lv_indev_wait_release(input);\n    }\n");
        } else {
            body.push_str("    (void)event;\n");
        }
        body.push_str("}\n");
    }
    if !body.is_empty() {
        fs::write(
            dir.join(format!("{screen}EventCallback.c")),
            format!(
                "#include \"{screen}.h\"\n\n#if defined(BUILDER_DEFAULT_CALLBACKS) && BUILDER_DEFAULT_CALLBACKS\n{body}#endif\n"
            ),
        )?;
    }
    Ok(())
}

fn wrapper(
    screen: &Value,
    project: &str,
    folder: &Path,
    root_events: &BTreeSet<&str>,
    emitted: &mut BTreeSet<String>,
) -> Result<()> {
    let name = field(screen, "name")?;
    let widgets = all_widgets(screen)?;
    let guard = format!(
        "{}_{}_H",
        project.to_ascii_uppercase(),
        name.to_ascii_uppercase()
    );
    let mut header = format!(
        "#ifndef {guard}\n#define {guard}\n#include \"lvgl/lvgl.h\"\n#ifdef __cplusplus\nextern \"C\" {{\n#endif\n"
    );
    let mut c = format!(
        "#include \"{project}/{project}.h\"\n#include \"builder_ui.h\"\n#include <string.h>\n"
    );
    let mut bind = String::from("    (void)screen; (void)object;\n    if (!widget) return;\n");
    let events = std::iter::once(screen)
        .chain(widgets.iter().copied())
        .filter_map(event_callback)
        .collect();
    let screen_dir = folder.join(name);
    fs::create_dir(&screen_dir)?;
    callback_template(
        name,
        event_callback(screen),
        &events,
        root_events,
        emitted,
        &screen_dir,
    )?;
    for cb in &events {
        writeln!(header, "void {cb}(lv_obj_t *, lv_event_t);")?;
    }
    for w in widgets {
        let widget = field(w, "name")?;
        let global = handle(name, widget);
        writeln!(header, "extern lv_obj_t *{global};")?;
        writeln!(c, "lv_obj_t *{global};")?;
        writeln!(
            bind,
            "    if (strcmp(widget, {}) == 0) {{\n        {global} = object;",
            literal(widget)?
        )?;
        let kind = match field(w, "class")? {
            "lv_label" => Some("label"),
            "lv_msgbox" => Some("msgbox"),
            _ => None,
        };
        if let Some(kind) = kind {
            writeln!(
                bind,
                "        if (!lv_plugin_{kind}_allocate_ext_attr(object)) return;"
            )?;
            if let Some(id) = w["string id"]
                .as_str()
                .filter(|id| *id != "None" && !id.is_empty())
            {
                // Macro is taken from a validated project language table, never arbitrary C.
                if id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                    let key = format!("LV_PLUGIN_STRING_ID_{}", id.to_ascii_uppercase());
                    writeln!(
                        bind,
                        "#ifdef {key}\n        lv_plugin_{kind}_set_text(object, {key});\n#endif"
                    )?;
                }
            }
            for (key, part) in [
                ("font type", ""),
                ("font type(bg)", ", LV_MSGBOX_PART_BG"),
                ("font type(btn)", ", LV_MSGBOX_PART_BTN"),
                ("font type(btn_bg)", ", LV_MSGBOX_PART_BTN_BG"),
            ] {
                if let Some(t) = w[key].as_str().and_then(|t| t.strip_prefix("Font_Type")) {
                    let index: u8 = t.parse()?;
                    writeln!(
                        bind,
                        "        lv_plugin_{kind}_set_font_type(object, (LV_PLUGIN_LANGUAGE_FONT_TYPE){index}{part});"
                    )?;
                }
            }
        }
        bind.push_str("        return;\n    }\n");
    }
    writeln!(
        header,
        "lv_obj_t *{name}_create(void);\n#ifdef __cplusplus\n}}\n#endif\n#endif"
    )?;
    writeln!(
        c,
        "\nstatic void created(const char *screen, const char *widget, lv_obj_t *object) {{\n{bind}}}\nstatic lv_event_cb_t resolve(const char *name) {{\n    (void)name;"
    )?;
    for cb in events {
        writeln!(
            c,
            "    if (strcmp(name, {}) == 0) return {cb};",
            literal(cb)?
        )?;
    }
    writeln!(
        c,
        "    return NULL;\n}}\nlv_obj_t *{name}_create(void) {{\n    static const builder_hooks_t hooks = {{ .event = resolve, .created = created, .screen = lv_plugin_scr_create }};\n    return builder_screen_create({}, NULL, &hooks);\n}}",
        literal(name)?
    )?;
    fs::write(screen_dir.join(format!("{name}.h")), header)?;
    fs::write(screen_dir.join(format!("{name}.c")), c)?;
    Ok(())
}

pub(super) fn write_adapter(p: &Project, dir: &Path, scope: Scope) -> Result<()> {
    let project = field(&p.manifest["project"], "name")?;
    let firmware = dir.join("firmware");
    let folder = firmware.join(project);
    fs::create_dir_all(&folder)?;
    let guard = format!("{}_BUILDER_PROJECT_H", project.to_ascii_uppercase());
    let mut h = format!(
        "#ifndef {guard}\n#define {guard}\n#include \"Resource/Plugin/lvgl_plugin.h\"\n#ifdef __cplusplus\nextern \"C\" {{\n#endif\n"
    );
    let mut c = format!(
        "#include \"{project}/{project}.h\"\n#ifndef BUILDER_NOVATEK_API\n#error Compile_the_firmware_adapter_and_images_with_BUILDER_NOVATEK_API\n#endif\n"
    );
    let mut creation = String::new();
    let root_events = p
        .screens
        .iter()
        .filter_map(|s| event_callback(&s.data))
        .collect();
    let mut emitted = BTreeSet::new();
    for screen in &p.screens {
        if scope.includes(Scope::Screens) {
            wrapper(&screen.data, project, &folder, &root_events, &mut emitted)?;
        }
        let name = field(&screen.data, "name")?;
        writeln!(
            h,
            "#include \"{project}/{name}/{name}.h\"\nextern lv_obj_t *{name};"
        )?;
        writeln!(c, "lv_obj_t *{name};")?;
        writeln!(creation, "    if (!{name}) {name} = {name}_create();")?;
    }

    resource_tables(p, project, &firmware, scope, false, &mut h, &mut c)?;
    writeln!(
        c,
        "void {project}(void) {{\n    static bool registered;\n    if (!registered) {{\n#if defined(LV_IMG_USE_RAW_DATA) && LV_IMG_USE_RAW_DATA && defined(LV_USE_PNG) && LV_USE_PNG\n        lv_png_init();\n#endif\n#if defined(LV_IMG_USE_RAW_DATA) && LV_IMG_USE_RAW_DATA && defined(LV_USE_SJPG) && LV_USE_SJPG\n        lv_split_jpeg_init();\n#endif\n        lv_plugin_init();\n        if (lv_plugin_install_resource(&lv_plugin_{project}_res) != LV_PLUG_SUCCESS) return;\n        registered = true;\n    }}\n{creation}}}"
    )?;
    writeln!(
        h,
        "extern lv_plugin_res_t lv_plugin_{project}_res;\nvoid {project}(void);\n#ifdef __cplusplus\n}}\n#endif\n#endif"
    )?;
    fs::write(folder.join(format!("{project}.h")), h)?;
    fs::write(folder.join(format!("{project}.c")), c)?;
    Ok(())
}

pub(super) fn resource_tables(
    p: &Project,
    project: &str,
    firmware: &Path,
    scope: Scope,
    modern: bool,
    h: &mut String,
    c: &mut String,
) -> Result<()> {
    let image_declare = if modern {
        "LV_IMAGE_DECLARE"
    } else {
        "LV_IMG_DECLARE"
    };
    let images = array(&p.manifest, "images")?;
    let mut image_table = String::from("    {NULL},\n");
    for (i, img) in images.iter().enumerate() {
        let symbol = resource_symbol(field(img, "name")?);
        writeln!(
            h,
            "{image_declare}({symbol});\n#define LV_PLUGIN_IMG_ID_{} {}",
            symbol.to_ascii_uppercase(),
            i + 1
        )?;
        writeln!(image_table, "    {{ &{symbol} }},")?;
    }
    writeln!(h, "#define LV_PLUGIN_IMG_TABLE_SIZE {}", images.len() + 1)?;
    writeln!(
        c,
        "lv_plugin_img_t lv_plugin_{project}_img_table[] = {{\n{image_table}}};"
    )?;

    let mut font_table = String::from("    {NULL},\n");
    for (index, (conf, symbol)) in [
        ("LV_FONT_MONTSERRAT_16", "lv_font_montserrat_16"),
        (
            "LV_FONT_DEJAVU_16_PERSIAN_HEBREW",
            "lv_font_dejavu_persian_hebrew_16",
        ),
    ]
    .iter()
    .enumerate()
    {
        writeln!(
            h,
            "#define LV_PLUGIN_FONT_ID_{} {}",
            symbol.to_ascii_uppercase(),
            index + 1
        )?;
        writeln!(
            font_table,
            "#if {conf}\n    {{ &{symbol} }},\n#else\n    {{ NULL }},\n#endif"
        )?;
    }
    let mut font_ids = BTreeMap::new();
    for (i, f) in array(&p.manifest, "fonts")?.iter().enumerate() {
        let key = font_key(f)?;
        let name = resource_symbol(&key);
        let id = i + 3;
        let font = if modern {
            name.clone()
        } else {
            format!("builder_font_{i}")
        };
        writeln!(h, "extern const lv_font_t {font};")?;
        if !modern {
            writeln!(h, "#define {name} {font}")?;
        }
        writeln!(
            h,
            "#define LV_PLUGIN_FONT_ID_{} {id}",
            name.to_ascii_uppercase()
        )?;
        writeln!(font_table, "    {{ &{font} }},")?;
        font_ids.insert(key, id);
    }
    writeln!(
        h,
        "#define LV_PLUGIN_FONT_TABLE_SIZE {}",
        font_ids.len() + 3
    )?;
    writeln!(
        c,
        "lv_plugin_font_t lv_plugin_{project}_font_table[] = {{\n{font_table}}};"
    )?;

    let empty = Value::Null;
    let lang = p.language.as_ref().unwrap_or(&empty);
    let ids = array(lang, "string id")?;
    let langs = array(lang, "languages")?;
    let ntypes = lang["max font type"].as_u64().unwrap_or(0);
    ensure!(ntypes <= 255, "too many font types for Novatek plugin ABI");
    let font_rows = array(lang, "font names")?;
    writeln!(
        h,
        "#define LV_PLUGIN_LANGUAGE_TABLE_SIZE {}\n#define LV_PLUGIN_STRING_TABLE_SIZE {}\n#define LV_PLUGIN_LANGUAGE_FONT_TYPE_SIZE {ntypes}",
        langs.len() + 1,
        ids.len() + 1
    )?;
    let mut tables = String::from("    NULL,\n");
    let mut mappings = String::from("    NULL,\n");
    let mut fixed = BTreeMap::new();
    for row in array(lang, "fixed language string id")? {
        for (key, c) in row.as_object().context("invalid fixed language record")? {
            fixed.insert(key.as_str(), c.as_str().context("invalid language")?);
        }
    }
    for (i, row) in langs.iter().enumerate() {
        let (name, strings) = row
            .as_object()
            .context("invalid language record")?
            .iter()
            .next()
            .context("empty language record")?;
        writeln!(
            h,
            "#define LV_PLUGIN_LANGUAGE_ID_{} {}",
            name.to_ascii_uppercase(),
            i + 1
        )?;
        writeln!(
            c,
            "extern lv_plugin_string_t lv_plugin_{name}_string_table[];\nlv_plugin_res_id lv_plugin_language_font_table_{name}[] = {{"
        )?;
        if scope.includes(Scope::Languages) {
            let language_dir = firmware.join("Resource/Languages");
            fs::create_dir_all(&language_dir)?;
            let mut data = format!(
                "#include \"Resource/Plugin/lv_plugin_common.h\"\nlv_plugin_string_t lv_plugin_{name}_string_table[] = {{\n    {{NULL, 0}},\n"
            );
            for value in strings.as_array().context("invalid language table")? {
                let text = value.as_str().context("expected translation")?;
                let (encoded, size) = if modern {
                    (literal(text)?, text.len())
                } else {
                    plugin_translation(text)?
                };
                writeln!(data, "    {{ {encoded}, {size} }},")?;
            }
            data.push_str("};\n");
            if modern {
                data = format!("#ifdef BUILDER_NOVATEK_API\n{data}#endif\n");
            }
            fs::write(language_dir.join(format!("Language_{name}.c")), data)?;
        }
        let list = font_rows.get(i).and_then(Value::as_array);
        if ntypes == 0 {
            writeln!(c, "    0,")?;
        }
        for j in 0..ntypes as usize {
            let id = list
                .and_then(|l| l.get(j))
                .and_then(Value::as_str)
                .and_then(|s| font_ids.get(s))
                .copied()
                .unwrap_or(1);
            writeln!(c, "    {id},")?;
        }
        writeln!(c, "}};")?;
        writeln!(tables, "    lv_plugin_{name}_string_table,")?;
        writeln!(mappings, "    lv_plugin_language_font_table_{name},")?;
    }
    writeln!(
        c,
        "lv_plugin_string_t *lv_plugin_language_table[] = {{\n{tables}}};\nlv_plugin_res_id *lv_plugin_language_fonts_table[] = {{\n{mappings}}};\nlv_plugin_res_id lv_plugin_fixed_language_string_id_table[] = {{\n    0,"
    )?;
    for (i, id) in ids.iter().enumerate() {
        let id = id.as_str().context("invalid string ID")?;
        writeln!(
            h,
            "#define LV_PLUGIN_STRING_ID_{} {}",
            id.to_ascii_uppercase(),
            i + 1
        )?;
        let value = fixed
            .get(id)
            .map(|code| format!("LV_PLUGIN_LANGUAGE_ID_{}", code.to_ascii_uppercase()))
            .unwrap_or_else(|| "0".into());
        writeln!(c, "    {value},")?;
    }
    writeln!(
        c,
        "}};\nlv_plugin_res_t lv_plugin_{project}_res = {{ .img_table = lv_plugin_{project}_img_table, .font_table = lv_plugin_{project}_font_table, .language_table = lv_plugin_language_table, .language_font_map = lv_plugin_language_fonts_table, .fixed_language_string_id_table = lv_plugin_fixed_language_string_id_table, .img_table_size = LV_PLUGIN_IMG_TABLE_SIZE, .font_table_size = LV_PLUGIN_FONT_TABLE_SIZE, .language_table_size = LV_PLUGIN_LANGUAGE_TABLE_SIZE, .string_table_size = LV_PLUGIN_STRING_TABLE_SIZE, .language_font_type_size = LV_PLUGIN_LANGUAGE_FONT_TYPE_SIZE }};",
    )?;
    Ok(())
}

/// The Qt exporter counts two source escapes in the plugin ABI's size. Pad the
/// C storage so that field stays valid even for text with multiple such escapes.
fn plugin_translation(text: &str) -> Result<(String, usize)> {
    let pad = text.bytes().filter(|b| *b == b'"').count() + text.matches("\\/").count();
    let mut s = literal(text)?;
    if pad > 0 {
        s.pop();
        for _ in 0..pad {
            s.push_str("\\000");
        }
        s.push('"');
    }
    Ok((s, text.len() + pad))
}

#[test]
fn novatek_language_size_counts_quotes_and_slash_escape_but_preserves_runtime_text() {
    let (c, size) = plugin_translation("中\"\\/").unwrap();
    assert_eq!(size, 8);
    assert!(c.ends_with("\\000\\000\""));
    assert_eq!(plugin_translation("a\tb").unwrap().1, 3);
}

#[test]
fn shared_event_templates_belong_to_one_screen_and_keep_root_key_behavior() -> Result<()> {
    let templates = tempfile::tempdir()?;
    let mut emitted = BTreeSet::new();
    let roots = BTreeSet::from(["MainEvent", "MenuEvent"]);
    let events = BTreeSet::from(["MainEvent", "MenuEvent", "ItemEvent"]);
    for (name, root) in [("Main", "MainEvent"), ("Menu", "MenuEvent")] {
        callback_template(
            name,
            Some(root),
            &events,
            &roots,
            &mut emitted,
            templates.path(),
        )?;
    }
    let main = fs::read_to_string(templates.path().join("MainEventCallback.c"))?;
    let menu = fs::read_to_string(templates.path().join("MenuEventCallback.c"))?;
    assert!(main.contains("void MainEvent(") && main.contains("void ItemEvent("));
    assert!(menu.contains("void MenuEvent(") && !menu.contains("void ItemEvent("));
    assert!(!main.contains("void MenuEvent(") && !menu.contains("void MainEvent("));
    for c in [&main, &menu] {
        assert_eq!(c.matches("lv_indev_wait_release").count(), 1);
    }
    Ok(())
}
