//! Score card: big score, planned points, 0-120 bar and verdict line.

use egui::{Align2, CornerRadius, Margin, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};

use crate::{color::score_color, fmt, theme, views::card};

/// Full bar width = 120 points.
const SCALE: f32 = 120.0;

pub fn show(ui: &mut Ui, score: u64, planned: u64, done: usize, total: usize) {
    card(Margin {
        left: 18,
        right: 18,
        top: 18,
        bottom: 16,
    })
    .show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        let color = score_color(score);

        // Score row.
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        let p = ui.painter();
        let big = p.layout_no_wrap(score.to_string(), theme::mono_bold(44.0), color);
        let big_w = big.size().x;
        let baseline = row.bottom();
        p.galley(pos2(row.left(), baseline - big.size().y + 4.0), big, color);
        p.text(
            pos2(row.left() + big_w + 6.0, baseline - 4.0),
            Align2::LEFT_BOTTOM,
            "/ 100",
            theme::mono(18.0),
            theme::TEXT_DIM,
        );
        p.text(
            pos2(row.right(), row.top() + 6.0),
            Align2::RIGHT_TOP,
            "prévu",
            theme::text(12.0),
            theme::TEXT_DIM,
        );
        p.text(
            pos2(row.right(), baseline - 4.0),
            Align2::RIGHT_BOTTOM,
            planned.to_string(),
            theme::mono(15.0),
            theme::TEXT_SOFT,
        );

        // Bar.
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
        let p = ui.painter();
        let track = Rect::from_min_size(bar.min + vec2(0.0, 6.0), vec2(bar.width(), 12.0));
        p.rect_filled(track, CornerRadius::same(6), theme::TRACK);
        let frac = |v: u64| (v.min(SCALE as u64) as f32) / SCALE;
        if score > 0 {
            let fill =
                Rect::from_min_size(track.min, vec2(track.width() * frac(score), track.height()));
            p.rect_filled(fill, CornerRadius::same(6), color);
        }
        let x100 = bar.left() + bar.width() * (100.0 / SCALE);
        p.rect_filled(
            Rect::from_min_size(pos2(x100 - 1.0, bar.top() + 2.0), vec2(2.0, 20.0)),
            CornerRadius::same(1),
            theme::TEXT.gamma_multiply(0.55),
        );
        let xp = bar.left() + bar.width() * frac(planned);
        let tip = bar.top() + 20.0;
        p.add(Shape::convex_polygon(
            vec![
                pos2(xp, tip),
                pos2(xp + 5.0, tip + 6.0),
                pos2(xp - 5.0, tip + 6.0),
            ],
            theme::TEXT_DIM,
            Stroke::NONE,
        ));

        // Verdict line.
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
        let p = ui.painter();
        p.text(
            line.left_center(),
            Align2::LEFT_CENTER,
            fmt::verdict(score),
            theme::text(12.0),
            theme::TEXT_DIM,
        );
        let counts = p.layout_no_wrap(
            format!("{done}/{total}"),
            theme::mono(12.0),
            theme::TEXT_DIM,
        );
        let suffix = p.layout_no_wrap(" tâches".into(), theme::text(12.0), theme::TEXT_DIM);
        let x = line.right() - suffix.size().x;
        p.galley(
            pos2(x, line.center().y - suffix.size().y / 2.0),
            suffix,
            theme::TEXT_DIM,
        );
        p.galley(
            pos2(x - counts.size().x, line.center().y - counts.size().y / 2.0),
            counts,
            theme::TEXT_DIM,
        );
    });
}
