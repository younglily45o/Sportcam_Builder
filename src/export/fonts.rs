use super::*;
use ab_glyph::{Font, FontRef, ScaleFont};
use std::io::{BufWriter, Write};

fn rasterize(
    font: &FontRef<'_>,
    size: i32,
    bpp: u8,
    chars: &BTreeSet<char>,
    version: LvglVersion,
    file: &mut impl Write,
) -> Result<(usize, bool)> {
    // ab_glyph measures its scale in ascender-to-descender height. Convert the
    // editor's pixels-per-em to that scale before computing glyph bounds.
    let scale = size as f32 * font.height_unscaled()
        / font.units_per_em().context("font has no em size")?;
    let scaled = font.as_scaled(scale);
    let mut bitmap = Vec::new();
    let mut metrics = String::from("    {0},\n");
    let mut glyphs = Vec::new();
    let mut missing = 0;
    let mut large = false;
    for &c in chars {
        let glyph = scaled.scaled_glyph(c);
        if glyph.id.0 == 0 {
            missing += 1;
            continue;
        }
        let advance = (scaled.h_advance(glyph.id) * 16.0).round() as i32;
        let start = bitmap.len();
        let mut w = 0;
        let mut h = 0;
        let mut x = 0;
        let mut y = 0;
        if let Some(outline) = scaled.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            w = bounds.width() as usize;
            h = bounds.height() as usize;
            x = bounds.min.x as i32;
            y = -(bounds.max.y as i32);
            let bits = w * h * usize::from(bpp);
            bitmap.resize(start + bits.div_ceil(8), 0);
            let maximum = (1u32 << bpp) - 1;
            outline.draw(|px, py, coverage| {
                let offset = (py as usize * w + px as usize) * usize::from(bpp);
                let intensity = (coverage.clamp(0.0, 1.0) * maximum as f32).round() as u8;
                bitmap[start + offset / 8] |= intensity << (8 - usize::from(bpp) - offset % 8);
            });
        }
        ensure!(
            w <= u16::MAX.into()
                && h <= u16::MAX.into()
                && i16::try_from(x).is_ok()
                && i16::try_from(y).is_ok()
                && (0..1 << 28).contains(&advance)
                && u32::try_from(start).is_ok(),
            "glyph U+{:04X} exceeds LVGL font limits",
            c as u32
        );
        large |= w > 255
            || h > 255
            || i8::try_from(x).is_err()
            || i8::try_from(y).is_err()
            || advance >= 4096
            || start >= 1 << 20;
        writeln!(
            metrics,
            "    {{ .bitmap_index = {start}, .adv_w = {advance}, .box_w = {w}, .box_h = {h}, .ofs_x = {x}, .ofs_y = {y} }},"
        )?;
        glyphs.push(c as u32);
    }
    ensure!(
        !glyphs.is_empty() && glyphs.len() < 65535,
        "font has no requested glyphs or too many glyphs"
    );
    if large {
        writeln!(
            file,
            "#if !LV_FONT_FMT_TXT_LARGE\n#error Enable_LV_FONT_FMT_TXT_LARGE_for_this_font\n#endif"
        )?;
    }
    writeln!(file, "static const uint8_t bitmap[] =")?;
    assets::bytes(file, &bitmap)?;
    writeln!(
        file,
        ";\nstatic const lv_font_fmt_txt_glyph_dsc_t glyphs[] = {{\n{metrics}}};"
    )?;
    let mut cmaps = String::new();
    let mut cursor = 0;
    while cursor < glyphs.len() {
        let start = glyphs[cursor];
        let length = glyphs[cursor..].partition_point(|x| x - start < 65535);
        let offsets = &glyphs[cursor..cursor + length];
        let span = offsets.last().unwrap() - start + 1;
        writeln!(file, "static const uint16_t offsets_{cursor}[] = {{")?;
        for row in offsets.chunks(16) {
            for cp in row {
                write!(file, "{},", cp - start)?;
            }
            writeln!(file)?;
        }
        writeln!(file, "}};")?;
        writeln!(
            cmaps,
            "    {{ .range_start = {start}, .range_length = {span}, .glyph_id_start = {}, .unicode_list = offsets_{cursor}, .list_length = {length}, .type = LV_FONT_FMT_TXT_CMAP_SPARSE_TINY }},",
            cursor + 1
        )?;
        cursor += length;
    }
    let baseline = (-scaled.descent()).ceil() as i32;
    let height = scaled.ascent().ceil() as i32 + baseline;
    let bitmap_flag = if version == LvglVersion::V9_6 {
        ".static_bitmap = 1, "
    } else {
        ""
    };
    writeln!(
        file,
        "static const lv_font_fmt_txt_cmap_t maps[] = {{\n{cmaps}}};\nstatic lv_font_fmt_txt_dsc_t descriptor = {{ .glyph_bitmap = bitmap, .glyph_dsc = glyphs, .cmaps = maps, .cmap_num = sizeof(maps)/sizeof(maps[0]), .bpp = {bpp} }};\nconst lv_font_t BUILDER_FONT = {{ .get_glyph_dsc = lv_font_get_glyph_dsc_fmt_txt, .get_glyph_bitmap = lv_font_get_bitmap_fmt_txt, .line_height = {height}, .base_line = {baseline}, .dsc = &descriptor, {bitmap_flag}}};"
    )?;
    Ok((missing, large))
}

pub(super) fn export(
    project: &Project,
    dir: &Path,
    notes: &mut BTreeSet<String>,
    version: LvglVersion,
    native_only: bool,
) -> Result<usize> {
    let mut names = BTreeSet::new();
    let mut declarations = String::from("#include <string.h>\n");
    let mut matches = String::new();
    for (i, spec) in array(&project.manifest, "fonts")?.iter().enumerate() {
        let name = field(spec, "name")?;
        let size = number(spec, "size")?;
        ensure!(
            (1..=255).contains(&size),
            "font size {size} outside supported range"
        );
        let bpp = u8::try_from(number(spec, "bpp")?)?;
        ensure!(
            [1, 2, 3, 4, 8].contains(&bpp),
            "unsupported font bit depth {bpp}"
        );
        let compressed = spec["compressed"] == true;
        let key = format!(
            "{name} {size} {bpp}bpp{}",
            if compressed { " compressed" } else { "" }
        );
        ensure!(names.insert(key.clone()), "duplicate font face {key:?}");

        warn_fields(
            spec,
            &[
                "name",
                "size",
                "bpp",
                "compressed",
                "file path",
                "unicode range names",
                "include language table",
                "custom code range",
            ],
            "font",
            notes,
        );
        let symbol = if native_only {
            firmware::resource_symbol(&key)
        } else {
            format!("builder_font_{i}")
        };
        if !native_only && std::env::var_os("LV_FONT_CONV").is_some() {
            let converted = dir.join(format!("builder_font_{i}.c"));
            let skipped = crate::fontbin::convert_font(project, spec, &converted, true)?;
            fs::rename(converted, dir.join(format!("font_{i}.c")))?;
            notes.insert(format!(
                "Font {key:?} used lv_font_conv, skipping {skipped} empty ranges."
            ));
        } else {
            if compressed {
                notes.insert(format!("Font {key:?} exported without compression."));
            }
            let path = project.resource_path(field(spec, "file path")?)?;
            let data = fs::read(&path).with_context(|| format!("read font {}", path.display()))?;
            let font = FontRef::try_from_slice(&data)
                .with_context(|| format!("parse {}", path.display()))?;
            let filename = if native_only {
                ensure!(
                    !symbol.eq_ignore_ascii_case("fonts"),
                    "font filename conflicts with fonts.c"
                );
                format!("{symbol}.c")
            } else {
                format!("font_{i}.c")
            };
            let mut file = BufWriter::new(fs::File::create(dir.join(filename))?);
            writeln!(
                file,
                "#include \"builder_ui.h\"\n#define BUILDER_FONT {symbol}"
            )?;
            let chars = crate::fontbin::ranges(spec, project.language.as_ref())?
                .into_iter()
                .flat_map(|(lo, hi)| lo..=hi)
                .filter_map(char::from_u32)
                .filter(|c| !c.is_control())
                .collect();
            let native_bpp = if bpp == 3 {
                notes.insert(format!("Font {key:?} uses 4bpp in native C because LVGL only accepts 3bpp with compression."));
                4
            } else {
                bpp
            };
            let (missing, large) = rasterize(&font, size, native_bpp, &chars, version, &mut file)
                .with_context(|| format!("rasterize {key}"))?;
            file.flush()?;
            if large {
                notes.insert(format!(
                    "Font {key:?} requires LV_FONT_FMT_TXT_LARGE=1 in the target SDK."
                ));
            }
            if missing > 0 {
                notes.insert(format!(
                    "Font {key:?} has no glyph for {missing} of {} requested characters.",
                    chars.len()
                ));
            }
        }
        writeln!(declarations, "extern const lv_font_t {symbol};")?;
        writeln!(
            matches,
            "    if (strcmp(name, {}) == 0) return &{symbol};",
            literal(&key)?
        )?;
    }
    let mut file = BufWriter::new(fs::File::create(dir.join("fonts.c"))?);
    writeln!(
        file,
        "#include \"builder_ui.h\"\n#define BUILDER_FONT sportcam_builtin_font"
    )?;
    let font = FontRef::try_from_slice(crate::fonts::MONTSERRAT)?;
    let chars = font
        .codepoint_ids()
        .map(|(_, ch)| ch)
        .filter(|ch| !ch.is_control())
        .collect();
    rasterize(&font, 16, 4, &chars, version, &mut file)?;
    fs::write(dir.join("Montserrat-OFL.txt"), crate::fonts::LICENSE)?;
    names.insert(crate::fonts::DEFAULT_FONT.to_owned());

    writeln!(
        declarations,
        "const lv_font_t *builder_font(const char *name, const builder_hooks_t *hooks) {{\n    if (!name) return NULL;\n    if (hooks && hooks->font) {{\n        const lv_font_t *override = hooks->font(name);\n        if (override) return override;\n    }}\n{matches}    return &sportcam_builtin_font;\n}}"
    )?;
    file.write_all(declarations.as_bytes())?;
    file.flush()?;
    if let Some(lang) = &project.language {
        let mut absent = BTreeSet::new();
        for row in array(lang, "font names")? {
            for s in row.as_array().context("invalid font row")? {
                if let Some(font) = s.as_str()
                    && !font.is_empty()
                    && !names.contains(font)
                {
                    absent.insert(font);
                }
            }
        }
        if !absent.is_empty() {
            notes.insert(format!(
                "These language font names fall back to the built-in Montserrat 16 4bpp unless overridden by hooks.font: {}",
                absent.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
    }
    Ok(names.len())
}
