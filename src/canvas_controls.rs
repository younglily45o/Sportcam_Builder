use super::*;

/// Changes made while running the preview belong only to this screen and this run.
#[derive(Default)]
pub(super) struct Preview {
    project: PathBuf,
    screen: usize,
    pub(super) pressed: Option<Vec<usize>>,
    focused: Option<Vec<usize>>,
    hovered: Option<Vec<usize>>,
    tile_drag: Option<(Vec<usize>, Point)>,
    dropdown: Option<Vec<usize>>,
    dropdown_scroll: f32,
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

/// Build a transient drawing view, leaving the widget used for editing and input intact.
pub(super) fn styled_widget(
    w: &Value,
    selector: Option<(u64, u64)>,
    preview: Option<&Preview>,
    path: &[usize],
) -> Option<Value> {
    let mut active = [false; 7];
    if let Some((_, state)) = selector {
        if let Some(slot) = active.get_mut(usize::try_from(state).ok()?) {
            *slot = true;
        }
    } else {
        let name = string(&w["state"]).to_ascii_lowercase();
        active[1] = name.contains("checked")
            || flag(&w["checked"])
            || (w["widget"] == "Switch" && flag(&w["state"]));
        active[2] = preview.and_then(|p| p.focused.as_deref()) == Some(path);
        active[4] = preview.and_then(|p| p.hovered.as_deref()) == Some(path);
        active[5] =
            name.contains("pressed") || preview.and_then(|p| p.pressed.as_deref()) == Some(path);
        active[6] = name.contains("disabled") || flag(&w["disabled"]);
    }
    let styles = items(&w["styles"]);
    let open_list =
        w["widget"] == "Dropdown" && selector.is_some_and(|(p, _)| matches!(p, 64..=66));
    let stateful = selector.is_some()
        && matches!(
            string(&w["widget"]),
            "Check box" | "Switch" | "Image button"
        );
    let mut overrides = std::collections::BTreeMap::new();
    for (state, _) in active
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, enabled)| **enabled)
    {
        for entry in styles.iter().filter(|entry| entry["state"] == state) {
            let Some(part) = entry["part"].as_u64() else {
                continue;
            };
            for (group, attrs) in entry.as_object()?.iter() {
                let Some(attrs) = attrs.as_object() else {
                    continue;
                };
                for (key, value) in attrs {
                    let effective = overrides.entry(part).or_insert_with(|| {
                        let mut base = style(w, part).clone();
                        base["part"] = part.into();
                        base["state"] = 0.into();
                        base
                    });
                    effective[group][key] = value.clone();
                }
            }
        }
    }
    if overrides.is_empty() && !open_list && !stateful {
        return None;
    }
    let mut view = serde_json::Map::new();
    for (k, v) in w.as_object()? {
        if k != "children" && k != "styles" {
            view.insert(k.clone(), v.clone());
        }
    }
    let mut result = Value::Object(view);
    let mut defaults: Vec<_> = styles
        .iter()
        .filter(|s| s["state"] == 0)
        .map(|s| {
            s["part"]
                .as_u64()
                .and_then(|p| overrides.remove(&p))
                .unwrap_or_else(|| s.clone())
        })
        .collect();
    defaults.extend(overrides.into_values());
    result["styles"] = Value::Array(defaults);
    if open_list {
        result["open"] = true.into();
    }
    if stateful {
        match string(&w["widget"]) {
            "Switch" => result["state"] = active[1].into(),
            "Check box" => result["checked"] = active[1].into(),
            "Image button" => {
                result["state"] = if active[6] {
                    "Disabled"
                } else if active[5] {
                    "Pressed"
                } else if active[1] {
                    "Checked released"
                } else {
                    "Released"
                }
                .into()
            }
            _ => {}
        }
    }
    Some(result)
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

struct Popup {
    bounds: Rect,
    row_height: f32,
    max_scroll: f32,
}

impl Popup {
    fn new(rect: Rect, clip: Rect, w: &Value, count: usize, scale: f32) -> Self {
        let row_height = (font_size(string(&style(w, 64)["Text"]["text_font"])) + 8.) * scale;
        let total = row_height * count as f32;
        let limit = number(&w["max height"], clip.h / scale) * scale;
        let mut h = total.min(limit.max(1.)).min(clip.h.max(0.));
        let mut width = rect.w.min(clip.w.max(0.));
        let (mut x, mut y) = (rect.x, rect.y);
        if matches!(string(&w["dir"]), "Left" | "Right") {
            let left = (rect.x - clip.x).max(0.);
            let right = (clip.right() - rect.right()).max(0.);
            let prefer_left = w["dir"] == "Left";
            let use_left = if prefer_left {
                left >= width || left >= right
            } else {
                right < width && left > right
            };
            width = width.min(if use_left { left } else { right });
            x = if use_left {
                rect.x - width
            } else {
                rect.right()
            };
        } else {
            let above = (rect.y - clip.y).max(0.);
            let below = (clip.bottom() - rect.bottom()).max(0.);
            let prefer_up = w["dir"] == "Up";
            let up = if prefer_up {
                above >= h || above >= below
            } else {
                below < h && above > below
            };
            h = h.min(if up { above } else { below });
            y = if up { rect.y - h } else { rect.bottom() };
        }
        let x = x.max(clip.x).min(clip.right() - width);
        let y = y.max(clip.y).min(clip.bottom() - h);
        Self {
            bounds: sized_rect(point(x, y), point(width, h)),
            row_height,
            max_scroll: (total - h).max(0.),
        }
    }

    fn scroll(&self, offset: f32) -> f32 {
        offset.clamp(0., self.max_scroll)
    }

    fn row(&self, index: usize, offset: f32) -> Rect {
        sized_rect(
            point(
                self.bounds.x,
                self.bounds.y + index as f32 * self.row_height - self.scroll(offset),
            ),
            point(self.bounds.w, self.row_height),
        )
    }
}

pub(super) fn initially_open(node: &Node<'_>) -> bool {
    let w = node.styled.as_ref().unwrap_or(node.widget);
    w["widget"] == "Dropdown" && flag(&w["open"])
}

impl Preview {
    pub(super) fn dropdown_open(&self) -> bool {
        self.dropdown.is_some()
    }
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
                dropdown: nodes
                    .iter()
                    .rev()
                    .find(|n| initially_open(n))
                    .map(|n| n.path.clone()),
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
            let count = options(node.widget).len();
            let popup = Popup::new(
                node.transform.bounds(node.rect),
                clip,
                node.widget,
                count,
                scale,
            );
            if let Some(p) = cursor.filter(|p| {
                count > 0 && popup.bounds.is_positive() && popup.bounds.contains(p.x, p.y)
            }) {
                self.dropdown_scroll = popup.scroll(self.dropdown_scroll + ui.input().scroll);
                let i = (((p.y - popup.bounds.y + self.dropdown_scroll) / popup.row_height)
                    as usize)
                    .min(count - 1);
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
        self.hovered = hit.map(|n| n.path.clone());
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
                    "Dropdown" => {
                        self.dropdown = Some(node.path.clone());
                        self.dropdown_scroll = 0.;
                    }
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

    pub(super) fn paint_popup(
        &self,
        fonts: &mut ProjectFonts,
        p: &Painter,
        nodes: &[Node<'_>],
        scale: f32,
        clip: Rect,
    ) {
        let Some(node) = self
            .dropdown
            .as_ref()
            .and_then(|path| nodes.iter().find(|n| &n.path == path))
        else {
            return;
        };
        let w = node
            .styled
            .as_ref()
            .or_else(|| self.overrides.get(&node.path))
            .unwrap_or(node.widget);
        paint_dropdown_popup(
            fonts,
            p,
            node.transform.bounds(node.rect),
            clip,
            w,
            scale,
            self.dropdown_scroll,
        );
    }
}

pub(super) fn paint_dropdown_popup(
    fonts: &mut ProjectFonts,
    p: &Painter,
    rect: Rect,
    clip: Rect,
    w: &Value,
    scale: f32,
    offset: f32,
) {
    let choices = options(w);
    let popup = Popup::new(rect, clip, w, choices.len(), scale);
    if !popup.bounds.is_positive() {
        return;
    }
    let painter = p.with_clip_rect(popup.bounds);
    let list = style(w, 64);
    draw_box_defaults(
        &painter,
        popup.bounds,
        list,
        scale,
        Color::hex(0x373737),
        255,
        0.,
    );
    for (i, choice) in choices.into_iter().enumerate() {
        let row = popup.row(i, offset);
        if !row.intersect(popup.bounds).is_positive() {
            continue;
        }
        let st = if i == selected_index(w) {
            let sel = style(w, 66);
            draw_box_defaults(&painter, row, sel, scale, Color::hex(0x256396), 255, 0.);
            sel
        } else {
            list
        };
        row_text(fonts, &painter, row, choice, scale, st, list, "Center");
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

pub(super) fn row_text(
    fonts: &mut ProjectFonts,
    p: &Painter,
    r: Rect,
    text: &str,
    scale: f32,
    st: &Value,
    base: &Value,
    align: &str,
) {
    if text.is_empty() || !r.is_positive() {
        return;
    }
    let attr = |key: &str| st["Text"].get(key).unwrap_or(&base["Text"][key]);
    fonts.draw(p, r, string(attr("text_font")), scale, |p, r, font| {
        let ink = colored(attr("text_color"), WHITE, alpha(attr("text_opa"), 255));
        let width = p.frame.borrow_mut().measure(font, text);
        let x = match align {
            "Left" => r.x,
            "Right" => r.right() - width,
            _ => r.center().x - width / 2.,
        };
        p.with_clip_rect(r).text(
            point(x, r.center().y),
            TextAnchor::LeftCenter,
            text,
            font,
            ink,
        );
    });
}

pub(super) fn draw(
    fonts: &mut ProjectFonts,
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
            row_text(fonts, p, label, lang.text(w, "text"), scale, st, st, "Left");
        }
        "Switch" => {
            let checked = flag(&w["state"]);
            let radius = rect.h.min(rect.w) * 0.5;
            if checked {
                draw_box_defaults(
                    p,
                    rect,
                    style(w, 1),
                    scale,
                    Color::hex(0x1985c4),
                    255,
                    radius,
                );
            }
            let x = if checked {
                rect.right() - radius
            } else {
                rect.x + radius
            };
            let knob = (radius - 2. * scale).max(0.);
            draw_box_defaults(
                p,
                sized_rect(
                    point(x - knob, rect.center().y - knob),
                    Point::splat(2. * knob),
                ),
                style(w, 2),
                scale,
                WHITE,
                255,
                knob,
            );
        }
        "Dropdown" | "Roller" => {
            let items = options(w);
            let i = selected_index(w).min(items.len().saturating_sub(1));
            if w["widget"] == "Dropdown" {
                let arrow = w["arrow"].as_str().unwrap_or("Down");
                let left = w["dir"] == "Left";
                let inset = if arrow == "None" {
                    0.
                } else {
                    (18. * scale).min(rect.w)
                };
                let label = sized_rect(
                    point(if left { rect.x + inset } else { rect.x }, rect.y),
                    point(rect.w - inset, rect.h),
                );
                row_text(
                    fonts,
                    p,
                    label,
                    w["button label"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .or_else(|| items.get(i).copied())
                        .unwrap_or(""),
                    scale,
                    st,
                    st,
                    "Center",
                );
                if arrow == "None" {
                    return true;
                }
                let c = if left {
                    rect.left_center() + point(inset / 2., 0.)
                } else {
                    rect.right_center() - point(inset / 2., 0.)
                };
                let axis = match arrow {
                    "Left" => point(-1., 0.),
                    "Right" => point(1., 0.),
                    "Up" => point(0., -1.),
                    _ => point(0., 1.),
                };
                let perp = point(axis.y, -axis.x);
                p.polygon(
                    vec![
                        c - axis * (2. * scale) - perp * (4. * scale),
                        c - axis * (2. * scale) + perp * (4. * scale),
                        c + axis * (3. * scale),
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
                    row_text(
                        fonts,
                        p,
                        r,
                        items.get(idx).copied().unwrap_or(""),
                        scale,
                        if row == rows / 2 { style(w, 3) } else { st },
                        st,
                        string(&w["align"]),
                    );
                }
            }
        }
        _ => return false,
    }
    true
}
