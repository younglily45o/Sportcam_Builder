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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    All,
    Screens,
    Images,
    Fonts,
    Palette,
    Languages,
}

impl Scope {
    fn includes(self, part: Self) -> bool {
        self == Self::All || self == part
    }
}

fn output_folder(root: &Path, relative: &str) -> Result<PathBuf> {
    let folder = root.join(relative);
    fs::create_dir_all(&folder)?;
    Ok(folder)
}

pub fn export(project: &Project, destination: &Path) -> Result<String> {
    export_scope(project, destination, Scope::All)
}

pub fn export_scope(project: &Project, destination: &Path, scope: Scope) -> Result<String> {
    write_export(project, destination, scope, false)
}

fn write_export(
    project: &Project,
    destination: &Path,
    scope: Scope,
    uiflow: bool,
) -> Result<String> {
    let version = if uiflow {
        LvglVersion::V9_6
    } else {
        project.lvgl_version()?
    };
    let stage = crate::publish::stage(destination)?;
    // Stage the entire tree so a first export can also create the chosen parent.
    let nested = uiflow
        && !destination
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("LVGL_SPORTCAM"));
    let relative_root = if nested { "LVGL_SPORTCAM" } else { "" };
    let root = output_folder(stage.path(), relative_root)?;
    let dir = root.as_path();
    let layout = |generic, camera| if uiflow { camera } else { generic };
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
    let modern = version == LvglVersion::V9_6;
    ensure!(
        !modern || scope != Scope::Palette,
        "Novatek display palette export requires LVGL 7"
    );
    if modern && (scope.includes(Scope::Images) || scope.includes(Scope::Screens)) {
        fs::write(
            dir.join("LVGL-EXAMPLES-LICENSE.txt"),
            include_bytes!("../assets/LVGL-EXAMPLES-LICENSE.txt"),
        )?;
    }
    let adapter = if modern {
        None
    } else {
        Some(firmware::validate(
            project,
            field(&project.manifest["project"], "name")?,
            false,
        ))
    };
    let mut images = assets::Images::new();
    if scope.includes(Scope::Images) {
        let folder = output_folder(dir, layout("ui/images", "Resource/Images"))?;
        images = if modern {
            v9::images(project, &folder, uiflow)?
        } else {
            assets::export(
                project,
                &folder,
                &mut notes,
                adapter.as_ref().is_some_and(Result::is_ok),
            )?
        };
    } else if scope == Scope::Screens {
        for spec in array(&project.manifest, "images")? {
            let filename = field(spec, "filename")?;
            let gif = if modern {
                image::ImageReader::open(project.resource_path(filename)?)?
                    .with_guessed_format()?
                    .format()
                    == Some(image::ImageFormat::Gif)
            } else {
                filename.to_lowercase().ends_with(".gif")
            };
            images.insert(field(spec, "name")?.to_owned(), gif);
        }
    }
    let fonts = if scope.includes(Scope::Fonts) {
        fonts::export(
            project,
            &output_folder(dir, layout("ui/fonts", "Resource/Fonts"))?,
            &mut notes,
            version,
            uiflow,
        )?
    } else {
        0
    };
    if scope.includes(Scope::Languages) {
        strings::export(
            project.language.as_ref(),
            &output_folder(dir, layout("ui/languages", "Resource/Languages"))?,
        )?;
    }
    let widget_count = if scope.includes(Scope::Screens) {
        write_screens(
            project,
            &output_folder(dir, layout("ui/screens", "UIFlowLVGL"))?,
            &images,
            &mut notes,
            modern,
            uiflow,
        )?
    } else {
        0
    };
    let palette = if !modern && scope.includes(Scope::Palette) {
        assets::write_palette(project, dir)?
    } else {
        0
    };
    if scope == Scope::Palette {
        ensure!(
            palette > 0,
            "This project has no display palette table. Import a palette before exporting."
        );
    } else {
        fs::write(
            output_folder(dir, layout("ui/include", ""))?.join("builder_ui.h"),
            if modern { v9::HEADER } else { HEADER },
        )?;
        if uiflow {
            obsolete = uiflow::adapter(project, dir, &destination.join(relative_root))?;
        } else if let Some(adapter) = adapter {
            match adapter {
                Ok(()) => {
                    firmware::write_adapter(project, dir, scope)?;
                    if scope == Scope::All {
                        write_plugin_templates(&dir.join("firmware"), version, project)?;
                    }
                }
                Err(error) => {
                    notes.insert(format!("Firmware adapter omitted: {error:#}"));
                }
            }
        }
    }
    let target = if uiflow {
        "9.6 UIFlowLVGL"
    } else {
        version.as_str()
    };
    let description = match scope {
        Scope::All => format!(
            "LVGL {target} C export: {} screens, {widget_count} widgets, {} images, {fonts} fonts",
            project.screens.len(),
            images.len()
        ),
        Scope::Screens => format!(
            "LVGL {target} screen export: {} screens, {widget_count} widgets",
            project.screens.len()
        ),
        Scope::Images => format!("LVGL {target} image export: {} images", images.len()),
        Scope::Fonts => format!("LVGL {target} font export: {fonts} fonts"),
        Scope::Languages => format!(
            "LVGL {target} language export: {} language columns",
            project
                .language
                .as_ref()
                .and_then(|l| l["languages"].as_array())
                .map_or(0, Vec::len)
        ),
        Scope::Palette => format!("Novatek display palette: {palette} entries"),
    };
    let summary = format!(
        "{description}. {} export notes; see EXPORT.txt.",
        notes.len()
    );
    let mut report = format!("{summary}\n\n");
    if !modern && scope != Scope::All && scope != Scope::Palette {
        report.push_str("Partial export: overlay the generated files onto a complete export of the same project and directory layout, then rebuild. After deleting or renaming screens or resources, use a fresh full export to remove obsolete C files. The aggregate firmware registration files carry current resource IDs. If another resource category also changed, export that category or use All.\n\n");
    }
    if scope != Scope::Palette {
        report.push_str(if uiflow {
            uiflow::GUIDE
        } else if modern {
            v9::GUIDE
        } else {
            INCLUDE_GUIDE
        });
    }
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
    uiflow: bool,
) -> Result<usize> {
    let mut factories = String::from("#include \"builder_ui.h\"\n#include <string.h>\n\n");
    let palette = if modern {
        Default::default()
    } else {
        assets::palette_colors(project)?
    };
    let mut branches = String::new();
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
        let (code, n) = (if modern {
            v9::screen(&data, i, images, notes, uiflow)
        } else {
            widgets::screen(&data, i, images, notes, &palette)
        })
        .with_context(|| format!("export screen {}", screen.path))?;
        let path = if uiflow {
            let symbol = uiflow::screen_symbol(name);
            output_folder(dir, &symbol)?.join(format!("{symbol}.c"))
        } else {
            dir.join(format!("screen_{i}.c"))
        };
        fs::write(path, code)?;
        count += n;
        writeln!(
            factories,
            "lv_obj_t *builder_screen_{i}(const char *, const builder_hooks_t *);"
        )?;
        writeln!(
            branches,
            "    if (strcmp(name, {}) == 0) return builder_screen_{i}(language, hooks);",
            literal(name)?
        )?;
    }
    writeln!(
        factories,
        "\nlv_obj_t *builder_screen_create(const char *name, const char *language, const builder_hooks_t *hooks) {{\n    (void)language; (void)hooks;\n    if (!name) return NULL;\n{branches}    return NULL;\n}}"
    )?;
    fs::write(dir.join("builder_ui.c"), factories)?;
    Ok(count)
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
const INCLUDE_GUIDE: &str = r#"Compile the .c files under ui/ recursively as UTF-8 C99 alongside Novatek LVGL 7.
Add ui/include/ to the include path for builder_ui.h. Page factories are in ui/screens/,
image data in ui/images/, fonts in ui/fonts/, and language lookups in ui/languages/.
Set LV_COLOR_DEPTH to the project's export depth. Initialize the display at the project's
resolution. To open a screen, call builder_screen_create(screen_name, language, hooks)
and pass the non-NULL result to lv_scr_load. Delete it with lv_obj_del after loading another screen.
Language is a project code such as EN. NULL selects the first language. Recreate the screen
to switch languages. builder_text also exposes the translated strings to application code.
Pass NULL hooks for a static preview. Implement hooks.event to resolve firmware callbacks,
hooks.created to record widget handles (valid until deletion), and hooks.font for firmware fonts.
Standalone factories use LVGL screen objects and these hooks in place of the vendor plugin ABI.
Bindings and resource names are looked up by their original UTF-8 strings.
Still images contain all four compile-time color-depth branches. Eight-bit targets use palette
indices, 16-bit targets use little-endian RGB565, 24-bit targets use RGB565 + alpha, and
32-bit targets use BGRA. Novatek uses chroma-keyed descriptors for 8/16-bit projects.
For indexed display output, use the project's firmware/Resource/Palette/palette.c on the board.
Define LV_IMG_USE_RAW_DATA=1 to embed the original PNG/JPEG streams instead; initialize the corresponding Novatek 7.11.2+ decoders.
If firmware/ is present, it contains Novatek screen factories, resource tables and the aggregate project entry point.
To use the adapter compile the ui/ and firmware/ C sources together.
Add ui/include/ and firmware/ to include paths. A full firmware export includes firmware/Resource/Plugin.
Compile its two C sources once. On POSIX targets compiling under strict C99, enable
strdup with -D_POSIX_C_SOURCE=200809L. With application-owned callbacks, leave
BUILDER_DEFAULT_CALLBACKS unset. For the generated defaults, compile the *EventCallback.c files beside their screen sources
in firmware/<project>/<screen>/ with -DBUILDER_DEFAULT_CALLBACKS=1 to supply all screen and widget callback implementations.
The screen defaults wait for non-Enter key release on the active input device. Widget defaults
are empty. Copy individual template functions into your application when adding custom behavior.
When migrating from firmware/default_callbacks/, remove the old generated sources from the build
and preserve any application edits before replacing templates.
Select either your previous generated UI and resources or this export to avoid duplicate symbols.
By default the native rasterizer emits uncompressed fonts without kerning or hinting.
Set LV_FONT_CONV to the converter executable or JS entry point to use its rasterizer and compression.
Unresolved font names use the current LVGL theme or a matching enabled built-in font.
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn full_and_partial_exports_share_the_same_layout() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut project = Project::create(&temp.path().join("Demo.sqlite"), "Demo", 320, 240)?;
        project.manifest["display"]["palette table"] = json!([
            {"index": 0, "color": {"red": 0, "green": 0, "blue": 0, "alpha": 255}}
        ]);
        project.screens[0].data["event callback"] = json!("on_screen_event");
        let callback = "firmware/Demo/Screen_1/Screen_1EventCallback.c";
        let full = temp.path().join("full");
        export(&project, &full)?;
        for (scope, relative) in [
            (Scope::Screens, "ui/screens/screen_0.c"),
            (Scope::Images, "ui/images/images.c"),
            (Scope::Fonts, "ui/fonts/fonts.c"),
            (Scope::Languages, "ui/languages/languages.c"),
            (Scope::Palette, "firmware/Resource/Palette/palette.c"),
        ] {
            let partial = temp.path().join(format!("{scope:?}"));
            export_scope(&project, &partial, scope)?;
            assert_eq!(
                fs::read(full.join(relative))?,
                fs::read(partial.join(relative))?
            );
            if scope == Scope::Screens {
                assert_eq!(
                    fs::read(full.join(callback))?,
                    fs::read(partial.join(callback))?
                );
            } else {
                assert!(!partial.join(callback).exists());
            }
            assert!(!partial.join("firmware/default_callbacks").exists());
            assert_eq!(
                partial.join("ui/include/builder_ui.h").is_file(),
                scope != Scope::Palette
            );
        }
        assert!(!full.join("firmware/default_callbacks").exists());
        assert!(
            full.join("firmware/Resource/Plugin/lv_plugin_common.c")
                .is_file()
        );
        assert!(
            full.join("firmware/Resource/Plugin/lv_plugin_menu.c")
                .is_file()
        );
        assert!(full.join("firmware/Demo/Demo.h").is_file());
        assert!(full.join("ui/screens/builder_ui.c").is_file());
        assert!(fs::read_dir(&full)?.all(|entry| {
            let path = entry.unwrap().path();
            path.is_dir() || path.file_name().unwrap() == "EXPORT.txt"
        }));
        Ok(())
    }

    #[test]
    fn partial_exports_preserve_png_alpha_and_publish_only_after_success() -> Result<()> {
        let work = tempfile::tempdir()?;
        let root = work.path().join("source");
        let mut p = Project::create(&root.join("Demo.lvglp"), "Demo", 320, 240)?;
        p.manifest["display"]["color depth"] = json!(32);
        p.manifest["images"] = json!([{"name":"icon","filename":"icon.png","colorFormat":"RGBA"}]);
        let rgba = image::RgbaImage::from_raw(2, 1, vec![17, 34, 51, 0, 68, 85, 102, 127]).unwrap();
        rgba.save(root.join("icon.png"))?;
        let out = work.path().join("images");
        export_scope(&p, &out, Scope::Images)?;
        let code = fs::read_to_string(out.join("ui/images/images.c"))?;
        assert!(code.contains(r"\x33\x22\x11\x00\x66\x55\x44\x7f"));
        assert!(code.contains("LV_IMG_USE_RAW_DATA"));
        assert!(!out.join("ui/screens").exists() && !out.join("ui/languages").exists());
        fs::write(out.join("keep.txt"), "keep")?;
        fs::write(out.join("ui/images/images.c"), "obsolete")?;
        export_scope(&p, &out, Scope::Images)?;
        assert_eq!(fs::read_to_string(out.join("ui/images/images.c"))?, code);
        assert_eq!(fs::read_to_string(out.join("keep.txt"))?, "keep");
        p.manifest["images"][0]["filename"] = json!("missing.png");
        let failed = work.path().join("failed");
        assert!(export_scope(&p, &failed, Scope::Images).is_err());
        assert!(!failed.exists());
        export_scope(&p, &work.path().join("languages"), Scope::Languages)?;
        Ok(())
    }
}
