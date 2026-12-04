//! New task row: title field, points field and "+" button.

use egui::{CornerRadius, CursorIcon, Key, Margin, Rect, Sense, TextEdit, Ui, vec2};

use crate::app::parse_new_task;
use crate::{icons, theme};

const H: f32 = 44.0;
const POINTS_W: f32 = 64.0;

/// Returns the task to add, if the user validated a correct one.
pub fn show(
    ui: &mut Ui,
    title: &mut String,
    points: &mut String,
    focus_title: &mut bool,
) -> Option<(String, i64)> {
    let mut submit = false;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), H), Sense::hover());
    let title_w = rect.width() - POINTS_W - H - 16.0;
    let title_rect = Rect::from_min_size(rect.min, vec2(title_w, H));
    let points_rect =
        Rect::from_min_size(title_rect.right_top() + vec2(8.0, 0.0), vec2(POINTS_W, H));
    let btn_rect = Rect::from_min_size(points_rect.right_top() + vec2(8.0, 0.0), vec2(H, H));

    let t = ui.put(
        title_rect,
        TextEdit::singleline(title)
            .hint_text("Nouvelle tâche…")
            .font(theme::text(14.0))
            .margin(Margin::symmetric(12, 0)),
    );
    if std::mem::take(focus_title) {
        t.request_focus();
    }
    let pts = ui.put(
        points_rect,
        TextEdit::singleline(points)
            .hint_text("pts")
            .font(theme::mono(14.0))
            .margin(Margin::symmetric(10, 0))
            .align(egui::Align2::CENTER_CENTER),
    );
    let enter = ui.input(|i| i.key_pressed(Key::Enter));
    if (t.lost_focus() || pts.lost_focus()) && enter {
        submit = true;
    }

    let valid = parse_new_task(title, points);
    let sense = if valid.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let btn = ui.interact(btn_rect, ui.scope_id().with("add"), sense);
    btn.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, valid.is_some(), "Ajouter la tâche")
    });
    let (bg, fg) = if valid.is_some() {
        (theme::ACCENT, egui::Color32::WHITE)
    } else {
        (theme::HOVER, theme::TODO_RING)
    };
    ui.painter()
        .rect_filled(btn_rect, CornerRadius::same(theme::R_INPUT), bg);
    icons::plus(ui.painter(), btn_rect.center(), 7.0, fg);
    if valid.is_some() {
        let btn = btn.on_hover_cursor(CursorIcon::PointingHand);
        submit |= btn.clicked();
    }

    let out = if submit { valid } else { None };
    if out.is_some() {
        title.clear();
        points.clear();
        *focus_title = true;
    }
    out
}
