//! Tiny dependency-free vector icon set for the compact Algodoo-style HUD.
//!
//! egui's bundled font does not include emoji/icon glyphs, so every icon is
//! drawn from a few strokes / primitives inside a 24×24 design grid.

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

/// HUD palette (dark slate Algodoo-like chrome).
pub const PANEL_BG: Color32 = Color32::from_rgb(43, 47, 58);
pub const PANEL_BG_SOFT: Color32 = Color32::from_rgb(52, 57, 70);
pub const PANEL_STROKE: Color32 = Color32::from_rgb(74, 81, 97);
pub const ICON: Color32 = Color32::from_rgb(226, 230, 238);
pub const ICON_DIM: Color32 = Color32::from_rgb(170, 176, 190);
pub const ACCENT: Color32 = Color32::from_rgb(126, 214, 96);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(74, 150, 56);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Cursor,
    Move,
    Rotate,
    Scale,
    Box,
    Sphere,
    Cylinder,
    Polygon,
    Gear,
    Brush,
    Plane,
    Rope,
    Chain,
    Spring,
    Hinge,
    Thruster,
    Laser,
    Mirror,
    Lens,
    Fluid,
    Attractor,
    ZoomIn,
    ZoomOut,
    Frame,
    Play,
    Pause,
    Step,
    Reset,
    Grid,
    Shake,
    Graph,
    Cube,
    Palette,
    Templates,
    Help,
    Save,
    Folder,
}

/// Draw `icon` centred in `rect` using `fg`.
pub fn paint(p: &Painter, rect: Rect, icon: Icon, fg: Color32) {
    let s = rect.width().min(rect.height()) / 24.0;
    let c = rect.center();
    let w = Stroke::new((1.7 * s).max(1.2), fg);
    let w_thin = Stroke::new((1.2 * s).max(0.9), fg);
    let fill = fg;

    // Map a 24×24 design point to screen.
    let m = |x: f32, y: f32| -> Pos2 { Pos2::new(c.x + (x - 12.0) * s, c.y + (y - 12.0) * s) };
    let cr = |r: f32| CornerRadius::same(r.round().clamp(0.0, 255.0) as u8);

    let line = |a: (f32, f32), b: (f32, f32), st: Stroke| {
        p.line_segment([m(a.0, a.1), m(b.0, b.1)], st);
    };
    let poly = |pts: &[(f32, f32)], closed: bool, st: Stroke| {
        let mut v: Vec<Pos2> = pts.iter().map(|(x, y)| m(*x, *y)).collect();
        if closed && v.len() >= 2 {
            v.push(v[0]);
        }
        if v.len() >= 2 {
            p.line(v, st);
        }
    };
    let ellipse = |cx: f32, cy: f32, rx: f32, ry: f32, fill: Color32, stroke: Option<Stroke>| {
        let pts: Vec<Pos2> = (0..=28)
            .map(|i| {
                let a = (i as f32 / 28.0) * std::f32::consts::TAU;
                m(cx + rx * a.cos(), cy + ry * a.sin())
            })
            .collect();
        p.add(egui::Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
        if let Some(st) = stroke {
            p.line(pts, st);
        }
    };
    let circle = |cx: f32, cy: f32, r: f32, st: Stroke| {
        p.circle_stroke(m(cx, cy), r * s, st);
    };
    let disc = |cx: f32, cy: f32, r: f32, col: Color32| {
        p.circle_filled(m(cx, cy), r * s, col);
    };
    let rrect = |min: (f32, f32), max: (f32, f32), col: Color32| {
        let r = Rect::from_min_max(m(min.0, min.1), m(max.0, max.1));
        p.rect_filled(r, cr(2.0 * s), col);
    };
    let rrect_stroke = |min: (f32, f32), max: (f32, f32), st: Stroke| {
        let r = Rect::from_min_max(m(min.0, min.1), m(max.0, max.1));
        p.rect_stroke(r, cr(2.0 * s), st, StrokeKind::Middle);
    };

    match icon {
        Icon::Cursor => {
            let pts = [(6.0, 4.0), (6.0, 19.0), (10.0, 15.5), (12.5, 20.5), (15.0, 19.3), (12.4, 14.4), (17.0, 14.4)];
            let v: Vec<Pos2> = pts.iter().map(|(x, y)| m(*x, *y)).collect();
            p.add(egui::Shape::convex_polygon(v, fg, Stroke::NONE));
        }
        Icon::Move => {
            // Four-headed move arrows.
            line((12.0, 3.0), (12.0, 21.0), w);
            line((3.0, 12.0), (21.0, 12.0), w);
            for (a, b, c) in [
                ((12.0, 2.5), (9.5, 5.5), (14.5, 5.5)),
                ((12.0, 21.5), (9.5, 18.5), (14.5, 18.5)),
                ((2.5, 12.0), (5.5, 9.5), (5.5, 14.5)),
                ((21.5, 12.0), (18.5, 9.5), (18.5, 14.5)),
            ] {
                let tri = [m(a.0, a.1), m(b.0, b.1), m(c.0, c.1)];
                p.add(egui::Shape::convex_polygon(tri.to_vec(), fg, Stroke::NONE));
            }
        }
        Icon::Rotate => {
            circle(12.0, 12.0, 7.0, w);
            // Arrow head at top-right.
            let tri = [m(19.5, 6.5), m(15.5, 6.0), m(18.0, 10.0)];
            p.add(egui::Shape::convex_polygon(tri.to_vec(), fg, Stroke::NONE));
            line((19.0, 7.0), (20.5, 4.0), w);
        }
        Icon::Scale => {
            rrect_stroke((7.0, 7.0), (17.0, 17.0), w_thin);
            line((4.0, 4.0), (9.0, 9.0), w);
            line((20.0, 4.0), (15.0, 9.0), w);
            line((4.0, 20.0), (9.0, 15.0), w);
            line((20.0, 20.0), (15.0, 15.0), w);
            for (x, y) in [(4.0, 4.0), (20.0, 4.0), (4.0, 20.0), (20.0, 20.0)] {
                disc(x, y, 1.6, fg);
            }
        }
        Icon::Box => {
            let top = [(12.0, 4.0), (20.0, 8.0), (12.0, 12.0), (4.0, 8.0)];
            let left = [(4.0, 8.0), (12.0, 12.0), (12.0, 21.0), (4.0, 17.0)];
            let right = [(20.0, 8.0), (12.0, 12.0), (12.0, 21.0), (20.0, 17.0)];
            p.add(egui::Shape::convex_polygon(top.iter().map(|(x, y)| m(*x, *y)).collect(), fg.gamma_multiply(1.15), Stroke::NONE));
            p.add(egui::Shape::convex_polygon(left.iter().map(|(x, y)| m(*x, *y)).collect(), fg.gamma_multiply(0.7), Stroke::NONE));
            p.add(egui::Shape::convex_polygon(right.iter().map(|(x, y)| m(*x, *y)).collect(), fg.gamma_multiply(0.9), Stroke::NONE));
            poly(&[(12.0, 4.0), (20.0, 8.0), (20.0, 17.0), (12.0, 21.0), (4.0, 17.0), (4.0, 8.0), (12.0, 4.0), (12.0, 12.0), (20.0, 8.0)], false, w_thin);
            line((12.0, 12.0), (4.0, 8.0), w_thin);
            line((12.0, 12.0), (12.0, 21.0), w_thin);
        }
        Icon::Sphere => {
            circle(12.0, 12.0, 8.0, w);
            // Shading arc.
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = -1.1 + (i as f32 / 16.0) * 2.2;
                    m(12.0 + 8.0 * a.cos(), 12.0 + 8.0 * a.sin())
                })
                .collect();
            p.line(pts, w_thin);
        }
        Icon::Cylinder => {
            p.rect_filled(
                Rect::from_min_max(m(6.0, 7.0), m(18.0, 18.0)),
                CornerRadius::ZERO,
                fg.gamma_multiply(0.85),
            );
            ellipse(12.0, 18.0, 6.0, 2.25, fg.gamma_multiply(0.7), None);
            ellipse(12.0, 7.0, 6.0, 2.25, fg.gamma_multiply(1.1), Some(w_thin));
            line((6.0, 7.0), (6.0, 18.0), w_thin);
            line((18.0, 7.0), (18.0, 18.0), w_thin);
        }
        Icon::Polygon => {
            // Pen nib drawing a polygon.
            poly(&[(5.0, 19.0), (9.0, 6.0), (19.0, 9.0), (15.0, 14.0), (10.0, 15.0)], true, w);
            disc(9.0, 6.0, 1.5, ACCENT);
        }
        Icon::Gear => {
            let teeth = 8;
            let mut outer = Vec::new();
            for i in 0..teeth * 2 {
                let a = (i as f32 / (teeth * 2) as f32) * std::f32::consts::TAU;
                let r = if i % 2 == 0 { 9.0 } else { 7.2 };
                outer.push((12.0 + r * a.cos(), 12.0 + r * a.sin()));
            }
            poly(&outer, true, w);
            circle(12.0, 12.0, 2.6, w);
        }
        Icon::Brush => {
            // Wavy painted stroke + brush tip.
            let pts: Vec<Pos2> = (0..=14)
                .map(|i| {
                    let t = i as f32 / 14.0;
                    m(4.0 + t * 11.0, 17.0 - t * 9.0 + (t * 9.0).sin() * 1.6)
                })
                .collect();
            p.line(pts, Stroke::new(2.6 * s, ACCENT));
            // Handle.
            line((14.0, 8.0), (20.0, 4.0), Stroke::new(3.0 * s, fg));
            line((13.0, 9.0), (15.5, 6.5), Stroke::new(2.0 * s, ACCENT));
        }
        Icon::Plane => {
            // Ground plane parallelogram + up arrow.
            poly(&[(3.0, 17.0), (12.0, 13.0), (21.0, 17.0), (12.0, 21.0)], true, w);
            line((12.0, 13.0), (12.0, 4.0), w);
            let tri = [m(12.0, 3.0), m(9.8, 6.5), m(14.2, 6.5)];
            p.add(egui::Shape::convex_polygon(tri.to_vec(), ACCENT, Stroke::NONE));
        }
        Icon::Rope => {
            let pts: Vec<Pos2> = (0..=18)
                .map(|i| {
                    let t = i as f32 / 18.0;
                    m(3.0 + t * 18.0, 12.0 + (t * std::f32::consts::TAU * 1.5).sin() * 3.2)
                })
                .collect();
            p.line(pts, Stroke::new(2.4 * s, Color32::from_rgb(230, 170, 70)));
        }
        Icon::Chain => {
            for (cx, cy, rot) in [(9.0_f32, 12.0_f32, -0.5_f32), (15.0, 12.0, 0.5)] {
                let mut pts = Vec::new();
                for i in 0..=20 {
                    let a = (i as f32 / 20.0) * std::f32::consts::TAU;
                    let (x, y) = (3.4_f32 * a.cos(), 2.2_f32 * a.sin());
                    let xr = x * rot.cos() - y * rot.sin();
                    let yr = x * rot.sin() + y * rot.cos();
                    pts.push(m(cx + xr, cy + yr));
                }
                p.line(pts, w);
            }
        }
        Icon::Spring => {
            let mut pts = vec![m(3.0, 12.0)];
            for i in 0..6 {
                let x = 5.0 + i as f32 * 2.4;
                pts.push(m(x, if i % 2 == 0 { 7.5 } else { 16.5 }));
            }
            pts.push(m(21.0, 12.0));
            p.line(pts, Stroke::new(2.0 * s, ACCENT));
        }
        Icon::Hinge => {
            circle(12.0, 12.0, 6.5, w);
            disc(12.0, 12.0, 2.2, ACCENT);
            // Axle line.
            line((12.0, 3.0), (12.0, 8.0), w_thin);
            line((12.0, 16.0), (12.0, 21.0), w_thin);
        }
        Icon::Thruster => {
            // Rocket body + flame.
            rrect((9.0, 4.0), (15.0, 15.0), fg);
            let nose = [m(9.0, 5.0), m(12.0, 2.5), m(15.0, 5.0)];
            p.add(egui::Shape::convex_polygon(nose.to_vec(), fg, Stroke::NONE));
            let flame = [m(10.0, 15.0), m(12.0, 21.0), m(14.0, 15.0)];
            p.add(egui::Shape::convex_polygon(flame.to_vec(), Color32::from_rgb(255, 120, 40), Stroke::NONE));
            disc(12.0, 9.5, 1.6, PANEL_BG);
        }
        Icon::Laser => {
            // Emitter + beam.
            rrect((3.0, 9.0), (8.0, 15.0), fg);
            line((8.0, 12.0), (21.0, 12.0), Stroke::new(2.2 * s, Color32::from_rgb(255, 70, 80)));
            disc(21.0, 12.0, 1.6, Color32::from_rgb(255, 90, 100));
        }
        Icon::Mirror => {
            line((6.0, 20.0), (18.0, 4.0), Stroke::new(3.0 * s, Color32::from_rgb(190, 230, 255)));
            line((4.0, 12.0), (9.0, 12.0), w_thin);
            line((15.0, 12.0), (20.0, 12.0), w_thin);
            // Shine.
            line((9.0, 15.0), (12.0, 11.0), Stroke::new(1.4 * s, Color32::WHITE));
        }
        Icon::Lens => {
            circle(12.0, 12.0, 7.5, Stroke::new(2.0 * s, Color32::from_rgb(170, 215, 255)));
            line((12.0, 4.5), (12.0, 19.5), Stroke::new(1.2 * s, Color32::from_rgb(170, 215, 255)));
            line((4.5, 12.0), (19.5, 12.0), Stroke::new(1.2 * s, Color32::from_rgb(170, 215, 255)));
        }
        Icon::Fluid => {
            for (x, y, r) in [(9.0, 9.0, 3.2), (15.0, 10.5, 2.6), (11.5, 16.0, 2.8)] {
                disc(x, y, r, Color32::from_rgb(90, 170, 255));
            }
        }
        Icon::Attractor => {
            circle(12.0, 12.0, 8.0, w_thin);
            circle(12.0, 12.0, 4.5, w_thin);
            disc(12.0, 12.0, 1.8, ACCENT);
        }
        Icon::ZoomIn => {
            circle(10.5, 10.5, 6.0, w);
            line((15.0, 15.0), (20.5, 20.5), Stroke::new(2.4 * s, fg));
            line((10.5, 8.0), (10.5, 13.0), w_thin);
            line((8.0, 10.5), (13.0, 10.5), w_thin);
        }
        Icon::ZoomOut => {
            circle(10.5, 10.5, 6.0, w);
            line((15.0, 15.0), (20.5, 20.5), Stroke::new(2.4 * s, fg));
            line((8.0, 10.5), (13.0, 10.5), w_thin);
        }
        Icon::Frame => {
            for (cx, cy, dx, dy) in [
                (4.0, 4.0, 1.0, 1.0),
                (20.0, 4.0, -1.0, 1.0),
                (4.0, 20.0, 1.0, -1.0),
                (20.0, 20.0, -1.0, -1.0),
            ] {
                let _ = (dx, dy);
                line((cx, cy + if cy < 12.0 { 4.0 } else { -4.0 }), (cx, cy), w);
                line((cx, cy), (cx + if cx < 12.0 { 4.0 } else { -4.0 }, cy), w);
            }
        }
        Icon::Play => {
            let tri = [m(8.0, 5.0), m(8.0, 19.0), m(19.0, 12.0)];
            p.add(egui::Shape::convex_polygon(tri.to_vec(), fg, Stroke::NONE));
        }
        Icon::Pause => {
            rrect((8.0, 5.0), (11.0, 19.0), fg);
            rrect((13.0, 5.0), (16.0, 19.0), fg);
        }
        Icon::Step => {
            let tri = [m(7.0, 6.0), m(7.0, 18.0), m(15.0, 12.0)];
            p.add(egui::Shape::convex_polygon(tri.to_vec(), fg, Stroke::NONE));
            rrect((16.5, 6.0), (18.5, 18.0), fg);
        }
        Icon::Reset => {
            // Circular arrow.
            let pts: Vec<Pos2> = (0..=22)
                .map(|i| {
                    let a = -0.4 + (i as f32 / 22.0) * 5.2;
                    m(12.0 + 7.5 * a.cos(), 12.0 + 7.5 * a.sin())
                })
                .collect();
            p.line(pts, w);
            let head = [m(18.5, 5.0), m(15.0, 5.5), m(17.5, 8.5)];
            p.add(egui::Shape::convex_polygon(head.to_vec(), fg, Stroke::NONE));
        }
        Icon::Grid => {
            rrect_stroke((4.0, 4.0), (20.0, 20.0), w_thin);
            line((12.0, 4.0), (12.0, 20.0), w_thin);
            line((4.0, 12.0), (20.0, 12.0), w_thin);
        }
        Icon::Shake => {
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    m(4.0 + t * 16.0, 12.0 + (t * std::f32::consts::TAU * 2.0).sin() * 3.5)
                })
                .collect();
            p.line(pts, w);
        }
        Icon::Graph => {
            line((4.0, 20.0), (20.0, 20.0), w_thin);
            line((4.0, 20.0), (4.0, 4.0), w_thin);
            let pts = [(5.0, 16.0), (9.0, 12.0), (12.0, 14.0), (15.0, 7.0), (19.0, 9.0)];
            poly(&pts, false, Stroke::new(2.0 * s, ACCENT));
            for (x, y) in pts {
                disc(x, y, 1.3, ACCENT);
            }
        }
        Icon::Cube => {
            let top = [(12.0, 4.0), (19.0, 7.5), (12.0, 11.0), (5.0, 7.5)];
            let front = [(5.0, 7.5), (12.0, 11.0), (12.0, 20.0), (5.0, 16.5)];
            let side = [(19.0, 7.5), (12.0, 11.0), (12.0, 20.0), (19.0, 16.5)];
            p.add(egui::Shape::convex_polygon(top.iter().map(|(x, y)| m(*x, *y)).collect(), fg.gamma_multiply(1.15), Stroke::NONE));
            p.add(egui::Shape::convex_polygon(front.iter().map(|(x, y)| m(*x, *y)).collect(), fg.gamma_multiply(0.75), Stroke::NONE));
            p.add(egui::Shape::convex_polygon(side.iter().map(|(x, y)| m(*x, *y)).collect(), fg.gamma_multiply(0.92), Stroke::NONE));
        }
        Icon::Palette => {
            disc(12.0, 12.0, 8.0, fg);
            for (x, y, c) in [
                (9.0, 9.5, Color32::from_rgb(240, 90, 90)),
                (14.5, 9.0, Color32::from_rgb(250, 210, 70)),
                (15.0, 14.5, Color32::from_rgb(90, 200, 120)),
                (9.5, 15.0, Color32::from_rgb(90, 150, 245)),
            ] {
                disc(x, y, 1.7, c);
            }
        }
        Icon::Templates => {
            for (x, y) in [(5.0, 5.0), (13.0, 5.0), (5.0, 13.0), (13.0, 13.0)] {
                rrect((x, y), (x + 6.0, y + 6.0), fg);
            }
        }
        Icon::Help => {
            circle(12.0, 12.0, 9.0, w);
            // Question mark drawn with strokes.
            let q = [(9.5, 9.0), (10.2, 7.4), (12.4, 7.2), (13.8, 8.4), (13.4, 10.2), (12.0, 11.2), (12.0, 13.0)];
            poly(&q, false, w);
            disc(12.0, 16.5, 1.3, fg);
        }
        Icon::Save => {
            rrect((5.0, 4.0), (19.0, 20.0), fg);
            rrect((8.0, 4.0), (16.0, 10.0), PANEL_BG);
            rrect((8.0, 13.0), (16.0, 18.0), PANEL_BG);
        }
        Icon::Folder => {
            let body = vec![m(3.0, 8.0), m(9.0, 8.0), m(11.0, 10.0), m(21.0, 10.0), m(21.0, 19.0), m(3.0, 19.0)];
            p.add(egui::Shape::convex_polygon(body, fg, Stroke::NONE));
            rrect((3.0, 6.0), (10.0, 9.0), fg);
        }
    }
}

/// A compact square icon button with hover / selected chrome and a tooltip.
pub fn icon_button(ui: &mut Ui, icon: Icon, selected: bool, tooltip: &str) -> Response {
    let size = Vec2::splat(30.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter_at(rect);

    if selected {
        let rr = CornerRadius::same(8);
        painter.rect_filled(rect.expand(1.0), rr, Color32::from_rgba_premultiplied(96, 170, 80, 46));
        painter.rect_stroke(rect.expand(1.0), rr, Stroke::new(1.6, ACCENT), StrokeKind::Middle);
    } else if resp.hovered() || resp.is_pointer_button_down_on() {
        painter.rect_filled(rect, CornerRadius::same(7), Color32::from_rgba_premultiplied(255, 255, 255, 22));
    }

    let icon_rect = rect.shrink(5.0);
    let color = if selected { Color32::WHITE } else { ICON };
    paint(&painter, icon_rect, icon, color);

    resp.on_hover_text(tooltip)
}

/// A small monochrome transport button (used in the bottom pill).
pub fn transport_button(ui: &mut Ui, icon: Icon, tooltip: &str, accent: bool) -> Response {
    let size = Vec2::new(40.0, 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter_at(rect);
    if resp.hovered() || resp.is_pointer_button_down_on() {
        painter.rect_filled(rect, CornerRadius::same(7), Color32::from_rgba_premultiplied(255, 255, 255, 24));
    }
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(22.0));
    paint(&painter, icon_rect, icon, if accent { ACCENT } else { ICON });
    resp.on_hover_text(tooltip)
}
