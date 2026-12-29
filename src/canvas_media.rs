//! LVGL 9.6 animated images, Lottie and inline styled text.
use super::*;
use rasterlottie::{Animation, PreparedAnimation, RasterFrame, RenderConfig, Renderer};

pub(super) fn animation_frame(w: &Value, seconds: f64) -> Option<&str> {
    let frames = items(&w["frames"]);
    if frames.is_empty() {
        return None;
    }
    let cycles = seconds * 1000. / w["duration ms"].as_f64().unwrap_or(1000.).max(1.);
    let count = w["play count"].as_u64().unwrap_or(0);
    let index = if count > 0 && cycles >= count as f64 {
        frames.len() - 1
    } else {
        (cycles.fract() * frames.len() as f64) as usize
    };
    frames.get(index)?.as_str()
}

struct Clip {
    prepared: PreparedAnimation,
    start: f32,
    length: f32,
    rate: f32,
    width: f32,
    height: f32,
    rendered: Option<((i64, u32), RasterFrame)>,
}

impl Clip {
    fn load(data: &str) -> anyhow::Result<Self> {
        let a = Animation::from_json_str(data)?;
        anyhow::ensure!(
            a.out_point > a.in_point && a.frame_rate > 0. && a.width > 0 && a.height > 0,
            "Invalid timeline or dimensions"
        );
        let prepared = Renderer::default().prepare(&a)?;
        Ok(Self {
            prepared,
            start: a.in_point,
            length: a.out_point - a.in_point,
            rate: a.frame_rate,
            width: a.width as f32,
            height: a.height as f32,
            rendered: None,
        })
    }

    fn draw(&mut self, p: &Painter, rect: Rect, seconds: f64) -> anyhow::Result<()> {
        let index = ((seconds * f64::from(self.rate)) % f64::from(self.length)).floor() as i64;
        let scale = (rect.w / self.width)
            .min(rect.h / self.height)
            .min(2048. / self.width.max(self.height));
        let key = (index, scale.to_bits());
        if self.rendered.as_ref().is_none_or(|(k, _)| *k != key) {
            let mut config = RenderConfig::default();
            config.scale = scale;
            let mut image = self
                .prepared
                .render_frame(self.start + index as f32, config)?;
            // tiny-skia supplies premultiplied pixels; CPUI expects straight RGBA.
            for pixel in image.pixels.as_chunks_mut::<4>().0 {
                let alpha = u32::from(pixel[3]);
                if alpha != 0 && alpha != 255 {
                    for c in &mut pixel[..3] {
                        *c = ((u32::from(*c) * 255 + alpha / 2) / alpha).min(255) as u8;
                    }
                }
            }
            self.rendered = Some((key, image));
        }
        if let Some((_, img)) = &self.rendered {
            let fit = (rect.w / img.width as f32).min(rect.h / img.height as f32);
            let dest = centered_rect(
                rect.center(),
                point(img.width as f32, img.height as f32) * fit,
            );
            p.frame.borrow_mut().with_opacity(p.opacity, |f| {
                f.pixels_scaled(dest, img.width, img.height, &img.pixels, p.clip)
            });
        }
        Ok(())
    }
}

pub(super) struct LottiePreview {
    source: String,
    clip: Result<Clip, String>,
}

impl LottiePreview {
    pub fn can_play(&self) -> bool {
        self.clip.as_ref().is_ok_and(|clip| clip.length > 1.)
    }
    pub fn draw(
        cache: &mut HashMap<Vec<usize>, Self>,
        node: &Node,
        p: &Painter,
        rect: Rect,
        seconds: f64,
    ) {
        let source = string(&node.widget["animation json"]);
        if source.is_empty() {
            missing_image(p, rect, "Lottie JSON");
            return;
        }
        if cache
            .get(&node.path)
            .is_none_or(|clip| clip.source != source)
        {
            cache.insert(
                node.path.clone(),
                Self {
                    source: source.to_owned(),
                    clip: Clip::load(source).map_err(|e| e.to_string()),
                },
            );
        }
        let entry = cache.get_mut(&node.path).unwrap();
        if let Ok(clip) = &mut entry.clip
            && let Err(e) = clip.draw(p, rect, seconds)
        {
            entry.clip = Err(e.to_string());
        }
        if let Err(message) = &entry.clip {
            p.paragraph(
                rect,
                message,
                Font::ui(12.),
                LIGHT_GRAY,
                "Left",
                "Break",
                None,
                0,
            );
        }
    }
}

pub(super) fn spans(
    fonts: &mut ProjectFonts,
    p: &Painter,
    rect: Rect,
    w: &Value,
    st: &Value,
    scale: f32,
) {
    let rect = inner_rect(rect, st, scale);
    if !rect.is_positive() {
        return;
    }
    let rows = items(&w["spans"]);
    let font_for = |run: &Value| {
        run["text_font"]
            .as_str()
            .unwrap_or_else(|| string(&st["Text"]["text_font"]))
            .to_owned()
    };
    let height = rows
        .iter()
        .map(|run| font_size(&font_for(run)) * scale)
        .fold(1f32, f32::max);
    let step = (height + number(&st["Text"]["text_line_space"], 0.) * scale).max(1.);
    let indent = (number(&w["indent"], 0.) * scale).clamp(0., rect.w);
    let max_height = match w["max lines"].as_i64() {
        Some(n) if n >= 0 => rect.h.min(n as f32 * step),
        _ => rect.h,
    };
    let cursor = std::cell::Cell::new(point(indent, 0.));
    for (index, run) in rows.iter().enumerate() {
        if cursor.get().y >= max_height {
            break;
        }
        let ink = colored(
            run.get("text_color").unwrap_or(&st["Text"]["text_color"]),
            WHITE,
            alpha(&st["Text"]["text_opa"], 255),
        );
        fonts.draw(p, rect, &font_for(run), scale, |p, rect, font| {
            let mut frame = p.frame.borrow_mut();
            let font = font.letter_spacing(number(&st["Text"]["text_letter_space"], 0.) * scale);
            let mut pos = cursor.get();
            let baseline = height - font.size + frame.metrics(font).ascent;
            let mut text = string(&run["text"]);
            while !text.is_empty() && pos.y < max_height {
                let line = text.split('\n').next().unwrap_or("");
                let mut end = line.len();
                let width = rect.w - pos.x;
                let last_line = pos.y + step >= max_height;
                let has_tail = text.len() > line.len()
                    || rows[index + 1..]
                        .iter()
                        .any(|r| !string(&r["text"]).is_empty());
                let dots = "…";
                let line_width = frame.measure(font, line);
                let dots_width = frame.measure(font, dots);
                let ellipsis = last_line
                    && w["overflow"] == "Ellipsis"
                    && (line_width > width
                        || (has_tail
                            && (text.len() > line.len() || line_width + dots_width > width)));
                let available = if ellipsis {
                    (width - dots_width).max(0.)
                } else {
                    width
                };
                if line_width > available {
                    end = 0;
                    for (i, ch) in line.char_indices() {
                        let next = i + ch.len_utf8();
                        if frame.measure(font, &line[..next]) > available {
                            if i == 0 && pos.x == 0. && !ellipsis {
                                end = next;
                            }
                            break;
                        }
                        end = next;
                    }
                }
                if end > 0 {
                    let x = frame.text(
                        font,
                        (rect.x + pos.x, rect.y + pos.y + baseline),
                        &line[..end],
                        ink.alpha(ink.a * p.opacity),
                        p.clip.intersect(rect),
                    );
                    let offset = match run["text_decor"].as_str() {
                        Some("Underline") => Some(baseline + scale),
                        Some("Strikethrough") => Some(baseline - font.size * 0.3),
                        _ => None,
                    };
                    if let Some(offset) = offset {
                        frame.rect_clipped(
                            Rect::new(
                                rect.x + pos.x,
                                rect.y + pos.y + offset,
                                x - rect.x - pos.x,
                                scale.max(1.),
                            ),
                            0.,
                            ink.alpha(ink.a * p.opacity),
                            p.clip.intersect(rect),
                        );
                    }
                    pos.x = x - rect.x;
                }
                if ellipsis {
                    frame.text(
                        font,
                        (rect.x + pos.x, rect.y + pos.y + baseline),
                        dots,
                        ink.alpha(ink.a * p.opacity),
                        p.clip.intersect(rect),
                    );
                    pos.y = max_height;
                    break;
                }
                text = &text[end..];
                if end < line.len() || text.starts_with('\n') {
                    if let Some(rest) = text.strip_prefix('\n') {
                        text = rest;
                    }
                    pos = point(0., pos.y + step);
                }
            }
            cursor.set(pos);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn animation_clock_loops_or_holds_the_last_frame() {
        let mut w = json!({"frames":["a","b","c"],"duration ms":300,"play count":2});
        for (t, frame) in [
            (0., "a"),
            (0.12, "b"),
            (0.21, "c"),
            (0.31, "a"),
            (0.62, "c"),
        ] {
            assert_eq!(animation_frame(&w, t), Some(frame));
        }
        w["play count"] = 0.into();
        assert_eq!(animation_frame(&w, 0.62), Some("a"));
    }

    #[test]
    fn lottie_preview_rasterizes_an_embedded_vector_layer() {
        let data = r##"{"v":"5.7.4","fr":20,"ip":0,"op":20,"w":16,"h":16,"assets":[],"layers":[{"ty":4,"nm":"green","ind":1,"ip":0,"op":20,"st":0,"sr":1,"shapes":[{"ty":"rc","p":{"a":0,"k":[8,8]},"s":{"a":0,"k":[16,16]},"r":{"a":0,"k":0}},{"ty":"fl","c":{"a":0,"k":[0,1,0,1]},"o":{"a":0,"k":100}}],"ks":{"o":{"a":0,"k":100},"p":{"a":0,"k":[0,0]},"a":{"a":0,"k":[0,0]},"s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0}}}]}"##;
        let clip = Clip::load(data).unwrap();
        let frame = clip
            .prepared
            .render_frame(5., RenderConfig::default())
            .unwrap();
        assert_eq!(&frame.pixels[(16 * 8 + 8) * 4..][..4], &[0, 255, 0, 255]);
    }
}
