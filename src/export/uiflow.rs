//! LVGL 9.6 firmware entry points, generated from the open editor project.
use super::*;

pub(super) const GUIDE: &str = "Compile the C files under ui/ and firmware/ with LVGL 9.6.x. Add ui/include, firmware and the directory containing lvgl.h to the include path. Enable the widgets used by the project in lv_conf.h. After display initialization call UIFlowLVGL() and load the desired page with lv_screen_load(page). Each page also exposes page_create(). Event callbacks take lv_event_t *. Keep your callback implementations when merging into another source tree. For an existing Novatek 9.6 plugin, define BUILDER_NOVATEK_API and include the SDK plugin headers and implementation.\n\n";

pub fn available(p: &Project) -> bool {
    p.lvgl_version().ok() == Some(LvglVersion::V9_6)
        || (p.manifest["project"].get("lvgl version").is_none()
            && p.manifest["project"]["name"] == "UIFlowLVGL")
}

pub fn export(p: &Project, destination: &Path) -> Result<String> {
    ensure!(
        available(p),
        "UIFlowLVGL export requires an LVGL 9.6 or legacy UIFlowLVGL project"
    );
    firmware::validate(p, "UIFlowLVGL", true)?;
    write_export(p, destination, Scope::All, true)
}

pub(super) fn screen_symbol(name: &str) -> String {
    if firmware::portable_component(name)
        && !name.eq_ignore_ascii_case("UIFlowLVGL")
        && name != "main"
    {
        return name.to_owned();
    }
    let mut symbol = String::from("uiflow_page_");
    for byte in name.bytes() {
        write!(symbol, "{byte:02x}").unwrap();
    }
    symbol
}

// Existing SDK page headers can also contain hand-written declarations.
fn public_header(stage: &Path, existing: &Path, generated: &str) -> Result<()> {
    let include = format!("#include \"{generated}\"");
    let mut bytes = if existing.try_exists()? {
        ensure!(
            crate::project::file_type(existing)?.is_file(),
            "invalid header {}",
            existing.display()
        );
        fs::read(existing)?
    } else {
        Vec::new()
    };
    if !bytes
        .windows(include.len())
        .any(|part| part == include.as_bytes())
    {
        bytes.extend(format!("\n{include}\n").bytes());
    }
    fs::write(stage, bytes)?;
    Ok(())
}

pub(super) fn adapter(p: &Project, dir: &Path, destination: &Path) -> Result<()> {
    let firmware_dir = output_folder(dir, "firmware")?;
    let pages = output_folder(&firmware_dir, "UIFlowLVGL")?;
    let existing = destination.join("firmware/UIFlowLVGL");
    let mut header = String::from(
        "#pragma once\n#include \"builder_ui.h\"\n#ifdef BUILDER_NOVATEK_API\n#include \"Resource/Plugin/lvgl_plugin.h\"\n#endif\n#ifdef __cplusplus\nextern \"C\" {\n#endif\nvoid UIFlowLVGL(void);\n",
    );
    let mut entry = String::from("#include \"UIFlowLVGL.h\"\n");
    let mut create = String::new();
    let root_events: BTreeSet<_> = p
        .screens
        .iter()
        .filter_map(|s| firmware::event_callback(&s.data))
        .collect();
    let mut emitted = BTreeSet::new();
    for screen in &p.screens {
        let raw = field(&screen.data, "name")?;
        let name = screen_symbol(raw);
        let folder = output_folder(&pages, &name)?;
        let prior = existing.join(&name);
        writeln!(
            header,
            "#include \"{name}/{name}.h\"\nextern lv_obj_t *{name};"
        )?;
        writeln!(entry, "lv_obj_t *{name};")?;
        writeln!(create, "    if (!{name}) {name} = {name}_create();")?;
        let mut h = String::from(
            "#pragma once\n#include \"builder_ui.h\"\n#ifdef __cplusplus\nextern \"C\" {\n#endif\n",
        );
        let mut c = format!(
            "#include \"UIFlowLVGL/UIFlowLVGL.h\"\n#include \"{name}.h\"\n#include <string.h>\n"
        );
        let widgets = firmware::all_widgets(&screen.data)?;
        let events: BTreeSet<_> = std::iter::once(&screen.data)
            .chain(widgets.iter().copied())
            .filter_map(firmware::event_callback)
            .collect();
        let mut bind = String::from("    (void)screen; (void)object;\n    if (!widget) return;\n");
        for w in widgets {
            let widget = field(w, "name")?;
            let handle = firmware::handle(&name, widget);
            writeln!(h, "extern lv_obj_t *{handle};")?;
            writeln!(c, "lv_obj_t *{handle};")?;
            writeln!(
                bind,
                "    if (strcmp(widget, {}) == 0) {{\n        {handle} = object;",
                literal(widget)?
            )?;
            if w["class"] == "lv_label" {
                bind.push_str("#ifdef BUILDER_NOVATEK_API\n        lv_plugin_label_allocate_ext_attr(object);\n");
                if let Some(id) = w["string id"].as_str().filter(|id| {
                    !id.is_empty()
                        && *id != "None"
                        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                }) {
                    let id = id.to_ascii_uppercase();
                    writeln!(
                        bind,
                        "#ifdef LV_PLUGIN_STRING_ID_{id}\n        lv_plugin_label_set_text(object, LV_PLUGIN_STRING_ID_{id});\n#endif"
                    )?;
                }
                if let Some(n) = w["font type"]
                    .as_str()
                    .and_then(|s| s.strip_prefix("Font_Type"))
                {
                    let n: u16 = n.parse()?;
                    writeln!(
                        bind,
                        "        lv_plugin_label_set_font_type(object, (LV_PLUGIN_LANGUAGE_FONT_TYPE){n});"
                    )?;
                }
                bind.push_str("#endif\n");
            }
            bind.push_str("        return;\n    }\n");
        }
        writeln!(
            c,
            "static void created(const char *screen, const char *widget, lv_obj_t *object) {{\n{bind}}}\nstatic lv_event_cb_t resolve(const char *callback) {{\n    (void)callback;"
        )?;
        let mut defaults = String::new();
        for cb in events {
            writeln!(h, "void {cb}(lv_event_t *event);")?;
            writeln!(
                c,
                "    if (strcmp(callback, {}) == 0) return {cb};",
                literal(cb)?
            )?;
            if (!root_events.contains(cb) || firmware::event_callback(&screen.data) == Some(cb))
                && emitted.insert(cb)
            {
                writeln!(defaults, "void {cb}(lv_event_t *event) {{ (void)event; }}")?;
            }
        }
        let definitions = format!("{name}Defaults.inc");
        if !defaults.is_empty() || prior.join(&definitions).try_exists()? {
            let stub = format!("{name}EventCallback.c");
            fs::write(folder.join(&definitions), defaults)?;
            if !prior.join(&stub).try_exists()? {
                fs::write(
                    folder.join(stub),
                    format!("#include \"{name}.h\"\n#include \"{definitions}\"\n"),
                )?;
            }
        }
        writeln!(
            c,
            "    return NULL;\n}}\nlv_obj_t *{name}_create(void) {{\n    static const builder_hooks_t hooks = {{ .event = resolve, .created = created,\n#ifdef BUILDER_NOVATEK_API\n        .screen = lv_plugin_scr_create,\n#endif\n    }};\n    return builder_screen_create({}, NULL, &hooks);\n}}",
            literal(raw)?
        )?;
        writeln!(
            h,
            "lv_obj_t *{name}_create(void);\n#ifdef __cplusplus\n}}\n#endif"
        )?;
        let generated = format!("{name}Widgets.h");
        fs::write(folder.join(&generated), h)?;
        let public = format!("{name}.h");
        public_header(&folder.join(&public), &prior.join(&public), &generated)?;
        fs::write(folder.join(format!("{name}.c")), c)?;
    }

    for image in array(&p.manifest, "images")? {
        let symbol = firmware::resource_symbol(field(image, "name")?);
        writeln!(header, "extern const lv_image_dsc_t {symbol};")?;
    }
    for font in array(&p.manifest, "fonts")? {
        let symbol = firmware::resource_symbol(&firmware::font_key(font)?);
        writeln!(header, "extern const lv_font_t {symbol};")?;
    }
    header.push_str("#ifdef BUILDER_NOVATEK_API\n");
    entry.push_str("#ifdef BUILDER_NOVATEK_API\n");
    firmware::resource_tables(
        p,
        "UIFlowLVGL",
        &firmware_dir,
        Scope::All,
        true,
        &mut header,
        &mut entry,
    )?;
    header.push_str(
        "extern lv_plugin_res_t lv_plugin_UIFlowLVGL_res;\n#endif\n#ifdef __cplusplus\n}\n#endif\n",
    );
    writeln!(
        entry,
        "#endif\nvoid UIFlowLVGL(void) {{\n#ifdef BUILDER_NOVATEK_API\n    static bool installed;\n    if (!installed) {{\n        lv_plugin_init();\n        if (lv_plugin_install_resource(&lv_plugin_UIFlowLVGL_res) != LV_PLUG_SUCCESS) return;\n        installed = true;\n    }}\n#endif\n{create}}}"
    )?;
    fs::write(pages.join("UIFlowLVGL_generated.h"), header)?;
    fs::write(pages.join("UIFlowLVGL_generated.inc"), entry)?;
    public_header(
        &pages.join("UIFlowLVGL.h"),
        &existing.join("UIFlowLVGL.h"),
        "UIFlowLVGL_generated.h",
    )?;
    if !existing.join("UIFlowLVGL.c").try_exists()? {
        fs::write(
            pages.join("UIFlowLVGL.c"),
            "#include \"UIFlowLVGL_generated.inc\"\n",
        )?;
    }
    Ok(())
}
