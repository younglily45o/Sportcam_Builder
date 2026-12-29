//! Geometry and LVGL drawing primitives for the CPUI custom area.
use cpui::{Color, ColorStop, Font, Frame, GradientShape, Rect, StrokeStyle};
use std::{
    cell::RefCell,
    ops::{Add, Div, Mul, Sub},
};

/// Byte ranges refer to the visible UTF-8 text after removing LVGL color commands.
pub(super) struct LabelText<'a> {
    pub text: std::borrow::Cow<'a, str>,
    pub colors: Vec<(std::ops::Range<usize>, Color)>,
}

impl<'a> LabelText<'a> {
    pub fn new(source: &'a str, recolor: bool) -> Self {
        if !recolor || !source.contains('#') {
            return Self {
                text: source.into(),
                colors: Vec::new(),
            };
        }
        let mut visible = String::with_capacity(source.len());
        let mut colors = Vec::new();
        let mut rest = source;
        while let Some((plain, command)) = rest.split_once('#') {
            visible.push_str(plain);
            let Some(end) = command.find(['#', ' ']) else {
                rest = "";
                break;
            };
            if command.as_bytes()[end] == b'#' {
                visible.push('#');
                rest = &command[end + 1..];
                continue;
            }
            let parameter = &command[..end];
            let body = &command[end + 1..];
            let (colored, tail) = body.split_once('#').unwrap_or((body, ""));
            let start = visible.len();
            visible.push_str(colored);
            if !colored.is_empty()
                && parameter.len() == 6
                && parameter.bytes().all(|b| b.is_ascii_hexdigit())
                && let Ok(rgb) = u32::from_str_radix(parameter, 16)
            {
                colors.push((start..visible.len(), Color::hex(rgb)));
            }
            rest = tail;
        }
        visible.push_str(rest);
        Self {
            text: visible.into(),
            colors,
        }
    }
}

pub(super) const BLACK: Color = Color::hex(0);
pub(super) const WHITE: Color = Color::hex(0xffffff);
pub(super) const GRAY: Color = Color::hex(0x808080);
pub(super) const LIGHT_GRAY: Color = Color::hex(0xc0c0c0);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Point {
    pub x: f32,
    pub y: f32,
}

pub(super) fn point(x: f32, y: f32) -> Point {
    Point { x, y }
}

impl Point {
    pub fn splat(n: f32) -> Self {
        point(n, n)
    }
    pub fn min_elem(self) -> f32 {
        self.x.min(self.y)
    }
    pub fn max(self, other: Self) -> Self {
        point(self.x.max(other.x), self.y.max(other.y))
    }
    pub fn round(self) -> Self {
        point(self.x.round(), self.y.round())
    }
    pub fn angled(rad: f32) -> Self {
        point(rad.cos(), rad.sin())
    }
}

impl Add for Point {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        point(self.x + rhs.x, self.y + rhs.y)
    }
}
impl Sub for Point {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        point(self.x - rhs.x, self.y - rhs.y)
    }
}
impl Mul<f32> for Point {
    type Output = Self;
    fn mul(self, scale: f32) -> Self {
        point(self.x * scale, self.y * scale)
    }
}
impl Div<f32> for Point {
    type Output = Self;
    fn div(self, scale: f32) -> Self {
        point(self.x / scale, self.y / scale)
    }
}

pub(super) fn centered_rect(center: Point, size: Point) -> Rect {
    sized_rect(center - size * 0.5, size)
}
pub(super) fn sized_rect(top_left: Point, size: Point) -> Rect {
    Rect::new(top_left.x, top_left.y, size.x, size.y)
}
pub(super) fn corners_rect(top_left: Point, bottom_right: Point) -> Rect {
    sized_rect(top_left, bottom_right - top_left)
}

pub(super) trait RectGeometry {
    fn size(&self) -> Point;
    fn center(&self) -> Point;
    fn left_top(&self) -> Point;
    fn left_bottom(&self) -> Point;
    fn right_bottom(&self) -> Point;
    fn right_top(&self) -> Point;
    fn left_center(&self) -> Point;
    fn right_center(&self) -> Point;
    fn lerp_inside(&self, fraction: Point) -> Point;
    fn is_positive(&self) -> bool;
    fn translate(&self, delta: Point) -> Rect;
    fn shrink(&self, by: f32) -> Rect;
    fn expand(&self, by: f32) -> Rect;
}

impl RectGeometry for Rect {
    fn size(&self) -> Point {
        point(self.w, self.h)
    }
    fn center(&self) -> Point {
        self.left_top() + self.size() * 0.5
    }
    fn left_top(&self) -> Point {
        point(self.x, self.y)
    }
    fn left_bottom(&self) -> Point {
        point(self.x, self.bottom())
    }
    fn right_bottom(&self) -> Point {
        point(self.right(), self.bottom())
    }
    fn right_top(&self) -> Point {
        point(self.right(), self.y)
    }
    fn left_center(&self) -> Point {
        point(self.x, self.center().y)
    }
    fn right_center(&self) -> Point {
        point(self.right(), self.center().y)
    }
    fn lerp_inside(&self, fraction: Point) -> Point {
        self.left_top() + point(self.w * fraction.x, self.h * fraction.y)
    }
    fn is_positive(&self) -> bool {
        self.w > 0.0 && self.h > 0.0
    }
    fn translate(&self, delta: Point) -> Rect {
        sized_rect(self.left_top() + delta, self.size())
    }
    fn shrink(&self, by: f32) -> Rect {
        self.inset(by, by)
    }
    fn expand(&self, by: f32) -> Rect {
        self.inset(-by, -by)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Stroke {
    pub width: f32,
    pub color: Color,
}
impl Stroke {
    pub fn new(width: f32, color: Color) -> Self {
        Self { width, color }
    }
}

pub(super) enum Edge {
    Inside,
    Outside,
}
pub(super) enum TextAnchor {
    Center,
    LeftCenter,
}

#[derive(Clone, Copy)]
pub(super) struct Painter<'p, 'f, 'r> {
    pub frame: &'p RefCell<&'f mut Frame<'r>>,
    pub clip: Rect,
    pub opacity: f32,
    pub time: f64,
}

impl Painter<'_, '_, '_> {
    fn ink(&self, color: Color) -> Color {
        color.alpha(color.a * self.opacity)
    }

    pub fn with_clip_rect(&self, rect: Rect) -> Self {
        Self {
            clip: self.clip.intersect(rect),
            ..*self
        }
    }

    pub fn rect_filled(&self, rect: Rect, radius: f32, color: Color) {
        self.frame
            .borrow_mut()
            .rect_clipped(rect, radius, self.ink(color), self.clip);
    }

    pub fn rect_stroke(&self, rect: Rect, radius: f32, stroke: Stroke, edge: Edge) {
        let inset = match edge {
            Edge::Inside => stroke.width * 0.5,
            Edge::Outside => -stroke.width * 0.5,
        };
        self.frame.borrow_mut().stroke_rounded(
            rect.inset(inset, inset),
            (radius - inset).max(0.0),
            StrokeStyle::new(stroke.width),
            self.ink(stroke.color),
            self.clip,
        );
    }

    pub fn gradient(&self, rect: Rect, radius: f32, vertical: bool, colors: [(Color, f32); 2]) {
        let stops = colors.map(|(color, at)| ColorStop::new(self.ink(color), at));
        self.frame.borrow_mut().fill_gradient(
            rect,
            radius,
            GradientShape::Linear(if vertical { 180.0 } else { 90.0 }),
            &stops,
            self.clip,
        );
    }

    pub fn circle_filled(&self, center: Point, radius: f32, color: Color) {
        self.rect_filled(
            centered_rect(center, Point::splat(radius * 2.0)),
            radius,
            color,
        );
    }

    pub fn circle_stroke(&self, center: Point, radius: f32, pen: Stroke) {
        self.frame.borrow_mut().stroke(
            &[cpui::Stroke::Circle(center.x, center.y, radius)],
            pen.width,
            self.ink(pen.color),
            self.clip,
        );
    }

    pub fn line_segment(&self, [a, b]: [Point; 2], pen: Stroke) {
        self.frame.borrow_mut().stroke(
            &[cpui::Stroke::Line(a.x, a.y, b.x, b.y)],
            pen.width,
            self.ink(pen.color),
            self.clip,
        );
    }

    pub fn polyline(&self, points: Vec<Point>, pen: Stroke) {
        self.styled_polyline(points, pen, &[0., 0.], false);
    }

    pub fn styled_polyline(&self, points: Vec<Point>, pen: Stroke, dash: &[f32; 2], rounded: bool) {
        let Some(first) = points.first() else { return };
        let mut stroke = StrokeStyle::new(pen.width);
        if dash.iter().all(|&n| n > 0.) {
            stroke = stroke.dash(dash, 0.);
        }
        if rounded {
            stroke = stroke
                .cap(cpui_render::LineCap::Round)
                .join(cpui_render::LineJoin::Round);
        }
        let mut path = cpui::Path::new();
        path.move_to(first.x, first.y);
        for p in &points[1..] {
            path.line_to(p.x, p.y);
        }
        self.frame
            .borrow_mut()
            .stroke_path(&path, stroke, self.ink(pen.color), self.clip);
    }

    pub fn polygon(&self, points: Vec<Point>, color: Color) {
        let coords: Vec<_> = points.into_iter().map(|p| (p.x, p.y)).collect();
        self.frame
            .borrow_mut()
            .polygon(&coords, self.ink(color), self.clip);
    }

    pub fn text(&self, at: Point, anchor: TextAnchor, text: &str, font: Font, color: Color) {
        let mut frame = self.frame.borrow_mut();
        let metrics = frame.metrics(font);
        let x = match anchor {
            TextAnchor::Center => at.x - frame.measure(font, text) / 2.0,
            TextAnchor::LeftCenter => at.x,
        };
        let baseline = at.y + (metrics.ascent - metrics.descent) * 0.5;
        frame.text(font, (x, baseline), text, self.ink(color), self.clip);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paragraph(
        &self,
        bounds: Rect,
        text: &str,
        font: Font,
        color: Color,
        align: &str,
        mode: &str,
        line_height: Option<f32>,
        decoration: u64,
    ) {
        self.colored_paragraph(
            bounds,
            text,
            font,
            color,
            align,
            mode,
            line_height,
            decoration,
            &[],
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn colored_paragraph(
        &self,
        bounds: Rect,
        text: &str,
        font: Font,
        color: Color,
        align: &str,
        mode: &str,
        line_height: Option<f32>,
        decoration: u64,
        colors: &[(std::ops::Range<usize>, Color)],
    ) {
        let clip = self.clip.intersect(bounds);
        if !clip.is_positive() {
            return;
        }
        let mut frame = self.frame.borrow_mut();
        let metrics = frame.metrics(font);
        let step = line_height
            .unwrap_or(metrics.ascent + metrics.descent)
            .max(1.0);
        let mut y = bounds.y;
        let mut lines = text.split('\n').peekable();
        let mut next_start = 0;
        while let Some(mut rest) = lines.next() {
            let mut start = next_start;
            next_start += rest.len() + 1;
            loop {
                if y >= clip.bottom() {
                    return;
                }
                let dots = matches!(mode, "Dot" | "Dots");
                let exceeds = matches!(mode, "Break" | "Dot" | "Dots")
                    && frame.measure(font, rest) > bounds.w;
                let ellipsis = dots && (exceeds || lines.peek().is_some());
                let suffix = if ellipsis { "…" } else { "" };
                let room = bounds.w - frame.measure(font, suffix);
                let end = if exceeds || ellipsis {
                    fitting_prefix(&mut frame, font, rest, room, !dots)
                } else {
                    rest.len()
                };
                let (line, remaining) = rest.split_at(end);
                let width = frame.measure(font, line) + frame.measure(font, suffix);
                let x = match align {
                    "Center" => bounds.x + (bounds.w - width) / 2.0,
                    "Right" => bounds.right() - width,
                    _ => bounds.x,
                };
                let baseline = y + metrics.ascent;
                if y + step >= clip.y {
                    let end = start + line.len();
                    let mut cursor = start;
                    let mut end_x = x;
                    let first = colors.partition_point(|(range, _)| range.end <= start);
                    for (range, tint) in colors[first..]
                        .iter()
                        .take_while(|(range, _)| range.start < end)
                    {
                        let from = range.start.max(start);
                        let to = range.end.min(end);
                        if cursor < from {
                            end_x = frame.text_in(
                                font,
                                (end_x, baseline),
                                line,
                                cursor - start..from - start,
                                self.ink(color),
                                clip,
                            );
                        }
                        end_x = frame.text_in(
                            font,
                            (end_x, baseline),
                            line,
                            from - start..to - start,
                            self.ink(tint.alpha(color.a)),
                            clip,
                        );
                        cursor = to;
                    }
                    if cursor < end {
                        end_x = frame.text_in(
                            font,
                            (end_x, baseline),
                            line,
                            cursor - start..end - start,
                            self.ink(color),
                            clip,
                        );
                    }
                    if ellipsis {
                        frame.text(font, (end_x, baseline), suffix, self.ink(color), clip);
                    }
                    for (bit, offset) in [(1, font.size * 0.07), (2, -font.size * 0.3)] {
                        if decoration & bit != 0 {
                            frame.rect_clipped(
                                Rect::new(x, baseline + offset, width, (font.size / 16.).max(1.)),
                                0.,
                                self.ink(color),
                                clip,
                            );
                        }
                    }
                }
                y += step;
                if dots {
                    return;
                }
                if remaining.is_empty() {
                    break;
                }
                let next = remaining.trim_start_matches([' ', '\t']);
                start += rest.len() - next.len();
                rest = next;
            }
        }
    }

    pub fn tiled_image(
        &self,
        bounds: Rect,
        image: &image::RgbaImage,
        offset: Point,
        scale: f32,
        opacity: f32,
    ) {
        let clip = self.clip.intersect(bounds);
        if !clip.is_positive() {
            return;
        }
        let tile = point(image.width() as f32, image.height() as f32) * scale;
        let origin = bounds.left_top() + offset * scale;
        let start = clip.left_top()
            - point(
                (clip.x - origin.x).rem_euclid(tile.x),
                (clip.y - origin.y).rem_euclid(tile.y),
            );
        let cols = ((clip.right() - start.x) / tile.x).ceil() as usize;
        let rows = ((clip.bottom() - start.y) / tile.y).ceil() as usize;
        self.frame
            .borrow_mut()
            .with_opacity(self.opacity * opacity, |frame| {
                if cols.saturating_mul(rows) <= 512 {
                    for row in 0..rows {
                        for col in 0..cols {
                            let at = start + point(col as f32 * tile.x, row as f32 * tile.y);
                            frame.pixels_scaled(
                                sized_rect(at, tile),
                                image.width(),
                                image.height(),
                                image.as_raw(),
                                clip,
                            );
                        }
                    }
                } else {
                    // Tiny zoomed-out tiles can repeat millions of times in a few physical
                    // pixels. Sample those pixels directly, retaining the offset and nearest filter.
                    let density = frame.scale();
                    let width = (clip.w * density).ceil().max(1.0) as u32;
                    let height = (clip.h * density).ceil().max(1.0) as u32;
                    let mut scanline = vec![0; width as usize * 4];
                    for row in 0..height {
                        let y = clip.y + row as f32 / density;
                        let iy = (((y + 0.5 / density - origin.y) / scale).floor() as i64)
                            .rem_euclid(i64::from(image.height()))
                            as u32;
                        for (i, target) in scanline.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                            let x = clip.x + (i as f32 + 0.5) / density;
                            let ix = (((x - origin.x) / scale).floor() as i64)
                                .rem_euclid(i64::from(image.width()))
                                as u32;
                            target.copy_from_slice(&image.get_pixel(ix, iy).0);
                        }
                        frame.pixels((clip.x, y), width, 1, &scanline, clip);
                    }
                }
            });
    }
}

/// Largest UTF-8 prefix that fits, backing up to a word boundary when breaking lines.
fn fitting_prefix(frame: &mut Frame, font: Font, text: &str, width: f32, wrap: bool) -> usize {
    let ends: Vec<_> = std::iter::once(0)
        .chain(text.char_indices().map(|(index, c)| index + c.len_utf8()))
        .collect();
    let count = ends.partition_point(|end| frame.measure(font, &text[..*end]) <= width);
    let mut end = ends[count.saturating_sub(1)];
    if wrap && end < text.len() {
        if let Some((i, c)) = text[..end].char_indices().rfind(|(_, c)| c.is_whitespace()) {
            end = i + c.len_utf8();
        }
        if end == 0 {
            end = ends[1];
        }
    }
    end
}
