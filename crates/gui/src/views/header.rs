//! Day header: previous / next buttons around the long date.

use chrono::NaiveDate;
use egui::{Align2, CornerRadius, Rect, Sense, Stroke, Ui, vec2};

use crate::{fmt, icons, theme};

pub struct HeaderOut {
    pub prev: bool,
    pub next: bool,
}

pub fn show(
    ui: &mut Ui,
    date: NaiveDate,
    read_only: bool,
    can_prev: bool,
    can_next: bool,
) -> HeaderOut {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
    let left = Rect::from_min_size(rect.min, vec2(36.0, 36.0));
    let right = Rect::from_min_size(rect.right_top() - vec2(36.0, 0.0), vec2(36.0, 36.0));
    let prev = nav_button(ui, left, true, can_prev, "Jour précédent");
    let next = nav_button(ui, right, false, can_next, "Jour suivant");

    let p = ui.painter();
    let c = rect.center();
    p.text(
        c - vec2(0.0, 8.0),
        Align2::CENTER_CENTER,
        fmt::long_date_fr(date),
        theme::text_semibold(15.0),
        theme::TEXT,
    );
    let sub_y = c.y + 10.0;
    if read_only {
        let galley = p.layout_no_wrap("Lecture seule".into(), theme::text(12.0), theme::TEXT_DIM);
        let total = 12.0 + 4.0 + galley.size().x;
        let x0 = c.x - total / 2.0;
        icons::lock(p, egui::pos2(x0 + 6.0, sub_y), theme::TEXT_DIM);
        p.galley(
            egui::pos2(x0 + 16.0, sub_y - galley.size().y / 2.0),
            galley,
            theme::TEXT_DIM,
        );
    } else {
        p.text(
            egui::pos2(c.x, sub_y),
            Align2::CENTER_CENTER,
            "Aujourd'hui",
            theme::text(12.0),
            theme::TEXT_DIM,
        );
    }
    HeaderOut { prev, next }
}

fn nav_button(ui: &mut Ui, rect: Rect, left: bool, enabled: bool, label: &str) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(rect, ui.scope_id().with(label), sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let p = ui.painter();
    let radius = CornerRadius::same(theme::R_ROW);
    if enabled {
        let fill = if resp.hovered() {
            theme::HOVER
        } else {
            theme::SURFACE
        };
        p.rect(
            rect,
            radius,
            fill,
            Stroke::new(1.0, theme::BORDER_INPUT),
            egui::StrokeKind::Inside,
        );
        icons::chevron(p, rect.center(), left, theme::TEXT_DIM);
    } else {
        p.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, theme::HOVER),
            egui::StrokeKind::Inside,
        );
        icons::chevron(p, rect.center(), left, theme::DISABLED);
    }
    let resp = resp.on_hover_cursor(if enabled {
        egui::CursorIcon::PointingHand
    } else {
        egui::CursorIcon::Default
    });
    enabled && resp.clicked()
}
