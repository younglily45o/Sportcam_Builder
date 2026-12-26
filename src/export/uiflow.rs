//! LVGL 9.6 firmware entry points, generated from the open editor project.
use super::*;

pub(super) const GUIDE: &str = "Compile the generated C files under UIFlowLVGL/ and Resource/ with LVGL 9.6.x. Add LVGL_SPORTCAM and the directory containing lvgl.h to the include path. For an SDK with explicit source lists, include UIFlowLVGL/builder_ui.c, Resource/Fonts/fonts.c and Resource/Languages/languages.c along with the generated pages and assets. Enable the widgets used by the project in lv_conf.h. After display initialization call UIFlowLVGL() and open the desired page with lv_plugin_scr_open(page, NULL). Each page also exposes page_create(). Event callbacks take lv_event_t *. Keep your callback implementations when merging into another source tree. Compile Resource/Plugin/lv_plugin_common.c, lv_plugin_menu.c and lv_ui_scale.c once. The exported plugin initializes the screen manager and installs the project resource tables.\n\n";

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

fn read_existing(path: &Path) -> Result<Vec<u8>> {
    if !path.try_exists()? {
        return Ok(Vec::new());
    }
    ensure!(
        crate::project::file_type(path)?.is_file(),
        "expected a regular file: {}",
        path.display()
    );
    Ok(fs::read(path)?)
}

// Reinsert the generated section at its original include/marker, preserving SDK bytes around it.
fn merge_section(path: &Path, legacy: &str, generated: &str, append: bool) -> Result<Vec<u8>> {
    let previous = read_existing(path)?;
    let name = path.display();
    const BEGIN: &str = "/* Sportcam Builder: begin generated section */";
    const END: &str = "/* Sportcam Builder: end generated section */";
    let include = format!("#include \"{legacy}\"");
    let block = format!("{BEGIN}\n{generated}\n{END}\n");
    let mut result = Vec::new();
    let mut inserted = false;
    let mut inside = false;
    for line in previous.split_inclusive(|&b| b == b'\n') {
        let text = line.trim_ascii();
        if text == BEGIN.as_bytes() || text == include.as_bytes() {
            ensure!(!inserted, "duplicate generated declarations in {name}");
            result.extend_from_slice(block.as_bytes());
            inserted = true;
            inside = text == BEGIN.as_bytes();
        } else if text == END.as_bytes() {
            ensure!(inside, "unexpected end of generated declarations in {name}");
            inside = false;
        } else if !inside {
            result.extend_from_slice(line);
        }
    }
    ensure!(!inside, "missing end of generated declarations in {name}");
    if !inserted && append {
        if !result.is_empty() && !result.ends_with(b"\n") {
            result.push(b'\n');
        }
        result.extend_from_slice(block.as_bytes());
    }
    Ok(result)
}

fn legacy_callback_stub(name: &str) -> String {
    format!("void {name}(lv_event_t *event) {{ (void)event; }}")
}

fn callback_stub(name: &str) -> String {
    format!("void {name}(lv_event_t *event)\n{{\n\t(void)event;\n}}")
}

fn page_callbacks(
    folder: &Path,
    prior: &Path,
    name: &str,
    mut pending: BTreeSet<&str>,
) -> Result<()> {
    const FILE_MARK: &str = "/* Sportcam Builder event callbacks */";
    const PREFIX: &str = "/* Sportcam Builder callback: ";
    let filename = format!("{name}EventCallback.c");
    let existing = prior.join(&filename);
    let previous = read_existing(&existing)?;
    let legacy = format!("{name}Defaults.inc");
    let include = format!("#include \"{legacy}\"");
    let mut result = Vec::new();
    let mut managed = false;
    if !existing.try_exists()? {
        if pending.is_empty() {
            return Ok(());
        }
        writeln_bytes(&mut result, &format!("#include \"{name}.h\""));
        writeln_bytes(&mut result, FILE_MARK);
        managed = true;
    }
    let mut lines = previous.split_inclusive(|&b| b == b'\n').peekable();
    while let Some(line) = lines.next() {
        let text = line.trim_ascii();
        if text == include.as_bytes() {
            let old = read_existing(&prior.join(&legacy))?;
            // An edited legacy include is application code. Inline it verbatim.
            let pristine = old.split(|&b| b == b'\n').all(|line| {
                let line = line.trim_ascii();
                line.is_empty()
                    || std::str::from_utf8(line)
                        .ok()
                        .and_then(|s| s.strip_prefix("void ")?.split_once('('))
                        .is_some_and(|(cb, _)| {
                            firmware::identifier(cb) && legacy_callback_stub(cb).as_bytes() == line
                        })
            });
            if pristine {
                writeln_bytes(&mut result, FILE_MARK);
                managed = true;
            } else {
                result.extend_from_slice(&old);
                result.push(b'\n');
            }
            continue;
        }
        if text == FILE_MARK.as_bytes() {
            managed = true;
        }
        if let Some(cb) = std::str::from_utf8(text)
            .ok()
            .and_then(|s| s.strip_prefix(PREFIX)?.strip_suffix(" */"))
        {
            let required = pending.remove(cb);
            // Replace only untouched default bodies, including the previous single-line form.
            let mut probe = lines.clone();
            let stub = callback_stub(cb);
            let recognized = if lines
                .peek()
                .is_some_and(|next| next.trim_ascii() == legacy_callback_stub(cb).as_bytes())
            {
                probe.next();
                true
            } else {
                stub.lines().all(|expected| {
                    probe
                        .next()
                        .is_some_and(|line| line.trim_ascii() == expected.trim().as_bytes())
                })
            };
            if recognized {
                lines = probe;
                if required {
                    result.extend_from_slice(line);
                    writeln_bytes(&mut result, &stub);
                }
                continue;
            }
        }
        result.extend_from_slice(line);
    }
    if managed {
        for cb in pending {
            if !result.ends_with(b"\n") {
                result.push(b'\n');
            }
            writeln_bytes(&mut result, &format!("{PREFIX}{cb} */"));
            writeln_bytes(&mut result, &callback_stub(cb));
        }
    }
    if result != previous {
        fs::write(folder.join(filename), result)?;
    }
    Ok(())
}

fn writeln_bytes(buffer: &mut Vec<u8>, line: &str) {
    buffer.extend_from_slice(line.as_bytes());
    buffer.push(b'\n');
}

// Retire only byte-identical old output; keep modified companion files for manual review.
fn retire(
    path: PathBuf,
    owner: &Path,
    generated: &str,
    obsolete: &mut Vec<(PathBuf, Vec<u8>)>,
) -> Result<()> {
    if path.try_exists()?
        && crate::project::file_type(&path)?.is_file()
        && fs::read(&path)? == generated.as_bytes()
    {
        let include = format!(
            "#include \"{}\"",
            path.file_name().unwrap_or_default().to_string_lossy()
        );
        if !read_existing(owner)?
            .split(|&b| b == b'\n')
            .any(|line| line.trim_ascii() == include.as_bytes())
        {
            return Ok(());
        }
        obsolete.push((path, generated.as_bytes().to_vec()));
    }
    Ok(())
}

pub(super) fn adapter(
    p: &Project,
    dir: &Path,
    destination: &Path,
) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    write_plugin_templates(dir, LvglVersion::V9_6, p)?;
    let mut obsolete = Vec::new();
    let pages = output_folder(dir, "UIFlowLVGL")?;
    let existing = destination.join("UIFlowLVGL");
    let mut header = String::from(
        "#pragma once\n#include \"builder_ui.h\"\n#include \"Resource/Plugin/lvgl_plugin.h\"\n#ifdef __cplusplus\nextern \"C\" {\n#endif\nvoid UIFlowLVGL(void);\n",
    );
    let mut entry = String::from("#include \"UIFlowLVGL.h\"\n");
    let mut create = String::new();
    let root_events: BTreeSet<_> = p
        .screens
        .iter()
        .filter_map(|s| firmware::event_callback(&s.data))
        .collect();
    let mut emitted = BTreeSet::new();
    for (index, screen) in p.screens.iter().enumerate() {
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
            "#pragma once\n\n/* Includes */\n#include \"builder_ui.h\"\n\n#ifdef __cplusplus\nextern \"C\" {\n#endif\n\n/* Widget handles */\n",
        );
        let mut c = String::from(
            "/* Generated page implementation. */\n#include \"UIFlowLVGL/UIFlowLVGL.h\"\n#include <string.h>\n\n/* Widget handles */\n",
        );
        let source = folder.join(format!("{name}.c"));
        let widget_code = fs::read_to_string(&source)?;
        retire(
            prior.join("builder_widgets.inc"),
            &prior.join(format!("{name}.c")),
            &widget_code,
            &mut obsolete,
        )?;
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
                bind.push_str("        lv_plugin_label_allocate_ext_attr(object);\n");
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
            }
            bind.push_str("        return;\n    }\n");
        }
        writeln!(
            c,
            "\nstatic void created(const char *screen, const char *widget, lv_obj_t *object)\n{{\n{bind}}}\n\nstatic lv_event_cb_t resolve(const char *callback)\n{{\n    (void)callback;"
        )?;
        let mut defaults = BTreeSet::new();
        h.push_str("\n/* Event callbacks */\n");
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
                defaults.insert(cb);
            }
        }
        let legacy_defaults = prior.join(format!("{name}Defaults.inc"));
        if legacy_defaults.try_exists()? {
            let mut stubs = String::new();
            for cb in &defaults {
                writeln!(stubs, "{}", legacy_callback_stub(cb))?;
            }
            retire(
                legacy_defaults,
                &prior.join(format!("{name}EventCallback.c")),
                &stubs,
                &mut obsolete,
            )?;
        }
        page_callbacks(&folder, &prior, &name, defaults)?;
        c.push_str("    return NULL;\n}\n\n/* Page construction */\n");
        c.push_str(
            widget_code
                .strip_prefix("#include \"builder_ui.h\"\n\n")
                .unwrap_or(&widget_code),
        );
        writeln!(
            c,
            "\nlv_obj_t *{name}_create(void)\n{{\n    static const builder_hooks_t hooks = {{\n        .event = resolve,\n        .created = created,\n        .screen = lv_plugin_scr_create,\n    }};\n\n    if (lv_plugin_prepare_resource(&lv_plugin_UIFlowLVGL_res) != LV_PLUG_SUCCESS) return NULL;\n    return builder_screen_{index}(NULL, &hooks);\n}}"
        )?;
        writeln!(
            h,
            "\n/* Page creation */\nlv_obj_t *{name}_create(void);\n\n#ifdef __cplusplus\n}}\n#endif"
        )?;
        retire(
            prior.join(format!("{name}Widgets.h")),
            &prior.join(format!("{name}.h")),
            &h,
            &mut obsolete,
        )?;
        let public = format!("{name}.h");
        let merged = merge_section(&prior.join(&public), &format!("{name}Widgets.h"), &h, true)?;
        fs::write(folder.join(public), merged)?;
        let mut formatted = String::with_capacity(c.len());
        for line in c.lines() {
            let spaces = line.len() - line.trim_start_matches(' ').len();
            for _ in 0..spaces / 4 {
                formatted.push('\t');
            }
            writeln!(formatted, "{}", &line[spaces / 4 * 4..])?;
        }
        fs::write(source, formatted)?;
    }

    for image in array(&p.manifest, "images")? {
        let symbol = firmware::resource_symbol(field(image, "name")?);
        writeln!(header, "extern const lv_image_dsc_t {symbol};")?;
    }
    for font in array(&p.manifest, "fonts")? {
        let symbol = firmware::resource_symbol(&firmware::font_key(font)?);
        writeln!(header, "extern const lv_font_t {symbol};")?;
    }
    firmware::resource_tables(
        p,
        "UIFlowLVGL",
        dir,
        Scope::All,
        true,
        &mut header,
        &mut entry,
    )?;
    header.push_str(
        "extern lv_plugin_res_t lv_plugin_UIFlowLVGL_res;\n#ifdef __cplusplus\n}\n#endif\n",
    );
    writeln!(
        entry,
        "void UIFlowLVGL(void) {{\n    if (lv_plugin_prepare_resource(&lv_plugin_UIFlowLVGL_res) != LV_PLUG_SUCCESS) return;\n{create}}}"
    )?;
    retire(
        existing.join("UIFlowLVGL_generated.h"),
        &existing.join("UIFlowLVGL.h"),
        &header,
        &mut obsolete,
    )?;
    retire(
        existing.join("UIFlowLVGL_generated.inc"),
        &existing.join("UIFlowLVGL.c"),
        &entry,
        &mut obsolete,
    )?;
    fs::write(
        pages.join("UIFlowLVGL.h"),
        merge_section(
            &existing.join("UIFlowLVGL.h"),
            "UIFlowLVGL_generated.h",
            &header,
            true,
        )?,
    )?;
    let main = existing.join("UIFlowLVGL.c");
    fs::write(
        pages.join("UIFlowLVGL.c"),
        merge_section(
            &main,
            "UIFlowLVGL_generated.inc",
            &entry,
            !main.try_exists()?,
        )?,
    )?;
    Ok(obsolete)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merged_page_keeps_business_code_across_exports() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path();
        let header = path.join("Photo.h");
        fs::write(
            &header,
            "#include \"PhotoWidgets.h\"\r\nvoid custom(void);\r\n",
        )?;
        fs::write(
            &header,
            merge_section(&header, "PhotoWidgets.h", "int first;", true)?,
        )?;
        let next = merge_section(&header, "PhotoWidgets.h", "int second;", true)?;
        let next = std::str::from_utf8(&next)?;
        assert!(next.contains("int second;") && next.contains("void custom(void);\r\n"));
        assert!(!next.contains("PhotoWidgets.h") && !next.contains("first"));

        let callbacks = path.join("PhotoEventCallback.c");
        fs::write(
            &callbacks,
            "#include \"Photo.h\"\n#include \"PhotoDefaults.inc\"\n",
        )?;
        fs::write(
            path.join("PhotoDefaults.inc"),
            legacy_callback_stub("on_open"),
        )?;
        page_callbacks(path, path, "Photo", BTreeSet::from(["on_open", "on_close"]))?;
        let initial = fs::read_to_string(&callbacks)?;
        assert!(!initial.contains("Defaults.inc"));
        let edited = initial.replace(
            &callback_stub("on_open"),
            "void on_open(lv_event_t *event) { business(event); }",
        );
        fs::write(&callbacks, edited)?;
        let events = BTreeSet::from(["on_open", "on_press"]);
        page_callbacks(path, path, "Photo", events.clone())?;
        let updated = fs::read_to_string(&callbacks)?;
        assert!(
            updated.contains("business(event)") && updated.contains(&callback_stub("on_press"))
        );
        assert_eq!(updated.matches("void on_open(").count(), 1);
        assert!(!updated.contains("on_close"));
        page_callbacks(path, path, "Photo", events)?;
        assert_eq!(updated, fs::read_to_string(callbacks)?);
        Ok(())
    }
}
