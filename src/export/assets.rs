use super::*;
use std::collections::BTreeMap;
use std::io::{BufWriter, Write};

#[derive(Default)]
pub(super) struct Images {
    registered: BTreeMap<String, bool>,
    pub native_page: bool,
    pub fonts: BTreeSet<String>,
}

impl Images {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn get(&self, name: &str) -> Option<&bool> {
        self.registered.get(name)
    }
    pub fn contains_key(&self, name: &str) -> bool {
        self.registered.contains_key(name)
    }
    pub fn len(&self) -> usize {
        self.registered.len()
    }
    pub fn insert(&mut self, name: String, gif: bool) -> Option<bool> {
        self.registered.insert(name, gif)
    }

    pub fn image_ref(&self, name: &str, frame: bool) -> Result<String> {
        if self.native_page {
            if self.get(name) == Some(&true) {
                let resource = if frame {
                    "builder_button_frame"
                } else {
                    "builder_image"
                };
                return Ok(format!("{resource}({})", literal(name)?));
            }
            return sdk_symbol(name);
        }
        let function = if frame {
            "builder_button_frame"
        } else {
            "builder_image"
        };
        Ok(format!("{function}({})", literal(name)?))
    }

    pub fn font_ref(&self, name: &str, hooks: &str) -> Result<String> {
        if self.native_page {
            if name == crate::fonts::DEFAULT_FONT || !self.fonts.contains(name) {
                return Ok("&sportcam_builtin_font".into());
            }
            return sdk_symbol(name);
        }
        Ok(format!("builder_font({}, {hooks})", literal(name)?))
    }
}

fn sdk_symbol(name: &str) -> Result<String> {
    let symbol = firmware::resource_symbol(name);
    ensure!(
        firmware::identifier(&symbol),
        "invalid SDK resource symbol {name:?}"
    );
    Ok(format!("&{symbol}"))
}

/// Concatenated byte-string literals keep large C resources cheap for a
/// compiler to parse. The descriptor excludes the trailing C string NUL.
pub(super) fn bytes(out: &mut impl Write, data: &[u8]) -> Result<()> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for row in data.chunks(64) {
        let mut line = Vec::with_capacity(4 * row.len() + 3);
        line.push(b'"');
        for &v in row {
            line.extend_from_slice(&[b'\\', b'x', HEX[(v >> 4) as usize], HEX[(v & 15) as usize]]);
        }
        line.extend_from_slice(b"\"\n");
        out.write_all(&line)?;
    }
    if data.is_empty() {
        writeln!(out, "\"\"")?;
    }
    Ok(())
}

pub(super) type Palette = BTreeMap<u8, u32>;

pub(super) fn nearest(palette: &Palette, rgb: [u8; 3]) -> u8 {
    palette
        .iter()
        .min_by_key(|(_, color)| {
            let [_, r, g, b] = color.to_be_bytes();
            let dr = i32::from(r) - i32::from(rgb[0]);
            let dg = i32::from(g) - i32::from(rgb[1]);
            let db = i32::from(b) - i32::from(rgb[2]);
            dr * dr + dg * dg + db * db
        })
        .map_or(0, |(&index, _)| index)
}

fn native_pixels(out: &mut impl Write, bitmap: &image::RgbaImage, palette: &Palette) -> Result<()> {
    let mut indices = std::collections::HashMap::new();
    for (branch, depth) in [8, 16, 24, 32].into_iter().enumerate() {
        let mut native = Vec::with_capacity(bitmap.as_raw().len());
        for pixel in bitmap.pixels() {
            let [r, g, b, a] = pixel.0;
            match depth {
                8 if palette.is_empty() => native.push(0),
                8 => native.push(
                    *indices
                        .entry([r, g, b])
                        .or_insert_with(|| nearest(palette, [r, g, b])),
                ),
                32 => native.extend_from_slice(&[b, g, r, a]),
                _ => {
                    let rgb565 =
                        (u16::from(r >> 3) << 11) | (u16::from(g >> 2) << 5) | u16::from(b >> 3);
                    native.extend_from_slice(&rgb565.to_le_bytes());
                    if depth == 24 {
                        native.push(a);
                    }
                }
            }
        }
        writeln!(
            out,
            "#{} LV_COLOR_DEPTH == {depth}",
            if branch == 0 { "if" } else { "elif" }
        )?;
        bytes(out, &native)?;
    }
    writeln!(out, "#else\n#error Unsupported_LV_COLOR_DEPTH\n#endif")?;
    Ok(())
}

pub(super) fn export(
    project: &Project,
    dir: &Path,
    notes: &mut BTreeSet<String>,
    firmware_symbols: bool,
) -> Result<Images> {
    let depth = number(&project.manifest["display"], "color depth")?;
    ensure!(
        matches!(depth, 8 | 16 | 24 | 32),
        "unsupported color depth {depth}"
    );
    let palette = palette_colors(project)?;
    let mut file = BufWriter::new(fs::File::create(dir.join("images.c"))?);
    writeln!(
        file,
        "#include \"lvgl/lvgl.h\"\n#include <string.h>\n#ifndef LV_IMG_USE_RAW_DATA\n#define LV_IMG_USE_RAW_DATA 0\n#endif\n#if LV_COLOR_DEPTH == 16 && LV_COLOR_16_SWAP\n#error Swapped_source_RGB565_images_require_conversion\n#endif"
    )?;
    let mut images = Images::new();
    let mut table = String::new();
    let mut button_frames = String::new();
    let mut formats = BTreeSet::new();
    for (i, img) in array(&project.manifest, "images")?.iter().enumerate() {
        let name = field(img, "name")?;
        warn_fields(img, &["name", "filename", "colorFormat"], "image", notes);
        if let Some(format) = img.get("colorFormat") {
            formats.insert(format.to_string());
        }
        let filename = field(img, "filename")?;
        let path = project.resource_path(filename)?;
        let reader = image::ImageReader::open(&path)
            .with_context(|| format!("open image {filename:?}"))?
            .with_guessed_format()?;
        let format = reader
            .format()
            .with_context(|| format!("unknown image format: {filename}"))?;
        let (w, h) = reader
            .into_dimensions()
            .with_context(|| format!("image dimensions: {filename}"))?;
        ensure!(
            w > 0 && h > 0 && w <= 2047 && h <= 2047,
            "image {filename} is {w}x{h}, exceeding LVGL 7 descriptor limits"
        );
        let gif = format == image::ImageFormat::Gif;
        ensure!(
            images.insert(name.to_owned(), gif).is_none(),
            "duplicate image name {name:?}"
        );
        writeln!(
            file,
            "static const LV_ATTRIBUTE_MEM_ALIGN uint8_t builder_pixels_{i}[] ="
        )?;
        let raw_switch = matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg);
        let bitmap = image::ImageReader::open(&path)?
            .with_guessed_format()?
            .decode()
            .with_context(|| format!("decode {filename}"))?
            .into_rgba8();
        if raw_switch {
            writeln!(file, "#if LV_IMG_USE_RAW_DATA")?;
            bytes(&mut file, &fs::read(&path)?)?;
            writeln!(file, "#else")?;
        }
        if gif {
            notes.insert("GIF resources are embedded unchanged. GIF image widgets require Novatek LV_USE_GIF and lv_gif_create (7.11.2+).".into());
            bytes(&mut file, &fs::read(&path)?)?;
        } else {
            native_pixels(&mut file, &bitmap, &palette)?;
        }
        if raw_switch {
            writeln!(file, "#endif")?;
        }
        let native_cf = if depth >= 24 {
            "((LV_COLOR_DEPTH >= 24) ? LV_IMG_CF_TRUE_COLOR_ALPHA : LV_IMG_CF_TRUE_COLOR_CHROMA_KEYED)"
        } else {
            "LV_IMG_CF_TRUE_COLOR_CHROMA_KEYED"
        };
        let cf = if gif {
            "LV_IMG_CF_RAW_ALPHA".into()
        } else if raw_switch {
            format!("(LV_IMG_USE_RAW_DATA ? LV_IMG_CF_RAW_ALPHA : {native_cf})")
        } else {
            native_cf.to_owned()
        };
        let (storage, descriptor) = if firmware_symbols {
            ("", firmware::resource_symbol(name))
        } else {
            ("static ", format!("builder_image_{i}"))
        };
        writeln!(
            file,
            ";\n{storage}const lv_img_dsc_t {descriptor} = {{ .header = {{ .cf = {cf}, .w = {w}, .h = {h} }}, .data_size = sizeof(builder_pixels_{i})-1, .data = builder_pixels_{i} }};"
        )?;
        writeln!(
            table,
            "    if (strcmp(name, {}) == 0) return &{descriptor};",
            literal(name)?
        )?;
        if gif {
            // LVGL 7 image buttons draw a still descriptor for each button state.
            writeln!(
                file,
                "static const LV_ATTRIBUTE_MEM_ALIGN uint8_t builder_frame_pixels_{i}[] ="
            )?;
            native_pixels(&mut file, &bitmap, &palette)?;
            writeln!(
                file,
                ";\nstatic const lv_img_dsc_t builder_button_frame_{i} = {{ .header = {{ .cf = {native_cf}, .w = {w}, .h = {h} }}, .data_size = sizeof(builder_frame_pixels_{i})-1, .data = builder_frame_pixels_{i} }};"
            )?;
            writeln!(
                button_frames,
                "    if (strcmp(name, {}) == 0) return &builder_button_frame_{i};",
                literal(name)?
            )?;
        }
    }
    writeln!(
        file,
        "\nconst lv_img_dsc_t *builder_image(const char *name) {{\n    if (!name) return NULL;\n{table}    return NULL;\n}}"
    )?;
    writeln!(
        file,
        "\nconst lv_img_dsc_t *builder_button_frame(const char *name) {{\n    if (!name) return NULL;\n{button_frames}    return builder_image(name);\n}}"
    )?;
    file.flush()?;
    if !formats.is_empty() {
        notes.insert(format!("Still images contain Novatek 8/16/24/32-bit payloads. Eight-bit colors use project palette indices; a project without a palette emits index 0. Source settings: {}.",formats.into_iter().collect::<Vec<_>>().join(", ")));
    }
    Ok(images)
}

pub(super) fn palette_colors(p: &Project) -> Result<Palette> {
    let entries = array(&p.manifest["display"], "palette table")?;

    let mut colors = BTreeMap::new();
    for entry in entries {
        let index = u8::try_from(number(entry, "index")?)?;
        let c = &entry["color"];
        let mut packed = 0u32;
        for channel in ["alpha", "red", "green", "blue"] {
            packed = packed << 8 | u32::from(u8::try_from(number(c, channel)?)?);
        }
        ensure!(
            colors.insert(index, packed).is_none(),
            "duplicate palette index {index}"
        );
    }
    Ok(colors)
}

pub(super) fn write_palette(p: &Project, dir: &Path) -> Result<usize> {
    let colors = palette_colors(p)?;
    if colors.is_empty() {
        return Ok(0);
    }
    let mut data = String::from("#include <stdint.h>\n\nconst uint32_t palette_define[] = {\n");
    // Designated initializers preserve explicitly numbered and sparse palettes.
    for (index, color) in &colors {
        writeln!(data, "    [{index}] = 0x{color:08x}u,")?;
    }
    data.push_str("};\n");
    let folder = dir.join("Resource/Palette");
    fs::create_dir_all(&folder)?;
    fs::write(folder.join("palette.c"), data)?;
    Ok(colors.len())
}
