use crate::interface_language::translator;
use crate::project::Project;
use cpui::{Color, CursorIcon, Font, Key, Rect, Sizing, Ui};
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

#[path = "canvas_alignment.rs"]
mod alignment;
#[path = "canvas_viewfinder.rs"]
mod viewfinder;
use alignment::Alignment;
pub use alignment::CanvasEditing;
#[path = "canvas_controls.rs"]
mod controls;
#[path = "canvas_fonts.rs"]
mod fonts;
#[path = "canvas_media.rs"]
mod media;
#[path = "canvas_paint.rs"]
mod paint;
#[path = "canvas_rotation.rs"]
mod rotation;
use rotation::{ClipMask, RotationSurface, Rotations, Transform};
#[path = "canvas_widgets.rs"]
mod widgets;

use controls::Preview;
use fonts::ProjectFonts;
pub use fonts::base_fonts;
use paint::*;

pub const CANVAS_TAG: u32 = 0x4c56474c;

pub struct ToolboxWidget {
    pub class: &'static str,
}

#[derive(Default)]
pub struct Canvas {
    pub editing: CanvasEditing,
    /// Inspector part and state for the selected design widget.
    pub style_preview: Option<(u64, u64)>,
    light_workspace: bool,
    preview: Option<Preview>,
    playback_start: f64,
    lottie: HashMap<Vec<usize>, media::LottiePreview>,
    last_fit: Option<f32>,
    viewfinder_images: HashMap<PathBuf, CachedImage<viewfinder::Photo>>,
    fonts: ProjectFonts,
    label_sizes: HashMap<Vec<usize>, Point>,
    rotation_surface: RotationSurface,
    time: f64,
    wheel_resize: Option<alignment::WheelResize>,
    pan_start: Option<Point>,
    zoom: Option<f32>,
    pan: Point,
    language: usize,
    drag: Option<Drag>,
    drop_outline: Option<Vec<usize>>,
    images: HashMap<PathBuf, CachedImage<PreviewImage>>,
    thumbnails: HashMap<PathBuf, CachedImage<cpui::Bitmap>>,
}

struct CachedImage<T> {
    checked: Instant,
    modified: Option<SystemTime>,
    pixels: Option<T>,
}

struct Drag {
    companions: Vec<(Vec<usize>, Rect, Transform)>,
    alignment: Alignment,
    screen: usize,
    path: Vec<usize>,
    transform: Transform,
    parent: Transform,
    press: Point,
    initial: Rect,
    preview: Rect,
    handle: Option<ResizeHandle>,
    scale: f32,
}

#[derive(Clone, Copy)]
struct ResizeHandle {
    horizontal: i8,
    vertical: i8,
}

impl ResizeHandle {
    const fn new(horizontal: i8, vertical: i8) -> Self {
        Self {
            horizontal,
            vertical,
        }
    }

    const ALL: [Self; 8] = [
        Self::new(-1, -1),
        Self::new(0, -1),
        Self::new(1, -1),
        Self::new(-1, 0),
        Self::new(1, 0),
        Self::new(-1, 1),
        Self::new(0, 1),
        Self::new(1, 1),
    ];

    fn center(self, rect: Rect) -> Point {
        rect.lerp_inside(point(f32::from(self.horizontal + 1), f32::from(self.vertical + 1)) * 0.5)
    }

    fn visible(node: &Node<'_>) -> impl Iterator<Item = (Self, Point)> {
        Self::ALL
            .into_iter()
            .filter(|_| !crate::image_size::enabled(node.widget))
            .filter_map(|handle| {
                let center = node.transform.map(handle.center(node.rect));
                let clip = node.clip;
                (center.x >= clip.x
                    && center.x <= clip.right()
                    && center.y >= clip.y
                    && center.y <= clip.bottom()
                    && node.masks.iter().all(|m| {
                        let p = m.inverse.map(center);
                        p.x >= m.rect.x - 0.001
                            && p.x <= m.rect.right() + 0.001
                            && p.y >= m.rect.y - 0.001
                            && p.y <= m.rect.bottom() + 0.001
                    }))
                .then_some((handle, center))
            })
    }

    fn cursor(self, transform: Transform) -> CursorIcon {
        let direction =
            transform.vector(point(f32::from(self.horizontal), f32::from(self.vertical)));
        let sector = (direction.y.atan2(direction.x).to_degrees() / 45.).round() as i32;
        match sector.rem_euclid(4) {
            0 => CursorIcon::ResizeHorizontal,
            1 => CursorIcon::ResizeNwse,
            2 => CursorIcon::ResizeVertical,
            _ => CursorIcon::ResizeNesw,
        }
    }

    fn resize(self, rect: Rect, offset: Point) -> Rect {
        fn axis(start: f32, size: f32, delta: f32, edge: i8) -> (f32, f32) {
            match edge {
                -1 => {
                    let shift = delta.min(size - 1.0);
                    (start + shift, size - shift)
                }
                1 => (start, (size + delta).max(1.0)),
                _ => (start, size),
            }
        }
        let (x, w) = axis(rect.x, rect.w, offset.x, self.horizontal);
        let (y, h) = axis(rect.y, rect.h, offset.y, self.vertical);
        Rect::new(x, y, w, h)
    }

    fn hit(node: &Node<'_>, pointer: Point) -> Option<Self> {
        let rect = node.rect;
        // Reserve a movable interior even when a widget is smaller than a hit target.
        let interior = rect.inset((rect.w / 3.0).min(5.0), (rect.h / 3.0).min(5.0));
        let local = node.transform.inverse().map(pointer);
        if interior.contains(local.x, local.y) {
            return None;
        }
        Self::visible(node)
            .filter_map(|(handle, center)| {
                let delta = pointer - center;
                (delta.x.abs() <= 5.0 && delta.y.abs() <= 5.0)
                    .then_some((handle, delta.x * delta.x + delta.y * delta.y))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(handle, _)| handle)
    }
}

struct Node<'a> {
    transform: Transform,
    parent: Transform,
    children_transform: Transform,
    masks: Vec<ClipMask>,
    widget: &'a Value,
    styled: Option<Value>,
    scroll_text: Option<Point>,
    path: Vec<usize>,
    rect: Rect,
    clip: Rect,
    locked: bool,
    opacity: f32,
}

impl Node<'_> {
    fn contains(&self, at: Point) -> bool {
        let p = self.transform.inverse().map(at);
        self.clip.contains(at.x, at.y)
            && self.masks.iter().all(|m| m.contains(at))
            && self.rect.contains(p.x, p.y)
    }
}

fn items(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn string(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn number(value: &Value, default: f32) -> f32 {
    value
        .as_f64()
        .map(|v| v as f32)
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}

fn flag(value: &Value) -> bool {
    value.as_bool().unwrap_or(false)
}

fn geometry(widget: &Value) -> Rect {
    let g = &widget["geometry"];
    sized_rect(
        point(number(&g["x"], 0.0), number(&g["y"], 0.0)),
        point(number(&g["width"], 1.0), number(&g["height"], 1.0)).max(Point::splat(1.0)),
    )
}

fn style(widget: &Value, part: u64) -> &Value {
    items(&widget["styles"])
        .iter()
        .find(|s| s["part"].as_u64() == Some(part) && s["state"].as_u64() == Some(0))
        .unwrap_or(&Value::Null)
}

fn color(value: &Value, default: Color) -> Color {
    let Some(raw) = value.as_str() else {
        return default;
    };
    let hex = raw.trim().trim_start_matches("0x").trim_start_matches('#');
    if hex.len() != 6 {
        return default;
    }
    u32::from_str_radix(hex, 16)
        .map(Color::hex)
        .unwrap_or(default)
}

fn alpha(value: &Value, default: u8) -> u8 {
    number(value, default as f32).clamp(0.0, 255.0) as u8
}

fn colored(value: &Value, fallback: Color, alpha: u8) -> Color {
    let c = color(value, fallback);
    c.alpha(f32::from(alpha) / 255.0)
}

struct Layer {
    transform: Transform,
    masks: Vec<ClipMask>,
    origin: Point,
    clip: Rect,
    locked: bool,
    opacity: f32,
}

fn content_origin(w: &Value, rect: Rect, scale: f32) -> Point {
    let [x, y] = crate::editing::content_offset(w);
    rect.left_top() + point(x as f32, y as f32) * scale
}

fn child_area(parent: &Value, rect: Rect, scale: f32) -> Rect {
    if parent["class"] == "lv_win" {
        corners_rect(
            point(
                rect.x,
                content_origin(parent, rect, scale).y.min(rect.bottom()),
            ),
            rect.right_bottom(),
        )
    } else {
        rect
    }
}

fn collect<'a>(
    widgets: &'a [Value],
    path: &mut Vec<usize>,
    layer: &Layer,
    scale: f32,
    drag: Option<&Drag>,
    preview: Option<&controls::Preview>,
    inspector: Option<(&[usize], (u64, u64))>,
    nodes: &mut Vec<Node<'a>>,
    rotations: &mut Rotations,
    label_size: &mut impl FnMut(&[usize], &Value) -> Option<Point>,
) {
    for (index, widget) in widgets.iter().enumerate() {
        if flag(&widget["hidden"]) {
            continue;
        }
        path.push(index);
        let local = drag
            .and_then(|d| d.preview_for(path))
            .unwrap_or_else(|| geometry(widget));
        let mut rect = sized_rect(
            layer.origin + local.left_top() * scale,
            local.size() * scale,
        );
        let child_parent = preview
            .and_then(|r| r.overrides.get(path))
            .unwrap_or(widget);
        let selector = inspector
            .filter(|(target, _)| *target == path.as_slice())
            .map(|(_, selector)| selector);
        let styled = controls::styled_widget(child_parent, selector, preview, path);
        let child_parent = styled.as_ref().unwrap_or(child_parent);
        let mut scroll_text = None;
        if child_parent["widget"] == "Label" {
            let mode = string(&child_parent["long mode"]);
            if matches!(mode, "Expand" | "Roll" | "Roll Circularly")
                && let Some(text) = label_size(path, child_parent)
            {
                let inner = inner_rect(rect, style(child_parent, 0), scale);
                if mode == "Expand" {
                    rect.w = (text.x + rect.w - inner.w).max(rect.w);
                    rect.h = (text.y + rect.h - inner.h).max(rect.h);
                } else if text.x > inner.w || text.y > inner.h {
                    scroll_text = Some(text);
                }
            }
        }
        let transform = layer
            .transform
            .compose(rotations.widget(child_parent, rect, scale));
        let children_transform = if rotations.modern {
            transform
        } else {
            layer.transform
        };
        let shadow = BoxShadow::from_style(style(child_parent, 0), scale);
        let visible = transform
            .bounds(rect.expand(shadow.map_or(0., |s| s.extent())))
            .intersect(layer.clip);
        if visible.is_positive()
            || children_transform
                .bounds(rect)
                .intersect(layer.clip)
                .is_positive()
        {
            let locked = layer.locked || flag(&widget["locked"]);
            let opacity = layer.opacity
                * f32::from(alpha(&style(child_parent, 0)["Mix"]["opa_scale"], 255))
                / 255.0;
            let child_bounds = child_area(widget, rect, scale);
            let mut masks = layer.masks.clone();
            let mix = &style(child_parent, 0)["Mix"];
            let radius = if flag(&mix["clip_corner"]) || number(&mix["clip_corner"], 0.) != 0. {
                number(&mix["radius"], 0.) * scale
            } else {
                0.
            };
            if !children_transform.is_identity() && (radius <= 0. || child_bounds != rect) {
                masks.push(ClipMask {
                    inverse: children_transform.inverse(),
                    rect: child_bounds,
                    radius: 0.,
                });
            }
            if radius > 0. {
                masks.push(ClipMask {
                    inverse: children_transform.inverse(),
                    rect,
                    radius,
                });
            }
            let child_layer = Layer {
                transform: children_transform,
                masks,
                origin: content_origin(child_parent, rect, scale),
                clip: children_transform
                    .bounds(child_bounds)
                    .intersect(layer.clip),
                locked,
                opacity,
            };
            nodes.push(Node {
                transform,
                parent: layer.transform,
                children_transform,
                masks: layer.masks.clone(),
                widget,
                styled,
                scroll_text,
                path: path.clone(),
                rect,
                clip: layer.clip,
                locked,
                opacity,
            });
            collect(
                items(&widget["children"]),
                path,
                &child_layer,
                scale,
                drag,
                preview,
                inspector,
                nodes,
                rotations,
                label_size,
            );
        }
        path.pop();
    }
}

impl Drag {
    fn preview_for(&self, path: &[usize]) -> Option<Rect> {
        if path == self.path {
            return Some(self.preview);
        }
        let (_, initial, parent) = self.companions.iter().find(|(p, _, _)| p == path)?;
        let delta = self
            .parent
            .vector(self.preview.left_top() - self.initial.left_top());
        Some(initial.translate(parent.inverse().vector(delta).round()))
    }
}

fn apply_drag(root: &mut Value, drag: &Drag) -> bool {
    if drag.initial == drag.preview {
        return false;
    }
    if drag.companions.is_empty() {
        return commit_geometry(root, &drag.path, drag.initial, drag.preview);
    }
    let mut draft = root.clone();
    if !commit_geometry(&mut draft, &drag.path, drag.initial, drag.preview) {
        return false;
    }
    for (path, initial, _) in &drag.companions {
        if !commit_geometry(&mut draft, path, *initial, drag.preview_for(path).unwrap()) {
            return false;
        }
    }
    *root = draft;
    true
}

fn commit_geometry(root: &mut Value, path: &[usize], initial: Rect, preview: Rect) -> bool {
    let Some((&first, rest)) = path.split_first() else {
        return false;
    };
    let Some(mut widget) = root.get_mut("widgets").and_then(|a| a.get_mut(first)) else {
        return false;
    };
    for index in rest {
        if flag(&widget["locked"]) || flag(&widget["hidden"]) {
            return false;
        }
        let Some(next) = widget.get_mut("children").and_then(|a| a.get_mut(*index)) else {
            return false;
        };
        widget = next;
    }
    if flag(&widget["locked"]) || flag(&widget["hidden"]) || geometry(widget) != initial {
        return false;
    }
    let Some(g) = widget.get_mut("geometry").and_then(Value::as_object_mut) else {
        return false;
    };
    for (key, old, value) in [
        ("x", initial.x, preview.x),
        ("y", initial.y, preview.y),
        ("width", initial.w, preview.w),
        ("height", initial.h, preview.h),
    ] {
        if old != value {
            g.insert(key.into(), Value::from(value.round() as i64));
        }
    }
    true
}

fn screen_size(project: &Project) -> Point {
    let resolution = &project.manifest["display"]["resolution"];
    point(
        number(&resolution["width"], 320.0),
        number(&resolution["height"], 240.0),
    )
    .max(Point::splat(1.0))
}

fn fit_scale(viewport: Rect, size: Point) -> f32 {
    ((viewport.w - 32.0) / size.x)
        .min((viewport.h - 32.0) / size.y)
        .clamp(0.005, 8.0)
}

fn visible_nodes<'a>(
    current: &'a Value,
    display: Rect,
    viewport: Rect,
    scale: f32,
    drag: Option<&Drag>,
    preview: Option<&controls::Preview>,
    inspector: Option<(&[usize], (u64, u64))>,
    rotations: &mut Rotations,
    label_size: &mut impl FnMut(&[usize], &Value) -> Option<Point>,
) -> Vec<Node<'a>> {
    let layer = Layer {
        transform: Transform::IDENTITY,
        masks: Vec::new(),
        origin: display.left_top(),
        clip: viewport.intersect(display),
        locked: false,
        opacity: 1.0,
    };
    let mut nodes = Vec::new();
    collect(
        items(&current["widgets"]),
        &mut Vec::new(),
        &layer,
        scale,
        drag,
        preview,
        inspector,
        &mut nodes,
        rotations,
        label_size,
    );
    nodes
}

impl Canvas {
    pub fn is_running(&self) -> bool {
        self.preview.is_some()
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        project: &mut Project,
        screen: usize,
        selected: &mut Option<Vec<usize>>,
    ) -> bool {
        self.show_with_layers(
            ui,
            project,
            screen,
            selected,
            &std::collections::BTreeSet::new(),
        )
    }

    pub fn show_with_layers(
        &mut self,
        ui: &mut Ui,
        project: &mut Project,
        screen: usize,
        selected: &mut Option<Vec<usize>>,
        layers: &std::collections::BTreeSet<Vec<usize>>,
    ) -> bool {
        let tr = translator(ui);
        self.light_workspace = !ui.theme().is_dark();
        self.drop_outline = None;
        let Some(current) = project.screens.get(screen) else {
            return false;
        };
        self.fonts.prepare(ui, project, &mut self.rotation_surface);
        let size = screen_size(project);
        let languages = project
            .language
            .as_ref()
            .map(|v| items(&v["languages"]))
            .unwrap_or_default();
        self.language = self.language.min(languages.len().saturating_sub(1));
        let scale = self.zoom.or(self.last_fit).unwrap_or(1.0);
        ui.row()
            .w_fill()
            .flex_wrap()
            .gap(4)
            .items_center()
            .children(|ui| {
                let running = self.preview.is_some();
                if ui
                    .button(tr(if running { "Stop" } else { "Run" }))
                    .icon(if running {
                        cpui::IconName::Stop
                    } else {
                        cpui::IconName::Play
                    })
                    .outline()
                    .small()
                    .tooltip(tr("Try controls in this screen"))
                    .clicked()
                {
                    self.drag = None;
                    self.playback_start = ui.elapsed().as_secs_f64();
                    self.preview = (!running).then(Preview::default);
                }
                if ui
                    .button(tr("Fit"))
                    .small()
                    .tooltip(tr("Fit and center the screen"))
                    .clicked()
                {
                    self.zoom = None;
                    self.pan = Point::default();
                }
                if ui.button("−").small().tooltip(tr("Zoom out")).clicked() {
                    self.zoom = Some((scale / 1.25).clamp(0.005, 8.0));
                }
                if ui
                    .button(format!("{:.0}%", scale * 100.0))
                    .small()
                    .tooltip(tr("Show at 100%"))
                    .clicked()
                {
                    self.zoom = Some(1.0);
                }
                if ui.button("+").small().tooltip(tr("Zoom in")).clicked() {
                    self.zoom = Some((scale * 1.25).clamp(0.005, 8.0));
                }
                ui.text(format!("{} × {}", size.x, size.y)).muted();
                let options: Vec<_> = languages
                    .iter()
                    .enumerate()
                    .filter_map(|(i, lang)| {
                        let name = lang.as_object()?.keys().next()?;
                        (!name.is_empty()).then_some((i, name))
                    })
                    .collect();
                if !options.is_empty() {
                    ui.select(&mut self.language, &options)
                        .small()
                        .aria_label(tr("Preview language"));
                }
            });

        let area = ui
            .custom_area(CANVAS_TAG, Sizing::FILL, Sizing::FILL)
            .opaque()
            .track_pointer()
            .keys(if self.preview.is_none() {
                &[Key::Escape, Key::Left, Key::Right, Key::Up, Key::Down]
            } else {
                &[Key::Escape]
            })
            .aria_label(tr("Screen canvas"));
        let response = if self.preview.is_some() {
            area.ime()
        } else {
            area
        }
        .response();
        ui.grab(&response);
        let viewport = response.rect();
        let fit = fit_scale(viewport, size);
        self.last_fit = Some(fit);
        let mut scale = self.zoom.unwrap_or(fit);
        let cursor = ui.pointer().map(|(x, y)| point(x, y));
        let pinch = ui.pinch_on(&response);
        let wheel_targets_widget = self.editing.wheel_resize_selected
            && self.preview.is_none()
            && selected.is_some()
            && pinch.is_none();
        if !wheel_targets_widget || self.drag.is_some() {
            self.wheel_resize = None;
        }
        if self.drag.is_none() {
            if response.hovered() && ui.input().middle_pressed {
                self.pan_start = cursor;
            }
            if let (Some(previous), Some(at)) = (self.pan_start, cursor) {
                self.pan = self.pan + at - previous;
                self.pan_start = Some(at);
                ui.set_cursor(CursorIcon::Grabbing);
            }
            if !ui.input().middle_down {
                self.pan_start = None;
            }

            if (response.hovered()
                && !wheel_targets_widget
                && !self.editing.disable_wheel_zoom
                && !self.preview.as_ref().is_some_and(Preview::dropdown_open))
                || pinch.is_some()
            {
                let factor = pinch.map_or_else(|| (-ui.input().scroll * 0.004).exp(), |p| p.factor);
                if factor.is_finite() && factor != 1.0 {
                    let next = (scale * factor).clamp(0.005, 8.0);
                    let anchor = pinch
                        .map(|p| point(p.center.0, p.center.1))
                        .or(cursor)
                        .unwrap_or(viewport.center())
                        - viewport.center();
                    self.pan = anchor - (anchor - self.pan) * (next / scale);
                    self.zoom = Some(next);
                    scale = next;
                }
            }
        }
        let display = centered_rect(viewport.center() + self.pan, size * scale);
        if self
            .drag
            .as_ref()
            .is_some_and(|d| d.screen != screen || selected.as_ref() != Some(&d.path))
            || ui.key_pressed_on(&response, Key::Escape)
            || ui.input().cancel
        {
            self.drag = None;
        }
        if let (Some(drag), Some(pointer)) = (&mut self.drag, cursor) {
            drag.update(pointer);
        }
        self.label_sizes.clear();
        let lang = Language::new(project.language.as_ref(), self.language);
        let nodes = visible_nodes(
            &current.data,
            display,
            viewport,
            scale,
            self.drag.as_ref(),
            self.preview.as_ref(),
            selected
                .as_deref()
                .zip(self.style_preview)
                .filter(|_| self.preview.is_none()),
            &mut Rotations::new(project, &mut self.images),
            &mut |path, widget| {
                let st = style(widget, 0);
                let size = self.fonts.measure_lines(
                    lang.font(widget, st, "font type"),
                    scale,
                    &LabelText::new(lang.text(widget, "text"), flag(&widget["recolor"])).text,
                    &st["Text"],
                )?;
                self.label_sizes.insert(path.to_vec(), size);
                Some(size)
            },
        );
        if self.preview.is_none()
            && self.drag.is_none()
            && let Some(path) = selected.as_deref()
            && let Some((_, axis, delta)) = [
                (Key::Left, "x", -1),
                (Key::Right, "x", 1),
                (Key::Up, "y", -1),
                (Key::Down, "y", 1),
            ]
            .into_iter()
            .find(|(key, _, _)| ui.key_pressed_on(&response, *key))
        {
            if self.editing.limit_position || self.editing.limit_parent_position {
                let roots = if layers.contains(path) {
                    crate::editing::selected_roots(layers)
                } else {
                    vec![path.to_vec()]
                };
                let step = if axis == "x" {
                    point(delta as f32, 0.)
                } else {
                    point(0., delta as f32)
                };
                let canvas = sized_rect(Point::default(), size);
                let mut rotations = Rotations::new(project, &mut self.images);
                if roots.iter().any(|path| {
                    if crate::editing::widget(&current.data, path).is_none() {
                        return true;
                    }
                    let geometry =
                        alignment::position_geometry(&current.data, path, &mut rotations);
                    let step = geometry.parent.vector(step);
                    geometry
                        .limits(self.editing, canvas, Point::default(), true)
                        .iter()
                        .any(|limit| !limit.fits(step))
                }) {
                    return false;
                }
            }
            return crate::editing::nudge(
                &mut project.screens[screen].data,
                path,
                layers,
                axis,
                delta,
            );
        }
        if self.preview.is_none()
            && let Some(pointer) = cursor.filter(|p| display.contains(p.x, p.y))
        {
            let mut target = ui.drop_target::<ToolboxWidget>(&response);
            if target.hovered() {
                let hit = nodes.iter().rev().find(|n| n.contains(pointer));
                if !hit.is_some_and(|node| node.locked) {
                    if let Some(tool) = target.drop() {
                        let parent = hit.map(|node| node.path.clone()).unwrap_or_default();
                        let origin = hit.map_or(display.left_top(), |node| {
                            content_origin(node.widget, node.rect, scale)
                        });
                        let parent_point =
                            hit.map_or(pointer, |n| n.children_transform.inverse().map(pointer));
                        let mut position = ((parent_point - origin) / scale).round();
                        if hit.is_some_and(|n| n.widget["class"] == "lv_win") {
                            position.y = position.y.max(0.0);
                        }
                        let screen = &mut project.screens[screen].data;
                        if let Ok(path) =
                            crate::editing::add(screen, &parent, tool.class, size.y as u32)
                        {
                            let geometry =
                                &mut crate::editing::widget_mut(screen, &path).unwrap()["geometry"];
                            geometry["x"] = (position.x as i64).into();
                            geometry["y"] = (position.y as i64).into();
                            *selected = Some(path);
                            return true;
                        }
                        return false;
                    }
                    self.drop_outline = Some(hit.map(|n| n.path.clone()).unwrap_or_default());
                }
            }
        }
        self.time = ui.elapsed().as_secs_f64();
        let elapsed = (self.time - self.playback_start).max(0.);
        if (self.preview.is_some()
            && !string(&project.manifest["display"]["preview viewfinder"]).is_empty())
            || nodes.iter().any(|n| {
                if n.scroll_text.is_some() || n.widget["widget"] == "Spinner" {
                    return true;
                }
                self.preview.is_some()
                    && match n.widget["class"].as_str() {
                        Some("lv_lottie") => {
                            !string(&n.widget["animation json"]).is_empty()
                                && self
                                    .lottie
                                    .get(&n.path)
                                    .is_none_or(media::LottiePreview::can_play)
                        }
                        Some("lv_animimg") => {
                            let count = n.widget["play count"].as_u64().unwrap_or(0);
                            items(&n.widget["frames"]).len() > 1
                                && (count == 0
                                    || elapsed * 1000.
                                        < count as f64
                                            * n.widget["duration ms"].as_f64().unwrap_or(1000.))
                        }
                        _ => false,
                    }
            })
        {
            ui.request_repaint_after(Duration::from_millis(40));
        }
        let active = nodes.iter().find(|n| selected.as_ref() == Some(&n.path));
        if wheel_targets_widget
            && response.hovered()
            && self.drag.is_none()
            && ui.input().scroll.is_finite()
            && ui.input().scroll != 0.
        {
            let Some(node) = active.filter(|n| !n.locked && !crate::image_size::enabled(n.widget))
            else {
                return false;
            };
            let initial = geometry(node.widget);
            if self.wheel_resize.as_ref().is_none_or(|r| {
                r.project != project.manifest_path
                    || r.screen != current.path
                    || r.path != node.path
                    || r.last != initial
            }) {
                self.wheel_resize = Some(alignment::WheelResize {
                    project: project.manifest_path.clone(),
                    screen: current.path.clone(),
                    path: node.path.clone(),
                    last: initial,
                    original: initial.size(),
                    factor: 1.,
                });
            }
            let resize = self.wheel_resize.as_mut().unwrap();
            let next = resize.resize(
                ui.input().scroll,
                node,
                display,
                scale,
                self.editing.limit_resize,
            );
            return next != initial
                && commit_geometry(
                    &mut project.screens[screen].data,
                    &resize.path,
                    initial,
                    next,
                );
        }
        if let Some(preview) = self.preview.as_mut() {
            preview.update(
                ui,
                &response,
                &nodes,
                screen,
                &project.manifest_path,
                cursor,
                scale,
                display.intersect(viewport),
            );
        } else if let Some(pointer) = cursor.filter(|_| response.hovered() || response.pressed()) {
            let handle = active
                .filter(|n| !n.locked)
                .and_then(|n| ResizeHandle::hit(n, pointer));
            let node = if handle.is_some() {
                active
            } else {
                nodes
                    .iter()
                    .rev()
                    .find(|n| !n.locked && n.contains(pointer))
            };
            let group_move = handle.is_none()
                && layers.len() > 1
                && node.is_some_and(|n| layers.contains(&n.path));
            let roots = if group_move {
                crate::editing::selected_roots(layers)
            } else {
                Vec::new()
            };
            let node = if group_move {
                node.and_then(|hit| {
                    nodes
                        .iter()
                        .find(|n| roots.contains(&n.path) && hit.path.starts_with(&n.path))
                })
            } else {
                node
            };
            if let Some(drag) = &self.drag {
                ui.set_cursor(
                    drag.handle
                        .map_or(CursorIcon::Grab, |h| h.cursor(drag.transform)),
                );
            } else if let Some(n) = node.filter(|n| !n.locked) {
                ui.set_cursor(handle.map_or(CursorIcon::Grab, |h| h.cursor(n.transform)));
                if ui.input().pressed {
                    let initial = geometry(n.widget);
                    let companions = roots
                        .iter()
                        .filter(|p| **p != n.path)
                        .map(|path| {
                            let other = nodes
                                .iter()
                                .find(|other| &other.path == path && !other.locked)?;
                            Some((path.clone(), geometry(other.widget), other.parent))
                        })
                        .collect::<Option<Vec<_>>>();
                    let Some(companions) = companions else {
                        return false;
                    };
                    self.drag = Some(Drag {
                        companions,
                        alignment: Alignment::new(display, n, &nodes, self.editing, scale, &roots),
                        screen,
                        path: n.path.clone(),
                        parent: n.parent,
                        transform: n.transform,
                        press: pointer,
                        initial,
                        preview: initial,
                        handle,
                        scale,
                    });
                }
            }
            if ui.input().pressed {
                *selected = node.map(|n| n.path.clone());
            }
        }
        if ui.input().released {
            return self
                .drag
                .take()
                .is_some_and(|d| apply_drag(&mut project.screens[screen].data, &d));
        }
        if !ui.input().down {
            self.drag = None;
        }
        false
    }

    pub fn paint(
        &mut self,
        frame: &mut cpui::Frame<'_>,
        viewport: Rect,
        project: &Project,
        screen: usize,
        selected: &Option<Vec<usize>>,
    ) {
        let Some(current) = project.screens.get(screen) else {
            return;
        };
        let size = screen_size(project);
        let scale = self.zoom.unwrap_or_else(|| fit_scale(viewport, size));
        let display = centered_rect(viewport.center() + self.pan, size * scale);
        let lang = Language::new(project.language.as_ref(), self.language);
        let nodes = visible_nodes(
            &current.data,
            display,
            viewport,
            scale,
            self.drag.as_ref(),
            self.preview.as_ref(),
            selected
                .as_deref()
                .zip(self.style_preview)
                .filter(|_| self.preview.is_none()),
            &mut Rotations::new(project, &mut self.images),
            &mut |path, _| self.label_sizes.get(path).copied(),
        );
        let shared = RefCell::new(frame);
        let painter = Painter {
            frame: &shared,
            clip: viewport,
            opacity: 1.0,
            time: self.time,
        };
        let (background, grid_color) = if self.light_workspace {
            (0xe5ecf2, 0xcbd7e2)
        } else {
            (0x101923, 0x1d2a38)
        };
        painter.rect_filled(viewport, 0.0, Color::hex(background));
        let grid = Stroke::new(1.0, Color::hex(grid_color));
        // Anchor the work surface to the screen origin as the view is panned.
        let pitch = 24.0;
        let mut x = viewport.x + (display.x - viewport.x).rem_euclid(pitch);
        while x < viewport.right() {
            painter.line_segment([point(x, viewport.y), point(x, viewport.bottom())], grid);
            x += pitch;
        }
        let mut y = viewport.y + (display.y - viewport.y).rem_euclid(pitch);
        while y < viewport.bottom() {
            painter.line_segment([point(viewport.x, y), point(viewport.right(), y)], grid);
            y += pitch;
        }
        painter.rect_filled(display, 0.0, color(&current.data["screen color"], BLACK));
        let sources: HashMap<_, _> = items(&project.manifest["images"])
            .iter()
            .filter_map(|im| Some((im["name"].as_str()?, im["filename"].as_str()?)))
            .collect();
        let playback = if self.preview.is_some() {
            (self.time - self.playback_start).max(0.)
        } else {
            0.
        };
        let photo_path = sources
            .get(string(&project.manifest["display"]["preview viewfinder"]))
            .and_then(|name| project.resource_path(name).ok());
        self.viewfinder_images
            .retain(|path, _| Some(path) == photo_path.as_ref());
        if let Some(photo) = photo_path.and_then(|path| {
            cached_image(&mut self.viewfinder_images, &path, viewfinder::Photo::load)
        }) {
            photo.draw_background(&painter, photo.bounds(display, playback), display);
        }
        self.lottie.retain(|path, _| {
            nodes
                .iter()
                .any(|n| &n.path == path && n.widget["class"] == "lv_lottie")
        });
        for node in &nodes {
            let mut outer = painter;
            outer.opacity *= node.opacity;
            let widget = node
                .styled
                .as_ref()
                .or_else(|| {
                    self.preview
                        .as_ref()
                        .and_then(|r| r.overrides.get(&node.path))
                })
                .unwrap_or(node.widget);
            let down = self
                .preview
                .as_ref()
                .is_some_and(|r| r.pressed.as_ref() == Some(&node.path));
            let kind = string(&widget["widget"]);
            let st = style(widget, 0);
            let outline = &st["Outline"];
            let outline_width = number(&outline["outline_width"], 0.0) * scale;
            let pad = (number(&outline["outline_pad"], 0.0) * scale + outline_width).max(0.);
            let shadow = BoxShadow::from_style(st, scale);
            let pad = pad.max(shadow.map_or(0., |s| s.extent()));
            let default_radius = if kind == "Switch" {
                node.rect.w.min(node.rect.h) / 2.
            } else {
                0.
            };
            self.rotation_surface
                .draw(&outer, node, node.rect.expand(pad), |outer, origin| {
                    let rect = node.rect.translate(origin * -1.);
                    if let Some(shadow) = shadow {
                        shadow.draw(
                            outer,
                            rect,
                            number(&st["Mix"]["radius"], default_radius / scale) * scale,
                        );
                    }
                    if outline_width > 0.0 {
                        let outside = rect.expand(number(&outline["outline_pad"], 0.0) * scale);
                        let radius = number(&st["Mix"]["radius"], 0.0) * scale;
                        let ink = colored(
                            &outline["outline_color"],
                            WHITE,
                            alpha(&outline["outline_opa"], 255),
                        );
                        outer.rect_stroke(
                            outside,
                            radius,
                            Stroke::new(outline_width, ink),
                            Edge::Outside,
                        );
                    }
                    let p = outer.with_clip_rect(rect);
                    let opaque = matches!(
                        kind,
                        "Container"
                            | "Button"
                            | "Message box"
                            | "Bar"
                            | "Slider"
                            | "Chart"
                            | "Calendar"
                            | "Table"
                            | "List"
                            | "Page"
                            | "Tabview"
                            | "Window"
                            | "Tile view"
                            | "Button Matrix"
                            | "Keyboard"
                            | "Spinbox"
                            | "Text area"
                            | "Dropdown"
                            | "Roller"
                    );
                    let bg = if kind == "Switch" {
                        Color::hex(0x494949)
                    } else {
                        Color::hex(0x363636)
                    };
                    draw_box_surface(
                        &p,
                        rect,
                        st,
                        scale,
                        bg,
                        if opaque || kind == "Switch" { 255 } else { 0 },
                        default_radius,
                    );
                    let pattern = &st["Patter"];
                    if let Some(name) = pattern["pattern_image"].as_str()
                        && let Some(path) = sources
                            .get(name)
                            .and_then(|source| project.resource_path(source).ok())
                        && let Some(image) =
                            cached_image(&mut self.images, &path, PreviewImage::load)
                    {
                        let image = image.recolored(
                            &pattern["pattern_recolor"],
                            &pattern["pattern_recolor_opa"],
                        );
                        let tile = point(image.width() as f32, image.height() as f32) * scale;
                        let bounds = if pattern["pattern_repeat"] == true
                            || pattern["pattern_repeat"] == 1
                        {
                            rect
                        } else {
                            sized_rect(rect.center() - tile * 0.5, tile)
                        };
                        p.tiled_image(
                            bounds,
                            image,
                            point(0.0, 0.0),
                            scale,
                            f32::from(alpha(&pattern["pattern_opa"], 255)) / 255.0,
                        );
                    }
                    let img_style = &st["Image"];
                    match kind {
                        "Label" => self.fonts.draw(
                            &p,
                            rect,
                            lang.font(widget, st, "font type"),
                            scale,
                            |p, rect, font| {
                                draw_label(
                                    p,
                                    rect,
                                    widget,
                                    st,
                                    &lang,
                                    scale,
                                    font,
                                    node.scroll_text,
                                )
                            },
                        ),
                        "Span" => media::spans(&mut self.fonts, &p, rect, widget, st, scale),
                        "Lottie" => {
                            media::LottiePreview::draw(&mut self.lottie, node, &p, rect, playback)
                        }
                        "Animation Image" => {
                            let name = media::animation_frame(widget, playback);
                            if let Some(image) = name
                                .and_then(|n| sources.get(n))
                                .and_then(|source| project.resource_path(source).ok())
                                .and_then(|path| {
                                    cached_image(&mut self.images, &path, PreviewImage::load)
                                })
                            {
                                let image = image.recolored(
                                    &img_style["image_recolor"],
                                    &img_style["image_recolor_opa"],
                                );
                                let dest = centered_rect(
                                    rect.center(),
                                    point(image.width() as f32, image.height() as f32) * scale,
                                );
                                let opacity = p.opacity
                                    * f32::from(alpha(&st["Image"]["image_opa"], 255))
                                    / 255.;
                                p.frame.borrow_mut().with_opacity(opacity, |f| {
                                    f.pixels_scaled(
                                        dest,
                                        image.width(),
                                        image.height(),
                                        image.as_raw(),
                                        p.clip,
                                    )
                                });
                            } else {
                                missing_image(&p, rect, name.unwrap_or("Animation Image"));
                            }
                        }
                        "Image" | "Image button" => {
                            let key = if kind == "Image" {
                                "source".to_owned()
                            } else {
                                format!("source {}", controls::button_state(widget, down))
                            };
                            let source = widget[key.as_str()]
                                .as_str()
                                .filter(|s| *s != "default")
                                .or_else(|| widget["source released"].as_str())
                                .unwrap_or("");
                            let mut middle = rect;
                            for (key, left) in [("released left", true), ("released right", false)]
                            {
                                if let Some(image) = widget[key]
                                    .as_str()
                                    .and_then(|s| sources.get(s))
                                    .and_then(|s| project.resource_path(s).ok())
                                    .and_then(|path| {
                                        cached_image(&mut self.images, &path, PreviewImage::load)
                                    })
                                {
                                    let image = image.recolored(
                                        &img_style["image_recolor"],
                                        &img_style["image_recolor_opa"],
                                    );
                                    let width = (image.width() as f32 * scale).min(middle.w);
                                    let x = if left {
                                        middle.x
                                    } else {
                                        middle.right() - width
                                    };
                                    p.tiled_image(
                                        Rect::new(x, rect.y, width, rect.h),
                                        image,
                                        point(0., 0.),
                                        scale,
                                        f32::from(alpha(&img_style["image_opa"], 255)) / 255.,
                                    );
                                    if left {
                                        middle.x += width;
                                    }
                                    middle.w -= width;
                                }
                            }
                            if !source.is_empty() && source != "default" {
                                let path = sources
                                    .get(source)
                                    .and_then(|s| project.resource_path(s).ok());
                                let image = path.as_deref().and_then(|path| {
                                    cached_image(&mut self.images, path, PreviewImage::load)
                                });
                                if let Some(image) = image {
                                    let image = image.recolored(
                                        &img_style["image_recolor"],
                                        &img_style["image_recolor_opa"],
                                    );
                                    let offset = &widget["offset"];
                                    p.tiled_image(
                                        middle,
                                        image,
                                        point(number(&offset["X"], 0.0), number(&offset["Y"], 0.0)),
                                        scale,
                                        f32::from(alpha(&st["Image"]["image_opa"], 255)) / 255.0,
                                    );
                                } else {
                                    missing_image(&p, rect, source);
                                }
                            }
                        }
                        "Bar" | "Slider" => draw_range(&p, rect, widget, scale),
                        "Spinner" => draw_spinner(&p, rect, widget, scale),
                        "Line" => draw_line(&p, rect, widget, st, scale),
                        "Message box" => self.fonts.draw(
                            &p,
                            rect,
                            lang.font(widget, style(widget, 0), "font type(bg)"),
                            scale,
                            |p, rect, font| draw_message(p, rect, widget, &lang, scale, font),
                        ),
                        "Container" | "Button" => {}
                        _ if controls::draw(
                            &mut self.fonts,
                            &p,
                            rect,
                            widget,
                            st,
                            scale,
                            &lang,
                        ) || widgets::draw(&mut self.fonts, &p, rect, widget, st, scale) => {}
                        _ => {
                            p.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, GRAY), Edge::Inside);
                            p.text(
                                rect.center(),
                                TextAnchor::Center,
                                kind,
                                Font::ui(12.0),
                                LIGHT_GRAY,
                            );
                        }
                    }
                });
        }
        painter.rect_stroke(
            display,
            0.0,
            Stroke::new(1.0_f32, Color::hex(0x577087)),
            Edge::Outside,
        );
        if self.preview.is_none() {
            for node in nodes.iter().filter(|n| controls::initially_open(n)) {
                controls::paint_dropdown_popup(
                    &mut self.fonts,
                    &painter,
                    node.transform.bounds(node.rect),
                    viewport.intersect(display),
                    node.styled.as_ref().unwrap_or(node.widget),
                    scale,
                    0.,
                );
            }
        }
        if let Some(preview) = self.preview.as_ref() {
            preview.paint_popup(
                &mut self.fonts,
                &painter,
                &nodes,
                scale,
                viewport.intersect(display),
            );
        } else if let Some(path) = &self.drop_outline {
            let ink = Color::hex(0x44edba);
            if let Some(node) = nodes.iter().find(|n| &n.path == path) {
                self.rotation_surface.outline(&painter, node, ink, 3.);
            } else {
                painter.rect_stroke(
                    display.intersect(viewport),
                    0.,
                    Stroke::new(3., ink),
                    Edge::Inside,
                );
            }
        } else if let Some(node) = nodes.iter().find(|n| selected.as_ref() == Some(&n.path)) {
            let ink = if node.locked {
                Color::hex(0xf4bb68)
            } else {
                Color::hex(0x81caff)
            };
            self.rotation_surface.outline(&painter, node, ink, 1.5);
            if !node.locked {
                for (_, center) in ResizeHandle::visible(node) {
                    painter.rect_filled(centered_rect(center, Point::splat(6.0)), 0.0, ink);
                }
            }
        }
        if let Some(drag) = &self.drag {
            drag.alignment.paint(&painter, display);
        }
    }

    pub fn thumbnail(&mut self, path: &Path) -> Option<&cpui::Bitmap> {
        cached_image(&mut self.thumbnails, path, |path| {
            let image = image::DynamicImage::ImageRgba8(load_image(path)?)
                .thumbnail(112, 72)
                .into_rgba8();
            cpui::Bitmap::from_rgba(image.width(), image.height(), image.into_raw())
        })
        .map(|bitmap| &*bitmap)
    }
}

struct PreviewImage {
    original: image::RgbaImage,
    tinted: Option<([u8; 4], image::RgbaImage)>,
}

impl PreviewImage {
    fn load(path: &Path) -> Option<Self> {
        Some(Self {
            original: load_image(path)?,
            tinted: None,
        })
    }

    fn recolored(&mut self, tint: &Value, opacity: &Value) -> &image::RgbaImage {
        let amount = alpha(opacity, 0);
        if amount == 0 {
            return &self.original;
        }
        let color = color(tint, BLACK);
        let key = [
            (color.r * 255.).round() as u8,
            (color.g * 255.).round() as u8,
            (color.b * 255.).round() as u8,
            amount,
        ];
        if self.tinted.as_ref().is_none_or(|(old, _)| old != &key) {
            let mut image = self.original.clone();
            for pixel in image.pixels_mut() {
                for (component, target) in pixel.0[..3].iter_mut().zip(key) {
                    *component = ((u32::from(*component) * u32::from(255 - amount)
                        + u32::from(target) * u32::from(amount)
                        + 127)
                        / 255) as u8;
                }
            }
            self.tinted = Some((key, image));
        }
        &self.tinted.as_ref().unwrap().1
    }
}

fn cached_image<'a, T>(
    images: &'a mut HashMap<PathBuf, CachedImage<T>>,
    path: &Path,
    load: impl FnOnce(&Path) -> Option<T>,
) -> Option<&'a mut T> {
    let now = Instant::now();
    if images
        .get(path)
        .is_none_or(|entry| now.duration_since(entry.checked) >= Duration::from_secs(2))
    {
        let modified = path.metadata().ok().and_then(|m| m.modified().ok());
        if let Some(entry) = images.get_mut(path).filter(|e| e.modified == modified) {
            entry.checked = now;
        } else {
            let pixels = load(path);
            images.insert(
                path.to_owned(),
                CachedImage {
                    checked: now,
                    modified,
                    pixels,
                },
            );
        }
    }
    images.get_mut(path)?.pixels.as_mut()
}

fn load_image(path: &Path) -> Option<image::RgbaImage> {
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    Some(reader.decode().ok()?.into_rgba8())
}

fn missing_image(p: &Painter, rect: Rect, name: &str) {
    let edge = Color::hex(0xb6806a);
    p.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, edge), Edge::Inside);
    p.line_segment(
        [rect.left_bottom(), rect.right_top()],
        Stroke::new(1.0_f32, edge),
    );
    if rect.w > 64.0 && rect.h > 20.0 {
        p.text(
            rect.center(),
            TextAnchor::Center,
            name,
            Font::ui(11.0),
            LIGHT_GRAY,
        );
    }
}

struct Language<'a> {
    ids: HashMap<&'a str, usize>,
    translations: &'a [Value],
    fonts: &'a [Value],
}

impl<'a> Language<'a> {
    fn new(table: Option<&'a Value>, index: usize) -> Self {
        let table = table.unwrap_or(&Value::Null);
        let ids = items(&table["string id"])
            .iter()
            .enumerate()
            .filter_map(|(i, v)| Some((v.as_str()?, i)))
            .collect();
        let translations = table["languages"]
            .get(index)
            .and_then(Value::as_object)
            .and_then(|m| m.values().next())
            .map(items)
            .unwrap_or_default();
        let fonts = table["font names"]
            .get(index)
            .map(items)
            .unwrap_or_default();
        Self {
            ids,
            translations,
            fonts,
        }
    }

    fn text<'b>(&'b self, widget: &'b Value, fallback: &str) -> &'b str {
        let id = string(&widget["string id"]);
        if !matches!(id, "" | "None") {
            return self
                .ids
                .get(id)
                .and_then(|i| self.translations.get(*i))
                .and_then(Value::as_str)
                .unwrap_or_else(|| string(&widget[fallback]));
        }
        widget[fallback]
            .as_str()
            .unwrap_or_else(|| match string(&widget["widget"]) {
                "Label" => "Text",
                "Message box" => "Message",
                _ => "",
            })
    }

    fn font<'b>(&'b self, widget: &'b Value, fallback: &'b Value, field: &str) -> &'b str {
        if self.ids.contains_key(string(&widget["string id"])) {
            let index = string(&widget[field])
                .strip_prefix("Font_Type")
                .and_then(|s| s.parse::<usize>().ok());
            if let Some(font) = index
                .and_then(|i| self.fonts.get(i))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                return font;
            }
        }
        string(&fallback["Text"]["text_font"])
    }
}

fn font_size(name: &str) -> f32 {
    name.split_ascii_whitespace()
        .rev()
        .find_map(|token| token.parse::<f32>().ok())
        .filter(|n| n.is_finite())
        .unwrap_or(16.0)
        .clamp(1.0, 512.0)
}

#[derive(Clone, Copy)]
struct BoxShadow {
    blur: f32,
    spread: f32,
    offset: Point,
    color: Color,
}

impl BoxShadow {
    fn from_style(style: &Value, scale: f32) -> Option<Self> {
        let shadow = &style["Shadow"];
        let width = number(&shadow["shadow_width"], 0.);
        let opacity = alpha(&shadow["shadow_opa"], 255);
        if width <= 0. || opacity == 0 {
            return None;
        }
        Some(Self {
            blur: width * scale / 2.,
            spread: number(&shadow["shadow_spread"], 0.) * scale,
            offset: point(
                number(&shadow["shadow_ofs_x"], 0.),
                number(&shadow["shadow_ofs_y"], 0.),
            ) * scale,
            color: colored(&shadow["shadow_color"], BLACK, opacity),
        })
    }

    fn extent(self) -> f32 {
        (self.offset.x.abs().max(self.offset.y.abs()) + self.spread + self.blur + 1.).max(0.)
    }

    fn draw(self, p: &Painter, rect: Rect, radius: f32) {
        let core = rect.expand(self.spread).translate(self.offset);
        if !core.is_positive() || !core.expand(self.blur + 1.).intersect(p.clip).is_positive() {
            return;
        }
        let ink = self.color.alpha(self.color.a * p.opacity);
        p.frame.borrow_mut().within(p.clip, |frame| {
            let covered = frame.covered(rect, radius.max(0.));
            frame.shadow(core, radius.max(0.), self.blur, 0., ink, Some(covered));
        });
    }
}

fn draw_box(p: &Painter, rect: Rect, style: &Value, scale: f32, opaque: bool) {
    draw_box_defaults(
        p,
        rect,
        style,
        scale,
        Color::hex(0x363636),
        if opaque { 255 } else { 0 },
        0.,
    );
}

fn draw_box_defaults(
    p: &Painter,
    rect: Rect,
    style: &Value,
    scale: f32,
    bg_color: Color,
    opacity: u8,
    default_radius: f32,
) {
    if let Some(shadow) = BoxShadow::from_style(style, scale) {
        shadow.draw(
            p,
            rect,
            number(&style["Mix"]["radius"], default_radius / scale) * scale,
        );
    }
    draw_box_surface(p, rect, style, scale, bg_color, opacity, default_radius);
}

fn draw_box_surface(
    p: &Painter,
    rect: Rect,
    style: &Value,
    scale: f32,
    bg_color: Color,
    opacity: u8,
    default_radius: f32,
) {
    if !rect.is_positive() {
        return;
    }
    let bg = &style["Background"];
    let radius = (number(&style["Mix"]["radius"], default_radius / scale) * scale)
        .clamp(0.0, rect.w.min(rect.h) / 2.0);
    let fill = colored(&bg["bg_color"], bg_color, alpha(&bg["bg_opa"], opacity));
    if fill.a > 0.0 {
        let dir = &bg["bg_grad_dir"];
        let vertical = dir == 1 || dir == "Vertical";
        if (vertical || dir == 2 || dir == "Horizontal") && bg["bg_grad_color"].is_string() {
            let end = color(&bg["bg_grad_color"], fill).alpha(fill.a);
            let start = (number(&bg["bg_main_stop"], 0.0) / 255.0).clamp(0.0, 1.0);
            let stop = (number(&bg["bg_grad_stop"], 255.0) / 255.0).clamp(start, 1.0);
            p.gradient(rect, radius, vertical, [(fill, start), (end, stop)]);
        } else {
            p.rect_filled(rect, radius, fill);
        }
    }
    let border = &style["Border"];
    let width = number(&border["border_width"], 0.0) * scale;
    let stroke = Stroke::new(
        width,
        colored(
            &border["border_color"],
            GRAY,
            alpha(&border["border_opa"], 255),
        ),
    );
    if width > 0.0 {
        let mask = border["border_side"].as_u64().unwrap_or(15);
        if mask & 15 == 15 {
            p.rect_stroke(rect, radius, stroke, Edge::Inside);
        } else {
            for (bit, a, b) in [
                (1, rect.left_bottom(), rect.right_bottom()),
                (2, rect.left_top(), rect.right_top()),
                (4, rect.left_top(), rect.left_bottom()),
                (8, rect.right_top(), rect.right_bottom()),
            ] {
                if mask & bit != 0 {
                    p.line_segment([a, b], stroke);
                }
            }
        }
    }
}

fn inner_rect(rect: Rect, st: &Value, scale: f32) -> Rect {
    let pad = &st["Padding"];
    corners_rect(
        rect.left_top()
            + point(number(&pad["pad_left"], 0.0), number(&pad["pad_top"], 0.0)) * scale,
        rect.right_bottom()
            - point(
                number(&pad["pad_right"], 0.0),
                number(&pad["pad_bottom"], 0.0),
            ) * scale,
    )
}

fn draw_label(
    p: &Painter,
    rect: Rect,
    w: &Value,
    st: &Value,
    lang: &Language<'_>,
    scale: f32,
    font: Font,
    scroll_text: Option<Point>,
) {
    let content = inner_rect(rect, st, scale);
    let label = LabelText::new(lang.text(w, "text"), flag(&w["recolor"]));
    if label.text.is_empty() || !content.is_positive() {
        return;
    }
    let size = font.size;
    let text_style = &st["Text"];
    let ink = colored(
        &text_style["text_color"],
        WHITE,
        alpha(&text_style["text_opa"], 255),
    );
    let font = font.letter_spacing(number(&text_style["text_letter_space"], 0.0) * scale);
    let line_height = text_style["text_line_space"]
        .as_f64()
        .map(|space| (size + space as f32 * scale).max(1.0));
    let p = p.with_clip_rect(content);
    let draw = |bounds| {
        p.colored_paragraph(
            bounds,
            &label.text,
            font,
            ink,
            string(&w["align"]),
            string(&w["long mode"]),
            line_height,
            text_style["text_decor"].as_u64().unwrap_or(0),
            &label.colors,
        )
    };
    let Some(text_size) = scroll_text else {
        draw(content);
        return;
    };
    let horizontal = text_size.x > content.w;
    let (length, viewport, axis) = if horizontal {
        (text_size.x, content.w, point(1., 0.))
    } else {
        (text_size.y, content.h, point(0., 1.))
    };
    let bounds = sized_rect(content.left_top(), content.size().max(text_size));
    let travel = p.time * f64::from(32. * scale);
    if w["long mode"] == "Roll Circularly" {
        let period = length + font.size * 2.;
        let offset = travel.rem_euclid(f64::from(period)) as f32;
        draw(bounds.translate(axis * -offset));
        draw(bounds.translate(axis * (period - offset)));
    } else {
        let distance = length - viewport;
        let phase = travel.rem_euclid(f64::from(2. * distance)) as f32;
        draw(bounds.translate(axis * -(distance - (distance - phase).abs())));
    }
}

fn range_is_horizontal(track: Rect, w: &Value) -> bool {
    match w["orientation"].as_str() {
        Some("Horizontal") => true,
        Some("Vertical") => false,
        _ => track.w >= track.h,
    }
}

fn draw_range(p: &Painter, rect: Rect, w: &Value, scale: f32) {
    let min = number(&w["range"]["min"], 0.0);
    let max = number(&w["range"]["max"], 100.0);
    let length = max - min;
    if length <= 0.0 {
        return;
    }
    let track = inner_rect(rect, style(w, 0), scale);
    if !track.is_positive() {
        return;
    }
    let frac = ((number(&w["value"], min) - min) / length).clamp(0.0, 1.0);
    let start = if string(&w["type"]).eq_ignore_ascii_case("symmetrical") {
        (-min / length).clamp(0.0, 1.0)
    } else if matches!(w["type"].as_str(), Some("Custom" | "Range")) {
        ((number(&w["start value"], min) - min) / length).clamp(0., 1.)
    } else {
        0.0
    };
    let (a, b) = (frac.min(start), frac.max(start));
    let horizontal = range_is_horizontal(track, w);
    let (fill, center, diameter) = if horizontal {
        (
            Rect::new(track.x + track.w * a, track.y, track.w * (b - a), track.h),
            point(track.x + track.w * frac, track.center().y),
            track.h,
        )
    } else {
        (
            Rect::new(
                track.x,
                track.y + track.h * (1.0 - b),
                track.w,
                track.h * (b - a),
            ),
            point(track.center().x, track.y + track.h * (1.0 - frac)),
            track.w,
        )
    };
    draw_box(p, fill, style(w, 1), scale, true);
    if w["widget"] == "Slider" {
        let st = style(w, 2);
        let pad = &st["Padding"];
        let l = number(&pad["pad_left"], 0.0) * scale;
        let t = number(&pad["pad_top"], 0.0) * scale;
        let knob = Rect::new(
            center.x - diameter / 2.0 - l,
            center.y - diameter / 2.0 - t,
            diameter + l + number(&pad["pad_right"], 0.0) * scale,
            diameter + t + number(&pad["pad_bottom"], 0.0) * scale,
        );
        draw_box(p, knob, st, scale, true);
    }
}

fn line_stroke(style: &Value, scale: f32, default_width: f32) -> Stroke {
    let line = &style["Line"];
    Stroke::new(
        number(&line["line_width"], default_width).max(0.0) * scale,
        colored(&line["line_color"], WHITE, alpha(&line["line_opa"], 255)),
    )
}

fn rounded_arc(st: &Value) -> bool {
    let v = st["Arc"]
        .get("arc_rounded")
        .unwrap_or(&st["Line"]["line_rounded"]);
    v.as_bool()
        .unwrap_or_else(|| v.as_i64().is_some_and(|n| n != 0))
}

fn draw_spinner(p: &Painter, rect: Rect, w: &Value, scale: f32) {
    let stroke = |part, width| {
        let st = style(w, part);
        let base = line_stroke(st, scale, width);
        let arc = &st["Arc"];
        Stroke::new(
            number(&arc["arc_width"], base.width / scale) * scale,
            color(&arc["arc_color"], base.color)
                .alpha(number(&arc["arc_opa"], base.color.a * 255.) / 255.),
        )
    };
    let base = stroke(0, 2.);
    let indicator = stroke(1, 4.);
    let radius = (rect.size().min_elem() * 0.5 - indicator.width.max(base.width) * 0.5).max(0.0);
    p.circle_stroke(rect.center(), radius, base);
    let arc = number(&w["arc length"], 60.0)
        .clamp(0.0, 360.0)
        .to_radians();
    let time = p.time;
    let period = f64::from(number(&w["spin time(ms)"], 1000.0).max(1.0)) / 1000.0;
    let direction = if string(&w["spin dir"]).eq_ignore_ascii_case("backward") {
        -1.0
    } else {
        1.0
    };
    let start = (time.rem_euclid(period) / period) as f32 * std::f32::consts::TAU * direction;
    if arc <= 0. || radius <= 0. || indicator.width <= 0. {
        return;
    }
    let indicator_style = style(w, 1);
    if rounded_arc(indicator_style) && arc < std::f32::consts::TAU {
        for angle in [start, start + arc] {
            p.circle_filled(
                rect.center() + Point::angled(angle) * radius,
                indicator.width / 2.,
                indicator.color,
            );
        }
    }
    let segments = (arc * radius / 4.0).ceil().clamp(4.0, 90.0) as usize;
    let points = (0..=segments)
        .map(|i| rect.center() + Point::angled(start + arc * i as f32 / segments as f32) * radius)
        .collect();
    p.polyline(points, indicator);
}

fn draw_line(p: &Painter, rect: Rect, w: &Value, st: &Value, scale: f32) {
    let points: Vec<_> = items(&w["points"])
        .iter()
        .map(|q| {
            let x = number(&q["x"], 0.0) * scale;
            let mut y = number(&q["y"], 0.0) * scale;
            if flag(&w["inverty"]) {
                y = rect.h - y;
            }
            rect.left_top() + point(x, y)
        })
        .collect();
    if points.len() >= 2 {
        let line = &st["Line"];
        let dash = [
            number(&line["line_dash_width"], 0.) * scale,
            number(&line["line_dash_gap"], 0.) * scale,
        ];
        p.styled_polyline(points, line_stroke(st, scale, 1.0), &dash, rounded_arc(st));
    }
}

fn draw_message(p: &Painter, rect: Rect, w: &Value, lang: &Language<'_>, scale: f32, font: Font) {
    let st = style(w, 0);
    let inside = inner_rect(rect.shrink(6.0 * scale), st, scale);
    if !inside.is_positive() {
        return;
    }
    let mut inside = inside;
    if let Some(title) = w["title"].as_str().filter(|s| !s.is_empty()) {
        let height = (24. * scale).min(inside.h);
        p.text(
            point(inside.x, inside.y + height / 2.),
            TextAnchor::LeftCenter,
            title,
            font,
            WHITE,
        );
        if w["close button"] == true {
            p.text(
                point(inside.right() - 8. * scale, inside.y + height / 2.),
                TextAnchor::Center,
                "×",
                font,
                WHITE,
            );
        }
        inside.y += height;
        inside.h -= height;
    }
    let text = lang.text(w, "content");
    let ink = colored(
        &st["Text"]["text_color"],
        WHITE,
        alpha(&st["Text"]["text_opa"], 255),
    );
    if !text.is_empty() {
        let text_style = &st["Text"];
        let font = font.letter_spacing(number(&text_style["text_letter_space"], 0.) * scale);
        p.paragraph(
            inside,
            text,
            font,
            ink,
            "Left",
            "Break",
            text_style["text_line_space"]
                .as_f64()
                .map(|space| font.size + space as f32 * scale),
            text_style["text_decor"].as_u64().unwrap_or(0),
        );
    }
    let buttons: Vec<_> = string(&w["button's text"])
        .split(',')
        .filter(|s| !s.is_empty())
        .collect();
    if buttons.is_empty() {
        return;
    }
    let panel = corners_rect(
        point(inside.x, inside.bottom() - inside.h.min(font.size * 2.0)),
        inside.right_bottom(),
    );
    draw_box(p, panel, style(w, 64), scale, true);
    let button_style = style(w, 65);
    let btn_ink = color(&button_style["Text"]["text_color"], WHITE);
    let width = panel.w / buttons.len() as f32;
    for (index, label) in buttons.into_iter().enumerate() {
        let part = sized_rect(
            panel.left_top() + point(index as f32 * width, 0.0),
            point(width, panel.h),
        )
        .shrink(2.0 * scale);
        draw_box(p, part, button_style, scale, true);
        p.with_clip_rect(part)
            .text(part.center(), TextAnchor::Center, label, font, btn_ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn nested_hit_coordinates_inherit_clip_lock_and_visibility() {
        let widgets = json!([{
            "geometry":{"x":10,"y":8,"width":40,"height":30},"locked":true,
            "children":[
              {"geometry":{"x":30,"y":20,"width":20,"height":20}},
              {"hidden":true,"geometry":{"x":0,"y":0,"width":10,"height":10}}
            ]
        }]);
        let view = sized_rect(point(100.0, 50.0), point(400.0, 240.0));
        let layer = Layer {
            transform: Transform::IDENTITY,
            masks: Vec::new(),
            origin: view.left_top(),
            clip: view,
            locked: false,
            opacity: 1.0,
        };
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(&dir.path().join("test.lvglp"), "test", 100, 100).unwrap();
        let mut nodes = Vec::new();
        collect(
            items(&widgets),
            &mut Vec::new(),
            &layer,
            2.0,
            None,
            None,
            None,
            &mut nodes,
            &mut Rotations::new(&project, &mut HashMap::new()),
            &mut |_, _| None,
        );
        assert_eq!(nodes.len(), 2);
        let child = &nodes[1];
        assert_eq!(child.path, vec![0, 0]);
        assert!(child.locked);
        assert_eq!(child.rect.left_top(), point(180.0, 106.0));
        assert_eq!(child.rect.intersect(child.clip).size(), point(20.0, 20.0));
    }

    #[test]
    fn drag_commits_parent_local_coordinates_once_at_display_scale() {
        let mut screen = json!({"widgets":[{"geometry":{"x":40,"y":40,"width":100,"height":100},
            "children":[{"geometry":{"x":3,"y":7,"width":18,"height":9,"extra":1}}]}]});
        let initial = geometry(&screen["widgets"][0]["children"][0]);
        let mut drag = Drag {
            companions: Vec::new(),
            alignment: Alignment::default(),
            screen: 0,
            path: vec![0, 0],
            parent: Transform::IDENTITY,
            transform: Transform::IDENTITY,
            press: point(200.0, 200.0),
            initial,
            preview: initial,
            handle: None,
            scale: 2.0,
        };
        drag.update(point(212.0, 208.0));
        assert!(apply_drag(&mut screen, &drag));
        assert!(!apply_drag(&mut screen, &drag));
        assert_eq!(
            screen["widgets"][0]["children"][0]["geometry"],
            json!({"x":9,"y":11,"width":18,"height":9,"extra":1})
        );
        drag.initial = drag.preview;
        drag.handle = Some(ResizeHandle::new(1, 1));
        drag.update(point(224.0, 194.0));
        assert!(apply_drag(&mut screen, &drag));
        assert_eq!(
            screen["widgets"][0]["children"][0]["geometry"],
            json!({"x":9,"y":11,"width":30,"height":6,"extra":1})
        );
        screen["widgets"][0]["locked"] = true.into();
        drag.initial = drag.preview;
        drag.update(point(240.0, 200.0));
        assert!(!apply_drag(&mut screen, &drag));
    }

    use cpui_test::{Harness, Role, Setup};
    struct Editor {
        project: Project,
        canvas: Canvas,
        selected: Option<Vec<usize>>,
        changes: usize,
        layers: std::collections::BTreeSet<Vec<usize>>,
    }
    impl cpui::App for Editor {
        fn ui(&mut self, ui: &mut Ui) {
            ui.column().w_fill().h_fill().children(|ui| {
                self.changes += usize::from(self.canvas.show_with_layers(
                    ui,
                    &mut self.project,
                    0,
                    &mut self.selected,
                    &self.layers,
                ));
            });
        }
        fn paint(&mut self, tag: u32, frame: &mut cpui::Frame<'_>, rect: Rect) {
            assert_eq!(tag, CANVAS_TAG);
            self.canvas
                .paint(frame, rect, &self.project, 0, &self.selected);
        }
    }

    fn harness(project: Project) -> Harness<Editor> {
        Harness::with(
            Setup::new().size(500, 400),
            Editor {
                project,
                canvas: Canvas {
                    zoom: Some(1.0),
                    ..Default::default()
                },
                selected: None,
                changes: 0,
                layers: Default::default(),
            },
        )
    }

    #[test]
    fn moving_selected_layers_on_canvas_translates_each_root_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = Project::create(&dir.path().join("test.lvglp"), "test", 100, 100).unwrap();
        p.screens[0].data["widgets"] = json!([
          {"widget":"Container","geometry":{"x":5,"y":5,"width":30,"height":30},"children":[{"widget":"Label","geometry":{"x":2,"y":2,"width":5,"height":5}}]},
          {"widget":"Container","geometry":{"x":50,"y":5,"width":20,"height":20}}
        ]);
        let mut h = harness(p);
        h.app.selected = Some(vec![1]);
        h.app.layers = [vec![0], vec![0, 0], vec![1]].into_iter().collect();
        h.app.canvas.editing.snap_alignment = false;
        let origin = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(50.);
        h.drag_at(
            (origin.x + 60., origin.y + 15.),
            (origin.x + 66., origin.y + 23.),
        );
        let widgets = &h.app.project.screens[0].data["widgets"];
        assert_eq!(widgets[0]["geometry"]["x"], 11);
        assert_eq!(widgets[1]["geometry"]["x"], 56);
        assert_eq!(widgets[0]["geometry"]["y"], 13);
        assert_eq!(widgets[0]["children"][0]["geometry"]["x"], 2);
        assert_eq!(h.app.changes, 1);
    }

    #[test]
    fn eight_resize_handles_anchor_the_opposite_edges_at_canvas_zoom() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Test.lvglp");
        let mut project = Project::create(&path, "Test", 100, 100).unwrap();
        let original = json!({"x":8,"y":10,"width":32,"height":24});
        project.screens[0].data["widgets"] = json!([{
            "geometry":{"x":10,"y":5,"width":80,"height":75},
            "children":[{"geometry":original}]
        }]);
        let mut h = harness(project);
        h.app.canvas.editing.snap_alignment = false;
        h.app.canvas.zoom = Some(1.5);
        h.app.selected = Some(vec![0, 0]);
        let origin = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(75.0);
        // Each case drags six project pixels right and four down.
        for ((x, y), (left, top, width, height)) in [
            ((18, 15), (14, 14, 26, 20)),
            ((34, 15), (8, 14, 32, 20)),
            ((50, 15), (8, 14, 38, 20)),
            ((18, 27), (14, 10, 26, 24)),
            ((50, 27), (8, 10, 38, 24)),
            ((18, 39), (14, 10, 26, 28)),
            ((34, 39), (8, 10, 32, 28)),
            ((50, 39), (8, 10, 38, 28)),
        ] {
            h.app.project.screens[0].data["widgets"][0]["children"][0]["geometry"] =
                original.clone();
            h.settle();
            let start = origin + point(x as f32, y as f32) * 1.5;
            let end = (start.x + 9., start.y + 6.);
            let before = h.app.changes;
            h.press_at((start.x, start.y));
            h.move_to(end);
            assert_eq!(h.app.changes, before);
            h.release_at(end);
            assert_eq!(h.app.changes, before + 1);
            assert_eq!(
                h.app.project.screens[0].data["widgets"][0]["children"][0]["geometry"],
                json!({"x":left,"y":top,"width":width,"height":height}),
                "handle at {x}, {y}"
            );
        }
        // Pull the top-left past the far corner. The fixed edges stay at (46, 38) locally.
        let start = origin + point(18., 15.) * 1.5;
        h.drag_at((start.x, start.y), (start.x + 90., start.y + 90.));
        h.app.project.save().unwrap();
        assert_eq!(
            Project::open(&path).unwrap().screens[0].data["widgets"][0]["children"][0]["geometry"],
            json!({"x":45,"y":37,"width":1,"height":1})
        );
    }

    #[test]
    fn move_and_resize_snap_to_visible_widget_and_guides_end_on_release() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Test.lvglp"), "Test", 160, 100).unwrap();
        project.screens[0].data["widgets"] = json!([
            {"widget":"Container","geometry":{"x":10,"y":20,"width":20,"height":16}},
            {"widget":"Container","geometry":{"x":70,"y":30,"width":20,"height":16}},
            {"hidden":true,"geometry":{"x":67,"y":0,"width":20,"height":80}}
        ]);
        let mut h = harness(project);
        let o = h.get(Role::Image, "Screen canvas").rect().center() - point(80., 50.);
        let at = |x, y| (o.x + x, o.y + y);
        h.press_at(at(20., 28.));
        h.move_to(at(57., 37.)); // raw right 67 -> visible neighbour's left 70
        let drag = h.app.canvas.drag.as_ref().unwrap();
        assert_eq!(drag.preview, Rect::new(50., 30., 20., 16.));
        assert_eq!(h.app.changes, 0);
        let guide = |h: &Harness<Editor>| {
            let snap = h.snapshot();
            let row = (o.y + 78.).round() as usize * snap.width as usize;
            // A one-pixel CPUI stroke may straddle two pixel columns.
            (69..=70).any(|x| {
                let rgb = snap.pixels[row + o.x.round() as usize + x];
                ((rgb >> 16) & 255) > 90 && ((rgb >> 16) & 255) > ((rgb >> 8) & 255) + 45
            })
        };
        assert!(guide(&h));
        h.release_at(at(57., 37.));
        assert!(!guide(&h));
        assert_eq!(h.app.changes, 1);
        // Drag the bottom-right towards the neighbour's right edge and the canvas midline.
        h.drag_at(at(70., 46.), at(88., 51.));
        let geometry = &h.app.project.screens[0].data["widgets"][0]["geometry"];
        assert_eq!(geometry, &json!({"x":50,"y":30,"width":40,"height":20}));
        h.app.canvas.editing.snap_alignment = false;
        h.drag_at(at(90., 50.), at(87., 53.));
        assert_eq!(
            h.app.project.screens[0].data["widgets"][0]["geometry"],
            json!({"x":50,"y":30,"width":37,"height":23})
        );
    }

    #[test]
    fn rotated_child_resize_stops_at_screen_edge_and_can_be_unrestricted() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Test.lvglp"), "Test", 100, 100).unwrap();
        project.manifest["project"]["lvgl version"] = "9.6".into();
        project.screens[0].data["widgets"] = json!([{"widget":"Container",
            "geometry":{"x":90,"y":10,"width":90,"height":80},
            "styles":[{"part":0,"state":0,"Mix":{"transform_angle":900}}],
            "children":[{"widget":"Container","geometry":{"x":20,"y":10,"width":20,"height":30}}]}]);
        let mut h = harness(project);
        h.app.canvas.zoom = Some(1.5);
        h.app.selected = Some(vec![0, 0]);
        h.settle();
        let o = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(75.);
        let at = |x: f32, y: f32| (o.x + x * 1.5, o.y + y * 1.5);
        // Local bottom-right is at (50,50) after parent rotation.
        h.drag_at(at(50., 50.), at(40., 130.));
        assert_eq!(
            h.app.project.screens[0].data["widgets"][0]["children"][0]["geometry"],
            json!({"x":20,"y":10,"width":70,"height":40})
        );
        h.app.canvas.editing.limit_resize = false;
        h.drag_at(at(40., 100.), at(40., 123.));
        assert_eq!(
            h.app.project.screens[0].data["widgets"][0]["children"][0]["geometry"]["width"],
            93
        );
    }

    #[test]
    fn cpui_drag_commits_on_release_and_run_slider_is_transient() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Test.lvglp"), "Test", 100, 100).unwrap();
        project.screens[0].data["widgets"] = json!([{"widget":"Container","geometry":{"x":30,"y":30,"width":60,"height":50},
            "children":[{"widget":"Slider","click":true,"value":0,"range":{"min":0,"max":100},
            "geometry":{"x":5,"y":6,"width":48,"height":10}}]}]);
        let mut h = harness(project);
        h.app.canvas.editing.snap_alignment = false;
        let view = h.get(Role::Image, "Screen canvas").rect();
        let origin = view.center() - Point::splat(50.0);
        h.press_at((origin.x + 43.0, origin.y + 41.0));
        assert_eq!(h.app.selected, Some(vec![0, 0]));
        h.move_to((origin.x + 48.0, origin.y + 42.0));
        assert_eq!(h.app.changes, 0);
        h.release_at((origin.x + 48.0, origin.y + 42.0));
        assert_eq!(h.app.changes, 1);
        assert_eq!(
            h.app.project.screens[0].data["widgets"][0]["children"][0]["geometry"]["x"],
            10
        );
        let grip = (origin.x + 88.0, origin.y + 47.0);
        h.drag_at(grip, (grip.0 - 4.0, grip.1 + 2.0));
        assert_eq!(h.app.changes, 2);
        let geometry = &h.app.project.screens[0].data["widgets"][0]["children"][0]["geometry"];
        assert_eq!(
            (geometry["width"].as_i64(), geometry["height"].as_i64()),
            (Some(44), Some(12))
        );
        h.drag_at((grip.0 - 4.0, grip.1 + 2.0), grip);
        assert_eq!(h.app.changes, 3);
        let anchor = (origin.x + 65.0, origin.y + 40.0);
        h.move_to(anchor);
        h.ctx.input.middle_pressed = true;
        h.ctx.input.middle_down = true;
        h.frame();
        h.move_to((anchor.0 + 12.0, anchor.1 - 7.0));
        assert_eq!(h.app.canvas.pan, point(12.0, -7.0));
        h.ctx.input.middle_down = false;
        h.ctx.input.middle_released = true;
        h.frame();
        h.app.canvas.editing.disable_wheel_zoom = true;
        let before = (h.app.canvas.zoom, h.app.canvas.pan);
        for delta in [-50., 50.] {
            h.scroll_at(anchor, 0., delta);
            assert_eq!((h.app.canvas.zoom, h.app.canvas.pan), before);
        }
        h.app.canvas.editing.disable_wheel_zoom = false;
        h.scroll_at(anchor, 0.0, -50.0);
        assert!(h.app.canvas.zoom.unwrap() > 1.0);
        h.click(Role::Button, "Fit");
        assert!(h.app.canvas.zoom.is_none());
        assert_eq!(h.app.canvas.pan, Point::default());
        h.click(
            Role::Button,
            &format!("{:.0}%", h.app.canvas.last_fit.unwrap() * 100.0),
        );
        assert_eq!(h.app.canvas.zoom, Some(1.0));
        let saved = h.app.project.screens[0].data.clone();
        h.click(Role::Button, "Run");
        h.click_at((origin.x + 76.0, origin.y + 42.0));
        let runtime = h.app.canvas.preview.as_ref().unwrap();
        assert_eq!(number(&runtime.overrides[&vec![0, 0]]["value"], 0.0), 75.0);
        assert_eq!(h.app.project.screens[0].data, saved);
    }

    #[test]
    fn run_text_and_dropdown_receive_input_and_reset_on_stop() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project::create(&dir.path().join("ui.lvglp"), "ui", 120, 120).unwrap();
        project.screens[0].data["widgets"] = json!([
            {"widget":"Text area","click":true,"text":"A","max length":3,"geometry":{"x":4,"y":4,"width":95,"height":30}},
            {"widget":"Dropdown","click":true,"selected":0,"options":"EN\nZH","geometry":{"x":4,"y":40,"width":95,"height":20}}
        ]);
        let initial = project.screens[0].data.clone();
        let mut h = harness(project);
        let origin = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(60.0);
        h.click(Role::Button, "Run");
        h.click_at((origin.x + 17.0, origin.y + 12.0));
        h.type_text("中文D");
        h.key(Key::Backspace);
        assert_eq!(
            h.app.canvas.preview.as_ref().unwrap().overrides[&vec![0]]["text"],
            "A中"
        );
        h.click_at((origin.x + 18.0, origin.y + 50.0));
        h.click_at((origin.x + 18.0, origin.y + 93.0));
        assert_eq!(
            h.app.canvas.preview.as_ref().unwrap().overrides[&vec![1]]["selected"],
            1
        );
        h.click(Role::Button, "Stop");
        h.click(Role::Button, "Run");
        assert!(h.app.canvas.preview.as_ref().unwrap().overrides.is_empty());
        assert_eq!(h.app.project.screens[0].data, initial);
    }

    #[test]
    fn dropdown_arrow_choices_produce_five_distinct_canvas_images() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("arrow.lvglp"), "arrow", 120, 120).unwrap();
        project.screens[0].data["widgets"] =
            json!([{"widget":"Dropdown","geometry":{"x":10,"y":10,"width":80,"height":24}}]);
        let mut h = harness(project);
        let origin = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(60.);
        let mut images = std::collections::HashSet::new();
        for arrow in ["None", "Up", "Down", "Left", "Right"] {
            h.app.project.screens[0].data["widgets"][0]["arrow"] = arrow.into();
            h.settle();
            let snap = h.snapshot();
            let mut pixels = Vec::new();
            for y in 15..30 {
                let row = (origin.y.round() as usize + y) * snap.width as usize
                    + origin.x.round() as usize;
                pixels.extend_from_slice(&snap.pixels[row + 72..row + 90]);
            }
            assert!(images.insert(pixels), "{arrow}");
        }
    }

    #[test]
    fn dropdown_preview_paints_and_selects_rows_in_each_direction() {
        let dir = tempfile::tempdir().unwrap();
        for (direction, x, y) in [
            ("Up", 46, 43),
            ("Down", 46, 87),
            ("Left", 16, 75),
            ("Right", 76, 75),
        ] {
            let mut project = Project::create(
                &dir.path().join(format!("{direction}.lvglp")),
                direction,
                120,
                120,
            )
            .unwrap();
            project.screens[0].data["widgets"] = json!([{
                "widget":"Dropdown","click":true,"dir":direction,"open":true,"arrow":"None",
                "options":"A\nB\nC","max height":32,"geometry":{"x":45,"y":50,"width":30,"height":12},
                "styles":[{"part":64,"state":0,"Background":{"bg_color":"0xee3355"}}]
            }]);
            let mut h = harness(project);
            let origin = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(60.);
            let at = (origin.x + x as f32, origin.y + y as f32);
            let snap = h.snapshot();
            assert_eq!(
                snap.pixels[at.1.round() as usize * snap.width as usize + at.0.round() as usize]
                    & 0xffffff,
                0xee3355,
                "{direction}"
            );
            h.click(Role::Button, "Run");
            h.app.canvas.editing.disable_wheel_zoom = true;
            h.scroll_at(at, 0., 24.);
            h.click_at(at);
            assert_eq!(
                h.app.canvas.preview.as_ref().unwrap().overrides[&vec![0]]["selected"],
                2,
                "{direction}"
            );
        }
    }

    #[test]
    fn tile_swipe_moves_child_viewport_without_changing_project() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Test.lvglp"), "Test", 120, 120).unwrap();
        let screen = &mut project.screens[0].data;
        let tile = crate::editing::add(screen, &[], "lv_tileview", 120).unwrap();
        screen["widgets"][0]["geometry"] = json!({"x":0,"y":0,"width":90,"height":80});
        crate::editing::add(screen, &tile, "lv_canvas", 120).unwrap();
        screen["widgets"][0]["children"][0]["geometry"] =
            json!({"x":97,"y":5,"width":15,"height":15});
        let mut h = harness(project);
        let origin = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(60.);
        h.click(Role::Button, "Run");
        h.drag_at(
            (origin.x + 70., origin.y + 25.),
            (origin.x + 15., origin.y + 25.),
        );
        let preview = h.app.canvas.preview.as_ref().unwrap();
        assert_eq!(preview.overrides[&tile]["active x"], 1);
        let screen = &h.app.project.screens[0].data;
        assert_eq!(screen["widgets"][0]["active x"], 0);
        let viewport = sized_rect(origin, Point::splat(120.));
        let nodes = visible_nodes(
            screen,
            viewport,
            viewport,
            1.,
            None,
            Some(preview),
            None,
            &mut Rotations::new(&h.app.project, &mut HashMap::new()),
            &mut |_, _| None,
        );
        assert_eq!(nodes[1].rect.left_top(), origin + point(7., 5.));
    }

    #[test]
    fn position_limit_clamps_group_drag_and_blocks_outward_nudges() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Position.lvglp"), "Position", 100, 100).unwrap();
        project.screens[0].data["widgets"] = json!([
            {"widget":"Label","geometry":{"x":10,"y":10,"width":20,"height":20}},
            {"widget":"Label","geometry":{"x":60,"y":20,"width":20,"height":20}}]);
        let mut h = harness(project);
        h.app.canvas.editing.limit_position = true;
        let o = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(50.);
        h.click_at((o.x + 20., o.y + 20.));
        h.app.layers = [vec![0], vec![1]].into();
        h.press_at((o.x + 20., o.y + 20.));
        h.move_to((o.x + 120., o.y - 50.));
        let drag = h.app.canvas.drag.as_ref().unwrap();
        assert_eq!(drag.preview.left_top(), point(30., 0.));
        h.release_at((o.x + 120., o.y - 50.));
        h.key(Key::Right);
        h.key(Key::Up);
        let group = &h.app.project.screens[0].data["widgets"];
        assert_eq!(geometry(&group[0]).left_top(), point(30., 0.));
        assert_eq!(geometry(&group[1]).left_top(), point(80., 10.));
        h.key(Key::Left);
        assert_eq!(
            geometry(&h.app.project.screens[0].data["widgets"][1]).x,
            79.
        );
        h.app.canvas.editing.limit_position = false;
        h.key(Key::Up);
        assert_eq!(
            geometry(&h.app.project.screens[0].data["widgets"][0]).y,
            -1.
        );
    }

    #[test]
    fn parent_limit_stops_drag_and_keyboard_at_child_edges() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("parent.lvglp"), "parent", 100, 100).unwrap();
        project.screens[0].data["widgets"] = json!([
            {"name":"box","widget":"Container","geometry":{"x":10,"y":10,"width":60,"height":50},
             "children":[{"name":"child","widget":"Label","geometry":{"x":10,"y":10,"width":20,"height":20}}]}]);
        let mut h = harness(project);
        h.app.canvas.editing.limit_parent_position = true;
        let o = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(50.);
        h.drag_at((o.x + 30., o.y + 30.), (o.x + 95., o.y + 95.));
        let pos = |h: &Harness<Editor>| {
            geometry(&h.app.project.screens[0].data["widgets"][0]["children"][0]).left_top()
        };
        assert_eq!(pos(&h), point(40., 30.));
        h.key(Key::Right);
        h.key(Key::Down);
        assert_eq!(pos(&h), point(40., 30.));
        h.key(Key::Left);
        assert_eq!(pos(&h), point(39., 30.));
        h.app.canvas.editing.limit_parent_position = false;
        h.key(Key::Down);
        assert_eq!(pos(&h), point(39., 31.));
    }

    #[test]
    fn group_drag_uses_each_childs_immediate_parent() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("group.lvglp"), "group", 100, 100).unwrap();
        project.screens[0].data["widgets"] = json!([
            {"widget":"Container","geometry":{"x":10,"y":0,"width":55,"height":40},
             "children":[{"widget":"Label","geometry":{"x":5,"y":5,"width":20,"height":20}}]},
            {"widget":"Container","geometry":{"x":10,"y":50,"width":35,"height":40},
             "children":[{"widget":"Label","geometry":{"x":10,"y":5,"width":20,"height":20}}]}]);
        let mut h = harness(project);
        h.app.canvas.editing.limit_parent_position = true;
        let o = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(50.);
        h.click_at((o.x + 25., o.y + 15.));
        h.app.layers = [vec![0, 0], vec![1, 0]].into();
        h.drag_at((o.x + 25., o.y + 15.), (o.x + 80., o.y + 15.));
        let widgets = &h.app.project.screens[0].data["widgets"];
        assert_eq!(geometry(&widgets[0]["children"][0]).x, 10.);
        assert_eq!(geometry(&widgets[1]["children"][0]).x, 15.);
    }

    #[test]
    fn parent_limit_honors_rotated_frame_and_optional_canvas_limit() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("parent.lvglp"), "parent", 100, 100).unwrap();
        project.manifest["project"]["lvgl version"] = "9.6".into();
        project.screens[0].data["widgets"] = json!([
            {"name":"box","widget":"Container","geometry":{"x":80,"y":70,"width":60,"height":40},
             "styles":[{"state":0,"part":0,"Mix":{"transform_angle":900}}],"children":[]}]);
        let previous = project.screens[0].data.clone();
        for (canvas, expected_x) in [(false, 40.), (true, 10.)] {
            project.screens[0].data = previous.clone();
            project.screens[0].data["widgets"][0]["children"] = json!([{"name":"new","widget":"Label","geometry":{"x":500,"y":-20,"width":20,"height":10}}]);
            Canvas::default().constrain_position_edits(
                &mut project,
                0,
                &previous,
                CanvasEditing {
                    limit_position: canvas,
                    limit_parent_position: true,
                    ..CanvasEditing::default()
                },
            );
            assert_eq!(
                geometry(&project.screens[0].data["widgets"][0]["children"][0]).left_top(),
                point(expected_x, 0.)
            );
            assert_eq!(
                project.screens[0].data["widgets"][0]["geometry"],
                previous["widgets"][0]["geometry"]
            );
        }
    }

    #[test]
    fn position_edits_clamp_rotated_nested_widgets_and_new_widgets() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Position.lvglp"), "Position", 100, 100).unwrap();
        project.manifest["project"]["lvgl version"] = "9.6".into();
        project.screens[0].data["widgets"] = json!([
            {"name":"parent","widget":"Container","geometry":{"x":80,"y":20,"width":60,"height":60},
             "styles":[{"state":0,"part":0,"Mix":{"transform_angle":900}}],
             "children":[{"name":"child","widget":"Label","geometry":{"x":10,"y":10,"width":20,"height":10}}]},
            {"name":"legacy","widget":"Label","geometry":{"x":-150,"y":40,"width":10,"height":10}}]);
        let previous = project.screens[0].data.clone();
        let widgets = &mut project.screens[0].data["widgets"];
        widgets[0]["children"][0]["geometry"]["x"] = 500.into();
        widgets.as_array_mut().unwrap().push(json!({"name":"paste","widget":"Label","geometry":{"x":94,"y":-4,"width":30,"height":20}}));
        Canvas::default().constrain_position_edits(
            &mut project,
            0,
            &previous,
            CanvasEditing {
                limit_position: true,
                ..CanvasEditing::default()
            },
        );
        let widgets = &project.screens[0].data["widgets"];
        assert_eq!(
            geometry(&widgets[0]["children"][0]).left_top(),
            point(60., 10.)
        );
        assert_eq!(geometry(&widgets[2]).left_top(), point(70., 0.));
        assert_eq!(widgets[1], previous["widgets"][1]);
    }

    #[test]
    fn arrow_keys_nudge_focused_canvas_selection_in_project_pixels() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("keys.lvglp"), "keys", 100, 100).unwrap();
        project.screens[0].data["widgets"] = json!([
            {"widget":"Container","geometry":{"x":10,"y":10,"width":40,"height":40},
             "children":[{"widget":"Label","geometry":{"x":5,"y":5,"width":15,"height":15}}]},
            {"widget":"Label","geometry":{"x":70,"y":20,"width":10,"height":10}}]);
        let mut h = harness(project);
        h.app.canvas.zoom = Some(2.);
        h.settle();
        let (cx, cy) = h.get(Role::Image, "Screen canvas").center();
        h.click_at((cx - 30., cy - 30.));
        assert_eq!(h.app.selected, Some(vec![0]));
        h.app.layers = [vec![0], vec![0, 0], vec![1]].into();
        for (key, x, y) in [
            (Key::Right, 11, 10),
            (Key::Up, 11, 9),
            (Key::Left, 10, 9),
            (Key::Down, 10, 10),
        ] {
            h.key(key);
            let widgets = &h.app.project.screens[0].data["widgets"];
            assert_eq!(widgets[0]["geometry"]["x"], x);
            assert_eq!(widgets[0]["geometry"]["y"], y);
            assert_eq!(widgets[1]["geometry"]["x"], x + 60);
            assert_eq!(widgets[1]["geometry"]["y"], y + 10);
            assert_eq!(widgets[0]["children"][0]["geometry"]["x"], 5);
        }
        h.app.project.screens[0].data["widgets"][1]["locked"] = true.into();
        h.key(Key::Right);
        assert_eq!(h.app.changes, 4);
        assert_eq!(
            h.app.project.screens[0].data["widgets"][0]["geometry"]["x"],
            10
        );
    }

    #[test]
    fn wheel_resizes_selection_proportionally_and_obeys_canvas_limit() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project::create(&dir.path().join("A.lvglp"), "A", 100, 100).unwrap();
        project.screens[0].data["widgets"] = json!([{"widget":"Label",
            "geometry":{"x":30,"y":20,"width":40,"height":20}}]);
        let mut h = harness(project);
        let at = h.get(Role::Image, "Screen canvas").rect().center();
        let size = |h: &Harness<Editor>| geometry(&h.app.project.screens[0].data["widgets"][0]);
        h.app.selected = Some(vec![0]);
        h.app.canvas.editing.wheel_resize_selected = true;
        h.app.canvas.editing.disable_wheel_zoom = true;
        h.scroll_at((at.x, at.y), 0., -500.);
        assert_eq!(size(&h), Rect::new(30., 20., 70., 35.));
        assert_eq!(h.app.canvas.zoom, Some(1.));
        h.scroll_at((at.x, at.y), 0., 100.);
        let smaller = size(&h);
        assert!(smaller.w < 70. && (smaller.w - 2. * smaller.h).abs() <= 1.);
        h.app.project.screens[0].data["widgets"][0]["locked"] = true.into();
        h.scroll_at((at.x, at.y), 0., -150.);
        assert_eq!(size(&h), smaller);
        h.app.selected = None;
        h.app.canvas.editing.disable_wheel_zoom = false;
        h.scroll_at((at.x, at.y), 0., -50.);
        assert!(h.app.canvas.zoom.unwrap() > 1.);
    }

    #[test]
    fn label_shadow_is_visible_outside_its_box_and_clipped_to_its_parent() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Test.lvglp"), "Test", 100, 100).unwrap();
        project.screens[0].data["widgets"] = json!([{"widget":"Container",
            "geometry":{"x":10,"y":10,"width":50,"height":50},
            "styles":[{"part":0,"state":0,"Background":{"bg_color":"0x000000","bg_opa":255}}],
            "children":[{"widget":"Label","text":"","geometry":{"x":10,"y":10,"width":20,"height":12},
            "styles":[{"part":0,"state":0,"Shadow":{"shadow_width":8,"shadow_color":"0xffffff",
            "shadow_opa":255,"shadow_ofs_x":23,"shadow_ofs_y":4,"shadow_spread":4}}]}]}]);
        let h = harness(project);
        let origin = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(50.);
        let snap = h.snapshot();
        let pixel = |x, y| {
            snap.pixels[(origin.y.round() as usize + y) * snap.width as usize
                + origin.x.round() as usize
                + x]
                & 0xffffffu32
        };
        assert_eq!(pixel(28usize, 26usize), 0);
        assert_eq!(pixel(50usize, 29usize), 0xffffff);
        assert_eq!(pixel(61usize, 29usize), 0);
    }

    #[test]
    fn simulated_viewfinder_stays_sharp_with_legacy_blur_style() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Glass.lvglp"), "Glass", 100, 80).unwrap();
        let stripes = image::RgbaImage::from_fn(200, 80, |x, _| {
            let gray = if (x / 3) % 2 == 0 { 255 } else { 0 };
            image::Rgba([gray, gray, gray, 255])
        });
        stripes.save(dir.path().join("photo.png")).unwrap();
        project.manifest["images"] = json!([{"name":"scene","filename":"photo.png"}]);
        project.manifest["display"]["preview viewfinder"] = "scene".into();
        project.screens[0].data["widgets"] = json!([{"widget":"Container","class":"lv_cont",
            "geometry":{"x":20,"y":20,"width":60,"height":40},
            "styles":[{"part":0,"state":0,"Background":{"preview_blur":8,"bg_opa":0},"Mix":{"radius":20}}]}]);
        let mut h = harness(project);
        let origin = h.get(Role::Image, "Screen canvas").rect().center() - point(50., 40.);
        let pixel = |h: &Harness<Editor>, x: usize, y: usize| {
            let snap = h.snapshot();
            snap.pixels[(origin.y.round() as usize + y) * snap.width as usize
                + origin.x.round() as usize
                + x]
                & 255
        };
        assert!((40..60).all(|x| matches!(pixel(&h, x, 40), 0 | 255)));
        assert!(matches!(pixel(&h, 21, 21), 0 | 255));
        let strip = |h: &Harness<Editor>| (0..40).map(|x| pixel(h, x, 5)).collect::<Vec<_>>();
        let initial = strip(&h);
        h.click(Role::Button, "Run");
        h.advance(Duration::from_secs(2));
        assert_ne!(strip(&h), initial);
        assert!((40..60).all(|x| matches!(pixel(&h, x, 40), 0 | 255)));
    }

    #[test]
    fn cpui_repeats_offset_image_and_clips_to_parent() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Test.lvglp"), "Test", 100, 100).unwrap();
        let tile = image::RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 255, 0, 255]).unwrap();
        tile.save(dir.path().join("tile.png")).unwrap();
        project.manifest["images"] = json!([{"name":"tile","filename":"tile.png"}]);
        project.screens[0].data["screen color"] = "0x001122".into();
        project.screens[0].data["widgets"] = json!([{"widget":"Container","geometry":{"x":10,"y":10,"width":12,"height":10},
            "children":[{"widget":"Image","source":"tile","offset":{"X":1,"Y":0},
            "geometry":{"x":2,"y":2,"width":16,"height":4}}]}]);
        let h = harness(project);
        let origin = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(50.0);
        let snap = h.snapshot();
        let pixel = |x: usize| {
            snap.pixels[(origin.y.round() as usize + 13) * snap.width as usize
                + origin.x.round() as usize
                + x]
                & 0xffffff
        };
        assert_eq!(
            [pixel(12), pixel(13), pixel(14), pixel(21), pixel(22)],
            [0x00ff00, 0xff0000, 0x00ff00, 0xff0000, 0x001122]
        );
    }

    #[test]
    fn recolor_label_draws_colored_glyphs_and_measures_only_visible_text() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Colors.lvglp"), "Colors", 160, 80).unwrap();
        project.screens[0].data["widgets"] = json!([{"widget":"Label","text":"#FF0000 abc# xyz",
            "recolor":true,"long mode":"Expand","geometry":{"x":0,"y":0,"width":16,"height":24}}]);
        let mut h = harness(project);
        let red_pixels = |h: &Harness<Editor>| {
            h.snapshot()
                .pixels
                .iter()
                .filter(|&&p| (p & 0xff0000) > 0x800000 && p & 0xffff == 0)
                .count()
        };
        let marked = red_pixels(&h);
        let width = h.app.canvas.label_sizes[&vec![0]].x;
        h.app.project.screens[0].data["widgets"][0]["recolor"] = false.into();
        h.settle();
        assert!(red_pixels(&h) < marked);
        assert!(h.app.canvas.label_sizes[&vec![0]].x > width);
        h.app.project.screens[0].data["widgets"][0]["text"] = "abc xyz".into();
        h.settle();
        assert_eq!(h.app.canvas.label_sizes[&vec![0]].x, width);
        let escaped = LabelText::new("## #00FF00 韩文\n한글#.", true);
        assert_eq!(escaped.text, "# 韩文\n한글.");
        assert_eq!(&escaped.text[escaped.colors[0].0.clone()], "韩文\n한글");
    }

    #[test]
    fn long_labels_expand_or_scroll_inside_their_viewport() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project::create(&dir.path().join("Text.lvglp"), "Text", 160, 80).unwrap();
        project.screens[0].data["screen color"] = "000000".into();
        project.screens[0].data["widgets"] = json!([{"widget":"Label","text":"Wide label 0123456789",
            "long mode":"Expand","geometry":{"x":5,"y":5,"width":36,"height":24}}]);
        let mut h = harness(project);
        let origin = h.get(Role::Image, "Screen canvas").rect().center() - point(80., 40.);
        let pixels = |h: &Harness<Editor>, start, end| {
            let snap = h.snapshot();
            let mut result = Vec::new();
            for y in 5..29 {
                for x in start..end {
                    result.push(
                        snap.pixels[(origin.y.round() as usize + y) * snap.width as usize
                            + origin.x.round() as usize
                            + x]
                            & 0xffffff,
                    );
                }
            }
            result
        };
        assert!(pixels(&h, 42, 110).iter().any(|&px| px != 0));
        for mode in ["Roll", "Roll Circularly"] {
            h.app.project.screens[0].data["widgets"][0]["long mode"] = mode.into();
            h.advance(Duration::from_millis(80));
            let before = pixels(&h, 5, 41);
            h.advance(Duration::from_millis(450));
            assert_ne!(before, pixels(&h, 5, 41), "{mode}");
            assert!(pixels(&h, 42, 110).iter().all(|&px| px == 0), "{mode}");
        }
    }

    #[test]
    fn label_decoration_and_line_gaps_change_canvas_pixels() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Test.lvglp"), "Test", 100, 100).unwrap();
        project.screens[0].data["screen color"] = "000000".into();
        project.screens[0].data["widgets"] = json!([
            {"widget":"Label","text":"Hello","geometry":{"x":10,"y":10,"width":80,"height":32},
             "styles":[{"part":0,"state":0,"Text":{"text_color":"0xffffff"}}]},
            {"widget":"Line","geometry":{"x":10,"y":60,"width":40,"height":8},
             "points":[{"x":0,"y":4},{"x":36,"y":4}],
             "styles":[{"part":0,"state":0,"Line":{"line_width":2,"line_color":"0xffffff","line_dash_width":4,"line_dash_gap":4}}]}]);
        let mut h = harness(project);
        let origin = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(50.);
        let mut counts = Vec::new();
        for decor in [0, 1, 2, 3] {
            h.app.project.screens[0].data["widgets"][0]["styles"][0]["Text"]["text_decor"] =
                decor.into();
            h.settle();
            let snap = h.snapshot();
            let pixel = |x: usize, y: usize| {
                snap.pixels[(origin.y.round() as usize + y) * snap.width as usize
                    + origin.x.round() as usize
                    + x]
                    & 0xffffff
            };
            counts.push(
                (10..42)
                    .map(|y| (10..90).filter(|&x| pixel(x, y) != 0).count())
                    .sum::<usize>(),
            );
            assert_eq!([pixel(11, 64), pixel(16, 64)], [0xffffff, 0]);
        }
        assert!(
            counts[1] > counts[0] && counts[2] > counts[0] && counts[3] > counts[1].max(counts[2]),
            "{counts:?}"
        );
    }

    #[test]
    fn rounded_parent_clips_child_pixels_only_when_enabled() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Test.lvglp"), "Test", 100, 100).unwrap();
        project.screens[0].data["screen color"] = "001122".into();
        project.screens[0].data["widgets"] = json!([{"widget":"Container",
            "geometry":{"x":10,"y":10,"width":40,"height":40},
            "styles":[{"part":0,"state":0,"Mix":{"radius":20,"clip_corner":true}}],
            "children":[{"widget":"Container","geometry":{"x":0,"y":0,"width":40,"height":40},
            "styles":[{"part":0,"state":0,"Background":{"bg_color":"0x00ff00","bg_opa":255}}]}]}]);
        let mut h = harness(project);
        let origin = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(50.);
        for (clip, corner) in [(true, 0x001122), (false, 0x00ff00)] {
            h.app.project.screens[0].data["widgets"][0]["styles"][0]["Mix"]["clip_corner"] =
                clip.into();
            h.settle();
            let snap = h.snapshot();
            let pixel = |x: usize, y: usize| {
                snap.pixels[(origin.y.round() as usize + y) * snap.width as usize
                    + origin.x.round() as usize
                    + x]
                    & 0xffffff
            };
            assert_eq!([pixel(12, 12), pixel(30, 30)], [corner, 0x00ff00]);
        }
    }

    #[test]
    fn image_recolor_preserves_alpha_and_zoom_scales_the_result() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Test.lvglp"), "Test", 100, 100).unwrap();
        image::RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 255, 0, 0, 0])
            .unwrap()
            .save(dir.path().join("tile.png"))
            .unwrap();
        project.manifest["project"]["lvgl version"] = "9.6".into();
        project.manifest["images"] = json!([{"name":"tile","filename":"tile.png"}]);
        project.screens[0].data["screen color"] = "001122".into();
        project.screens[0].data["widgets"] = json!([{"widget":"Image","source":"tile",
            "geometry":{"x":20,"y":20,"width":8,"height":4},
            "styles":[{"part":0,"state":0,"Mix":{"transform_zoom":512},
            "Image":{"image_recolor":"0x00ff00","image_recolor_opa":255}}]}]);
        let h = harness(project);
        let origin = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(50.);
        let snap = h.snapshot();
        let pixel = |x: usize| {
            snap.pixels[(origin.y.round() as usize + 22) * snap.width as usize
                + origin.x.round() as usize
                + x]
                & 0xffffff
        };
        assert_eq!(
            [pixel(20), pixel(22), pixel(32), pixel(36)],
            [0x00ff00, 0x001122, 0x00ff00, 0x001122]
        );
    }

    #[test]
    fn image_rotation_matches_version_pivot_and_rotated_hit_area() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Test.lvglp"), "Test", 100, 100).unwrap();
        let bitmap = image::RgbaImage::from_fn(12, 4, |x, _| {
            image::Rgba(if x < 6 {
                [255, 0, 0, 255]
            } else {
                [0, 255, 0, 255]
            })
        });
        bitmap.save(dir.path().join("mark.png")).unwrap();
        project.manifest["images"] = json!([{"name":"mark","filename":"mark.png"}]);
        project.screens[0].data["screen color"] = "001122".into();
        project.screens[0].data["widgets"] = json!([{"widget":"Image","source":"mark",
            "geometry":{"x":50,"y":30,"width":12,"height":4},
            "styles":[{"part":0,"state":0,"Mix":{"transform_angle":900}}]}]);
        let mut h = harness(project);
        let origin = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(50.);
        let pixel = |snap: &cpui_render::Snapshot, x: usize, y: usize| {
            snap.pixels[(origin.y.round() as usize + y) * snap.width as usize
                + origin.x.round() as usize
                + x]
                & 0xffffff
        };
        for (version, x, top) in [("7", 56, 26), ("9.6", 48, 30)] {
            h.app.project.manifest["project"]["lvgl version"] = version.into();
            h.app.selected = None;
            h.settle();
            let snap = h.snapshot();
            assert_eq!(pixel(snap, x, top + 2), 0xff0000, "{version}");
            assert_eq!(pixel(snap, x, top + 8), 0x00ff00, "{version}");
            assert_eq!(pixel(snap, 60, 31), 0x001122);
            h.click_at((origin.x + x as f32, origin.y + top as f32 + 8.));
            assert_eq!(h.app.selected, Some(vec![0]));
        }
    }

    #[test]
    fn label_pixels_rotate_only_on_v9_and_update_on_style_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Test.lvglp"), "Test", 160, 140).unwrap();
        // Both renderers must shape the same face across operating systems.
        let fonts = cpui_test::fonts();
        let cpui::FontSpec::Bytes(bytes) = &fonts.ui[0] else {
            panic!("expected bundled test font");
        };
        std::fs::write(dir.path().join("Fixture.ttf"), bytes).unwrap();
        project.manifest["fonts"] = json!([{"name":"Fixture", "file path":"Fixture.ttf"}]);
        project.screens[0].data["screen color"] = "000000".into();
        project.screens[0].data["widgets"] = json!([{"widget":"Label","text":"Abc", "geometry":{"x":60,"y":40,"width":90,"height":28},
            "styles":[{"part":0,"state":0,"Mix":{"transform_angle":900},"Text":{"text_color":"ffffff","text_font":"Fixture 18"}}]}]);
        let mut h = harness(project);
        let o = h.get(Role::Image, "Screen canvas").rect().center() - point(80., 70.);
        let pixel = |snap: &cpui_render::Snapshot, x: i32, y: i32| {
            snap.pixels[(o.y.round() as i32 + y) as usize * snap.width as usize
                + (o.x.round() as i32 + x) as usize]
                & 0xffffff
                != 0
        };
        let normal = cpui_render::Snapshot {
            pixels: h.snapshot().pixels.clone(),
            width: h.snapshot().width,
            height: h.snapshot().height,
        };
        assert!(
            (0..70)
                .filter(|x| (0..28).any(|y| pixel(&normal, 60 + x, 40 + y)))
                .count()
                > 15
        );
        h.app.project.manifest["project"]["lvgl version"] = "9.6".into();
        h.settle();
        let rotated = h.snapshot();
        for x in 0..85 {
            for y in 0..28 {
                assert_eq!(
                    pixel(&normal, 60 + x, 40 + y),
                    pixel(rotated, 59 - y, 40 + x),
                    "glyph pixel {x},{y}"
                );
            }
        }
        h.app.project.screens[0].data["widgets"][0]["styles"][0]["Mix"]["transform_angle"] =
            0.into();
        h.settle();
        assert_eq!(h.snapshot().pixels, normal.pixels);
    }

    #[test]
    fn rotated_parent_clips_child_paint_and_mouse_hits_to_its_edges() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Test.lvglp"), "Test", 100, 100).unwrap();
        project.manifest["project"]["lvgl version"] = "9.6".into();
        project.screens[0].data["screen color"] = "001122".into();
        project.screens[0].data["widgets"] = json!([{"widget":"Container","geometry":{"x":45,"y":20,"width":30,"height":20},
            "styles":[{"part":0,"state":0,"Mix":{"transform_angle":450}}],
            "children":[{"widget":"Container","geometry":{"x":-20,"y":-20,"width":70,"height":60},
            "styles":[{"part":0,"state":0,"Background":{"bg_color":"ff0000","bg_opa":255}}]}]}]);
        let mut h = harness(project);
        let o = h.get(Role::Image, "Screen canvas").rect().center() - Point::splat(50.);
        for (x, y, inside) in [(46, 37, true), (34, 22, false)] {
            let snap = h.snapshot();
            let rgb = snap.pixels
                [(o.y.round() as usize + y) * snap.width as usize + o.x.round() as usize + x]
                & 0xffffff;
            assert_eq!(rgb, if inside { 0xff0000 } else { 0x001122 });
            h.click_at((o.x + x as f32, o.y + y as f32));
            assert_eq!(h.app.selected, inside.then(|| vec![0, 0]));
        }
    }

    #[test]
    fn labels_with_ninth_project_face_render_with_the_same_font_metrics() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Test.lvglp"), "Test", 180, 100).unwrap();
        let fonts = cpui_test::fonts();
        let cpui::FontSpec::Bytes(bytes) = &fonts.ui[0] else {
            panic!("expected bundled test font");
        };
        let manifest: Vec<_> = (0..9)
            .map(|i| {
                let path = format!("Font{i}.ttf");
                std::fs::write(dir.path().join(&path), bytes).unwrap();
                json!({"name":format!("Font{i}"), "file path":path})
            })
            .collect();
        project.manifest["fonts"] = manifest.into();
        project.screens[0].data["screen color"] = "000000".into();
        project.screens[0].data["widgets"] = [0,8].into_iter().enumerate().map(|(row,i)| json!({
            "widget":"Label","text":"Project font","geometry":{"x":4,"y":row*45,"width":160,"height":40},
            "styles":[{"part":0,"state":0,"Text":{"text_font":format!("Font{i} 22 2bpp"),"text_color":"ffffff"}}]
        })).collect::<Vec<_>>().into();
        let h = harness(project);
        let origin = h.get(Role::Image, "Screen canvas").rect().center() - point(90.0, 50.0);
        let snap = h.snapshot();
        // A nonblack pixel marks an occupied column. Both stacks shape the same file.
        let columns = |row| {
            (4..165)
                .filter(|x| {
                    (3..39).any(|y| {
                        let idx = (origin.y.round() as usize + y + row) * snap.width as usize
                            + origin.x.round() as usize
                            + *x;
                        snap.pixels[idx] & 0xffffff != 0
                    })
                })
                .collect::<Vec<usize>>()
        };
        let main = columns(0);
        assert!(main.len() > 40);
        assert_eq!(main, columns(45));
    }

    #[test]
    fn localized_text_resolves_by_column_and_font_type() {
        let data = json!({"string id":["EMPTY","YES"], "languages":[{"EN":["","Yes"]},{"CHS":["","是"]}],
                          "font names":[["Latin 16 1bpp"],["SC 24 1bpp","SC 28 1bpp"]]});
        let lang = Language::new(Some(&data), 1);
        assert_eq!(
            lang.text(
                &json!({"widget":"Label","string id":"None","text":""}),
                "text"
            ),
            ""
        );
        assert_eq!(
            lang.text(&json!({"widget":"Message box","content":""}), "content"),
            ""
        );
        assert_eq!(
            lang.text(
                &json!({"widget":"Label","string id":"EMPTY","text":""}),
                "text"
            ),
            ""
        );
        assert_eq!(lang.text(&json!({"widget":"Label"}), "text"), "Text");
        let label = json!({"string id":"YES","font type":"Font_Type1","text":"Yes"});
        assert_eq!(lang.text(&label, "text"), "是");
        assert_eq!(
            font_size(lang.font(&label, &Value::Null, "font type")),
            28.0
        );
        assert_eq!(
            lang.text(&json!({"string id":"None","text":"00:00"}), "text"),
            "00:00"
        );
        assert_eq!(
            lang.text(&json!({"string id":"EMPTY","text":"fallback"}), "text"),
            ""
        );
    }
}
