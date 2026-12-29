//! Static painting and hit geometry for the palette controls beyond the SPORTCAM screens.
use super::*;

const ACCENT: Color = Color::hex(0x0093e9);
const TRACK: Color = Color::hex(0x555555);

pub(super) fn draw(
    fonts: &mut ProjectFonts,
    p: &Painter,
    r: Rect,
    w: &Value,
    st: &Value,
    scale: f32,
) -> bool {
    let ink = color(&st["Text"]["text_color"], WHITE);
    match string(&w["widget"]) {
        "Canvas" => {
            let p = p.with_clip_rect(r);
            p.rect_filled(r, 0.0, color(&w["fill color"], Color::hex(0x306070)));
            for shape in items(&w["rectangles"]) {
                let rect = Rect::new(
                    r.x + number(&shape["x"], 0.) * scale,
                    r.y + number(&shape["y"], 0.) * scale,
                    number(&shape["width"], 0.) * scale,
                    number(&shape["height"], 0.) * scale,
                );
                if !rect.is_positive() {
                    continue;
                }
                let radius = number(&shape["radius"], 0.) * scale;
                p.rect_filled(rect, radius, color(&shape["fill color"], WHITE));
                for (prefix, edge) in [("border", Edge::Inside), ("outline", Edge::Outside)] {
                    let width = number(&shape[format!("{prefix} width")], 0.) * scale;
                    if width > 0. {
                        let pad = if prefix == "outline" {
                            number(&shape["outline pad"], 0.) * scale
                        } else {
                            0.
                        };
                        let opacity = if prefix == "outline" {
                            alpha(&shape["outline opacity"], 255)
                        } else {
                            255
                        };
                        p.rect_stroke(
                            rect.inset(-pad, -pad),
                            radius + pad,
                            Stroke::new(
                                width,
                                colored(&shape[format!("{prefix} color")], BLACK, opacity),
                            ),
                            edge,
                        );
                    }
                }
            }
        }
        "Window" => {
            let h = (number(&w["header height"], 32.0) * scale).clamp(0.0, r.h);
            let header = sized_rect(r.left_top(), point(r.w, h));
            draw_box(
                p,
                sized_rect(point(r.x, r.y + h), point(r.w, r.h - h)),
                style(w, 65),
                scale,
                false,
            );
            draw_box(p, header, style(w, 64), scale, true);
            let mut left = header.x;
            let mut right = header.right()
                - items(&w["toolbar"])
                    .iter()
                    .filter(|b| b["before title"] != true)
                    .map(|b| number(&b["width"], 40.) * scale)
                    .sum::<f32>();
            for button in items(&w["toolbar"]) {
                let x = if button["before title"] == true {
                    &mut left
                } else {
                    &mut right
                };
                let width = number(&button["width"], 40.) * scale;
                let symbol = match string(&button["icon"]) {
                    "LEFT" => "‹",
                    "RIGHT" => "›",
                    "CLOSE" => "×",
                    s => s,
                };
                txt(
                    &p.with_clip_rect(header),
                    point(*x + width / 2., header.center().y),
                    TextAnchor::Center,
                    symbol,
                    scale,
                    ink,
                );
                *x += width;
            }
            txt(
                &p.with_clip_rect(header),
                point(left + 5.0 * scale, header.center().y),
                TextAnchor::LeftCenter,
                string(&w["title"]),
                scale,
                color(&style(w, 64)["Text"]["text_color"], ink),
            );
        }
        "Menu" => {
            draw_box(p, r, st, scale, true);
            let p = p.with_clip_rect(r);
            let entries = items(&w["menu entries"]);
            if let Some(i) = w["_preview_subpage"]
                .as_u64()
                .and_then(|n| entries.get(n as usize))
            {
                txt(
                    &p,
                    r.left_top() + point(10., 14.) * scale,
                    TextAnchor::LeftCenter,
                    "‹",
                    scale,
                    ink,
                );
                txt(
                    &p,
                    r.left_top() + point(8., 48.) * scale,
                    TextAnchor::LeftCenter,
                    string(&i["detail"]),
                    scale,
                    ink,
                );
            } else {
                txt(
                    &p,
                    r.left_top() + point(6., 12.) * scale,
                    TextAnchor::LeftCenter,
                    string(&w["title"]),
                    scale,
                    ink,
                );
                for (i, entry) in entries.iter().enumerate() {
                    txt(
                        &p,
                        r.left_top() + point(8., 40. + i as f32 * 28.) * scale,
                        TextAnchor::LeftCenter,
                        string(&entry["text"]),
                        scale,
                        ink,
                    );
                }
            }
        }
        "Scale" => {
            let mode = string(&w["mode"]);
            let count = number(&w["ticks"], 11.0).clamp(2.0, 256.0) as usize;
            let major = number(&w["major tick every"], 5.0).max(1.0) as usize;
            for i in 0..count {
                let t = i as f32 / (count - 1) as f32;
                let big = i % major == 0;
                let len = number(
                    &style(w, if big { 2 } else { 1 })["Ticks"]["length"],
                    if big { 8.0 } else { 4.0 },
                ) * scale;
                let (a, b) = if mode.starts_with("Round") {
                    let radius = r.size().min_elem() * 0.4;
                    (
                        polar(r.center(), radius, 135.0 + 270.0 * t),
                        polar(
                            r.center(),
                            if mode == "Round Outer" {
                                radius + len
                            } else {
                                radius - len
                            },
                            135.0 + 270.0 * t,
                        ),
                    )
                } else if mode.starts_with("Vertical") {
                    let y = r.bottom() - r.h * t;
                    (
                        point(r.center().x, y),
                        point(
                            r.center().x + if mode == "Vertical Left" { -len } else { len },
                            y,
                        ),
                    )
                } else {
                    let x = r.x + r.w * t;
                    (
                        point(x, r.center().y),
                        point(
                            x,
                            r.center().y + if mode == "Horizontal Top" { -len } else { len },
                        ),
                    )
                };
                let tick = style(w, if big { 2 } else { 1 });
                let line = &tick["Line"];
                let width = number(&line["line_width"], 1.) * scale;
                if width > 0. {
                    p.line_segment(
                        [a, b],
                        Stroke::new(
                            width,
                            colored(&line["line_color"], ink, alpha(&line["line_opa"], 255)),
                        ),
                    );
                }
                if big && flag(&w["show labels"]) {
                    let min = number(&w["range"]["min"], 0.0);
                    let max = number(&w["range"]["max"], 100.0);
                    txt(
                        p,
                        b,
                        TextAnchor::Center,
                        &format!("{:.0}", min + (max - min) * t),
                        scale,
                        ink,
                    );
                }
            }
        }
        "Tile view" => {}
        "Arc" => {
            let rotation = number(&w["rotation"], 0.0);
            for (key, part, default, fallback) in [
                ("set bg angle", 0, (135.0, 45.0), TRACK),
                ("set angle", 1, (135.0, 135.0), ACCENT),
            ] {
                let (mut start, mut end) = angle_pair(w, key, default);
                if part == 1 && w["use value"] == true {
                    let (a, b) = angle_pair(w, "set bg angle", (135., 45.));
                    let lo = number(&w["range"]["min"], 0.);
                    let hi = number(&w["range"]["max"], 100.);
                    start = a;
                    let span = if (b - a).abs() >= 360. {
                        360.
                    } else {
                        (b - a).rem_euclid(360.)
                    };
                    end = a + span
                        * ((number(&w["value"], lo) - lo) / (hi - lo).max(1.)).clamp(0., 1.);
                }
                let raw = end - start;
                let sweep = if raw.abs() >= 360.0 {
                    360.0
                } else {
                    raw.rem_euclid(360.0)
                };
                let arc = &style(w, part)["Arc"];
                let line = &style(w, part)["Line"];
                let stroke = Stroke::new(
                    number(arc.get("arc_width").unwrap_or(&line["line_width"]), 5.0) * scale,
                    colored(
                        arc.get("arc_color").unwrap_or(&line["line_color"]),
                        fallback,
                        alpha(arc.get("arc_opa").unwrap_or(&line["line_opa"]), 255),
                    ),
                );
                let radius = (r.size().min_elem() - stroke.width).max(0.0) * 0.5;
                draw_arc(p, r.center(), radius, start + rotation, sweep, stroke);
                if (0.001..360.).contains(&sweep)
                    && stroke.width > 0.
                    && rounded_arc(style(w, part))
                {
                    for angle in [start + rotation, start + rotation + sweep] {
                        p.circle_filled(
                            polar(r.center(), radius, angle),
                            stroke.width / 2.,
                            stroke.color,
                        );
                    }
                }
                if part == 1 && flag(&w["adjustable"]) {
                    p.circle_filled(
                        polar(r.center(), radius, end + rotation),
                        stroke.width.max(3.0 * scale),
                        color(&style(w, 2)["Background"]["bg_color"], ACCENT),
                    );
                }
            }
        }
        "Gauge" | "Line meter" => meter(p, r, w, scale),
        "LED" => {
            let brightness = if w["switch"] == "Off" {
                0.15
            } else {
                (number(&w["brightness"], 255.0) / 255.0).clamp(0.15, 1.0)
            };
            let bulb = BLACK.mix(
                color(
                    w.get("led color").unwrap_or(&st["Background"]["bg_color"]),
                    ACCENT,
                ),
                brightness,
            );
            p.circle_filled(r.center(), r.size().min_elem() * 0.5, bulb);
        }
        "Color picker" => color_picker(p, r, w, scale),
        "Calendar" => calendar(p, r, w, scale),
        "Chart" => chart(p, r, w, scale),
        "Table" => {
            let rows = w["row count"].as_u64().unwrap_or(0);
            let cols = w["column count"].as_u64().unwrap_or(0);
            if rows > 0 && cols > 0 {
                let cell_style = style(w, 1);
                let border = &cell_style["Border"];
                let stroke = Stroke::new(
                    number(&border["border_width"], 1.) * scale,
                    colored(
                        &border["border_color"],
                        TRACK,
                        alpha(&border["border_opa"], 255),
                    ),
                );
                let bg = &cell_style["Background"];
                p.rect_filled(
                    r,
                    0.,
                    colored(
                        &bg["bg_color"],
                        TRACK,
                        alpha(
                            &bg["bg_opa"],
                            if bg["bg_color"].is_string() { 255 } else { 0 },
                        ),
                    ),
                );
                p.rect_stroke(r, 0.0, stroke, Edge::Inside);
                // Once subdivisions are smaller than a pixel, draw at pixel resolution.
                let visible_lines = |start: f32, length: f32, count: u64, lo: f32, hi: f32| {
                    let count = count.min(length.ceil() as u64).max(1);
                    let step = length / count as f32;
                    let first = (((lo - start) / step).ceil() as u64).max(1);
                    let last = (((hi - start) / step).floor() as u64).min(count - 1);
                    (first..=last).map(move |i| start + i as f32 * step)
                };
                for cell in items(&w["cells"]) {
                    let (row, col) = (
                        cell["row"].as_u64().unwrap_or(rows),
                        cell["column"].as_u64().unwrap_or(cols),
                    );
                    if row >= rows || col >= cols {
                        continue;
                    }
                    let (width, height) = (r.w / cols as f32, r.h / rows as f32);
                    let area = Rect::new(
                        r.x + col as f32 * width,
                        r.y + row as f32 * height,
                        width,
                        height,
                    );
                    controls::row_text(
                        fonts,
                        p,
                        area.shrink(2. * scale),
                        string(&cell["text"]),
                        scale,
                        cell_style,
                        st,
                        "Left",
                    );
                }
                for y in visible_lines(r.y, r.h, rows, p.clip.y, p.clip.bottom()) {
                    p.line_segment([point(r.x, y), point(r.right(), y)], stroke);
                }
                for x in visible_lines(r.x, r.w, cols, p.clip.x, p.clip.right()) {
                    p.line_segment([point(x, r.y), point(x, r.bottom())], stroke);
                }
            }
        }
        "Page" | "List" | "Tabview" => {
            match string(&w["widget"]) {
                "List" => {
                    let rh = (26.0 * scale).max(1.0);
                    for (i, item) in items(&w["items"]).iter().enumerate() {
                        let row =
                            sized_rect(r.left_top() + point(0.0, i as f32 * rh), point(r.w, rh));
                        if row.y >= r.bottom() {
                            break;
                        }
                        let title = record_text(item);
                        if item["heading"] == true {
                            p.rect_filled(row, 0., TRACK);
                        }
                        if w["_preview_row"].as_u64() == Some(i as u64) {
                            p.rect_filled(row, 0.0, ACCENT);
                        }
                        txt(
                            p,
                            row.left_center() + point(5.0 * scale, 0.0),
                            TextAnchor::LeftCenter,
                            title,
                            scale,
                            ink,
                        );
                    }
                }
                "Tabview" => {
                    let cells = tab_cells(r, w, scale);
                    for (i, (cell, name)) in cells.iter().enumerate() {
                        let bg = if w["current tab"].as_u64() == Some(i as u64) {
                            ACCENT
                        } else {
                            TRACK
                        };
                        let buttons = style(w, 66);
                        draw_box_defaults(p, *cell, buttons, scale, bg, 255, 0.);
                        controls::row_text(fonts, p, *cell, name, scale, buttons, st, "Center");
                    }
                }
                // Page children are painted by the parent-relative layout pass.
                _ => {}
            }
        }
        "Button Matrix" | "Keyboard" => {
            for (i, (key, title)) in key_cells(r, w).iter().enumerate() {
                if key_hidden(w, i) {
                    continue;
                }
                let cell = key.shrink(scale.min(2.0));
                let active = w["_preview_key"].as_u64() == Some(i as u64)
                    || w["focus"].as_u64() == Some(i as u64);
                let buttons = style(w, 1);
                draw_box_defaults(
                    p,
                    cell,
                    buttons,
                    scale,
                    if active { ACCENT } else { TRACK },
                    255,
                    2. * scale,
                );
                controls::row_text(
                    fonts,
                    p,
                    cell,
                    title,
                    scale.min(cell.h / 19.).max(0.01),
                    buttons,
                    st,
                    string(&w["text align"]),
                );
            }
        }
        "Spinbox" => {
            let n = w["value"].as_i64().unwrap_or(0);
            let count = w["digits"].as_u64().unwrap_or(5).clamp(1, 10) as usize;
            let sep = w["separator position"].as_u64().unwrap_or(0) as usize;
            let mut value = format!("{:0count$}", n.unsigned_abs());
            if sep > 0 && sep < count {
                value.insert(sep, '.');
            }
            if n < 0 {
                value.insert(0, '-');
            } else if w["range"]["min"].as_i64().unwrap_or(-99999) < 0 {
                value.insert(0, '+');
            }
            txt(p, r.center(), TextAnchor::Center, &value, scale, ink);
        }
        "Text area" => {
            let content = inner_rect(r, st, scale).shrink(3.0 * scale);
            let source = string(&w["text"]);
            let base = &st["Text"];
            let part = if source.is_empty() {
                &style(w, 4)["Text"]
            } else {
                base
            };
            let attr = |key: &str| part.get(key).unwrap_or(&base[key]);
            let ink = colored(
                attr("text_color"),
                if source.is_empty() { LIGHT_GRAY } else { WHITE },
                alpha(attr("text_opa"), 255),
            );
            let text = if source.is_empty() {
                string(&w["placeholder"]).to_owned()
            } else if flag(&w["password mode"]) {
                "•".repeat(source.chars().count())
            } else {
                source.to_string()
            };
            if content.is_positive() {
                fonts.draw(
                    p,
                    content,
                    string(attr("text_font")),
                    scale,
                    |p, content, font| {
                        let mode = if flag(&w["one line mode"]) {
                            ""
                        } else {
                            "Break"
                        };
                        let font =
                            font.letter_spacing(number(attr("text_letter_space"), 0.) * scale);
                        p.paragraph(
                            content,
                            &text,
                            font,
                            ink,
                            string(&w["text align"]),
                            mode,
                            attr("text_line_space")
                                .as_f64()
                                .map(|space| font.size + space as f32 * scale),
                            attr("text_decor").as_u64().unwrap_or(0),
                        );
                    },
                );
            }
        }
        _ => return false,
    }
    true
}

pub(super) fn drag_arc(w: &mut Value, r: Rect, at: Point) {
    let delta = at - r.center();
    let rotation = number(&w["rotation"], 0.);
    let (start, end) = angle_pair(w, "set bg angle", (135., 45.));
    let span = if (end - start).abs() >= 360. {
        360.
    } else {
        (end - start).rem_euclid(360.)
    };
    let relative = (delta.y.atan2(delta.x).to_degrees() - rotation - start).rem_euclid(360.);
    let pos = if relative <= span {
        relative
    } else if relative - span < 360. - relative {
        span
    } else {
        0.
    };
    if w["use value"] == true && span > 0. {
        let lo = number(&w["range"]["min"], 0.);
        let hi = number(&w["range"]["max"], 100.);
        w["value"] = ((lo + (hi - lo) * pos / span).round() as i64).into();
    }
    let end = (start + pos).round().rem_euclid(360.) as i32;
    w["set angle"] = serde_json::json!([format!("{}@{}@", start.round() as i32, end)]);
}

fn angle_pair(w: &Value, key: &str, default: (f32, f32)) -> (f32, f32) {
    let mut angles = w[key]
        .get(0)
        .and_then(Value::as_str)
        .unwrap_or("")
        .split('@');
    let start = angles
        .next()
        .and_then(|a| a.parse().ok())
        .unwrap_or(default.0);
    let end = angles
        .next()
        .and_then(|a| a.parse().ok())
        .unwrap_or(default.1);
    (start, end)
}

fn txt(p: &Painter, at: Point, align: TextAnchor, text: &str, scale: f32, ink: Color) {
    p.text(
        at,
        align,
        text,
        Font::new(cpui::FontKind::Custom(0), (16.0 * scale).clamp(0.5, 512.0)),
        ink,
    );
}

fn polar(center: Point, r: f32, deg: f32) -> Point {
    center + Point::angled(deg.to_radians()) * r
}

fn draw_arc(p: &Painter, center: Point, r: f32, start: f32, sweep: f32, stroke: Stroke) {
    if r <= 0.0 || sweep.abs() < 0.001 {
        return;
    }
    let n = (sweep.to_radians().abs() * r / 3.0)
        .ceil()
        .clamp(3.0, 160.0) as usize;
    let pts = (0..=n)
        .map(|i| polar(center, r, start + sweep * i as f32 / n as f32))
        .collect();
    p.polyline(pts, stroke);
}

fn meter(p: &Painter, r: Rect, w: &Value, scale: f32) {
    let gauge = w["widget"] == "Gauge";
    let radius = r.size().min_elem() / 2.0;
    let c = r.center();
    let cfg = &w["scale"];
    let span = number(&cfg["angle"], 240.0).clamp(1.0, 360.0);
    let start = (360.0 - span) * 0.5 + 90.0 + number(&w["angle"], 0.0);
    let count = number(&cfg["lines"], 18.0).clamp(2.0, 360.0) as usize;
    let min = number(&w["range"]["min"], 0.0);
    let max = number(&w["range"]["max"], 100.0);
    let value = number(&w["value"], min);
    let frac = ((value - min) / (max - min).max(1.0)).clamp(0.0, 1.0);
    let cfg_color = &style(w, 0)["Scale"];
    let tick = color(&cfg_color["scale_grad_color"], ACCENT);
    for i in 0..count {
        let fraction = i as f32 / (count - 1) as f32;
        let angle = start + span * fraction;
        let active = if gauge {
            min + (max - min) * fraction >= number(&w["critical value"], max)
        } else {
            fraction <= frac
        };
        p.line_segment(
            [
                polar(c, radius * 0.78, angle),
                polar(c, radius * 0.98, angle),
            ],
            Stroke::new(
                (radius * 0.045).max(1.0),
                if active { tick } else { LIGHT_GRAY },
            ),
        );
    }
    if gauge {
        let count = number(&cfg["labels"], 6.0).clamp(0.0, 35.0) as usize;
        for i in 0..count {
            let f = i as f32 / count.saturating_sub(1).max(1) as f32;
            let size = scale.min(radius / 77.0);
            txt(
                p,
                polar(c, radius * 0.60, start + f * span),
                TextAnchor::Center,
                &format!("{:.0}", min + (max - min) * f),
                size,
                WHITE,
            );
        }
        p.line_segment(
            [c, polar(c, radius * 0.75, start + frac * span)],
            Stroke::new((2.0 * scale).max(0.5), ACCENT),
        );
        p.circle_filled(c, (3.0 * scale).min(radius), ACCENT);
    }
}

fn hue_color(h: f32) -> Color {
    let channel =
        |phase: f32| (((h * 6.0 + phase).rem_euclid(6.0) - 3.0).abs() - 1.0).clamp(0.0, 1.0);
    Color {
        r: channel(0.0),
        g: channel(4.0),
        b: channel(2.0),
        a: 1.0,
    }
}

fn color_picker(p: &Painter, r: Rect, w: &Value, scale: f32) {
    let hue = number(&w["hue"], 0.0) / 360.0;
    let disc = w["type"] != "Rect";
    let c = r.center();
    let radius = r.size().min_elem() * 0.40;
    let point = if disc {
        for i in 0..72 {
            draw_arc(
                p,
                c,
                radius,
                i as f32 * 5.0,
                5.5,
                Stroke::new(radius * 0.36, hue_color(i as f32 / 72.0)),
            );
        }
        polar(c, radius, hue * 360.0)
    } else {
        for i in 0..72 {
            let x0 = r.x + i as f32 * r.w / 72.0;
            let x1 = x0 + r.w / 72.0;
            p.rect_filled(
                corners_rect(point(x0, r.y), point(x1, r.bottom())),
                0.0,
                hue_color(i as f32 / 72.0),
            );
        }
        r.lerp_inside(point(hue, 0.5))
    };
    let knob = (radius * 0.17).max(1.0);
    p.circle_filled(
        point,
        knob,
        if flag(&w["knob colored"]) {
            hue_color(hue)
        } else {
            WHITE
        },
    );
    p.circle_stroke(point, knob, Stroke::new(scale, WHITE));
}

pub(super) fn pick_hue(r: Rect, w: &Value, p: Point) -> i64 {
    let frac = if w["type"] == "Rect" {
        ((p.x - r.x) / r.w).clamp(0.0, 1.0)
    } else {
        let d = p - r.center();
        d.y.atan2(d.x).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU
    };
    ((frac * 360.0).round() as i64) % 360
}

fn chart(p: &Painter, r: Rect, w: &Value, scale: f32) {
    for (field, horizontal) in [("x division lines", false), ("y division lines", true)] {
        let n = number(&w[field], 3.0).clamp(0.0, 100.0) as usize;
        for i in 1..=n {
            let a = i as f32 / (n + 1) as f32;
            let (start, end) = if horizontal {
                (r.lerp_inside(point(0.0, a)), r.lerp_inside(point(1.0, a)))
            } else {
                (r.lerp_inside(point(a, 0.0)), r.lerp_inside(point(a, 1.0)))
            };
            let line = &style(w, 1)["Line"];
            let width = number(&line["line_width"], 0.75) * scale;
            if width > 0. {
                p.line_segment(
                    [start, end],
                    Stroke::new(
                        width,
                        colored(&line["line_color"], TRACK, alpha(&line["line_opa"], 255)),
                    ),
                );
            }
        }
    }
    if w["type"] == "None" {
        return;
    }
    for series in items(&w["add series"]) {
        let Some((axis, rgb, values)) = crate::widget_catalog::chart_series(series) else {
            continue;
        };
        let range = if axis == "Secondary" {
            &w["secondary y range"]
        } else {
            &w["y range"]
        };
        let lo = number(&range["min"], 0.);
        let hi = number(&range["max"], 100.);
        let line = &style(w, 2)["Line"];
        let ink = colored(&Value::from(rgb), ACCENT, alpha(&line["line_opa"], 255));
        let width = number(&line["line_width"], 2.) * scale;
        if width <= 0. {
            continue;
        }
        let data: Vec<f32> = values
            .split(',')
            .filter_map(|s| s.trim().parse::<f32>().ok().filter(|f| f.is_finite()))
            .collect();
        let points: Vec<_> = data
            .iter()
            .enumerate()
            .map(|(i, y)| {
                r.lerp_inside(point(
                    i as f32
                        / w["point count"]
                            .as_u64()
                            .filter(|n| *n > 0)
                            .unwrap_or(data.len() as u64)
                            .saturating_sub(1)
                            .max(1) as f32,
                    1.0 - (*y - lo) / (hi - lo).max(1.0),
                ))
            })
            .collect();
        if w["type"] == "Column" {
            for x in points {
                p.line_segment([point(x.x, r.bottom()), x], Stroke::new(width, ink));
            }
        } else if points.len() >= 2 {
            p.polyline(points, Stroke::new(width, ink));
        }
    }
}

fn record_text(value: &Value) -> &str {
    let text = value
        .as_str()
        .or_else(|| value["name"].as_str())
        .unwrap_or("");
    let mut parts = text.split('@');
    let first = parts.next().unwrap_or("");
    if first.parse::<usize>().is_ok() {
        parts.next().unwrap_or(first)
    } else {
        first
    }
}

pub(super) fn key_hidden(w: &Value, index: usize) -> bool {
    items(&w["button's ctrl"]).iter().any(|ctrl| {
        let mut parts = string(ctrl).split('@');
        parts.next().and_then(|s| s.parse::<usize>().ok()) == Some(index)
            && parts.any(|c| c == "LV_BTNMATRIX_CTRL_HIDDEN")
    })
}

pub(super) fn key_cells(r: Rect, w: &Value) -> Vec<(Rect, String)> {
    let mut rows = vec![Vec::new()];
    if w["widget"] == "Keyboard" {
        let letters = if string(&w["mode"]).contains("Upper") {
            ["QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"]
        } else if string(&w["mode"]).contains("Num") {
            ["123", "456", "789"]
        } else {
            ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
        };
        rows = letters
            .iter()
            .map(|s| s.chars().map(|c| c.to_string()).collect())
            .collect();
        rows.push(vec!["⌫".into(), "Space".into(), "↵".into()]);
    } else {
        for text in string(&w["button's text"]).split(',') {
            if text == "\n" {
                rows.push(Vec::new());
            } else if !text.is_empty() {
                rows.last_mut().unwrap().push(text.to_owned());
            }
        }
    }
    let mut cells = Vec::new();
    let height = r.h / rows.len() as f32;
    for (row, keys) in rows.into_iter().enumerate() {
        let width = r.w / keys.len().max(1) as f32;
        for (j, key) in keys.into_iter().enumerate() {
            let rect = sized_rect(
                r.left_top() + point(j as f32 * width, row as f32 * height),
                point(width, height),
            );
            cells.push((rect, key));
        }
    }
    cells
}

pub(super) fn tab_cells(r: Rect, w: &Value, scale: f32) -> Vec<(Rect, &str)> {
    if w["tab position"] == "None" {
        return Vec::new();
    }
    let tabs = items(&w["add tabs"]);
    let count = tabs.len().max(1) as f32;
    let h = (28.0 * scale).min(r.h);
    tabs.iter()
        .enumerate()
        .map(|(i, tab)| {
            let vertical = matches!(string(&w["tab position"]), "Left" | "Right");
            let top = if w["tab position"] == "Bottom" {
                r.bottom() - h
            } else {
                r.y
            };
            let rect = if vertical {
                let width = (r.w * 0.3).max(1.0);
                let x = if w["tab position"] == "Right" {
                    r.right() - width
                } else {
                    r.x
                };
                sized_rect(
                    point(x, r.y + r.h * i as f32 / count),
                    point(width, r.h / count),
                )
            } else {
                sized_rect(
                    point(r.x + r.w * i as f32 / count, top),
                    point(r.w / count, h),
                )
            };
            (rect, record_text(tab))
        })
        .collect()
}

fn date(w: &Value, key: &str) -> (i32, i32, i32) {
    let mut parts = string(&w[key])
        .split('-')
        .filter_map(|v| v.parse::<i32>().ok());
    (
        parts.next().unwrap_or(2020).clamp(1, 9999),
        parts.next().unwrap_or(1).clamp(1, 12),
        parts.next().unwrap_or(1).clamp(1, 31),
    )
}

fn first_weekday(y: i32, m: i32) -> i32 {
    let offsets = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let year = if m < 3 { y - 1 } else { y };
    (year + year / 4 - year / 100 + year / 400 + offsets[(m - 1) as usize] + 1) % 7
}

fn month_length(y: i32, m: i32) -> i32 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn calendar(p: &Painter, r: Rect, w: &Value, scale: f32) {
    let (y, m, _) = date(w, "shown date");
    let today = date(w, "current date");
    let rh = r.h / 8.0;
    let cw = r.w / 7.0;
    let s = scale.min(rh / 19.0).min(cw / 24.0);
    let month = items(&w["month names"])
        .get((m - 1) as usize)
        .and_then(Value::as_str)
        .unwrap_or("");
    let header = point(r.center().x, r.y + rh * 0.5);
    txt(
        p,
        header,
        TextAnchor::Center,
        &format!("{month} {y}"),
        s,
        WHITE,
    );
    txt(
        p,
        point(r.x + cw / 2.0, header.y),
        TextAnchor::Center,
        "‹",
        s,
        WHITE,
    );
    txt(
        p,
        point(r.right() - cw / 2.0, header.y),
        TextAnchor::Center,
        "›",
        s,
        WHITE,
    );
    for (i, n) in items(&w["day names"]).iter().take(7).enumerate() {
        txt(
            p,
            point(r.x + (i as f32 + 0.5) * cw, r.y + rh * 1.5),
            TextAnchor::Center,
            string(n),
            s,
            LIGHT_GRAY,
        );
    }
    let offset = first_weekday(y, m);
    for day in 1..=month_length(y, m) {
        let index = day + offset - 1;
        let center = point(
            r.x + ((index % 7) as f32 + 0.5) * cw,
            r.y + ((index / 7 + 2) as f32 + 0.5) * rh,
        );
        if today == (y, m, day) {
            p.rect_filled(centered_rect(center, point(cw, rh)), 2.0, ACCENT);
        }
        txt(p, center, TextAnchor::Center, &day.to_string(), s, WHITE);
    }
}

pub(super) fn calendar_click(r: Rect, w: &mut Value, p: Point) {
    let (mut y, mut m, _) = date(w, "shown date");
    let col = (((p.x - r.x) / r.w * 7.0) as i32).clamp(0, 6);
    let row = (((p.y - r.y) / r.h * 8.0) as i32).clamp(0, 7);
    if row == 0 && (col == 0 || col == 6) {
        m += if col == 0 { -1 } else { 1 };
        if m == 0 {
            y = (y - 1).max(1);
            m = 12;
        } else if m == 13 {
            y = (y + 1).min(9999);
            m = 1;
        }
        w["shown date"] = format!("{y:04}-{m:02}-01").into();
    } else if row >= 2 {
        let day = (row - 2) * 7 + col - first_weekday(y, m) + 1;
        if day >= 1 && day <= month_length(y, m) {
            w["current date"] = format!("{y:04}-{m:02}-{day:02}").into();
        }
    }
}
