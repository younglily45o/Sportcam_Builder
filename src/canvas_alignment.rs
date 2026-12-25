//! Drag constraints are evaluated in canvas coordinates and committed in parent-local project pixels.
use super::*;

#[derive(Clone, Copy, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct CanvasEditing {
    pub limit_resize: bool,
    pub snap_alignment: bool,
    pub disable_wheel_zoom: bool,
}

impl Default for CanvasEditing {
    fn default() -> Self {
        Self {
            limit_resize: true,
            snap_alignment: true,
            disable_wheel_zoom: false,
        }
    }
}

const SNAP_DISTANCE: f32 = 5.0;

#[derive(Default)]
pub(super) struct Alignment {
    targets: [Vec<f32>; 2],
    guides: [Option<f32>; 2],
    initial_origin: Point,
    resize_limit: Option<Rect>,
}

fn anchors(rect: Rect, axis: usize) -> [f32; 3] {
    if axis == 0 {
        [rect.x, rect.center().x, rect.right()]
    } else {
        [rect.y, rect.center().y, rect.bottom()]
    }
}

impl Alignment {
    pub fn new(
        display: Rect,
        node: &Node,
        nodes: &[Node],
        options: CanvasEditing,
        moving: &[Vec<usize>],
    ) -> Self {
        let initial = node.transform.bounds(node.rect);
        // An imported widget may already cross the border. Allow it to shrink without
        // snapping its opposite edge to a new position or increasing the overflow.
        let resize_limit = options.limit_resize.then(|| {
            corners_rect(
                point(display.x.min(initial.x), display.y.min(initial.y)),
                point(
                    display.right().max(initial.right()),
                    display.bottom().max(initial.bottom()),
                ),
            )
        });
        let mut result = Self {
            initial_origin: node.transform.map(node.rect.left_top()),
            resize_limit,
            ..Default::default()
        };
        if options.snap_alignment {
            for (axis, targets) in result.targets.iter_mut().enumerate() {
                targets.extend(anchors(display, axis));
                for other in nodes.iter().filter(|other| {
                    !other.path.starts_with(&node.path)
                        && !moving.iter().any(|p| other.path.starts_with(p))
                }) {
                    let rect = other.transform.bounds(other.rect);
                    let visible = rect.intersect(other.clip);
                    if visible.is_positive() {
                        let [start, _, end] = anchors(visible, axis);
                        targets.extend(
                            anchors(rect, axis)
                                .into_iter()
                                .filter(|v| (start..=end).contains(v)),
                        );
                    }
                }
                targets.sort_unstable_by(f32::total_cmp);
                targets.dedup();
            }
        }
        result
    }

    pub fn paint(&self, painter: &Painter, display: Rect) {
        let p = painter.with_clip_rect(display);
        let pen = Stroke::new(1., Color::hex(0xf54faa));
        if let Some(x) = self.guides[0] {
            p.line_segment([point(x, display.y), point(x, display.bottom())], pen);
        }
        if let Some(y) = self.guides[1] {
            p.line_segment([point(display.x, y), point(display.right(), y)], pen);
        }
    }

    fn nearest(&self, axis: usize, values: [f32; 3]) -> Option<(f32, f32)> {
        let targets = &self.targets[axis];
        let mut best = None;
        for value in values {
            let i = targets.partition_point(|t| *t < value);
            for &target in &targets[i.saturating_sub(1)..(i + 1).min(targets.len())] {
                let delta = target - value;
                if delta.abs() <= SNAP_DISTANCE
                    && best.is_none_or(|(_, d): (_, f32)| delta.abs() < d.abs())
                {
                    best = Some((target, delta));
                }
            }
        }
        best
    }
}

impl Drag {
    fn geometry_at(&self, offset: Point) -> Rect {
        let offset = offset.round();
        if let Some(handle) = self.handle {
            let resized = handle.resize(self.initial, offset);
            let shift = resized.left_top() - self.initial.left_top();
            sized_rect(
                self.initial.left_top()
                    + self
                        .parent
                        .inverse()
                        .vector(self.transform.vector(shift))
                        .round(),
                resized.size(),
            )
        } else {
            self.initial.translate(offset)
        }
    }

    fn visual_origin(&self, rect: Rect) -> Point {
        self.alignment.initial_origin
            + self
                .parent
                .vector((rect.left_top() - self.initial.left_top()) * self.scale)
    }

    fn bounds_at(&self, rect: Rect) -> Rect {
        self.transform
            .bounds(sized_rect(Point::default(), rect.size() * self.scale))
            .translate(self.visual_origin(rect) - self.transform.map(Point::default()))
    }

    fn resize_inside(&self, offset: Point, limit: Rect) -> Rect {
        let fits = |rect: Rect| {
            let b = self.bounds_at(rect);
            b.x >= limit.x - 0.001
                && b.y >= limit.y - 0.001
                && b.right() <= limit.right() + 0.001
                && b.bottom() <= limit.bottom() + 0.001
        };
        let wanted = self.geometry_at(offset);
        if fits(wanted) {
            return wanted;
        }
        // Fit each dimension independently so a corner can slide along a border.
        // Apply reductions first to make the released space available at oblique angles.
        let mut axes = [point(offset.x, 0.), point(0., offset.y)];
        if wanted.h < self.initial.h {
            axes.swap(0, 1);
        }
        let mut accepted = Point::default();
        for axis in axes {
            let length = axis.x.abs().max(axis.y.abs()).round() as i64;
            if length == 0 {
                continue;
            }
            let step = axis / length as f32;
            let (mut low, mut high) = (0, length);
            while low < high {
                let mid = low + (high - low + 1) / 2;
                if fits(self.geometry_at(accepted + step * mid as f32)) {
                    low = mid;
                } else {
                    high = mid - 1;
                }
            }
            accepted = accepted + step * low as f32;
        }
        self.geometry_at(accepted)
    }

    fn snap_anchors(&self, rect: Rect, axis: usize) -> [f32; 3] {
        if let Some(handle) = self.handle {
            let local = handle.center(sized_rect(Point::default(), rect.size())) * self.scale;
            let p = self.visual_origin(rect) + self.transform.vector(local);
            [if axis == 0 { p.x } else { p.y }; 3]
        } else {
            anchors(self.bounds_at(rect), axis)
        }
    }

    pub(super) fn update(&mut self, cursor: Point) {
        self.alignment.guides = [None; 2];
        let delta = cursor - self.press;
        if delta == Point::default() {
            self.preview = self.initial;
            return;
        }
        let basis = if self.handle.is_some() {
            self.transform
        } else {
            self.parent
        };
        let mut offset = (basis.inverse().vector(delta) / self.scale).round();
        let raw = self.geometry_at(offset);
        let hits: [_; 2] =
            std::array::from_fn(|axis| self.alignment.nearest(axis, self.snap_anchors(raw, axis)));
        let dx = hits[0].map_or(0., |h| h.1);
        let dy = hits[1].map_or(0., |h| h.1);
        let correction = match self.handle {
            Some(handle) if handle.horizontal == 0 || handle.vertical == 0 => {
                // A side handle can move only along its rotated normal. Pick the
                // closest reachable guide, with a screen-space capture distance.
                let unit = point(f32::from(handle.horizontal), f32::from(handle.vertical));
                let direction = basis.vector(unit);
                let amount = [(hits[0], direction.x), (hits[1], direction.y)]
                    .into_iter()
                    .filter_map(|(hit, k)| hit.filter(|_| k.abs() > 0.0001).map(|h| h.1 / k))
                    .filter(|v| v.abs() <= SNAP_DISTANCE)
                    .min_by(|a, b| a.abs().total_cmp(&b.abs()))
                    .unwrap_or(0.);
                unit * amount
            }
            _ => basis.inverse().vector(point(dx, dy)),
        };
        // Rebase from the feasible handle position when the pointer has crossed
        // the opposite edge and the minimum one-pixel size is already reached.
        if let Some(h) = self.handle {
            offset = point(
                (raw.w - self.initial.w) * f32::from(h.horizontal),
                (raw.h - self.initial.h) * f32::from(h.vertical),
            );
        }
        let offset = (offset + correction / self.scale).round();
        self.preview = match (self.handle, self.alignment.resize_limit) {
            (Some(_), Some(limit)) => self.resize_inside(offset, limit),
            _ => self.geometry_at(offset),
        };
        // Check the final integer geometry. If the border stops a resize, its
        // guide still appears; a target that rounding made unreachable does not.
        for axis in 0..2 {
            self.alignment.guides[axis] = self
                .alignment
                .nearest(axis, self.snap_anchors(self.preview, axis))
                .filter(|(_, error)| error.abs() <= 0.51)
                .map(|(position, _)| position);
        }
    }
}
