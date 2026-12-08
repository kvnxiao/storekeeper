# Development Guide

Storekeeper is a cross-platform desktop application built with [Tauri](https://tauri.app/) that tracks stamina resources for gacha games. The backend is a Rust workspace; the frontend is SolidJS with TanStack Start/Router/Query/Form.

## Prerequisites

| Tool | Details |
|------|---------|
| [Rust 1.95+](https://rustup.rs/) | 2024 edition; `rust-toolchain.toml` selects the stable channel with Clippy |
| Rust nightly toolchain | Used by `cargo +nightly fmt` for formatting only |
| [fnm](https://github.com/Schniz/fnm) | See `frontend/.node-version` for Node.js version |
| [pnpm](https://pnpm.io/) | See `frontend/package.json` `packageManager` field for version |
| [Vite+](https://viteplus.dev/) | `vp` CLI: frontend checks, fixes, tests, and dependency updates |
| [just](https://github.com/casey/just) | Command runner |
| [cargo-shear](https://github.com/Boshen/cargo-shear) | Finds unused Rust dependencies for `just lint` |
| [tauri-cli](https://v2.tauri.app/reference/cli/) | Tauri commands |
| [Platform deps](https://v2.tauri.app/start/prerequisites/) | OS-specific Tauri build dependencies |

Install or update both Rust toolchains with:

```bash
rustup toolchain install stable --profile minimal --component clippy
rustup toolchain install nightly --profile minimal --component rustfmt
```

`.rustfmt.toml` enables unstable options, so editor formatting must also run nightly rustfmt. For rust-analyzer, use this setting:

```json
{
  "rust-analyzer.rustfmt.overrideCommand": ["rustup", "run", "nightly", "rustfmt"]
}
```

## Commands

```bash
just dev      # Run tauri desktop app in dev mode
just lint     # Run clippy, check formatting, and find unused dependencies
just fix      # Lint and apply fixes + formatting
just test     # Run Rust tests
just doc      # Build Rust documentation, failing on rustdoc warnings
just audit    # Check dependency advisories, licenses, and sources
just check    # Run lint, test, doc, and audit
just check-msrv storekeeper-core # Check one workspace member on its declared rust-version
just lint-web # Lint, format check, and type check frontend code
just fix-web  # Lint and apply fixes + formatting for frontend code
just test-web # Run frontend tests
just bundle   # Create tauri release bundle
```

See the [justfile](justfile) for all available commands.

Never disable a lint rule to silence an error. If the same rule fires repeatedly, stop and ask how to proceed.

### Frontend

Run from the `frontend/` directory:

```bash
pnpm install  # Install dependencies, then compile i18n messages (postinstall)

# NOTE: dev server and production builds should use `just dev` and `just bundle`
```

Use `vp` (backed by pnpm) for frontend checks, fixes, tests, and dependency updates. Use `pnpm install` to install dependencies and `pnpm` or `pnpm exec` when `vp` does not provide the command. Do not use `npm` or `npx`.

## Localization

`locales/` has one catalog per supported locale, shared by the backend (tray labels, OS notifications) and the frontend (all UI text). Adding a string means adding one key to each locale file. Compiled message output for the frontend is generated and gitignored; `pnpm install` regenerates it.

## Configuration

Configuration files are loaded from:

| Platform | Config Directory |
|----------|----------------------------------------------|
| Windows  | `%APPDATA%\storekeeper\` |
| macOS    | `~/Library/Application Support/storekeeper/` |
| Linux    | `~/.config/storekeeper/` |

Config files (`config.toml` and `secrets.toml`) are auto-created with commented templates on first `just dev` run.

## Logging

Log lines go to stdout in a human-readable format and to `logs/` under the config
directory as one JSON object per line, rotated daily with seven files retained.
The settings page has two log buttons: **View Logs** opens the in-app viewer on
the current day's file, and **Open Log Folder** reveals the directory.

The **Log Level** dropdown applies without a restart. When `RUST_LOG` is set it
overrides the dropdown for the whole process, so saving settings does not replace
it.

## Continuous Integration

GitHub Actions runs Rust linting, Rust tests, and frontend linting for pull requests and pushes to `main` (`.github/workflows/`). Run `just lint`, `just doc`, `just test`, and `just lint-web` locally for the checks CI runs. Run `just test-web` for frontend tests. The Rust linting workflow also runs `just check-msrv` for every workspace member, so code must compile on the `rust-version` declared in `Cargo.toml`.

The `Bundle installers` workflow builds installers for every commit pushed or merged to `main` and uploads them as workflow run artifacts named `storekeeper-<platform>-<commit SHA>`:

- `linux-x86_64`: AppImage, deb, and rpm packages, built on GitHub's `ubuntu-latest` runner. They require a glibc version at least as new as that runner's.
- `macos-universal`: a universal (Apple Silicon and Intel) DMG.
- `windows-x86_64`: NSIS and MSI installers, plus the standalone `storekeeper.exe`.

Download them from the workflow run's summary page while signed in to GitHub. Downloads are zip files that do not preserve file permissions, so on Linux, run `chmod +x` on the AppImage after extracting it. The builds are unsigned, so Windows SmartScreen warns on first launch and macOS Gatekeeper blocks the app. On macOS, run `xattr -cr /Applications/Storekeeper.app` after copying the app from the DMG to remove the quarantine attribute.

## Further Reading

See [`docs/`](docs/README.md) for architecture and onboarding documentation:

- **[Architecture](docs/architecture/)** for system design, crate layout, data flow
- **[Onboarding](docs/onboarding/)** for environment setup and adding a new game
- **[Standards](.claude/skills/)** for Rust and frontend coding conventions (`rust-rules`, `solidjs-rules`). Each is a skill: a folder with a `SKILL.md` rules document and its references. The repository also stores these skills under `.agents/skills/`.
