# daypoints V0 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build daypoints V0: a Rust workspace with a `core` library (model, business rules, locked atomic JSON storage), an egui desktop app and a stdio MCP server, both sharing `core`.

**Architecture:** `core` is the only layer touching `tasks.json`. Every write goes through `Store::update(today, f)` which runs the §5 sequence (lock → reread → rollover → f → purge → atomic write → unlock). `gui` and `mcp` are thin clients that pass `today` explicitly (injectable clock).

**Tech Stack:** Rust 1.95 (edition 2024), eframe/egui, rmcp (stdio, tokio), serde/serde_json, chrono, dirs, fs4, notify + notify-debouncer-mini, thiserror, anyhow, rand, tempfile (dev).

**Spec:** `SPEC.md` (repo root). Read it alongside this plan.

## Global Constraints

- Workspace lives at the repo root (`/projets/perso/daylimiter`), crates under `crates/`: package names `daypoints-core`, `daypoints` (gui binary), `daypoints-mcp`.
- No Windows-specific API. Paths via `dirs::config_dir()`; override `DAYPOINTS_FILE`. Development and tests run on Linux (WSL); Windows build is a final step, not a prerequisite.
- File: `<config_dir>/daypoints/tasks.json`, lock `tasks.json.lock`, temp `tasks.json.tmp`, same folder.
- `version` = 1; any other version → error, file untouched.
- `id`: 6 chars `[a-z0-9]`, unique across the whole file.
- `title` trimmed, non-empty. `points` integer > 0, no max (`u32`).
- Lock: retry every 50 ms, timeout 2 s.
- Retention: 14 most recent days including today.
- Only `today` is writable (GUI and MCP).
- Colors: 0 → hsl(217, 91%, 60%), 100 → hsl(142, 71%, 45%), ≥120 → hsl(0, 84%, 60%), linear HSL interpolation.
- `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --check` clean at every commit.
- UI copy in French, exactly as in SPEC §7.

## Review Focus

1. **Lock file left behind after a crash** — the lock is an OS advisory lock (fs4), not file existence; a stale `tasks.json.lock` must never block. Test in Task 3.
2. **Corrupt or future-version `tasks.json` while the GUI runs** — GUI keeps last valid state, shows the error in the footer, and no write overwrites the bad file. Test in Task 3 (store refuses) + manual check in Task 8.
3. **Day change while the GUI stays open past midnight** — `today` must be recomputed each frame / each action, not captured at startup; the first write after midnight triggers rollover. Test in Task 2 (rollover via `update` with a new `today`) + Task 7 uses `Local::now().date_naive()` per action.
4. **Whitespace-only title or `points = 0` from the MCP client** — explicit error, nothing written. Test in Task 4.
5. **Huge points value (e.g. 10 000)** — score bar clamps at 120, color stays red, no overflow in sums (`u32` sums into `u64`). Test in Task 2 (`score` with large values) and Task 6 (`score_color(10_000)`).

---

### Task 1: Workspace skeleton + core model

**Files:**
- Create: `Cargo.toml` (workspace, `resolver = "3"`, shared `[workspace.dependencies]`), `.gitignore` (`/target`), `rustfmt.toml` (empty ok)
- Create: `crates/core/Cargo.toml`, `crates/core/src/lib.rs`, `crates/core/src/model.rs`, `crates/core/src/error.rs`
- Create: `crates/gui/Cargo.toml` + `src/main.rs` (empty `fn main(){}`), `crates/mcp/Cargo.toml` + `src/main.rs` (same) — so the workspace builds.

**Interfaces — Produces:**
```rust
// model.rs
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Status { Todo, Doing, Done }
impl Status { pub fn next(self) -> Status } // todo→doing→done→todo

pub struct Task { pub id: String, pub title: String, pub points: u32, pub status: Status }
pub struct Day { pub tasks: Vec<Task> }
pub struct Data { pub version: u32, pub days: BTreeMap<NaiveDate, Day> }
impl Default for Data // version 1, empty days
pub const CURRENT_VERSION: u32 = 1;

// error.rs (thiserror)
pub enum Error {
    LockTimeout,                         // "lock timeout: tasks.json is busy (2 s)"
    InvalidFile(String),                 // JSON parse error text
    UnsupportedVersion(u32),
    Io(#[from] std::io::Error),
    UnknownTask(String),                 // id
    PastDay { id: String, date: NaiveDate },
    InvalidTitle,
    InvalidPoints,
    NoHomeDir,
}
pub type Result<T> = std::result::Result<T, Error>;
```
All structs derive `Serialize, Deserialize, Clone, Debug, PartialEq`. Error messages written so an LLM can act on them (say what to do, e.g. "task abc123 belongs to 2026-12-03, which is read-only; only today's tasks can be modified").

- [ ] **Step 1: Tests in `model.rs`** — `serde_roundtrip_matches_spec_example` (parse the SPEC §4 JSON, re-serialize, compare as `serde_json::Value`); `status_cycle` (`Todo.next()==Doing`, `Doing.next()==Done`, `Done.next()==Todo`).
- [ ] **Step 2: Run** `cargo test -p daypoints-core` → FAIL (types missing).
- [ ] **Step 3: Implement model + error.**
- [ ] **Step 4: Run** `cargo test -p daypoints-core` → PASS; `cargo clippy --workspace --all-targets -- -D warnings` clean.
- [ ] **Step 5: Commit** `feat(core): workspace skeleton and data model`.

### Task 2: Business rules (pure)

**Files:** Create `crates/core/src/rules.rs`, `crates/core/src/id.rs`.

**Interfaces — Produces:**
```rust
// id.rs
pub fn new_id(data: &Data, rng: &mut impl rand::Rng) -> String // 6 chars [a-z0-9], not used anywhere in data

// rules.rs
pub const RETENTION_DAYS: usize = 14;
pub fn rollover(data: &mut Data, today: NaiveDate, rng: &mut impl Rng)   // §6.1, no-op if today exists
pub fn purge(data: &mut Data)                                             // keep 14 most recent keys
pub fn score(day: &Day) -> u64
pub fn planned(day: &Day) -> u64
pub struct Trend { pub mean_gap: u64, pub on_target: usize, pub total: usize }
pub fn trend(data: &Data, today: NaiveDate) -> Trend                      // §6.5, days < today only
pub fn validate_title(s: &str) -> Result<String>                          // trimmed
pub fn validate_points(p: i64) -> Result<u32>                             // >0, fits u32
```
Purge: "14 derniers jours" = the 14 most recent day blocks present, today included (blocks only exist for days used, so gaps don't consume slots). `trend` with zero finished days → `Trend { mean_gap: 0, on_target: 0, total: 0 }`. Mean rounding: `f64::round`.

- [ ] **Step 1: Tests** —
  - `rollover_copies_unfinished_from_latest_day_with_gap`: days 12-01 (todo A) and 12-03 (todo B 10, doing C 20, done D 5); today 12-07 → today has B and C with same title/points/status, new ids ≠ old, D absent; 12-03 unchanged.
  - `rollover_noop_when_today_exists`.
  - `rollover_on_empty_data_creates_empty_today`.
  - `purge_keeps_14_most_recent`: 20 days → 14 left, oldest kept = 7th.
  - `score_and_planned`: [done 20, doing 40, todo 15] → 20 / 75; two done tasks of `u32::MAX` → no overflow.
  - `trend_excludes_today`: finished scores 100, 104, 80, 130 (+ today 50) → gaps 0+4+20+30 = 54, 54/4 = 13.5 → `mean_gap == 14`, `on_target == 2`, `total == 4`.
  - `new_id_is_unique_and_well_formed` (seeded rng, 1000 ids into a data set, all distinct, regex `^[a-z0-9]{6}$`).
  - `validate_title_trims_and_rejects_blank` ("  x " → "x", "   " → InvalidTitle); `validate_points_rejects_zero_and_negative` (0, -3 → InvalidPoints; 10_000 → Ok).
- [ ] **Step 2: Run** `cargo test -p daypoints-core rules` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(core): rollover, purge, score, trend, validation`.

### Task 3: Store (lock + atomic write)

**Files:** Create `crates/core/src/store.rs`; test `crates/core/tests/concurrency.rs`.

**Interfaces — Produces:**
```rust
pub struct Store { path: PathBuf }
impl Store {
    pub fn new(path: impl Into<PathBuf>) -> Self
    pub fn from_env() -> Result<Self>             // DAYPOINTS_FILE else dirs::config_dir()/daypoints/tasks.json
    pub fn path(&self) -> &Path
    pub fn load(&self) -> Result<Data>            // no lock; missing file → Data::default()
    pub fn update<T>(&self, today: NaiveDate, f: impl FnOnce(&mut Data) -> Result<T>) -> Result<T>
}
```
`update` = SPEC §5 steps 1–7 exactly. Lock via `fs4` `try_lock_exclusive` on `tasks.json.lock` (created if missing, never deleted), retry 50 ms, 2 s → `LockTimeout`. Create parent dir if missing. If `f` returns `Err`, nothing is written. Invalid JSON / unknown version → error, file untouched. Write: `tasks.json.tmp` → `sync_all` → `rename`. Pretty JSON.

- [ ] **Step 1: Tests (tempfile dirs)** —
  - `load_missing_file_returns_empty`.
  - `update_creates_file_and_dirs`.
  - `update_rejects_invalid_json_and_leaves_file`: write `"{oops"` → `InvalidFile`, bytes unchanged.
  - `update_rejects_unknown_version`: `{"version":2,"days":{}}` → `UnsupportedVersion(2)`, bytes unchanged.
  - `closure_error_writes_nothing`.
  - `lock_timeout_when_held`: hold the lock from the test via fs4, `update` returns `LockTimeout` after ≈2 s (assert elapsed in 1.9..3 s).
  - `stale_lock_file_does_not_block` (Review Focus 1): create `tasks.json.lock` without locking it → `update` succeeds.
  - `update_runs_rollover_and_purge`.
  - `concurrency.rs::parallel_writers_lose_nothing`: 8 threads × 25 `add` each via separate `Store` instances on the same path → 200 tasks in today, file parses.
- [ ] **Step 2: Run** `cargo test -p daypoints-core` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(core): locked atomic JSON store`.

### Task 4: Task operations (shared by GUI and MCP)

**Files:** Create `crates/core/src/ops.rs`; re-export the public API from `lib.rs`.

**Interfaces — Produces** (all take `&mut Data` + `today`; meant to be called inside `Store::update`):
```rust
pub fn add_task(data: &mut Data, today: NaiveDate, title: &str, points: i64, status: Status, rng: &mut impl Rng) -> Result<Task>
pub struct TaskPatch { pub title: Option<String>, pub points: Option<i64>, pub status: Option<Status> }
pub fn update_task(data: &mut Data, today: NaiveDate, id: &str, patch: TaskPatch) -> Result<Task>
pub fn delete_task(data: &mut Data, today: NaiveDate, id: &str) -> Result<()>
```
Lookup of an id: found in today → act; found in another day → `PastDay{id,date}`; absent → `UnknownTask`. Validation via Task 2 helpers before any mutation.

- [ ] **Step 1: Tests** — `add_appends_in_order`; `add_rejects_blank_title_and_zero_points` (Review Focus 4: `"   "` and `0` → errors, data unchanged); `update_partial_patch`; `update_past_day_task_is_refused`; `delete_unknown_id`; `delete_past_day_refused`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(core): task operations`.

### Task 5: MCP server

**Files:** `crates/mcp/Cargo.toml` (rmcp with `server`, `transport-io`, `macros` features — take current version via `cargo add`; tokio `macros, rt-multi-thread, io-std`; schemars as required by rmcp), `crates/mcp/src/main.rs`, `crates/mcp/src/server.rs`.

**Interfaces — Consumes:** `Store`, `ops::*`, `rules::{score, planned}`.

Tools per SPEC §8 table, using the rmcp `#[tool_router]`/`#[tool]` macros. JSON outputs:
- `list_tasks{date?}` → `{ "date", "tasks": [...], "score", "planned", "read_only": bool }`. When `date` is today (or omitted), go through `store.update(today, |_| Ok(()))` first so rollover is applied (decided with the user: avoids an empty list that would push the AI to recreate tasks). Other dates: `load()` only. Date missing → empty list, score 0.
- `add_task{title, points, status?}`, `update_task{id, title?, points?, status?}`, `delete_task{id}` → via `store.update(Local::now().date_naive(), …)`.
- `list_days` → `[{ "date", "score", "planned" }]` ascending.
- Errors → `McpError::invalid_params` (validation, unknown/past id) or `internal_error` (lock, file), message = `Error` display.
- Tool descriptions (English, LLM-facing) must say: points are mandatory, 100 points = one full day of work, only today is writable, status values.
- Server `instructions`: short summary of the 100-point model.
- Logs to stderr only (stdout = protocol).

- [ ] **Step 1: Test `server.rs`** — call the tool methods directly (not via stdio) against a temp `DAYPOINTS_FILE` store: add → list shows score/planned; `update_task` with unknown id → error message contains the id; `add_task` with points 0 → error.
- [ ] **Step 2: Run** `cargo test -p daypoints-mcp` → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: Smoke test over stdio:** pipe an `initialize` + `notifications/initialized` + `tools/list` JSON-RPC sequence into `DAYPOINTS_FILE=$SCRATCH/t.json cargo run -p daypoints-mcp` → response lists the 5 tools.
- [ ] **Step 6: Commit** `feat(mcp): stdio MCP server`.

### Task 6: GUI foundation — theme, fonts, score color

**Files:** `crates/gui/Cargo.toml`, `crates/gui/src/main.rs`, `crates/gui/src/theme.rs` (tokens §7 as `Color32` consts + `apply(ctx)`), `crates/gui/src/color.rs`, `crates/gui/assets/fonts/{Inter-Regular.ttf, Inter-SemiBold.ttf, JetBrainsMono-Regular.ttf, JetBrainsMono-Bold.ttf, OFL-Inter.txt, OFL-JetBrainsMono.txt}`.

Fonts: download official release archives (rsms/inter, JetBrains/JetBrainsMono GitHub releases) into a fresh scratch dir, extract, copy the TTFs + licence files. Register via `include_bytes!` as families `Proportional` (Inter) and a named `FontFamily::Name("mono")` (JetBrains Mono); bold variants as separate named families.

**Interfaces — Produces:**
```rust
pub fn score_color(score: u64) -> Color32
pub fn hsl_to_color32(h: f32, s: f32, l: f32) -> Color32
pub mod theme { pub const BG, SURFACE, BORDER, BORDER_INPUT, HOVER, PILL_BORDER, TRACK, TEXT, TEXT_DIM, DOING, DONE, ACCENT: Color32; pub fn apply(ctx: &egui::Context); pub fn mono(size: f32) -> FontId; pub fn mono_bold(size: f32) -> FontId }
```
Interpolation stops: (0, 217/91/60), (100, 142/71/45), (120, 0/84/60); between 100 and 120 hue goes 142 → 0 descending (passes yellow/orange). Clamp ≥120.

- [ ] **Step 1: Tests in `color.rs`** — `score_color(0) == hsl_to_color32(217.,0.91,0.60)`, same for 100 and 120; `score_color(50)` == hsl(179.5, 81%, 52.5%); `score_color(110)` == hsl(71, 77.5%, 52.5%); `score_color(150) == score_color(120)`; `score_color(10_000) == score_color(120)` (Review Focus 5). Plus `hsl_to_color32(0.,1.,0.5) == Color32::from_rgb(255,0,0)`.
- [ ] **Step 2: Run** `cargo test -p daypoints` → FAIL. **Step 3: Implement** + `main.rs` opening a 440×760 dark window with fonts and theme applied (empty panel).
- [ ] **Step 4: Run** tests → PASS; `cargo run -p daypoints` opens the window (WSLg) without panic.
- [ ] **Step 5: Commit** `feat(gui): theme, fonts, score color`.

### Task 7: GUI — app state, today view, past view

**Files:** `crates/gui/src/app.rs` (state + actions), `crates/gui/src/watch.rs` (notify debouncer 200 ms on the parent dir, filtered on `tasks.json`, sends on a channel + `ctx.request_repaint()`), `crates/gui/src/views/{header.rs, score_card.rs, task_list.rs, add_row.rs, footer.rs, history.rs}`, `crates/gui/src/icons.rs` (painter-drawn: status circles, check, cross, chevrons, lock, plus), `crates/gui/src/fmt.rs`.

**Interfaces — Consumes:** `Store`, `ops`, `rules`, `score_color`, `theme`.

```rust
// app.rs
pub struct App { store: Store, data: Data /* last valid */, error: Option<String>, last_reload: Instant, selected: NaiveDate, edit: Option<Edit>, new_title: String, new_points: String, rx: Receiver<()> }
fn today() -> NaiveDate { Local::now().date_naive() }   // called each frame (Review Focus 3)
fn reload(&mut self)                                     // load(); Ok → data, error=None; Err → keep data, error=Some
fn apply(&mut self, f: impl FnOnce(&mut Data, NaiveDate) -> core::Result<()>) // store.update + reload; Err → footer
// fmt.rs
pub fn long_date_fr(d: NaiveDate) -> String              // "Vendredi 4 décembre"
pub fn verdict(score: u64) -> String                     // "Reste N pts" / "Pile 100 · chiffrage juste" / "+N · vu trop court"
pub fn reloaded_ago(secs: u64) -> String                 // "tasks.json · rechargé il y a Xs"
```
At startup: `store.update(today, |_| Ok(()))` to trigger rollover (§6.1 "au lancement de la GUI"); on error show it, don't crash.
Layout per SPEC §7 and the mockup (open https://claude.ai/artifact/MgQ1u1BXxcTgUeToWgAWAN with `mcp__claude-artifacts__read_artifact` for exact spacing). History card shown only on past-day view. `selected` navigates only among existing day keys; `›` disabled on today.

- [ ] **Step 1: Tests in `fmt.rs`** — `long_date_fr(2026-12-04) == "Vendredi 4 décembre"`, `(2026-08-01) == "Samedi 1 août"`; `verdict(80) == "Reste 20 pts"`, `verdict(100) == "Pile 100 · chiffrage juste"`, `verdict(112) == "+12 · vu trop court"`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** `fmt.rs`, then views.
- [ ] **Step 4: Run** tests → PASS, clippy clean.
- [ ] **Step 5: Manual check (WSLg)** with `DAYPOINTS_FILE` on a scratch file: add/edit (double-click, Entrée, Échap)/cycle status/delete on hover; add button disabled on blank title or points ≤ 0; past day read-only with « reportée » and the 14-day histogram; editing the JSON by hand → GUI reloads within ~200 ms; writing `{oops` → red footer, last state kept (Review Focus 2); MCP `add_task` while GUI open → appears.
- [ ] **Step 6: Commit** `feat(gui): today and past day views with hot reload`.

### Task 8: README + Windows build

**Files:** `README.md` (build, `DAYPOINTS_FILE`, `claude mcp add daypoints -- C:\chemin\vers\daypoints-mcp.exe`, font licences).

- [ ] **Step 1:** `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` → all green.
- [ ] **Step 2: Windows build** — requires a toolchain not installed today (`x86_64-pc-windows-gnu` target + mingw, or `cargo-xwin`, or build natively on Windows). Stop and ask the user which route before installing anything.
- [ ] **Step 3: Commit** `docs: README`.
