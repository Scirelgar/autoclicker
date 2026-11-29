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
$metadata = cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
./.github/scripts/package-windows.ps1 -Tag "v$($metadata.packages[0].version)"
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

## Releasing

Install `cargo-release` once on the machine you use for releases.

```powershell
cargo install cargo-release --locked
```

Merge the changes you want to ship into `main` on GitHub. From the repository
root, update your local `main` and check that it matches `origin/main` with a
clean working tree.

```powershell
git switch main
git pull --ff-only --tags origin main
git status --short --branch
```

Preview the release. The default releases the version in `Cargo.toml` and
removes a prerelease suffix if present. For example, `0.3.0-rc1` becomes
`0.3.0`. To bump a stable version, add `patch`, `minor`, or `major` after
`cargo release`.

```powershell
cargo release --allow-branch main --no-publish
```

Check the version and tag in the preview, then rerun the same command with
`--execute`.

```powershell
cargo release --allow-branch main --no-publish --execute
```

When the version changes, `cargo-release` updates `Cargo.toml` and `Cargo.lock`
and commits the bump. It creates the matching `vX.Y.Z` tag and pushes `main`
and the tag to `origin`. The `--no-publish` flag and `publish = false` in
`Cargo.toml` keep releases GitHub-only.

The tag push starts the [draft release workflow](.github/workflows/draft-release.yaml).
It runs the Rust and Python checks, builds the portable Windows ZIP, and
attaches it and its SHA-256 checksum to a GitHub draft release. After the
workflow passes, review the draft's notes and both assets. Mark a release
candidate as a prerelease, then publish the draft from GitHub Releases when ready.
