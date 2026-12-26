use crate::{project::Project, publish};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashSet},
    ffi::OsString,
    fs,
    path::Path,
    process::Command,
};

/// Names shown by the 2.00.6 font editor. Explicit project ranges take hexadecimal code points.
fn group(name: &str) -> Option<(u32, u32)> {
    Some(match name {
        "Ascii" | "ASCII" => (0x20, 0x7e),
        "Latin Extend-A" => (0x80, 0x17f),
        "Latin Extend-B" => (0x180, 0x217),
        "IPA Extensions" => (0x250, 0x2ab),
        "Spacing Modifiers" => (0x2b0, 0x2e9),
        "Combining Diacritical" => (0x300, 0x345),
        "Greek and Coptic" => (0x374, 0x3f3),
        "Cyrillic" => (0x401, 0x4f9),
        "Cyrillic Supplementary" => (0x500, 0x52f),
        "Armenian" => (0x531, 0x589),
        "Hebrew" => (0x591, 0x5f4),
        "Arabic" => (0x600, 0x6ff),
        "Arabic Supplement" => (0x750, 0x77f),
        "Arabic Presentation Forms-A" => (0xfb50, 0xfdff),
        "Arabic Presentation Forms-B" => (0xfe70, 0xfeff),
        "Syriac" => (0x700, 0x74a),
        "Thaana" => (0x780, 0x7b0),
        "Devanagari" => (0x900, 0x97f),
        "Devanagari Extended" => (0xa8e0, 0xa8ff),
        "Vedic Extensions" => (0x1cd0, 0x1cfa),
        "Bengali" => (0x981, 0x9fa),
        "Gurmukhi" => (0xa02, 0xa74),
        "Gujarati" => (0xa81, 0xaef),
        "Hiragana" => (0x3041, 0x309e),
        "Katakana" => (0x30a0, 0x30ff),
        "CJK Compatibility" => (0x3300, 0x33ff),
        "CJK Unified Ideographs" => (0x4e00, 0x9fff),
        _ => return None,
    })
}
fn point(s: &str) -> Result<u32> {
    let s = s.trim();
    let s = s
        .trim_start_matches("0x")
        .trim_start_matches("0X")
        .trim_start_matches("U+");
    u32::from_str_radix(s, 16).with_context(|| format!("Invalid hexadecimal code point {s}"))
}
pub fn ranges(spec: &Value, language: Option<&Value>) -> Result<Vec<(u32, u32)>> {
    let mut out: Vec<(u32, u32)> = vec![];
    if spec["include language table"].as_bool() == Some(true)
        && let Some(l) = language
    {
        let mut chars = BTreeSet::new();
        for lang in l["languages"]
            .as_array()
            .context("Invalid language table")?
        {
            for strings in lang
                .as_object()
                .context("Invalid language column")?
                .values()
            {
                for text in strings.as_array().context("Invalid translations")? {
                    chars.extend(
                        text.as_str()
                            .context("Expected string translation")?
                            .chars()
                            .map(u32::from),
                    );
                }
            }
        }
        for n in chars {
            if let Some((_, last)) = out.last_mut()
                && n - *last <= 10
            {
                *last = n;
            } else {
                out.push((n, n));
            }
        }
    }
    if let Some(groups) = spec.get("unicode range names") {
        for v in groups.as_array().context("Invalid Unicode groups")? {
            let key = v.as_str().context("Expected Unicode group name")?;
            if let Some(range) = group(key) {
                out.push(range);
            }
        }
    }
    for field in spec["custom code range"]
        .as_str()
        .unwrap_or("")
        .split([',', ';'])
        .filter(|s| !s.trim().is_empty())
    {
        let (a, b) = field.split_once('-').unwrap_or((field, field));
        let (lo, hi) = (point(a)?, point(b)?);
        ensure!(
            lo <= hi && hi <= 0x10ffff,
            "Invalid Unicode interval {field}"
        );
        out.push((lo, hi));
    }
    Ok(out)
}

fn converter() -> Command {
    if let Some(script) = std::env::var_os("LV_FONT_CONV") {
        if Path::new(&script)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("js"))
        {
            let mut cmd = Command::new("node");
            cmd.arg(script);
            return cmd;
        }
        return Command::new(script);
    }
    Command::new(if cfg!(windows) {
        "lv_font_conv.cmd"
    } else {
        "lv_font_conv"
    })
}

fn range_text(xs: &[(u32, u32)]) -> String {
    xs.iter()
        .map(|(a, b)| {
            if a == b {
                format!("{a:#x}")
            } else {
                format!("{a:#x}-{b:#x}")
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Convert supported glyphs with the same external converter used by the Qt editor.
/// Converter 1.5.3 rejects an entire font when just one requested range has no glyphs.
pub fn export(project: &Project, destination: &Path) -> Result<String> {
    let stage = publish::stage(destination)?;
    let fonts = project.manifest["fonts"]
        .as_array()
        .context("Missing font registrations")?;
    let mut seen = HashSet::new();
    let mut empty_ranges = 0;
    for spec in fonts {
        let name = spec["name"].as_str().context("Missing font name")?;
        ensure!(
            !name.is_empty()
                && !name
                    .chars()
                    .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
                && name != "."
                && name != "..",
            "Invalid font name"
        );
        let size = spec["size"].as_u64().context("Missing font size")?;
        let bpp = spec["bpp"].as_u64().context("Missing font BPP")?;
        ensure!(
            (1..=1024).contains(&size) && [1, 2, 3, 4, 8].contains(&bpp),
            "Invalid size/BPP for {name}"
        );
        let compressed = spec["compressed"].as_bool().unwrap_or(false);
        let filename = format!(
            "{name} {size} {bpp}bpp{}.bin",
            if compressed { " compressed" } else { "" }
        );
        ensure!(
            seen.insert(filename.to_lowercase()),
            "Duplicate font output: {filename}"
        );
        empty_ranges += convert_font(project, spec, &stage.path().join(&filename), false)?;
    }
    let builtin = format!("{}.bin", crate::fonts::DEFAULT_FONT);
    if seen.insert(builtin.clone()) {
        fs::write(
            stage.path().join(builtin),
            include_bytes!("../assets/fonts/montserrat-16-4bpp.bin"),
        )?;
    }
    fs::write(
        stage.path().join("Montserrat-OFL.txt"),
        crate::fonts::LICENSE,
    )?;
    publish::directory(stage.path(), destination)?;
    Ok(format!(
        "Exported {} BIN fonts, skipped {empty_ranges} intervals with no glyphs in the selected face.",
        seen.len()
    ))
}

/// Use a deterministic symbol name as the file stem for C output.
pub(crate) fn convert_font(
    project: &Project,
    spec: &Value,
    out: &Path,
    c_source: bool,
) -> Result<usize> {
    let size = spec["size"].as_u64().context("Missing pixel size")?;
    let bpp = spec["bpp"].as_u64().context("Missing bit depth")?;
    let compressed = spec["compressed"].as_bool().unwrap_or(false);
    let src = project.resource_path(spec["file path"].as_str().context("Missing font path")?)?;
    let data = fs::read(&src)?;
    let face = ttf_parser::Face::parse(&data, 0)
        .map_err(|e| anyhow::anyhow!("Invalid font {}: {e:?}", src.display()))?;
    let mut xs = ranges(spec, project.language.as_ref())?;
    let before = xs.len();
    xs.retain(|(a, b)| {
        (*a..=*b)
            .filter_map(char::from_u32)
            .any(|c| face.glyph_index(c).is_some())
    });
    let skipped = before - xs.len();
    ensure!(
        !xs.is_empty(),
        "No font glyphs selected for {}",
        out.display()
    );
    let range = range_text(&xs);

    let mut cmd = converter();
    cmd.args([
        "--format",
        if c_source { "lvgl" } else { "bin" },
        "--size",
        &size.to_string(),
        "--bpp",
        &bpp.to_string(),
        "--font",
    ])
    .arg(&src)
    .args([
        OsString::from("-r"),
        range.into(),
        OsString::from("-o"),
        out.as_os_str().to_owned(),
    ]);
    if c_source {
        cmd.args(["--lv-include", "builder_ui.h"]);
    }
    if !compressed {
        cmd.arg("--no-compress");
    }
    let result=cmd.output().context("Cannot run lv_font_conv. Install lv_font_conv or set LV_FONT_CONV to its executable or JS entry point")?;
    ensure!(
        result.status.success(),
        "Font converter failed for {}: {}",
        out.display(),
        String::from_utf8_lossy(&result.stderr)
    );
    if fs::metadata(out).map(|m| m.len()).unwrap_or(0) == 0 {
        bail!("Font converter returned no output for {}", out.display());
    }

    Ok(skipped)
}

#[test]
fn coalesces_close_language_codepoints_before_project_groups() {
    let spec = serde_json::json!({"include language table":true,"unicode range names":["Ascii"],"custom code range":"0x1f600"});
    let l = serde_json::json!({"languages":[{"EN":["AKV"]}]});
    assert_eq!(
        ranges(&spec, Some(&l)).unwrap(),
        vec![(65, 75), (86, 86), (32, 126), (0x1f600, 0x1f600)]
    );
}
