# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project aims to follow [Semantic Versioning](https://semver.org/) once it reaches 1.0.

## [Unreleased]

### Fixed

- A canvas saved by a newer Argos is refused with a clear message instead of being read as the current format or reported as unreadable. Nothing writes over it, not even "keep this one" or the last good copy. Canvas files from 0.1.0 and 0.2.0 open as before.

## [0.2.0] - 2026-12-27

First release with binaries. The commands, the app and the file formats are the same as in 0.1.0.

### Added

- Binaries of `argos` and `argos-app` for Linux x86_64 (glibc 2.35 or newer) with `SHA256SUMS`, built from the tag by the release workflow.
- Installation from the release in both READMEs, with the system libraries the app needs.
- `CHANGELOG.md`, `CONTRIBUTING.md` and `SECURITY.md`.

### Changed

- The main README is in English. The Portuguese text moved to `README.pt-BR.md`.

## [0.1.0] - 2026-12-22

First version of Argos in Rust and gpui, for Linux (Wayland and X11). It was tagged without published binaries.

### Added

- **Adapters.** A versioned TOML contract in eight parts describes a command-line agent: how to start it, read its state, answer it, send a prompt and, optionally, switch its model. Contracts for Claude Code, Codex, Gemini CLI, OpenCode, agy and shell are built in, and files in `<config>/adapters` add or replace them, reloaded when they change.
- **Supervisor.** `argos serve` owns the agents' terminals, so closing the app does not end them. There is one per user, behind a Unix socket that only the owner can use. It keeps the screen and the scrollback of each agent and reads the state from the Hades-Core journal, the agent's session file, screen patterns and the process exit.
- **CLI.** `argos` recruits, lists, prompts, answers and dismisses agents (with 5 s to undo), switches models, and manages adapters, squads and proposals, with stable exit codes. `listar` and `estado` have `--json`.
- **App.** `argos-app` opens an infinite canvas where each agent is a node with its live terminal, next to a column with the decision box. It also has the screens to recruit, to focus on one agent, and for adapters, squads and history. `--demo` opens it with sample data, without a supervisor or agents.
- **Coordinator.** Requests to the team go to a coordinator agent, created on the first request. What it wants to change becomes a proposal and only runs after you accept it.
- **Squads.** Saved teams with a manifest and briefs, global or per project, summoned with an estimated cost. A member with `depende_de` waits for the declared deliverable.
- **Adapter test.** A trial agent checks an adapter's contract step by step and shows the cost at the end.
- **Canvas file.** The canvas is saved with a revision and an atomic write, next to the last good copy.

[Unreleased]: https://github.com/The-Hades-Organization/Argos/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/The-Hades-Organization/Argos/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/The-Hades-Organization/Argos/tree/v0.1.0
