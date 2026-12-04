//! Application state, actions and frame loop.

use std::time::{Duration, Instant};

use chrono::{Local, NaiveDate};
use daypoints_core::{self as core, Data, Day, Status, Store, TaskPatch};
use egui::{Frame, Margin, ScrollArea, Ui};

use crate::watch::{FileWatch, watch};
use crate::{fmt, theme, views};

/// How long a failed action stays in the footer.
const ACTION_ERROR_TTL: Duration = Duration::from_secs(5);
/// Delay before retrying a failed rollover.
const ROLLOVER_RETRY: Duration = Duration::from_secs(5);

/// Local date, read every frame so the app follows midnight.
fn today() -> NaiveDate {
    Local::now().date_naive()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nav {
    Prev,
    Next,
}

/// Day reached from `current` by `nav`, among stored days, never after `today`.
/// `today` is always reachable with Next, stored or not.
pub fn neighbor_day(
    days: &[NaiveDate],
    current: NaiveDate,
    today: NaiveDate,
    nav: Nav,
) -> Option<NaiveDate> {
    match nav {
        Nav::Prev => days.iter().rev().find(|d| **d < current).copied(),
        Nav::Next if current >= today => None,
        Nav::Next => Some(
            days.iter()
                .find(|d| **d > current && **d <= today)
                .copied()
                .unwrap_or(today),
        ),
    }
}

/// Valid (title, points) from the add row inputs, or None.
pub fn parse_new_task(title: &str, points: &str) -> Option<(String, i64)> {
    let title = title.trim();
    let points: i64 = points.trim().parse().ok()?;
    (!title.is_empty() && points > 0).then(|| (title.to_string(), points))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditField {
    Title,
    Points,
}

/// Inline edit in progress.
#[derive(Debug)]
pub struct Edit {
    pub id: String,
    pub field: EditField,
    pub buffer: String,
    pub focused: bool,
}

impl Edit {
    pub fn new(id: &str, field: EditField, value: &str) -> Self {
        Edit {
            id: id.to_string(),
            field,
            buffer: value.to_string(),
            focused: false,
        }
    }
}

/// User intents collected during a frame, applied after drawing.
#[derive(Debug)]
pub enum Action {
    Cycle(String),
    Delete(String),
    Rename(String, String),
    SetPoints(String, i64),
    Add(String, i64),
}

pub struct App {
    store: Store,
    file_name: String,
    /// Last valid content read from disk.
    data: Data,
    /// Last load error (invalid file...), cleared by a successful reload.
    file_error: Option<String>,
    /// Hot reload unavailable: shown for the whole session.
    watch_error: Option<String>,
    /// Failed user action or write, shown for ACTION_ERROR_TTL or until the next success.
    action_error: Option<(String, Instant)>,
    /// Last failed rollover attempt, to retry with a backoff instead of every frame.
    rollover_failed_at: Option<Instant>,
    last_reload: Instant,
    /// Day shown when browsing the past; None follows today.
    selected: Option<NaiveDate>,
    /// Day for which the rollover was last ensured.
    rolled_for: Option<NaiveDate>,
    edit: Option<Edit>,
    new_title: String,
    new_points: String,
    focus_title: bool,
    watch: Option<FileWatch>,
}

impl App {
    pub fn new(store: Store, ctx: &egui::Context) -> Self {
        let file_name = store
            .path()
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "tasks.json".into());
        let mut app = App {
            store,
            file_name,
            data: Data::default(),
            file_error: None,
            watch_error: None,
            action_error: None,
            rollover_failed_at: None,
            last_reload: Instant::now(),
            selected: None,
            rolled_for: None,
            edit: None,
            new_title: String::new(),
            new_points: String::new(),
            focus_title: false,
            watch: None,
        };
        app.ensure_rollover(today());
        app.reload();
        match watch(app.store.path(), ctx.clone()) {
            Ok(w) => app.watch = Some(w),
            Err(e) => {
                app.watch_error = Some(format!(
                    "Surveillance de {} impossible : {e}",
                    app.file_name
                ))
            }
        }
        app
    }

    fn reload(&mut self) {
        match self.store.load() {
            Ok(data) => {
                self.data = data;
                self.file_error = None;
                self.last_reload = Instant::now();
            }
            Err(e) => self.file_error = Some(fmt::error_fr(&e)),
        }
    }

    /// Rollover at startup and after midnight (SPEC §6.1).
    fn ensure_rollover(&mut self, today: NaiveDate) {
        if self.rolled_for == Some(today) {
            return;
        }
        if let Some(at) = self.rollover_failed_at
            && at.elapsed() < ROLLOVER_RETRY
        {
            return;
        }
        match self.store.update(today, |_| Ok(())) {
            Ok(()) => {
                self.rolled_for = Some(today);
                self.rollover_failed_at = None;
                self.reload();
            }
            Err(e) => {
                self.rollover_failed_at = Some(Instant::now());
                self.action_error = Some((fmt::error_fr(&e), Instant::now()));
            }
        }
    }

    fn apply(&mut self, action: Action, today: NaiveDate) {
        let mut rng = rand_rng();
        let result = self.store.update(today, |data| match action {
            Action::Cycle(id) => {
                let status =
                    current_status(data, today, &id).ok_or(core::Error::UnknownTask(id.clone()))?;
                let patch = TaskPatch {
                    status: Some(status.next()),
                    ..Default::default()
                };
                core::update_task(data, today, &id, patch).map(drop)
            }
            Action::Delete(id) => core::delete_task(data, today, &id),
            Action::Rename(id, title) => core::update_task(
                data,
                today,
                &id,
                TaskPatch {
                    title: Some(title),
                    ..Default::default()
                },
            )
            .map(drop),
            Action::SetPoints(id, points) => core::update_task(
                data,
                today,
                &id,
                TaskPatch {
                    points: Some(points),
                    ..Default::default()
                },
            )
            .map(drop),
            Action::Add(title, points) => {
                core::add_task(data, today, &title, points, Status::Todo, &mut rng).map(drop)
            }
        });
        match result {
            Ok(()) => {
                self.action_error = None;
                self.reload();
            }
            Err(e) => self.action_error = Some((fmt::error_fr(&e), Instant::now())),
        }
    }

    /// Footer text at `now`: recent action error, then file error, then watcher error, else reload age.
    fn footer_text(&self, now: Instant) -> (String, bool) {
        let recent_action = self
            .action_error
            .as_ref()
            .filter(|(_, at)| now.saturating_duration_since(*at) < ACTION_ERROR_TTL)
            .map(|(e, _)| e);
        match recent_action
            .or(self.file_error.as_ref())
            .or(self.watch_error.as_ref())
        {
            Some(e) => (e.clone(), true),
            None => (
                fmt::reloaded_ago(
                    &self.file_name,
                    now.saturating_duration_since(self.last_reload).as_secs(),
                ),
                false,
            ),
        }
    }

    fn draw(&mut self, ui: &mut Ui, today: NaiveDate) -> Vec<Action> {
        let mut actions = Vec::new();
        let shown = self.selected.filter(|d| *d < today).unwrap_or(today);
        let is_today = shown == today;
        let days: Vec<NaiveDate> = self.data.days.keys().copied().collect();
        let empty = Day::default();
        let day = self.data.days.get(&shown).unwrap_or(&empty).clone();

        ui.spacing_mut().item_spacing.y = 18.0;
        let prev = neighbor_day(&days, shown, today, Nav::Prev);
        let next = neighbor_day(&days, shown, today, Nav::Next);
        let nav = views::header::show(ui, shown, !is_today, prev.is_some(), next.is_some());
        if nav.prev {
            self.selected = prev;
            self.edit = None;
        } else if nav.next {
            self.selected = next.filter(|d| *d < today);
            self.edit = None;
        }

        let done = day
            .tasks
            .iter()
            .filter(|t| t.status == Status::Done)
            .count();
        views::score_card::show(
            ui,
            core::score(&day),
            core::planned(&day),
            done,
            day.tasks.len(),
        );

        let (footer, is_error) = self.footer_text(Instant::now());
        // Height reserved under the list: add row (today) or history card (past), plus footer.
        let bottom = if is_today {
            44.0 + 18.0
        } else {
            16.0 + 16.0 + 12.0 + 124.0 + 32.0 + 18.0
        } + 16.0
            + 18.0;
        let list_h = (ui.available_height() - bottom).max(60.0);
        ui.allocate_ui(egui::vec2(ui.available_width(), list_h), |ui| {
            ui.set_min_height(list_h);
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(list_h)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if is_today {
                        views::task_list::show_today(ui, &day.tasks, &mut self.edit, &mut actions);
                    } else {
                        views::task_list::show_past(ui, &day.tasks);
                    }
                });
        });

        if is_today {
            if let Some((title, points)) = views::add_row::show(
                ui,
                &mut self.new_title,
                &mut self.new_points,
                &mut self.focus_title,
            ) {
                actions.push(Action::Add(title, points));
            }
        } else {
            let trend = core::trend(&self.data, today);
            views::history::show(ui, &self.data, shown, today, trend);
        }
        views::footer::show(ui, &footer, is_error);
        actions
    }
}

fn rand_rng() -> impl rand::Rng {
    rand::rng()
}

fn current_status(data: &Data, today: NaiveDate, id: &str) -> Option<Status> {
    data.days
        .get(&today)?
        .tasks
        .iter()
        .find(|t| t.id == id)
        .map(|t| t.status)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let today = today();
        self.ensure_rollover(today);
        if let Some(w) = &self.watch
            && w.changes.try_iter().count() > 0
        {
            self.reload();
        }
        let frame = Frame::new().fill(theme::BG).inner_margin(Margin {
            left: 20,
            right: 20,
            top: 20,
            bottom: 14,
        });
        let actions = egui::CentralPanel::default_margins()
            .frame(frame)
            .show(ui, |ui| self.draw(ui, today))
            .inner;
        for action in actions {
            self.apply(action, today);
        }
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap()
    }

    #[test]
    fn navigation_moves_between_existing_days() {
        let days = [d(1), d(3), d(4)];
        assert_eq!(neighbor_day(&days, d(4), d(4), Nav::Prev), Some(d(3)));
        assert_eq!(neighbor_day(&days, d(3), d(4), Nav::Prev), Some(d(1)));
        assert_eq!(neighbor_day(&days, d(1), d(4), Nav::Prev), None);
        assert_eq!(neighbor_day(&days, d(3), d(4), Nav::Next), Some(d(4)));
        assert_eq!(neighbor_day(&days, d(4), d(4), Nav::Next), None);
    }

    #[test]
    fn next_never_goes_past_today() {
        // A future block (clock moved back) is not reachable.
        let days = [d(3), d(4), d(9)];
        assert_eq!(neighbor_day(&days, d(4), d(4), Nav::Next), None);
    }

    #[test]
    fn next_reaches_today_even_if_not_stored_yet() {
        let days = [d(1), d(3)];
        assert_eq!(neighbor_day(&days, d(3), d(4), Nav::Next), Some(d(4)));
    }

    fn app_with(json: &str) -> (tempfile::TempDir, App, egui::Context) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        if !json.is_empty() {
            std::fs::write(&path, json).unwrap();
        }
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let app = App::new(Store::new(path), &ctx);
        (dir, app, ctx)
    }

    fn frame(app: &mut App, ctx: &egui::Context) -> Vec<Action> {
        let mut actions = Vec::new();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(440.0, 760.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| actions = app.draw(ui, today()));
        out.textures_delta.clear();
        actions
    }

    #[test]
    fn startup_rolls_over_and_both_views_render() {
        let yesterday = today() - chrono::Days::new(1);
        let json = format!(
            r#"{{"version":1,"days":{{"{yesterday}":{{"tasks":[
                {{"id":"a00000","title":"Fini","points":60,"status":"done"}},
                {{"id":"b00000","title":"Énorme tâche au titre très long qui doit être tronqué proprement","points":10000,"status":"doing"}},
                {{"id":"c00000","title":"À faire","points":15,"status":"todo"}}]}}}}}}"#
        );
        let (_dir, mut app, ctx) = app_with(&json);
        assert!(!app.footer_text(Instant::now()).1);
        let today_tasks = &app.data.days[&today()].tasks;
        assert_eq!(today_tasks.len(), 2, "doing + todo carried over");
        for _ in 0..2 {
            assert!(frame(&mut app, &ctx).is_empty());
        }
        app.selected = Some(yesterday);
        for _ in 0..2 {
            assert!(frame(&mut app, &ctx).is_empty());
        }
    }

    #[test]
    fn actions_write_through_the_store() {
        let (_dir, mut app, _ctx) = app_with("");
        let t = today();
        app.apply(Action::Add("Doc".into(), 15), t);
        let id = app.data.days[&t].tasks[0].id.clone();
        app.apply(Action::Cycle(id.clone()), t);
        assert_eq!(app.data.days[&t].tasks[0].status, Status::Doing);
        app.apply(Action::SetPoints(id.clone(), 0), t);
        assert_eq!(
            app.footer_text(Instant::now()),
            ("Points invalides : entier supérieur à 0".to_string(), true)
        );
        app.apply(Action::Rename(id.clone(), "Runbook".into()), t);
        assert!(
            !app.footer_text(Instant::now()).1,
            "a successful action clears the action error"
        );
        assert_eq!(app.data.days[&t].tasks[0].title, "Runbook");
        app.apply(Action::Delete(id), t);
        assert!(app.data.days[&t].tasks.is_empty());
    }

    #[test]
    fn invalid_file_keeps_last_state_and_shows_error() {
        let (dir, mut app, _ctx) = app_with("");
        app.apply(Action::Add("Doc".into(), 15), today());
        std::fs::write(dir.path().join("tasks.json"), "{oops").unwrap();
        app.reload();
        let (text, is_error) = app.footer_text(Instant::now());
        assert!(
            is_error && text.starts_with("tasks.json invalide"),
            "{text}"
        );
        assert_eq!(app.data.days[&today()].tasks.len(), 1);
        app.apply(Action::Add("Autre".into(), 5), today());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("tasks.json")).unwrap(),
            "{oops"
        );
    }

    #[test]
    fn action_error_expires() {
        let (_dir, mut app, _ctx) = app_with("");
        let t = today();
        app.apply(Action::Add("Doc".into(), 15), t);
        let id = app.data.days[&t].tasks[0].id.clone();
        app.apply(Action::SetPoints(id, 0), t);
        assert!(app.footer_text(Instant::now()).1);
        let later = Instant::now() + ACTION_ERROR_TTL + Duration::from_secs(1);
        let (text, is_error) = app.footer_text(later);
        assert!(!is_error, "{text}");
        assert!(text.starts_with("tasks.json · rechargé"), "{text}");
    }

    #[test]
    fn watch_error_survives_reload() {
        let (_dir, mut app, _ctx) = app_with("");
        app.watch_error = Some("Surveillance de tasks.json impossible : x".into());
        app.reload();
        let (text, is_error) = app.footer_text(Instant::now());
        assert!(is_error && text.starts_with("Surveillance"), "{text}");
    }

    #[test]
    fn failed_rollover_is_not_retried_every_frame() {
        let (dir, mut app, _ctx) = app_with("");
        let holder = std::fs::File::create(dir.path().join("tasks.json.lock")).unwrap();
        holder.lock().unwrap();
        app.rolled_for = None;
        app.ensure_rollover(today()); // fails after the 2 s lock timeout
        assert!(app.footer_text(Instant::now()).1);
        let start = Instant::now();
        app.ensure_rollover(today());
        assert!(
            start.elapsed() < Duration::from_millis(200),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn rollover_reloads_data() {
        let (dir, mut app, _ctx) = app_with("");
        let yesterday = today() - chrono::Days::new(1);
        let json = format!(
            r#"{{"version":1,"days":{{"{yesterday}":{{"tasks":[{{"id":"y00000","title":"Reste","points":30,"status":"doing"}}]}}}}}}"#
        );
        std::fs::write(dir.path().join("tasks.json"), json).unwrap();
        app.rolled_for = None;
        app.ensure_rollover(today());
        assert_eq!(app.data.days[&today()].tasks[0].title, "Reste");
    }

    #[test]
    fn new_task_input_validation() {
        assert_eq!(
            parse_new_task("  Doc ", "15"),
            Some(("Doc".to_string(), 15))
        );
        assert_eq!(parse_new_task("   ", "15"), None);
        assert_eq!(parse_new_task("Doc", ""), None);
        assert_eq!(parse_new_task("Doc", "0"), None);
        assert_eq!(parse_new_task("Doc", "-4"), None);
        assert_eq!(parse_new_task("Doc", "abc"), None);
        assert_eq!(parse_new_task("Doc", " 20 "), Some(("Doc".to_string(), 20)));
    }
}
