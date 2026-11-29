# Repository Guidelines

## Rust Rewrite Goal

Rewrite the Windows autoclicker in Rust using the Python prototype and its tests as the behavior baseline. Port one behavior at a time and record the methodology, design decisions, verification results, and lessons learned in a migration log.

## Project Structure and Module Organization

- `src/` contains the Rust application. `src/windows_input.rs` wraps Win32 input and foreground-window monitoring.
- `legacy/src/main.py` is the Tkinter entry point and handles shortcut recording.
- `legacy/src/clicker.py` manages click sessions. `legacy/src/windows_input.py` wraps Win32 shortcuts, timers, mouse input, and foreground-window monitoring.
- `legacy/src/settings.py` validates and saves settings. `legacy/tests/` contains the pytest suite. The Rust settings tests use `tests/fixtures/python_settings.json`.

## Build, Test, and Development Commands

Run `cargo build`, `cargo run`, and `cargo test` from the repository root.

Run the Python commands from `legacy/` on Windows with Python 3.14 or newer, Tkinter, and uv.

- `uv sync --locked --group dev` installs locked development dependencies.
- `uv run python src/main.py` launches the prototype.
- `uv build` builds the Python source distribution and wheel.
- `uv run --locked pytest tests/` runs the unit tests.
- `uv run --locked ruff check .` and `uv run --locked ruff format --check .` check lint and formatting.

## Coding Style and Naming Conventions

Use four-space indentation, `snake_case` for modules and functions, and `PascalCase` for Python classes and Rust types. Keep Win32 calls in the input adapter. The Python pre-commit hooks run Ruff. Check Rust changes with `cargo fmt --check` and `cargo clippy`.

## Testing Guidelines

Name pytest files `test_*.py` and functions `test_<behavior>`. Use `FakeInput` for session logic and `tmp_path` for settings tests. Cover shortcut recording, activation and pause, failsafe and focus-loss disarming, and settings reload. Smoke-test these behaviors through the Windows UI when verifying Rust parity. GitHub Actions runs pytest on Windows.

## Commit and Pull Request Guidelines

Follow the history's short, descriptive subjects, including `feat:` for features and plain summaries for maintenance changes. In PRs, summarize the behavior change and verification, link relevant issues, and include screenshots for visible UI changes. Version tags matching `v*.*.*` trigger draft releases.
