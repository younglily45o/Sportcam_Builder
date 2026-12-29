//! Screen-space rotation and clipped compositing for the CPUI design canvas.
use super::*;
use cpui_render::Renderer;

#[derive(Clone, Copy)]
pub(super) struct Transform {
    cos: f32,
    sin: f32,
    offset: Point,
}

impl Transform {
    pub const IDENTITY: Self = Self {
        cos: 1.,
        sin: 0.,
        offset: Point { x: 0., y: 0. },
    };

    pub fn around(pivot: Point, tenths: i64, zoom: f32) -> Self {
        let angle = tenths.rem_euclid(3600);
        let (sin, cos) = match angle {
            0 => (0., 1.),
            900 => (1., 0.),
            1800 => (0., -1.),
            2700 => (-1., 0.),
            _ => (angle as f32 * std::f32::consts::PI / 1800.).sin_cos(),
        };
        let mut transform = Self {
            cos: cos * zoom,
            sin: sin * zoom,
            ..Self::IDENTITY
        };
        transform.offset = pivot - transform.vector(pivot);
        transform
    }

    pub fn vector(self, p: Point) -> Point {
        point(
            self.cos * p.x - self.sin * p.y,
            self.sin * p.x + self.cos * p.y,
        )
    }

    pub fn map(self, p: Point) -> Point {
        self.vector(p) + self.offset
    }

    pub fn inverse(self) -> Self {
        let norm = self.cos * self.cos + self.sin * self.sin;
        let mut result = Self {
            cos: self.cos / norm,
            sin: -self.sin / norm,
            ..self
        };
        result.offset = result.vector(self.offset) * -1.;
        result
    }

    pub fn compose(self, inner: Self) -> Self {
        Self {
            cos: self.cos * inner.cos - self.sin * inner.sin,
            sin: self.sin * inner.cos + self.cos * inner.sin,
            offset: self.map(inner.offset),
        }
    }

    pub fn is_identity(self) -> bool {
        self.cos == 1. && self.sin == 0. && self.offset == Point::default()
    }

    pub fn bounds(self, rect: Rect) -> Rect {
        if self.is_identity() {
            return rect;
        }
        let center = self.map(rect.center());
        let size = point(
            self.cos.abs() * rect.w + self.sin.abs() * rect.h,
            self.sin.abs() * rect.w + self.cos.abs() * rect.h,
        );
        centered_rect(center, size)
    }
}

#[derive(Clone, Copy)]
pub(super) struct ClipMask {
    pub inverse: Transform,
    pub rect: Rect,
    pub radius: f32,
}

impl ClipMask {
    pub fn contains(self, at: Point) -> bool {
        let p = self.inverse.map(at);
        let rect = self.rect;
        if !rect.contains(p.x, p.y) {
            return false;
        }
        let r = self.radius.min(rect.w.min(rect.h) * 0.5);
        if r <= 0. {
            return true;
        }
        let q = p - rect.center();
        let dx = (q.x.abs() - (rect.w * 0.5 - r)).max(0.);
        let dy = (q.y.abs() - (rect.h * 0.5 - r)).max(0.);
        dx * dx + dy * dy <= r * r
    }
}

pub(super) struct Rotations<'a> {
    pub modern: bool,
    project: &'a Project,
    images: &'a mut HashMap<PathBuf, CachedImage<PreviewImage>>,
}

impl<'a> Rotations<'a> {
    pub fn new(
        project: &'a Project,
        images: &'a mut HashMap<PathBuf, CachedImage<PreviewImage>>,
    ) -> Self {
        Self {
            modern: project.lvgl_version().unwrap_or_default() == crate::project::LvglVersion::V9_6,
            project,
            images,
        }
    }

    pub fn widget(&mut self, w: &Value, rect: Rect, scale: f32) -> Transform {
        if !self.modern && w["widget"] != "Image" {
            return Transform::IDENTITY;
        }
        let angle = style(w, 0)["Mix"]["transform_angle"].as_i64().unwrap_or(0);
        let zoom = number(&style(w, 0)["Mix"]["transform_zoom"], 256.).clamp(1., 32767.) / 256.;
        if angle.rem_euclid(3600) == 0 && zoom == 1. {
            return Transform::IDENTITY;
        }
        // v9 style transforms default to (0, 0). v7 lv_img_set_src sets the
        // pivot from the source header, independently of the widget's size.
        let pivot = if self.modern {
            rect.left_top()
        } else {
            let image = items(&self.project.manifest["images"])
                .iter()
                .find(|im| im["name"] == w["source"])
                .and_then(|im| self.project.resource_path(im["filename"].as_str()?).ok())
                .and_then(|path| cached_image(self.images, &path, PreviewImage::load));
            image.map_or(rect.left_top(), |im| {
                rect.left_top()
                    + point(
                        (im.original.width() / 2) as f32,
                        (im.original.height() / 2) as f32,
                    ) * scale
            })
        };
        Transform::around(pivot, angle, zoom)
    }
}

#[derive(Default)]
pub(super) struct RotationSurface {
    pub fonts: cpui::FontSet,
    pub renderer: Option<Renderer>,
}

impl RotationSurface {
    pub fn outline(&mut self, target: &Painter, node: &Node, ink: Color, width: f32) {
        self.draw(target, node, node.rect, |p, origin| {
            p.rect_stroke(
                node.rect.translate(origin * -1.),
                0.,
                Stroke::new(width, ink),
                Edge::Inside,
            );
        });
    }

    pub fn draw(
        &mut self,
        target: &Painter,
        node: &Node,
        bounds: Rect,
        mut draw: impl FnMut(&Painter, Point),
    ) {
        if node.transform.is_identity() && node.masks.is_empty() {
            draw(&target.with_clip_rect(node.clip), Point::default());
            return;
        }
        let dest = node.transform.bounds(bounds).intersect(node.clip);
        if !dest.is_positive() {
            return;
        }
        let density = target.frame.borrow().scale();
        let inverse = node.transform.inverse();
        // Allocate only the part visible through the viewport, even at high zoom.
        let src = inverse.bounds(dest).intersect(bounds);
        if !src.is_positive() {
            return;
        }
        let align = |p: Point| point((p.x * density).floor(), (p.y * density).floor()) / density;
        let origin = align(src.left_top());
        let ceil = |v: f32| (v * density).ceil() / density;
        let size = point(ceil(src.right()), ceil(src.bottom())) - origin;
        if self.renderer.is_none() {
            self.renderer = Renderer::offscreen_with(1., 1., 1., BLACK, &self.fonts)
                .or_else(|_| Renderer::offscreen(1., 1., 1., BLACK))
                .ok();
        }
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        renderer.set_zoom(density);
        let source = renderer.draw_transparent(size.x, size.y, |frame| {
            let local = Painter {
                frame: &RefCell::new(frame),
                clip: Rect::new(0., 0., size.x, size.y),
                opacity: target.opacity,
                time: target.time,
            };
            draw(&local, origin);
        });
        let start = align(dest.left_top());
        let width = ((ceil(dest.right()) - start.x) * density).round() as u32;
        let height = ((ceil(dest.bottom()) - start.y) * density).round() as u32;
        let mut pixels = vec![0; width as usize * height as usize * 4];
        for (y, row) in pixels.chunks_mut((width as usize * 4).max(1)).enumerate() {
            for (x, out) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let at = start + point(x as f32 + 0.5, y as f32 + 0.5) / density;
                if !node.masks.iter().all(|mask| mask.contains(at)) {
                    continue;
                }
                let p = (inverse.map(at) - origin) * density;
                if p.x < 0. || p.y < 0. || p.x >= source.width as f32 || p.y >= source.height as f32
                {
                    continue;
                }
                let argb = source.pixels[p.y as usize * source.width as usize + p.x as usize];
                let [a, r, g, b] = argb.to_be_bytes();
                if a != 0 {
                    let straight =
                        |v| ((u32::from(v) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8;
                    *out = [straight(r), straight(g), straight(b), a];
                }
            }
        }
        target
            .frame
            .borrow_mut()
            .pixels((start.x, start.y), width, height, &pixels, node.clip);
    }
}
