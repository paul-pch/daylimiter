//! Task rows: status toggle, title, points pill, delete on hover, inline edit.

use daypoints_core::{Status, Task};
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align2, CornerRadius, CursorIcon, Key, Margin, Rect, Sense, Stroke, StrokeKind, TextEdit, Ui,
    pos2, vec2,
};

use crate::app::{Action, Edit, EditField};
use crate::{icons, theme};

const ROW_H: f32 = 44.0;
const PAST_ROW_H: f32 = 42.0;
const BTN: f32 = 28.0;
const PAD: f32 = 8.0;
const GAP: f32 = 12.0;

/// Editable rows of today.
pub fn show_today(ui: &mut Ui, tasks: &[Task], edit: &mut Option<Edit>, actions: &mut Vec<Action>) {
    for task in tasks {
        today_row(ui, task, edit, actions);
    }
}

fn pill_width(ui: &Ui, points: &str) -> f32 {
    let g = ui
        .painter()
        .layout_no_wrap(points.to_string(), theme::mono(13.0), theme::TEXT);
    (g.size().x + 16.0).max(38.0)
}

fn title_job(title: &str, max_width: f32, color: egui::Color32, strike: bool) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(
        title,
        0.0,
        TextFormat {
            font_id: theme::text(14.0),
            color,
            strikethrough: if strike {
                Stroke::new(1.0, color)
            } else {
                Stroke::NONE
            },
            ..Default::default()
        },
    );
    job.wrap = TextWrapping {
        max_width,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    job
}

fn pill(ui: &Ui, rect: Rect, points: &str, color: egui::Color32) {
    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same(theme::R_PILL),
        theme::HOVER,
        Stroke::new(1.0, theme::PILL_BORDER),
        StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        points,
        theme::mono(13.0),
        color,
    );
}

fn edit_field(
    ui: &mut Ui,
    rect: Rect,
    e: &mut Edit,
    mono: bool,
    actions: &mut Vec<Action>,
) -> bool {
    let font = if mono {
        theme::mono(13.0)
    } else {
        theme::text(14.0)
    };
    let resp = ui.put(
        rect,
        TextEdit::singleline(&mut e.buffer)
            .font(font)
            .margin(Margin::symmetric(6, 2)),
    );
    if !e.focused {
        resp.request_focus();
        e.focused = true;
    }
    let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    if resp.lost_focus() {
        if enter && !escape {
            actions.push(match e.field {
                EditField::Title => Action::Rename(e.id.clone(), e.buffer.clone()),
                EditField::Points => {
                    Action::SetPoints(e.id.clone(), e.buffer.trim().parse().unwrap_or(0))
                }
            });
        }
        return true; // edit finished (validated, cancelled or clicked away)
    }
    false
}

fn today_row(ui: &mut Ui, task: &Task, edit: &mut Option<Edit>, actions: &mut Vec<Action>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let hovered = ui.rect_contains_pointer(rect);
    if hovered {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(theme::R_ROW), theme::HOVER);
    }
    let done = task.status == Status::Done;
    let text_color = if done { theme::TEXT_DIM } else { theme::TEXT };
    let id = ui.scope_id().with(&task.id);
    let cy = rect.center().y;

    // Status toggle.
    let status_rect =
        Rect::from_center_size(pos2(rect.left() + PAD + BTN / 2.0, cy), vec2(BTN, BTN));
    let st = ui
        .interact(status_rect, id.with("status"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    st.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Changer le statut"));
    if st.clicked() {
        actions.push(Action::Cycle(task.id.clone()));
    }
    icons::status(ui.painter(), status_rect.center(), task.status, 1.0);

    // Delete (slot always reserved so the layout does not jump on hover).
    let del_rect = Rect::from_center_size(pos2(rect.right() - PAD - BTN / 2.0, cy), vec2(BTN, BTN));
    if hovered {
        let del = ui
            .interact(del_rect, id.with("delete"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        del.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, "Supprimer la tâche")
        });
        if del.hovered() {
            ui.painter().rect_filled(
                del_rect,
                CornerRadius::same(theme::R_PILL),
                theme::PILL_BORDER,
            );
        }
        icons::cross(
            ui.painter(),
            del_rect.center(),
            4.5,
            if del.hovered() {
                theme::TEXT
            } else {
                theme::TEXT_DIM
            },
        );
        if del.clicked() {
            actions.push(Action::Delete(task.id.clone()));
        }
    }

    // Points pill.
    let pts = task.points.to_string();
    let editing_points = matches!(edit, Some(e) if e.id == task.id && e.field == EditField::Points);
    let pw = if editing_points {
        64.0
    } else {
        pill_width(ui, &pts)
    };
    let pill_rect =
        Rect::from_min_size(pos2(del_rect.left() - 4.0 - pw, cy - 13.0), vec2(pw, 26.0));

    // Title.
    let title_rect = Rect::from_min_max(
        pos2(status_rect.right() + GAP, rect.top() + 6.0),
        pos2(pill_rect.left() - GAP, rect.bottom() - 6.0),
    );

    let mut finished = false;
    match edit {
        Some(e) if e.id == task.id && e.field == EditField::Title => {
            finished = edit_field(ui, title_rect, e, false, actions);
        }
        _ => {
            let galley = ui.painter().layout_job(title_job(
                &task.title,
                title_rect.width(),
                text_color,
                done,
            ));
            ui.painter().galley(
                pos2(title_rect.left(), cy - galley.size().y / 2.0),
                galley,
                text_color,
            );
            if ui
                .interact(title_rect, id.with("title"), Sense::click())
                .double_clicked()
            {
                *edit = Some(Edit::new(&task.id, EditField::Title, &task.title));
            }
        }
    }
    match edit {
        Some(e) if e.id == task.id && e.field == EditField::Points => {
            finished = edit_field(ui, pill_rect, e, true, actions);
        }
        _ => {
            pill(ui, pill_rect, &pts, text_color);
            if ui
                .interact(pill_rect, id.with("points"), Sense::click())
                .double_clicked()
            {
                *edit = Some(Edit::new(&task.id, EditField::Points, &pts));
            }
        }
    }
    if finished {
        *edit = None;
    }
}

/// Read-only rows of a past day; unfinished tasks get the "reportée" tag.
pub fn show_past(ui: &mut Ui, tasks: &[Task]) {
    for task in tasks {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), PAST_ROW_H), Sense::hover());
        let p = ui.painter();
        let cy = rect.center().y;
        let done = task.status == Status::Done;
        let icon_status = if done { Status::Done } else { Status::Todo };
        icons::status(
            p,
            pos2(rect.left() + PAD + BTN / 2.0, cy),
            icon_status,
            if done { 0.7 } else { 1.0 },
        );

        let pts = task.points.to_string();
        let pw = pill_width(ui, &pts);
        let pill_rect =
            Rect::from_min_size(pos2(rect.right() - PAD - pw, cy - 13.0), vec2(pw, 26.0));
        pill(ui, pill_rect, &pts, theme::TEXT_DIM);

        let mut right = pill_rect.left() - GAP;
        let p = ui.painter();
        if !done {
            let tag = p.layout_no_wrap("reportée".into(), theme::text(11.0), theme::TEXT_DIM);
            let tag_rect = Rect::from_min_size(
                pos2(right - tag.size().x - 12.0, cy - tag.size().y / 2.0 - 2.0),
                vec2(tag.size().x + 12.0, tag.size().y + 4.0),
            );
            icons::dashed_rect(p, tag_rect, Stroke::new(1.0, theme::DISABLED));
            p.galley(tag_rect.min + vec2(6.0, 2.0), tag, theme::TEXT_DIM);
            right = tag_rect.left() - GAP;
        }
        let left = rect.left() + PAD + BTN + GAP;
        let color = if done {
            theme::TEXT_DIM
        } else {
            theme::TEXT_SOFT
        };
        let galley = p.layout_job(title_job(
            &task.title,
            (right - left).max(10.0),
            color,
            false,
        ));
        p.galley(pos2(left, cy - galley.size().y / 2.0), galley, color);
    }
}
