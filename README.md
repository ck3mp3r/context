# c5t

A personal context manager for AI agents — projects, task lists, tasks, notes, and skills, with git sync and a built-in web UI.

## Install

**macOS (Apple Silicon)** — the desktop app:

```sh
brew install --cask ck3mp3r/context/context
```

or download the `.dmg` from the [latest release](https://github.com/ck3mp3r/context/releases/latest).

**Linux / server** — the container:

```sh
docker run -d -p 3737:3737 -v ~/.local/share/c5t:/data ghcr.io/ck3mp3r/context:latest
```

**CLI only** — Homebrew:

```sh
brew tap ck3mp3r/context
brew install ck3mp3r/context/context
```

## Quick start

Launch the app (or run `c5t api`), then open http://localhost:3737/.

- Create a project, then task lists and tasks inside it.
- Capture knowledge in notes; search everything.
- Sync across machines to a private git repo with `c5t sync`.

Full documentation: https://ck3mp3r.github.io/context/

## What's inside

- Projects, task lists, tasks, notes, and skills
- Full-text search across notes and skills
- Live updates (CLI / REST / MCP → web UI)
- Git-backed sync across machines
- MCP server, REST API, and web UI in one binary

## License

GPL-2.0 — see [LICENSE](LICENSE).
