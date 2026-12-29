//! Project font stacks used by the live screen preview.
use super::{Project, font_size, items, paint::*};
use cpui::{Font, FontKind, FontSet, FontSpec, FontStack, Rect, Ui};
use cpui_render::{FontSystem, Renderer};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
};
pub fn base_fonts() -> FontSet {
    let mut fonts = FontSet::default();
    fonts.cjk_language = Some("zh-CN".into());
    if let Some(path) = [
        r"C:\Windows\Fonts\msyh.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    ]
    .iter()
    .map(Path::new)
    .find(|path| path.is_file())
    {
        fonts.ui.push(FontSpec::Path(path.into()));
        fonts.mono.push(FontSpec::Path(path.into()));
    }
    fonts
}

#[derive(Default)]
pub(super) struct ProjectFonts {
    project: PathBuf,
    primary: Option<FontSystem>,
    sources: Option<Vec<(String, String)>>,
    faces: HashMap<String, (usize, FontKind)>,
    extra: Vec<FontLayer>,
}

struct FontLayer {
    fonts: FontSet,
    renderer: Option<Renderer>,
}

impl ProjectFonts {
    pub fn prepare(
        &mut self,
        ui: &mut Ui,
        project: &Project,
        rotation: &mut super::RotationSurface,
    ) {
        let mut sources: Vec<_> = items(&project.manifest["fonts"])
            .iter()
            .filter_map(|f| {
                Some((
                    crate::fonts::registered_name(f)
                        .or_else(|| f["name"].as_str().map(str::to_owned))?,
                    f["file path"].as_str()?.to_owned(),
                ))
            })
            .collect();
        sources.sort();
        sources.dedup();
        if self.sources.as_ref() == Some(&sources) && self.project == project.manifest_path {
            return;
        }
        let base = base_fonts();
        let mut sets = vec![base.clone()];
        let builtin = sets[0].add(FontStack::proportional(vec![FontSpec::Bytes(
            crate::fonts::MONTSERRAT,
        )]));
        let mut paths = HashMap::new();
        self.faces.clear();
        self.faces.insert(String::new(), (0, builtin));
        for (name, rel) in &sources {
            let Ok(path) = project.resource_path(rel) else {
                continue;
            };
            if !path.metadata().is_ok_and(|m| m.len() <= 64 * 1024 * 1024) {
                continue;
            }
            let face = *paths.entry(path).or_insert_with_key(|path| {
                if sets.last().unwrap().stacks.len() == FontSet::MAX_STACKS {
                    sets.push(base.clone());
                }
                let index = sets.len() - 1;
                let kind =
                    sets[index].add(FontStack::proportional(vec![FontSpec::Path(path.clone())]));
                (index, kind)
            });
            self.faces.insert(name.clone(), face);
        }
        // Reload the main window's shared FontSystem outside its paint callback.
        let main = sets.remove(0);
        self.primary = Some(ui.font_system().clone());
        if let Ok(mut loader) = Renderer::offscreen(1.0, 1.0, 1.0, BLACK) {
            loader.set_font_system(ui.font_system().clone());
            if loader.set_fonts(&main).is_ok() {
                ui.request_repaint();
            }
        }
        rotation.fonts = main;
        rotation.renderer = None;
        self.extra = sets
            .into_iter()
            .map(|fonts| FontLayer {
                fonts,
                renderer: None,
            })
            .collect();
        self.sources = Some(sources);
        self.project = project.manifest_path.clone();
    }

    fn face(&self, description: &str, scale: f32) -> (usize, Font) {
        // Older registrations can contain only a family and a file path.
        let family = description
            .strip_suffix(" compressed")
            .unwrap_or(description);
        let family = family
            .rsplit_once(' ')
            .filter(|(_, bpp)| bpp.ends_with("bpp"))
            .map_or(family, |(prefix, _)| prefix);
        let family = family.rsplit_once(' ').map_or(family, |(name, _)| name);
        let (index, kind, size) = if let Some(&(index, kind)) = self
            .faces
            .get(description)
            .or_else(|| self.faces.get(family))
            .filter(|_| !family.is_empty())
        {
            (index, kind, font_size(description))
        } else {
            let (index, kind) = self.faces.get("").copied().unwrap_or((0, FontKind::Ui));
            (index, kind, 16.0)
        };
        let font = Font::new(kind, (size * scale).clamp(0.5, 512.0));
        (index, font)
    }

    pub fn measure_lines(
        &mut self,
        description: &str,
        scale: f32,
        text: &str,
        style: &serde_json::Value,
    ) -> Option<Point> {
        let (index, font) = self.face(description, scale);
        let system = if index == 0 {
            self.primary.as_ref()?
        } else {
            let layer = &mut self.extra[index - 1];
            if layer.renderer.is_none() {
                layer.renderer = Renderer::offscreen_with(1., 1., 1., BLACK, &layer.fonts).ok();
            }
            layer.renderer.as_ref()?.font_system()
        };
        let font = font.letter_spacing(super::number(&style["text_letter_space"], 0.) * scale);
        let metrics = system.metrics(font);
        let height = metrics.ascent + metrics.descent;
        let step = style["text_line_space"]
            .as_f64()
            .map_or(height, |gap| font.size + gap as f32 * scale)
            .max(1.);
        let mut width = 0f32;
        let mut lines = 0;
        for line in text.split('\n') {
            width = width.max(system.measure(font, line));
            lines += 1;
        }
        Some(point(
            width.ceil(),
            (height + (lines - 1) as f32 * step).ceil(),
        ))
    }

    pub fn draw(
        &mut self,
        painter: &Painter,
        rect: Rect,
        description: &str,
        scale: f32,
        draw: impl Fn(&Painter, Rect, Font),
    ) {
        let (index, font) = self.face(description, scale);
        if index == 0 {
            draw(painter, rect, font);
            return;
        }
        // Each CPUI renderer accepts eight custom stacks. Additional faces use the
        // same CPUI text shaper on a transparent surface limited to the visible widget.
        let layer = &mut self.extra[index - 1];
        if layer.renderer.is_none() {
            layer.renderer = Renderer::offscreen_with(1.0, 1.0, 1.0, BLACK, &layer.fonts).ok();
        }
        let Some(renderer) = &mut layer.renderer else {
            draw(painter, rect, Font::ui(font.size));
            return;
        };
        let visible = painter.clip.intersect(rect);
        if !visible.is_positive() {
            return;
        }
        let scale = painter.frame.borrow().scale();
        renderer.set_zoom(scale);
        let origin = point((visible.x * scale).floor(), (visible.y * scale).floor()) / scale;
        let size = point(
            (visible.right() * scale).ceil(),
            (visible.bottom() * scale).ceil(),
        ) / scale
            - origin;
        let image = renderer.draw_transparent(size.x, size.y, |frame| {
            let frame = RefCell::new(frame);
            let local = Painter {
                frame: &frame,
                clip: Rect::new(0.0, 0.0, size.x, size.y),
                opacity: painter.opacity,
                time: painter.time,
            };
            draw(&local, rect.translate(origin * -1.0), font);
        });
        let mut rgba = Vec::with_capacity(image.pixels.len() * 4);
        for argb in image.pixels {
            let [a, r, g, b] = argb.to_be_bytes();
            let straight = |v| {
                if a == 0 {
                    0
                } else {
                    ((u32::from(v) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
                }
            };
            rgba.extend_from_slice(&[straight(r), straight(g), straight(b), a]);
        }
        painter.frame.borrow_mut().pixels(
            (origin.x, origin.y),
            image.width,
            image.height,
            &rgba,
            visible,
        );
    }
}
