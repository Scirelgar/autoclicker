# Autoclicker

Minimalistic Windows autoclicker built with Rust and egui. Give your mouse some rest.

## Run

Extract `autoclicker-<version>-windows-x64.zip` from the project's GitHub
releases and open `autoclicker.exe`. The app targets Windows 10 and 11 x64 with
DirectX 12 or Vulkan graphics.

1. Click **Record** beside each shortcut and press the desired combination, for
   example `Ctrl+Alt+F8` for activation and `Ctrl+Alt+F9` for failsafe. Use one
   or more of Ctrl, Alt, or Shift with a letter, top-row digit, F1–F11, or Esc.
   Press Esc on its own or click **Cancel** to keep the current shortcut.
   Both shortcuts must be different and available in Windows.
2. Enter a whole interval from 10 to 2,147,483,647 milliseconds and click **Arm**.
3. Focus the window you want to use and move the pointer where you want to
   click. Press the activation shortcut to start clicking. Press it again to
   pause and stay armed. Each activation remembers the current foreground
   window. Switching to another window during clicking, even within the same
   application, stops clicking and disarms the autoclicker.
4. Press the failsafe at any time while armed to stop and disarm. Click **Arm**
   again in the window to resume using the shortcuts.

Successful arming saves the shortcuts and interval in
`%LOCALAPPDATA%\Autoclicker\settings.json`. On relaunch, the saved values are
filled in and the app starts disarmed.

## Development

Use [rustup](https://rustup.rs/) and the Visual Studio C++ build tools with the
Windows SDK. Run from the project directory.

```powershell
cargo run --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
```

Build the portable ZIP and checksum in `target/dist` by passing the current
Cargo version to the packaging script.

```powershell
./.github/scripts/package-windows.ps1 -Tag v0.3.0
```

### Python prototype

The parity reference uses Python 3.14 or newer with Tkinter and
[uv](https://docs.astral.sh/uv/).

```powershell
uv sync --locked --group dev
uv run python src/main.py
uv run --locked pytest tests/
uv run --locked ruff check .
uv run --locked ruff format --check .
```
