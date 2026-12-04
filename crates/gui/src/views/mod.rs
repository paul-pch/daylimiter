//! Pieces of the window, top to bottom.

pub mod add_row;
pub mod footer;
pub mod header;
pub mod history;
pub mod score_card;
pub mod task_list;

use egui::{CornerRadius, Frame, Margin, Stroke};

use crate::theme;

/// Rounded surface card used by the score and history blocks.
pub fn card(margin: Margin) -> Frame {
    Frame::new()
        .fill(theme::SURFACE)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(CornerRadius::same(theme::R_CARD))
        .inner_margin(margin)
}
