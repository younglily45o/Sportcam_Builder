//! Drag constraints are evaluated in canvas coordinates and committed in parent-local project pixels.
use super::*;

#[derive(Clone, Copy, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct CanvasEditing {
    pub limit_resize: bool,
    pub limit_position: bool,
    pub limit_parent_position: bool,
    pub snap_alignment: bool,
    pub disable_wheel_zoom: bool,
    pub wheel_resize_selected: bool,
}

impl Default for CanvasEditing {
    fn default() -> Self {
        Self {
            limit_resize: true,
            limit_position: false,
            limit_parent_position: false,
            snap_alignment: true,
            disable_wheel_zoom: false,
            wheel_resize_selected: false,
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
    movement: Vec<(MovementLimit, Transform)>,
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
        scale: f32,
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
        if options.limit_position || options.limit_parent_position {
            for root in nodes
                .iter()
                .filter(|n| n.path == node.path || moving.contains(&n.path))
            {
                let parent_area = root.path.split_last().and_then(|(_, owner)| {
                    nodes
                        .iter()
                        .find(|n| n.path == owner)
                        .map(|n| child_area(n.widget, n.rect, scale))
                });
                let position = PositionGeometry::new(
                    root.parent,
                    root.transform,
                    root.rect,
                    parent_area,
                    geometry(root.widget),
                );
                result.movement.extend(
                    position
                        .limits(options, display, Point::default(), true)
                        .into_iter()
                        .map(|limit| (limit, root.parent)),
                );
            }
        }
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
            (None, _) if !self.alignment.movement.is_empty() => {
                let desired = self.parent.vector(offset * self.scale);
                let delta = constrained_delta(
                    desired,
                    self.alignment.movement.iter().map(|(limit, _)| limit),
                );
                let local = (self.parent.inverse().vector(delta) / self.scale).round();
                let actual = self.parent.vector(local * self.scale);
                if self.alignment.movement.iter().all(|(range, parent)| {
                    let rounded = parent.vector(
                        (parent.inverse().vector(actual) / self.scale).round() * self.scale,
                    );
                    range.fits(rounded)
                }) {
                    self.geometry_at(local)
                } else {
                    self.preview
                }
            }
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

// Retain fractional wheel motion and the original aspect ratio between integer-pixel commits.
pub(super) struct WheelResize {
    pub project: PathBuf,
    pub screen: String,
    pub path: Vec<usize>,
    pub last: Rect,
    pub original: Point,
    pub factor: f32,
}

impl WheelResize {
    pub fn resize(
        &mut self,
        scroll: f32,
        node: &Node,
        display: Rect,
        scale: f32,
        limit: bool,
    ) -> Rect {
        let max = if matches!(
            node.widget["class"].as_str(),
            Some("lv_canvas" | "lv_lottie")
        ) {
            2047.
        } else {
            32767.
        };
        let min_factor = 1. / self.original.min_elem();
        let max_factor = (max / self.original.x.max(self.original.y)).max(min_factor);
        let wanted = (self.factor * (-scroll * 0.004).exp()).clamp(min_factor, max_factor);
        let size_at = |factor: f32| (self.original * factor).round().max(Point::splat(1.));
        let mut next = wanted;
        if limit && wanted > self.factor {
            let before = node.transform.bounds(node.rect);
            let fits = |factor| {
                let bounds = node
                    .transform
                    .bounds(sized_rect(node.rect.left_top(), size_at(factor) * scale));
                bounds.x >= display.x.min(before.x) - 0.001
                    && bounds.y >= display.y.min(before.y) - 0.001
                    && bounds.right() <= display.right().max(before.right()) + 0.001
                    && bounds.bottom() <= display.bottom().max(before.bottom()) + 0.001
            };
            if !fits(wanted) {
                let mut low = self.factor;
                let mut high = wanted;
                for _ in 0..24 {
                    let mid = (low + high) * 0.5;
                    if fits(mid) {
                        low = mid;
                    } else {
                        high = mid;
                    }
                }
                next = low;
            }
        }
        self.factor = next;
        self.last = sized_rect(self.last.left_top(), size_at(next));
        self.last
    }
}

// Screen-space translations that keep the object's bounding box inside the canvas.
// An oversized object can pan between the two edges without exposing more empty space.
pub(super) fn movement_range(canvas: Rect, bounds: Rect, allow_existing: bool) -> Rect {
    let a = canvas.left_top() - bounds.left_top();
    let b = canvas.right_bottom() - bounds.right_bottom();
    let mut low = point(a.x.min(b.x), a.y.min(b.y));
    let mut high = a.max(b);
    if allow_existing {
        low = point(low.x.min(0.), low.y.min(0.));
        high = high.max(Point::default());
    }
    corners_rect(low, high)
}
pub(super) fn clamp_delta(range: Rect, delta: Point) -> Point {
    point(
        delta.x.clamp(range.x, range.right().max(range.x)),
        delta.y.clamp(range.y, range.bottom().max(range.y)),
    )
}
pub(super) fn fits_delta(range: Rect, delta: Point) -> bool {
    let error = clamp_delta(range, delta) - delta;
    error.x.abs() <= 0.001 && error.y.abs() <= 0.001
}

// Each limit is axis-aligned in its own frame. A rotated parent's bounding
// rectangle in screen coordinates would incorrectly include the outer corners.
pub(super) struct MovementLimit {
    range: Rect,
    frame: Transform,
}
impl MovementLimit {
    fn clamp(&self, delta: Point) -> Point {
        self.frame
            .vector(clamp_delta(self.range, self.frame.inverse().vector(delta)))
    }
    pub(super) fn fits(&self, delta: Point) -> bool {
        fits_delta(self.range, self.frame.inverse().vector(delta))
    }
}

// Project in each constraint's coordinate frame until the candidate satisfies
// all of them. The final integer position is checked again after rounding.
fn constrained_delta<'a>(
    mut delta: Point,
    limits: impl Iterator<Item = &'a MovementLimit> + Clone,
) -> Point {
    for _ in 0..24 {
        if limits.clone().all(|l| l.fits(delta)) {
            break;
        }
        let last = delta;
        for limit in limits.clone() {
            delta = limit.clamp(delta);
        }
        if delta == last {
            break;
        }
    }
    delta
}

pub(super) struct PositionGeometry {
    pub parent: Transform,
    world_bounds: Rect,
    parent_bounds: Rect,
    owner: Option<Rect>,
    local: Rect,
}
impl PositionGeometry {
    fn new(
        parent: Transform,
        transform: Transform,
        rect: Rect,
        owner: Option<Rect>,
        local: Rect,
    ) -> Self {
        Self {
            parent,
            world_bounds: transform.bounds(rect),
            parent_bounds: parent.inverse().compose(transform).bounds(rect),
            owner,
            local,
        }
    }
    pub(super) fn limits(
        &self,
        options: CanvasEditing,
        canvas: Rect,
        requested: Point,
        existing: bool,
    ) -> Vec<MovementLimit> {
        let mut limits = Vec::new();
        if options.limit_position {
            limits.push(MovementLimit {
                range: movement_range(
                    canvas,
                    self.world_bounds.translate(requested * -1.),
                    existing,
                ),
                frame: Transform::IDENTITY,
            });
        }
        if options.limit_parent_position
            && let Some(owner) = self.owner
        {
            limits.push(MovementLimit {
                range: movement_range(
                    owner,
                    self.parent_bounds
                        .translate(self.parent.inverse().vector(requested) * -1.),
                    existing,
                ),
                frame: self.parent,
            });
        }
        limits
    }
}

pub(super) fn position_geometry(
    screen: &Value,
    path: &[usize],
    rotations: &mut Rotations,
) -> PositionGeometry {
    let mut owner = None;
    let mut parent = Transform::IDENTITY;
    let mut origin = Point::default();
    let mut siblings = items(&screen["widgets"]);
    for (depth, &i) in path.iter().enumerate() {
        let w = &siblings[i];
        let local = geometry(w);
        let rect = local.translate(origin);
        let styled = controls::styled_widget(w, None, None, &path[..=depth]);
        let transform = parent.compose(rotations.widget(styled.as_ref().unwrap_or(w), rect, 1.));
        if depth + 1 == path.len() {
            return PositionGeometry::new(parent, transform, rect, owner, local);
        }
        owner = Some(child_area(w, rect, 1.));
        origin = content_origin(w, rect, 1.);
        if rotations.modern {
            parent = transform;
        }
        siblings = items(&w["children"]);
    }
    unreachable!("a widget path contains at least one index")
}

impl Canvas {
    /// Apply the same canvas constraint to edits made outside a drag, including
    /// numeric fields, pasted widgets and changes to layer ownership.
    pub fn constrain_position_edits(
        &mut self,
        project: &mut Project,
        index: usize,
        previous: &Value,
        options: CanvasEditing,
    ) {
        let screen = &project.screens[index].data;
        let mut old = HashMap::new();
        fn index_by_name<'a>(
            widgets: &'a [Value],
            parent: &'a str,
            old: &mut HashMap<&'a str, (&'a str, Point)>,
        ) {
            for w in widgets {
                let name = string(&w["name"]);
                old.insert(name, (parent, geometry(w).left_top()));
                index_by_name(items(&w["children"]), name, old);
            }
        }
        index_by_name(items(&previous["widgets"]), "", &mut old);
        fn changed(
            widgets: &[Value],
            parent: &str,
            old: &HashMap<&str, (&str, Point)>,
            path: &mut Vec<usize>,
            edits: &mut Vec<(Vec<usize>, Option<Point>)>,
        ) {
            for (i, w) in widgets.iter().enumerate() {
                path.push(i);
                let name = string(&w["name"]);
                let before = old
                    .get(name)
                    .filter(|(owner, _)| *owner == parent)
                    .map(|(_, p)| *p);
                if before != Some(geometry(w).left_top()) && w["geometry"].is_object() {
                    edits.push((path.clone(), before));
                }
                changed(items(&w["children"]), name, old, path, edits);
                path.pop();
            }
        }
        let mut edits = Vec::new();
        changed(
            items(&screen["widgets"]),
            "",
            &old,
            &mut Vec::new(),
            &mut edits,
        );
        let canvas = sized_rect(Point::default(), screen_size(project));
        for (path, before) in edits {
            let mut rotations = Rotations::new(project, &mut self.images);
            let geometry = position_geometry(&project.screens[index].data, &path, &mut rotations);
            let parent = geometry.parent;
            let old = before.unwrap_or(geometry.local.left_top());
            let requested = parent.vector(geometry.local.left_top() - old);
            let limits = geometry.limits(options, canvas, requested, before.is_some());
            if limits.iter().any(|l| !l.fits(requested)) {
                let adjusted = constrained_delta(requested, limits.iter());
                let ideal = old + parent.inverse().vector(adjusted);
                let mut best = None;
                for x in -1..=1 {
                    for y in -1..=1 {
                        let candidate = ideal.round() + point(x as f32, y as f32);
                        let delta = parent.vector(candidate - old);
                        if limits.iter().all(|l| l.fits(delta)) {
                            let error = candidate - ideal;
                            let distance = error.x * error.x + error.y * error.y;
                            if best.is_none_or(|(_, d)| distance < d) {
                                best = Some((candidate, distance));
                            }
                        }
                    }
                }
                let position = best.map_or_else(|| before.unwrap_or(ideal.round()), |(p, _)| p);
                let g = &mut crate::editing::widget_mut(&mut project.screens[index].data, &path)
                    .unwrap()["geometry"];
                g["x"] = (position.x as i64).into();
                g["y"] = (position.y as i64).into();
            }
        }
    }
}
