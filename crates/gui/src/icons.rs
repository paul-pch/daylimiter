//! Stroke icons drawn with the egui painter (no emoji, no image files).

use std::f32::consts::{FRAC_PI_2, PI};

use daypoints_core::Status;
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

use crate::theme;

fn arc(center: Pos2, r: f32, from: f32, to: f32, n: usize) -> Vec<Pos2> {
    (0..=n)
        .map(|i| {
            let a = from + (to - from) * i as f32 / n as f32;
            center + vec2(a.cos(), a.sin()) * r
        })
        .collect()
}

/// Status icon centered on `c`: empty ring, half-filled orange ring, green check disc.
pub fn status(p: &Painter, c: Pos2, status: Status, opacity: f32) {
    match status {
        Status::Todo => {
            p.circle_stroke(
                c,
                8.0,
                Stroke::new(2.0, theme::TODO_RING.gamma_multiply(opacity)),
            );
        }
        Status::Doing => {
            let col = theme::DOING.gamma_multiply(opacity);
            p.circle_stroke(c, 8.0, Stroke::new(2.0, col));
            // Right half disc.
            p.add(Shape::convex_polygon(
                arc(c, 8.0, -FRAC_PI_2, FRAC_PI_2, 24),
                col,
                Stroke::NONE,
            ));
        }
        Status::Done => {
            p.circle_filled(c, 9.0, theme::DONE.gamma_multiply(opacity));
            check(p, c, theme::BG);
        }
    }
}

fn check(p: &Painter, c: Pos2, color: Color32) {
    let pts = vec![
        c + vec2(-4.0, 0.5),
        c + vec2(-1.4, 3.0),
        c + vec2(4.0, -2.5),
    ];
    p.add(Shape::line(pts, Stroke::new(2.2, color)));
}

/// `‹` or `›` chevron.
pub fn chevron(p: &Painter, c: Pos2, left: bool, color: Color32) {
    let dx = if left { 2.5 } else { -2.5 };
    let pts = vec![c + vec2(-dx, -5.0), c + vec2(dx, 0.0), c + vec2(-dx, 5.0)];
    p.add(Shape::line(pts, Stroke::new(1.6, color)));
}

pub fn cross(p: &Painter, c: Pos2, half: f32, color: Color32) {
    let s = Stroke::new(1.6, color);
    p.line_segment([c + vec2(-half, -half), c + vec2(half, half)], s);
    p.line_segment([c + vec2(-half, half), c + vec2(half, -half)], s);
}

pub fn plus(p: &Painter, c: Pos2, half: f32, color: Color32) {
    let s = Stroke::new(2.2, color);
    p.line_segment([c + vec2(-half, 0.0), c + vec2(half, 0.0)], s);
    p.line_segment([c + vec2(0.0, -half), c + vec2(0.0, half)], s);
}

/// Small padlock, 12 px tall, centered on `c`.
pub fn lock(p: &Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.2, color);
    let body = Rect::from_center_size(c + vec2(0.0, 2.0), vec2(8.0, 6.0));
    p.rect_stroke(body, 1.5, s, egui::StrokeKind::Middle);
    let mut shackle = vec![pos2(body.left() + 1.8, body.top())];
    shackle.extend(arc(pos2(c.x, body.top() - 1.5), 2.2, PI, 2.0 * PI, 10));
    shackle.push(pos2(body.right() - 1.8, body.top()));
    p.add(Shape::line(shackle, s));
}

/// Dashed outline of a rectangle (square corners).
pub fn dashed_rect(p: &Painter, r: Rect, stroke: Stroke) {
    let pts = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    p.extend(Shape::dashed_line(&pts, stroke, 3.0, 2.0));
}
