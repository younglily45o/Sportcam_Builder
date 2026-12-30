//! Photo-backed viewfinder simulation for the design canvas.
use super::{load_image, paint::*};
use cpui::Rect;
use image::RgbaImage;
use std::path::Path;

pub(super) struct Photo {
    sharp: RgbaImage,
}

impl Photo {
    pub fn load(path: &Path) -> Option<Self> {
        Some(Self {
            sharp: load_image(path)?,
        })
    }

    pub fn bounds(&self, display: Rect, seconds: f64) -> Rect {
        let cover = (display.w / self.sharp.width() as f32)
            .max(display.h / self.sharp.height() as f32)
            * 1.08;
        let size = point(self.sharp.width() as f32, self.sharp.height() as f32) * cover;
        let phase = 0.5 + 0.5 * (seconds * 0.4).sin() as f32;
        sized_rect(
            display.left_top() - point((size.x - display.w) * phase, (size.y - display.h) * 0.5),
            size,
        )
    }

    pub fn draw_background(&self, p: &Painter, bounds: Rect, display: Rect) {
        p.frame.borrow_mut().pixels_scaled(
            bounds,
            self.sharp.width(),
            self.sharp.height(),
            &self.sharp,
            display.intersect(p.clip),
        );
    }
}
