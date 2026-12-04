# daypoints

Personal daily task tracker weighted in points, to measure how well I estimate a day of work.

- Budget: **100 points = one day** of work capacity.
- Day score = sum of the points of tasks marked done. Goal: finish at exactly 100.
  Below 100, the day was estimated too wide; above, too short.
- An AI client (Claude Code or any MCP client) updates the tasks through an MCP server
  while the desktop app shows them live.

Full specification: [SPEC.md](SPEC.md).

## Layout

| Crate | Output | Role |
|---|---|---|
| `crates/core` (`daypoints-core`) | library | data model, rules (rollover, retention, score, trend), locked atomic storage |
| `crates/gui` (`daypoints`) | `daypoints` / `daypoints.exe` | egui desktop app |
| `crates/mcp` (`daypoints-mcp`) | `daypoints-mcp` / `daypoints-mcp.exe` | MCP server over stdio |

## Data file

- Default: `<config dir>/daypoints/tasks.json` (`%APPDATA%\daypoints\tasks.json` on Windows,
  `~/.config/daypoints/tasks.json` on Linux).
- Override with the `DAYPOINTS_FILE` environment variable (tests, debugging).
- Writers lock `tasks.json.lock` (2 s timeout) and replace the file atomically, so the app and
  the MCP server can write at the same time. An invalid file is never overwritten.
- Only the last 14 days are kept. Past days are read-only.

## Build

```sh
cargo build --release
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Binaries land in `target/release/`.

## MCP server with Claude Code

```sh
claude mcp add daypoints -- C:\chemin\vers\daypoints-mcp.exe
```

Tools: `list_tasks`, `add_task`, `update_task`, `delete_task`, `list_days`.
Points are mandatory (integer > 0, 100 = a full day). Only today's tasks can be changed.
`list_tasks` on today applies the day rollover first, so carried-over tasks are visible.

## Fonts

The app embeds Inter and JetBrains Mono (SIL Open Font License 1.1); licence texts are in
`crates/gui/assets/fonts/`.
