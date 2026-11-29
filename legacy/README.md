# Python prototype

The Tkinter autoclicker is the behavior reference for the Rust application.
Use Python 3.14 or newer with Tkinter and [uv](https://docs.astral.sh/uv/).
Run these commands from the `legacy/` directory on Windows.

```powershell
uv sync --locked --group dev
uv run --locked python src/main.py
uv run --locked pytest tests/
uv run --locked ruff check .
uv run --locked ruff format --check .
uv build
```

`uv build` writes the source distribution and wheel to `legacy/dist/`, using
the repository's Git tags for the package version.

To set up the Ruff pre-commit hooks, run this command from the repository root.

```powershell
uvx pre-commit install --config legacy/.pre-commit-config.yaml
```
