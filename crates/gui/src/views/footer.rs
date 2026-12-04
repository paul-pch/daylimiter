//! Status line: green dot + reload age, or red dot + error.

use egui::{Sense, Ui, pos2, vec2};

use crate::theme;

pub fn show(ui: &mut Ui, text: &str, error: bool) {
    let color = if error { theme::TEXT } else { theme::TEXT_DIM };
    let width = ui.available_width();
    let galley = ui
        .painter()
        .layout(text.to_string(), theme::text(11.0), color, width - 12.0);
    let h = galley.size().y.max(14.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    let p = ui.painter();
    let dot = if error { theme::ERROR } else { theme::DONE };
    p.circle_filled(pos2(rect.left() + 3.0, rect.top() + 7.0), 3.0, dot);
    p.galley(pos2(rect.left() + 12.0, rect.top()), galley, color);
}
