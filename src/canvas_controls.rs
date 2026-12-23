use super::*;
use std::borrow::Cow;

/// Changes made while running the preview belong only to this screen and this run.
#[derive(Default)]
pub(super) struct Preview {
    project: PathBuf,
    screen: usize,
    pub(super) pressed: Option<Vec<usize>>,
    focused: Option<Vec<usize>>,
    tile_drag: Option<(Vec<usize>, Point)>,
    dropdown: Option<Vec<usize>>,
    pub(super) overrides: HashMap<Vec<usize>, Value>,
}

pub(super) fn button_state(w: &Value, down: bool) -> String {
    let initial = string(&w["state"]).to_ascii_lowercase();
    if initial.contains("disabled") {
        return initial;
    }
    let checked = initial.contains("checked");
    match (checked, down || initial.contains("pressed")) {
        (true, true) => "checked pressed",
        (true, false) => "checked released",
        (false, true) => "pressed",
        (false, false) => "released",
    }
    .into()
}

pub(super) fn state_style(w: &Value, down: bool) -> Cow<'_, Value> {
    let base = style(w, 0);
    let name = string(&w["state"]).to_ascii_lowercase();
    let checked = name.contains("checked") || flag(&w["checked"]);
    let indices = [
        (1, checked),
        (5, down || name.contains("pressed")),
        (6, name.contains("disabled") || flag(&w["disabled"])),
    ];
    let mut result = Cow::Borrowed(base);
    for (index, _) in indices.into_iter().filter(|(_, on)| *on) {
        if let Some(overlay) = items(&w["styles"])
            .iter()
            .find(|s| s["part"] == 0 && s["state"] == index)
            .and_then(Value::as_object)
        {
            for (section, attrs) in overlay {
                if let Some(attrs) = attrs.as_object() {
                    for (key, value) in attrs {
                        result.to_mut()[section][key] = value.clone();
                    }
                }
            }
        }
    }
    result
}

fn options(w: &Value) -> Vec<&str> {
    match &w["options"] {
        Value::String(s) => s.split('\n').collect(),
        Value::Array(arr) => arr.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn selected_index(w: &Value) -> usize {
    w["selected"].as_u64().unwrap_or(0) as usize
}

fn choose(w: &mut Value, index: usize) {
    w["selected"] = index.into();
}

fn popup_rows(rect: Rect, clip: Rect, count: usize, scale: f32) -> Vec<Rect> {
    if count == 0 {
        return Vec::new();
    }
    let h = (24.0 * scale).min(clip.h / count as f32).max(1.0);
    let total = h * count as f32;
    let top = if rect.bottom() + total <= clip.bottom() {
        rect.bottom()
    } else {
        (rect.y - total).max(clip.y)
    };
    (0..count)
        .map(|i| sized_rect(point(rect.x, top + i as f32 * h), point(rect.w, h)).intersect(clip))
        .collect()
}

impl Preview {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn update(
        &mut self,
        ui: &mut Ui,
        response: &cpui::Response,
        nodes: &[Node<'_>],
        screen: usize,
        project: &Path,
        cursor: Option<Point>,
        scale: f32,
        clip: Rect,
    ) {
        if self.project != project || self.screen != screen {
            *self = Self {
                project: project.to_owned(),
                screen,
                ..Self::default()
            };
        }
        let press = ui.input().pressed;
        let release = ui.input().released;
        if let Some(node) = self
            .dropdown
            .as_ref()
            .and_then(|path| nodes.iter().find(|n| &n.path == path))
        {
            let rows = popup_rows(
                node.transform.bounds(node.rect),
                clip,
                options(node.widget).len(),
                scale,
            );
            if let Some(i) = cursor.and_then(|p| rows.iter().position(|r| r.contains(p.x, p.y))) {
                ui.set_cursor(CursorIcon::Pointer);
                if release {
                    choose(
                        self.overrides
                            .entry(node.path.clone())
                            .or_insert_with(|| node.widget.clone()),
                        i,
                    );
                    self.dropdown = None;
                    self.pressed = None;
                }
                return;
            }
            if press {
                self.dropdown = None;
            }
        }
        let hit = cursor
            .filter(|_| response.hovered() || response.pressed())
            .and_then(|p| {
                nodes.iter().rev().find(|n| {
                    n.contains(p)
                        && flag(&n.widget["click"])
                        && !flag(&n.widget["disabled"])
                        && !string(&n.widget["state"])
                            .to_ascii_lowercase()
                            .contains("disabled")
                })
            });
        if hit.is_some() {
            ui.set_cursor(CursorIcon::Pointer);
        }
        if press {
            self.pressed = hit.map(|n| n.path.clone());
            self.focused = self.pressed.clone();
            self.tile_drag = hit.zip(cursor).and_then(|(hit, start)| {
                nodes
                    .iter()
                    .rev()
                    .find(|n| hit.path.starts_with(&n.path) && n.widget["class"] == "lv_tileview")
                    .map(|n| (n.path.clone(), start))
            });
            if hit.is_some() {
                ui.focus(response);
            }
        }
        if release
            && let Some((path, start)) = self.tile_drag.take()
            && let Some(end) = cursor
            && let Some(node) = nodes.iter().find(|n| n.path == path)
        {
            let delta = node.transform.inverse().vector(end - start);
            let (distance, axis, count) = if delta.x.abs() >= delta.y.abs() {
                (delta.x, "active x", "tile columns")
            } else {
                (delta.y, "active y", "tile rows")
            };
            if distance.abs() >= (12.0 * scale).max(4.0) {
                let w = self
                    .overrides
                    .entry(path)
                    .or_insert_with(|| node.widget.clone());
                let current = w[axis].as_i64().unwrap_or(0);
                let last = w[count].as_i64().unwrap_or(1).max(1) - 1;
                let next = current
                    .saturating_sub(distance.signum() as i64)
                    .clamp(0, last);
                let (x, y) = (
                    w["active x"].as_i64().unwrap_or(0),
                    w["active y"].as_i64().unwrap_or(0),
                );
                let (nx, ny, dir) = if axis == "active x" {
                    (next, y, if next > x { "Right" } else { "Left" })
                } else {
                    (x, next, if next > y { "Bottom" } else { "Top" })
                };
                let tiles = items(&w["tiles"]);
                let at = |x, y| {
                    tiles
                        .iter()
                        .find(|t| t["x"].as_i64() == Some(x) && t["y"].as_i64() == Some(y))
                };
                if tiles.is_empty()
                    || (at(nx, ny).is_some()
                        && at(x, y).is_some_and(|t| {
                            string(&t["directions"]).split('|').any(|d| {
                                d.trim().eq_ignore_ascii_case(dir)
                                    || d.trim().eq_ignore_ascii_case("all")
                            })
                        }))
                {
                    w[axis] = next.into();
                }
                self.pressed = None;
                return;
            }
        }
        let mut keyboard_input = None;
        if let Some(node) = self
            .pressed
            .as_ref()
            .and_then(|path| nodes.iter().find(|n| &n.path == path))
        {
            let w = self
                .overrides
                .entry(node.path.clone())
                .or_insert_with(|| node.widget.clone());
            let cursor = cursor.map(|p| node.transform.inverse().map(p));
            let kind = string(&node.widget["widget"]);
            if kind == "Slider"
                && let Some(p) = cursor
            {
                let track = inner_rect(node.rect, style(w, 0), scale);
                let fraction = if range_is_horizontal(track, w) {
                    (p.x - track.x) / track.w.max(1.0)
                } else {
                    (track.bottom() - p.y) / track.h.max(1.0)
                };
                let min = number(&w["range"]["min"], 0.0);
                let max = number(&w["range"]["max"], 100.0);
                w["value"] = (min + (max - min) * fraction.clamp(0.0, 1.0))
                    .round()
                    .into();
            }
            if kind == "Arc"
                && flag(&w["adjustable"])
                && let Some(at) = cursor
            {
                widgets::drag_arc(w, node.rect, at);
            }
            if kind == "Color picker"
                && let Some(point) = cursor
            {
                w["hue"] = widgets::pick_hue(node.rect, w, point).into();
            }
            if release
                && hit.is_some_and(|n| n.path == node.path)
                && let Some(p) = cursor
            {
                match kind {
                    "Button" | "Image button" if flag(&w["checkable"]) => {
                        w["state"] = if button_state(w, false).contains("checked") {
                            "Released"
                        } else {
                            "Checked released"
                        }
                        .into();
                    }
                    "Check box" => {
                        w["checked"] = (!flag(&w["checked"])).into();
                    }
                    "Switch" => w["state"] = (!flag(&w["state"])).into(),
                    "Dropdown" => self.dropdown = Some(node.path.clone()),
                    "Calendar" => widgets::calendar_click(node.rect, w, p),
                    "Menu" => {
                        let y = (p.y - node.rect.y) / scale;
                        if w["_preview_subpage"].is_number() {
                            if y < 28. {
                                w["_preview_subpage"] = Value::Null;
                            }
                        } else if y >= 26. {
                            let i = ((y - 26.) / 28.) as usize;
                            if w["menu entries"]
                                .get(i)
                                .is_some_and(|e| !string(&e["detail"]).is_empty())
                            {
                                w["_preview_subpage"] = i.into();
                            }
                        }
                    }
                    "List" => {
                        let index = ((p.y - node.rect.y) / (26.0 * scale).max(1.0)) as usize;
                        if index < items(&w["items"]).len() && w["items"][index]["heading"] != true
                        {
                            w["_preview_row"] = index.into();
                        }
                    }
                    "Button Matrix" | "Keyboard" => {
                        if let Some((index, (_, label))) = widgets::key_cells(node.rect, w)
                            .into_iter()
                            .enumerate()
                            .find(|(i, (r, _))| r.contains(p.x, p.y) && !widgets::key_hidden(w, *i))
                        {
                            if kind == "Keyboard" {
                                keyboard_input =
                                    Some((string(&w["assign text area"]).to_owned(), label));
                            }
                            w["_preview_key"] = index.into();
                        }
                    }
                    "Tabview" => {
                        if let Some(index) = widgets::tab_cells(node.rect, w, scale)
                            .iter()
                            .position(|(r, _)| r.contains(p.x, p.y))
                        {
                            w["current tab"] = index.into();
                        }
                    }
                    "Roller" => {
                        let count = options(w).len();
                        if count > 0 {
                            let next = if p.y >= node.rect.center().y {
                                (selected_index(w) + 1) % count
                            } else {
                                (selected_index(w) + count - 1) % count
                            };
                            let next = if w["infinite"] == false {
                                if p.y >= node.rect.center().y {
                                    (selected_index(w) + 1).min(count - 1)
                                } else {
                                    selected_index(w).saturating_sub(1)
                                }
                            } else {
                                next
                            };
                            choose(w, next);
                        }
                    }
                    _ => {}
                }
            }
        }
        if let Some((name, key)) = keyboard_input
            && name != "None"
            && let Some(node) = nodes
                .iter()
                .find(|n| n.widget["name"] == name && n.widget["widget"] == "Text area")
        {
            let target = self
                .overrides
                .entry(node.path.clone())
                .or_insert_with(|| node.widget.clone());
            let mut text = string(&target["text"]).to_owned();
            match key.as_str() {
                "⌫" => {
                    text.pop();
                }
                "Space" => text.push(' '),
                "↵" => {
                    if !flag(&target["one line mode"]) {
                        text.push('\n');
                    }
                }
                _ => text.push_str(&key),
            }
            commit_text(target, text);
        }
        if release || !ui.input().down {
            self.pressed = None;
        }
        if response.focused()
            && let Some(node) = self
                .focused
                .as_ref()
                .and_then(|path| nodes.iter().find(|n| &n.path == path))
            && matches!(
                node.widget["widget"].as_str(),
                Some("Text area" | "Spinbox")
            )
        {
            let w = self
                .overrides
                .entry(node.path.clone())
                .or_insert_with(|| node.widget.clone());
            if node.widget["widget"] == "Spinbox" {
                let offset = i64::from(ui.key_pressed_on(response, Key::Up))
                    - i64::from(ui.key_pressed_on(response, Key::Down));
                let current = w["value"].as_i64().unwrap_or(0);
                let digits = w["digits"].as_u64().unwrap_or(5).clamp(1, 10);
                let limit = (10_i64.pow(digits as u32) - 1).min(i32::MAX.into());
                let lo = w["range"]["min"]
                    .as_i64()
                    .unwrap_or(-99999)
                    .clamp(-limit, limit);
                let hi = w["range"]["max"].as_i64().unwrap_or(99999).clamp(lo, limit);
                let step = w["step"].as_i64().unwrap_or(1).max(1);
                let value = if flag(&w["rollover"]) && offset > 0 && current == hi {
                    lo
                } else if flag(&w["rollover"]) && offset < 0 && current == lo {
                    hi
                } else {
                    current.saturating_add(offset * step).clamp(lo, hi)
                };
                w["value"] = value.into();
                return;
            }
            let mut text = string(&w["text"]).to_owned();
            if let Some(ime) = ui.ime_on(response) {
                text.push_str(ime.text());
            }
            if ui.key_pressed_on(response, Key::Backspace) {
                text.pop();
            }
            if ui.key_pressed_on(response, Key::Enter) && !flag(&w["one line mode"]) {
                text.push('\n');
            }
            commit_text(w, text);
        }
    }

    pub(super) fn paint_popup(&self, p: &Painter, nodes: &[Node<'_>], scale: f32, clip: Rect) {
        let Some(node) = self
            .dropdown
            .as_ref()
            .and_then(|path| nodes.iter().find(|n| &n.path == path))
        else {
            return;
        };
        let w = self.overrides.get(&node.path).unwrap_or(node.widget);
        let choices = options(w);
        let selected = selected_index(w);
        let painter = p.with_clip_rect(clip);
        for (i, (row, choice)) in
            popup_rows(node.transform.bounds(node.rect), clip, choices.len(), scale)
                .into_iter()
                .zip(choices)
                .enumerate()
        {
            let bg = if i == selected {
                Color::hex(0x256396)
            } else {
                Color::hex(0x373737)
            };
            painter.rect_filled(row, 0.0, bg);
            centered(&painter, row, choice, scale, WHITE);
        }
    }
}

fn commit_text(w: &mut Value, text: String) {
    let max = w["max length"]
        .as_u64()
        .filter(|n| *n > 0)
        .map_or(usize::MAX, |n| n as usize);
    let single = flag(&w["one line mode"]);
    let accepted = w["accepted characters"].as_str().unwrap_or("");
    w["text"] = text
        .chars()
        .filter(|c| accepted.is_empty() || accepted.contains(*c))
        .filter(|c| !(single && matches!(c, '\r' | '\n')))
        .take(max)
        .collect::<String>()
        .into();
}

fn centered(p: &Painter, r: Rect, text: &str, scale: f32, ink: Color) {
    if !text.is_empty() && r.is_positive() {
        p.with_clip_rect(r).text(
            r.center(),
            TextAnchor::Center,
            text,
            Font::ui((16.0 * scale).clamp(0.5, 512.0)),
            ink,
        );
    }
}

pub(super) fn draw(
    p: &Painter,
    rect: Rect,
    w: &Value,
    st: &Value,
    scale: f32,
    lang: &Language<'_>,
) -> bool {
    let color = color(&st["Text"]["text_color"], WHITE);
    match string(&w["widget"]) {
        "Check box" => {
            let side = rect.h.min(rect.w / 3.0);
            let mark = sized_rect(rect.left_top(), Point::splat(side));
            draw_box(p, mark, style(w, 64), scale, true);
            if flag(&w["checked"]) {
                p.polyline(
                    vec![
                        mark.lerp_inside(point(0.2, 0.52)),
                        mark.lerp_inside(point(0.43, 0.75)),
                        mark.lerp_inside(point(0.83, 0.22)),
                    ],
                    Stroke::new(2.0 * scale, color),
                );
            }
            let label = corners_rect(
                point(mark.right() + 4.0 * scale, rect.y),
                rect.right_bottom(),
            );
            centered(p, label, lang.text(w, "text"), scale, color);
        }
        "Switch" => {
            let checked = flag(&w["state"]);
            let radius = rect.h.min(rect.w) * 0.5;
            let bg = if checked {
                Color::hex(0x1985c4)
            } else {
                Color::hex(0x494949)
            };
            p.rect_filled(rect, radius, bg);
            let x = if checked {
                rect.right() - radius
            } else {
                rect.x + radius
            };
            p.circle_filled(
                point(x, rect.center().y),
                (radius - 2.0 * scale).max(0.0),
                WHITE,
            );
        }
        "Dropdown" | "Roller" => {
            let items = options(w);
            let i = selected_index(w).min(items.len().saturating_sub(1));
            if w["widget"] == "Dropdown" {
                centered(
                    p,
                    rect,
                    w["button label"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .or_else(|| items.get(i).copied())
                        .unwrap_or(""),
                    scale,
                    color,
                );
                let c = rect.right_center() - point(9.0 * scale, 0.0);
                p.polygon(
                    vec![
                        c + point(-4.0, -2.0) * scale,
                        c + point(4.0, -2.0) * scale,
                        c + point(0.0, 3.0) * scale,
                    ],
                    color,
                );
            } else {
                let rows = number(&w["visible rows"], 3.0).clamp(1.0, 100.0) as usize;
                let h = rect.h / rows as f32;
                for row in 0..rows {
                    let r = sized_rect(
                        rect.left_top() + point(0.0, row as f32 * h),
                        point(rect.w, h),
                    );
                    if row == rows / 2 {
                        draw_box(p, r, style(w, 3), scale, true);
                    }
                    let idx = i as isize + row as isize - rows as isize / 2;
                    let idx = if w["infinite"] == true && !items.is_empty() {
                        idx.rem_euclid(items.len() as isize)
                    } else {
                        idx
                    } as usize;
                    centered(p, r, items.get(idx).copied().unwrap_or(""), scale, color);
                }
            }
        }
        _ => return false,
    }
    true
}
