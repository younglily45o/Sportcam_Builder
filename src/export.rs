//! Version-specific standalone C export. Stage all generated files
//! before publishing them, so a bad resource cannot leave a partial export.
mod assets;
mod extra_widgets;
mod firmware;
mod fonts;
mod strings;
pub mod uiflow;
mod v9;
/// LVGL selector used by the 9.6 exporter, including separately styled child objects.
pub fn lvgl96_style_part(class: &str, id: i32) -> Option<&'static str> {
    v9::style_target(class, id).map(|(_, part)| part)
}

mod widgets;
use crate::project::LvglVersion;

use crate::project::Project;
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

pub(super) fn field<'a>(obj: &'a Value, key: &str) -> Result<&'a str> {
    obj[key]
        .as_str()
        .with_context(|| format!("expected a string in {key:?}"))
}

pub(super) fn number(obj: &Value, key: &str) -> Result<i32> {
    let n = obj[key]
        .as_i64()
        .with_context(|| format!("expected an integer in {key:?}"))?;
    Ok(i32::try_from(n)?)
}

// Numeric octal escapes have a fixed maximum length in C. UTF-8 remains
// readable in the C file, while '?' is escaped to prevent C99 trigraphs.
pub(super) fn literal(s: &str) -> Result<String> {
    ensure!(
        !s.contains('\0'),
        "embedded NUL cannot be represented in an LVGL string"
    );
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '?' => out.push_str("\\?"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_ascii_control() => write!(out, "\\{:03o}", c as u8)?,
            _ => out.push(c),
        }
    }
    out.push('"');
    Ok(out)
}

fn array<'a>(v: &'a Value, key: &str) -> Result<&'a [Value]> {
    match v.get(key) {
        None => Ok(&[]),
        Some(Value::Null) if key == "children" => Ok(&[]),
        Some(a) => a
            .as_array()
            .map(Vec::as_slice)
            .with_context(|| format!("expected an array in {key:?}")),
    }
}

pub(super) fn warn_fields(obj: &Value, allowed: &[&str], path: &str, notes: &mut BTreeSet<String>) {
    if let Some(map) = obj.as_object() {
        for k in map.keys().filter(|k| !allowed.contains(&k.as_str())) {
            notes.insert(format!("Skipped field {path}.{k}"));
        }
    }
}

fn output_folder(root: &Path, relative: &str) -> Result<PathBuf> {
    let folder = root.join(relative);
    fs::create_dir_all(&folder)?;
    Ok(folder)
}

pub fn export(project: &Project, destination: &Path) -> Result<String> {
    let version = project.lvgl_version()?;
    let modern = version == LvglVersion::V9_6;
    let stage = crate::publish::stage(destination)?;
    let relative_root = if destination
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("LVGL_SPORTCAM"))
    {
        ""
    } else {
        "LVGL_SPORTCAM"
    };
    let root = output_folder(stage.path(), relative_root)?;
    let dir = root.as_path();
    let mut notes = BTreeSet::new();
    let mut obsolete = Vec::new();
    warn_fields(
        &project.manifest,
        &[
            "project",
            "display",
            "screens",
            "images",
            "fonts",
            "language table",
        ],
        "manifest",
        &mut notes,
    );
    firmware::validate(project, "UIFlowLVGL")?;
    let image_dir = output_folder(dir, "Resource/Images")?;
    let mut images = if modern {
        fs::write(
            dir.join("LVGL-EXAMPLES-LICENSE.txt"),
            include_bytes!("../assets/LVGL-EXAMPLES-LICENSE.txt"),
        )?;
        v9::images(project, &image_dir, true)?
    } else {
        assets::export(project, &image_dir, &mut notes, true)?
    };
    images.native_page = true;
    let fonts = fonts::export(
        project,
        &output_folder(dir, "Resource/Fonts")?,
        &mut notes,
        version,
        modern,
    )?;
    strings::validate(project.language.as_ref())?;
    for font in array(&project.manifest, "fonts")? {
        images.fonts.insert(firmware::font_key(font)?);
    }
    let count = write_screens(
        project,
        &output_folder(dir, "UIFlowLVGL")?,
        &images,
        &mut notes,
        modern,
    )?;
    if modern {
        obsolete = uiflow::adapter(project, dir, &destination.join(relative_root))?;
    } else {
        assets::write_palette(project, dir)?;
        firmware::write_adapter(project, dir)?;
        write_plugin_templates(dir, version, project)?;
    }
    retire_legacy_dispatch(&destination.join(relative_root), &mut obsolete)?;
    let summary = format!(
        "LVGL {} UIFlowLVGL C export: {} screens, {count} widgets, {} images, {fonts} fonts. {} export notes; see EXPORT.txt.",
        version.as_str(),
        project.screens.len(),
        images.len(),
        notes.len()
    );
    let guide = if modern { uiflow::GUIDE } else { INCLUDE_GUIDE };
    let mut report = format!("{summary}\n\n{guide}");
    for note in notes {
        writeln!(report, "- {note}")?;
    }
    fs::write(dir.join("EXPORT.txt"), report)?;
    crate::publish::directory_pruning(stage.path(), destination, &obsolete)?;
    Ok(summary)
}

fn write_plugin_templates(root: &Path, version: LvglVersion, project: &Project) -> Result<()> {
    let target = output_folder(root, "Resource/Plugin")?;
    macro_rules! files {
        ($version:literal, $($file:literal),+) => {
            $(fs::write(target.join($file), include_bytes!(concat!("../assets/plugin/", $version, "/", $file)))?;)+
        };
    }
    match version {
        LvglVersion::V9_6 => {
            files!(
                "lvgl96",
                "lvgl_plugin.h",
                "lv_plugin_common.h",
                "lv_plugin_common.c",
                "lv_plugin_menu.h",
                "lv_plugin_menu.c",
                "lv_ui_scale.h",
                "lv_ui_scale.c"
            );
            let resolution = &project.manifest["display"]["resolution"];
            let width = number(resolution, "width")?;
            let height = number(resolution, "height")?;
            ensure!(
                width > 0 && height > 0,
                "invalid project display resolution"
            );
            let layout = include_str!("../assets/plugin/lvgl96/lv_ui_layout.h")
                .replace("@WIDTH@", &width.to_string())
                .replace("@HEIGHT@", &height.to_string());
            fs::write(target.join("lv_ui_layout.h"), layout)?;
        }
        LvglVersion::V7 => {
            files!(
                "lvgl7",
                "lvgl_plugin.h",
                "lv_plugin_common.h",
                "lv_plugin_common.c",
                "lv_plugin_menu.h",
                "lv_plugin_menu.c"
            );
        }
    }
    Ok(())
}

fn write_screens(
    project: &Project,
    dir: &Path,
    images: &assets::Images,
    notes: &mut BTreeSet<String>,
    modern: bool,
) -> Result<usize> {
    let palette = if modern {
        Default::default()
    } else {
        assets::palette_colors(project)?
    };
    let mut screen_names = BTreeSet::new();
    let mut count = 0;
    let mut image_sizes = crate::image_size::ImageSizes::new(project);
    for (i, screen) in project.screens.iter().enumerate() {
        let mut data = screen.data.clone();
        if let Some(nodes) = data.get_mut("widgets") {
            image_sizes.apply(nodes);
        }
        let name = field(&screen.data, "name")?;
        ensure!(screen_names.insert(name), "duplicate screen {name:?}");
        data["name"] = uiflow::screen_symbol(name).into();
        let (code, n) = (if modern {
            v9::screen(&data, i, images, notes, true)
        } else {
            widgets::screen(&data, i, images, notes, &palette)
        })
        .with_context(|| format!("export screen {}", screen.path))?;
        let symbol = uiflow::screen_symbol(name);
        let path = output_folder(dir, &symbol)?.join(format!("{symbol}.c"));
        fs::write(path, code)?;
        count += n;
    }
    Ok(count)
}

// Only retire files whose entire contents match the former generator.
fn retire_legacy_dispatch(root: &Path, obsolete: &mut Vec<(PathBuf, Vec<u8>)>) -> Result<()> {
    let header = root.join("builder_ui.h");
    if header.try_exists()? {
        let data = fs::read(&header)?;
        ensure!(
            data == HEADER.as_bytes() || data == v9::HEADER.as_bytes(),
            "Existing {} has custom contents. Export to a fresh directory.",
            header.display()
        );
        obsolete.push((header, data));
    }
    let dispatcher = root.join("UIFlowLVGL/builder_ui.c");
    if dispatcher.try_exists()? {
        let source = fs::read_to_string(&dispatcher)?;
        let mut expected = String::from("#include \"builder_ui.h\"\n#include <string.h>\n\n");
        let mut branches = String::new();
        for (i, line) in source
            .lines()
            .filter(|l| l.starts_with("    if (strcmp(name, "))
            .enumerate()
        {
            let branch = format!(") == 0) return builder_screen_{i}(language, hooks);");
            let literal = line
                .strip_prefix("    if (strcmp(name, ")
                .and_then(|s| s.strip_suffix(&branch));
            ensure!(
                literal
                    .is_some_and(|s| s.starts_with('"') && s.ends_with('"') && !s.contains(");")),
                "Custom dispatcher at {}",
                dispatcher.display()
            );
            writeln!(
                expected,
                "lv_obj_t *builder_screen_{i}(const char *, const builder_hooks_t *);"
            )?;
            writeln!(branches, "{line}")?;
        }
        writeln!(
            expected,
            "\nlv_obj_t *builder_screen_create(const char *name, const char *language, const builder_hooks_t *hooks) {{\n    (void)language; (void)hooks;\n    if (!name) return NULL;\n{branches}    return NULL;\n}}"
        )?;
        ensure!(
            expected == source,
            "Existing {} has custom contents. Export to a fresh directory.",
            dispatcher.display()
        );
        obsolete.push((dispatcher, source.into_bytes()));
    }
    Ok(())
}

const HEADER: &str = r#"#ifndef SPORTCAM_BUILDER_UI_H
#define SPORTCAM_BUILDER_UI_H
#include "lvgl/lvgl.h"
#ifdef __cplusplus
extern "C" {
#endif

#if LV_COLOR_DEPTH == 8
#define BUILDER_STYLE_COLOR(index, rgb) ((lv_color_t){ .full = (index) })
#else
#define BUILDER_STYLE_COLOR(index, rgb) lv_color_hex(rgb)
#endif

typedef struct {
    lv_event_cb_t (*event)(const char *callback_name);
    void (*created)(const char *screen_name, const char *widget_name, lv_obj_t *object);
    const lv_font_t *(*font)(const char *font_name);
    lv_obj_t *(*screen)(void);
} builder_hooks_t;

lv_obj_t *builder_screen_create(const char *name, const char *language, const builder_hooks_t *hooks);
const lv_img_dsc_t *builder_image(const char *name);
const lv_img_dsc_t *builder_button_frame(const char *name);
const lv_font_t *builder_font(const char *name, const builder_hooks_t *hooks);
const char *builder_text(const char *language, const char *id, const char *fallback);
const char *builder_language_font(const char *language, const char *string_id, unsigned type);
#ifdef __cplusplus
}
#endif
#endif
"#;
const INCLUDE_GUIDE: &str = "Compile the C sources under UIFlowLVGL/ and Resource/ with the Novatek LVGL 7 SDK. Add LVGL_SPORTCAM and the directory containing lvgl/lvgl.h to the include paths. Initialize UIFlowLVGL() after the display. Compile the two Resource/Plugin C sources once. Set BUILDER_DEFAULT_CALLBACKS=1 to use the generated callback templates, or supply callbacks in your application. The display color depth must match the project. Indexed projects use Resource/Palette/palette.c.\n\n";

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn full_export_uses_one_root_for_both_destination_choices() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut p = Project::create(&temp.path().join("Demo.sqlite"), "Demo", 320, 240)?;
        p.screens[0].data["event callback"] = json!("on_screen_event");
        let dest = temp.path().join("out");
        export(&p, &dest)?;
        let camera = dest.join("LVGL_SPORTCAM");
        export(&p, &camera)?;
        for file in [
            "UIFlowLVGL/UIFlowLVGL.c",
            "UIFlowLVGL/Screen_1/Screen_1.c",
            "UIFlowLVGL/Screen_1/Screen_1EventCallback.c",
            "UIFlowLVGL/UIFlowLVGL.h",
            "Resource/Plugin/lv_plugin_common.c",
            "Resource/Images/images.c",
        ] {
            assert!(camera.join(file).is_file(), "{file}");
        }
        assert!(
            !camera.join("builder_ui.h").exists()
                && !camera.join("UIFlowLVGL/builder_ui.c").exists()
        );
        assert!(
            !camera.join("LVGL_SPORTCAM").exists()
                && !camera.join("ui").exists()
                && !camera.join("firmware").exists()
        );
        Ok(())
    }

    #[test]
    fn legacy_project_name_does_not_override_version_and_reexport_retires_dispatcher() -> Result<()>
    {
        let temp = tempfile::tempdir()?;
        let mut project = Project::create(
            &temp.path().join("UIFlowLVGL.sqlite"),
            "UIFlowLVGL",
            320,
            240,
        )?;
        project.manifest["project"]
            .as_object_mut()
            .unwrap()
            .remove("lvgl version");
        let out = temp.path().join("LVGL_SPORTCAM");
        let pages = out.join("UIFlowLVGL");
        fs::create_dir_all(&pages)?;
        fs::write(out.join("builder_ui.h"), HEADER)?;
        fs::write(
            pages.join("builder_ui.c"),
            "#include \"builder_ui.h\"\n#include <string.h>\n\nlv_obj_t *builder_screen_0(const char *, const builder_hooks_t *);\n\nlv_obj_t *builder_screen_create(const char *name, const char *language, const builder_hooks_t *hooks) {\n    (void)language; (void)hooks;\n    if (!name) return NULL;\n    if (strcmp(name, \"Screen_1\") == 0) return builder_screen_0(language, hooks);\n    return NULL;\n}\n",
        )?;
        assert!(export(&project, &out)?.starts_with("LVGL 7 "));
        assert!(!out.join("builder_ui.h").exists() && !pages.join("builder_ui.c").exists());
        let page = fs::read_to_string(pages.join("Screen_1/Screen_1.c"))?;
        assert!(page.contains("Screen_1_create(void)") && !page.contains("builder_screen_"));
        Ok(())
    }

    #[test]
    fn exports_preserve_png_alpha_and_publish_only_after_success() -> Result<()> {
        let work = tempfile::tempdir()?;
        let root = work.path().join("source");
        let mut p = Project::create(&root.join("Demo.lvglp"), "Demo", 320, 240)?;
        p.manifest["display"]["color depth"] = json!(32);
        p.manifest["images"] = json!([{"name":"icon","filename":"icon.png","colorFormat":"RGBA"}]);
        let rgba = image::RgbaImage::from_raw(2, 1, vec![17, 34, 51, 0, 68, 85, 102, 127]).unwrap();
        rgba.save(root.join("icon.png"))?;
        let out = work.path().join("images");
        export(&p, &out)?;
        let code = fs::read_to_string(out.join("LVGL_SPORTCAM/Resource/Images/images.c"))?;
        assert!(code.contains(r"\x33\x22\x11\x00\x66\x55\x44\x7f"));
        assert!(code.contains("LV_IMG_USE_RAW_DATA"));
        assert!(!out.join("ui/screens").exists() && !out.join("ui/languages").exists());
        fs::write(out.join("keep.txt"), "keep")?;
        fs::write(
            out.join("LVGL_SPORTCAM/Resource/Images/images.c"),
            "obsolete",
        )?;
        export(&p, &out)?;
        assert_eq!(
            fs::read_to_string(out.join("LVGL_SPORTCAM/Resource/Images/images.c"))?,
            code
        );
        assert_eq!(fs::read_to_string(out.join("keep.txt"))?, "keep");
        p.manifest["images"][0]["filename"] = json!("missing.png");
        let failed = work.path().join("failed");
        assert!(export(&p, &failed).is_err());
        assert!(!failed.exists());
        Ok(())
    }
}
