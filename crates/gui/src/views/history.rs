//! "14 derniers jours" card: one bar per stored day, line at 100.

use chrono::NaiveDate;
use daypoints_core::{Data, Trend, score};
use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, CornerRadius, Margin, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::color::score_color;
use crate::{fmt, icons, theme, views::card};

const CHART_H: f32 = 124.0;
const LABEL_H: f32 = 18.0;
/// Bar height in px per point (100 points = 75 px), capped at 140 points.
const PX_PER_POINT: f32 = 0.75;
const GAP: f32 = 8.0;

pub fn show(ui: &mut Ui, data: &Data, selected: NaiveDate, today: NaiveDate, trend: Trend) {
    card(Margin {
        left: 18,
        right: 18,
        top: 16,
        bottom: 16,
    })
    .show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
        let p = ui.painter();
        p.text(
            head.left_center(),
            Align2::LEFT_CENTER,
            "14 derniers jours",
            theme::text_semibold(13.0),
            theme::TEXT,
        );
        let mut job = LayoutJob::default();
        let dim = |f| TextFormat {
            font_id: theme::text(12.0),
            color: theme::TEXT_DIM,
            ..f
        };
        let num = |f| TextFormat {
            font_id: theme::mono(12.0),
            color: theme::TEXT,
            ..f
        };
        job.append("écart moyen ", 0.0, dim(TextFormat::default()));
        job.append(
            &format!("±{}", trend.mean_gap),
            0.0,
            num(TextFormat::default()),
        );
        job.append(" · ", 0.0, dim(TextFormat::default()));
        job.append(
            &format!("{}/{}", trend.on_target, trend.total),
            0.0,
            num(TextFormat::default()),
        );
        job.append(" jours à ±5", 0.0, dim(TextFormat::default()));
        let g = p.layout_job(job);
        p.galley(
            pos2(
                head.right() - g.size().x,
                head.center().y - g.size().y / 2.0,
            ),
            g,
            theme::TEXT,
        );

        let (chart, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), CHART_H), Sense::hover());
        let p = ui.painter();
        let base = chart.bottom() - LABEL_H;
        let y100 = base - 100.0 * PX_PER_POINT;
        p.line_segment(
            [pos2(chart.left(), y100), pos2(chart.right(), y100)],
            Stroke::new(1.0, theme::TEXT.gamma_multiply(0.35)),
        );
        p.text(
            pos2(chart.right(), y100 - 2.0),
            Align2::RIGHT_BOTTOM,
            "100",
            theme::mono(10.0),
            theme::TEXT_DIM,
        );

        let n = data.days.len().max(1) as f32;
        let bar_w = (chart.width() - GAP * (n - 1.0)) / n;
        for (i, (date, day)) in data.days.iter().enumerate() {
            let s = score(day);
            let x = chart.left() + i as f32 * (bar_w + GAP);
            let h = ((s.min(140)) as f32 * PX_PER_POINT).max(2.0);
            let bar = Rect::from_min_max(pos2(x, base - h), pos2(x + bar_w, base));
            let color = score_color(s);
            let is_sel = *date == selected;
            if *date == today {
                icons::dashed_rect(p, bar.shrink(0.75), Stroke::new(1.5, color));
            } else {
                let op = if is_sel { 1.0 } else { 0.55 };
                p.rect_filled(
                    bar,
                    CornerRadius {
                        nw: 4,
                        ne: 4,
                        sw: 2,
                        se: 2,
                    },
                    color.gamma_multiply(op),
                );
            }
            let label_color = if is_sel { theme::TEXT } else { theme::TEXT_DIM };
            p.text(
                pos2(bar.center().x, base + 4.0),
                Align2::CENTER_TOP,
                fmt::weekday_initial(*date),
                theme::text(10.0),
                label_color,
            );
        }
    });
}
