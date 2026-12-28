# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project follows [Semantic Versioning](https://semver.org/) from 1.0.0 on.

## [Unreleased]

## [1.1.0] - 2026-12-28

The commands and the formats on disk are the same. To update, replace both binaries, `argos` and `argos-app`, and run `argos stop` when your agents can end: until then the old supervisor keeps running, without the coordinator's fixes.

### Added

- On the canvas: selection as in tldraw (click, **Shift**/**Ctrl** + click, a rectangle dragged on the background, **Ctrl+A**, **Esc**) and moving the whole selection; resizing agents and notes by their edges and corners, with the terminal size sent on release; **Delete**/**Backspace** dismisses and deletes the selection with a single 5 s undo; notes created at the mouse with **N**, edited in place, resized, deleted and linked to an agent. **[** collapses the coordinator's column into a strip that still counts who is waiting, remembered in `preferencias.json` (`column_collapsed`).
- Argos can run inside the Hades panel (`argos_app::embed`, the Hades-UI contract for embedded tools): no rail nor status bar of its own, the panel's theme, Brazilian Portuguese unless `ARGOS_LANG` or Settings say otherwise, its keys only while it has the focus, and the same supervisor as the app and the CLI.

### Changed

- An agent you dismiss leaves the canvas for History as soon as the 5 s to undo are over, instead of 10 minutes later. One that ends on its own or with an error still stays 10 minutes, now showing the last lines it left (the last frame of the alternate screen, which Claude Code clears on exit) or the reason it ended, never an empty black terminal; its **X** or **Delete** takes it off at once.
- Dragging the canvas background now selects. Pan with **Space** + drag, the middle button, the wheel or the hand tool (**H**).

### Fixed

- Closing the window, by the window manager or with the new **Ctrl+Q**, always ends the app: it saves the canvas, drops the connection to the supervisor and exits within 1.5 s even if something holds the shutdown. The supervisor and the agents keep running.
- The coordinator answers in the column. It started in the folder the app was opened from (often your home), where
  Claude Code asks "Trust this folder?" with the cursor on "No, exit"; Argos did not recognize that new text, showed the
  agent as idle, and the next request's Enter confirmed "No, exit". Now the start dialogs of Claude Code (trust in the
  folder, the mode without permissions, theme and login of the first run) reach the queue with their options and are
  answered with the arrow keys; prompts wait in a queue until the agent is ready; the coordinator works in
  `<state>/coordenador`; and the column shows the conversation read from its session file.
- "Ask the team" sends with Enter (Shift+Enter breaks the line; Ctrl+Enter still sends), and a click anywhere in a
  text box, its icon and padding included, gives it the keyboard; before, only a click on the line of text did, and
  what you typed next went to the shortcuts.
- A prompt to an agent in error, with its process alive, is delivered at once: another prompt is how an agent leaves
  an error, so it is not held in the queue.
- `argos conversation <agent>` prints an agent's conversation; `argos prompt` says when the prompt was queued.

## [1.0.1] - 2026-12-27

Fixes for 1.0.0. The commands and the formats on disk are the same. To update, replace both binaries, `argos` and `argos-app`, and run `argos stop` when your agents can end: until then the old supervisor keeps running, without what this version fixes in it.

### Security

- `serde_json` goes to 1.0.157, for [RUSTSEC-2026-0649](https://rustsec.org/advisories/RUSTSEC-2026-0649.html), [RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html) and [RUSTSEC-2026-0659](https://rustsec.org/advisories/RUSTSEC-2026-0659.html). The app, the CLI and the supervisor use it.
- The zbus 6 that the app uses for notifications goes to 6.9.0, which fixes [RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724.html). The zbus 5 that comes with the interface library has no fixed version and stays: another program on your session bus can still cut the app off from the bus ([#21](https://github.com/The-Hades-Organization/Argos/issues/21)).
- CI runs `cargo audit` every day and on each change of the dependencies. That zbus 5 is the only exception.

### Fixed

- The History keeps the start of the last answer of Claude Code and Codex agents, up to 300 characters in one line, with what looks like a password or token replaced by `***`. It always said that there was no summary. The text is stored in `historico.jsonl`, which from now on only you can read, and `--json` shows it in the new key `ultima_resposta`. Entries that are already in the History stay as they are ([#24](https://github.com/The-Hades-Organization/Argos/issues/24)).
- Questions with options from Codex, and single questions with options from Gemini CLI, reach the queue. They were checked against the sample screens in the code of those programs, not with the programs running. Those of Claude Code and OpenCode still have to be answered in the terminal ([#25](https://github.com/The-Hades-Organization/Argos/issues/25)).
- When the options of a question change on the screen, the queue shows the new ones.
- A question from Codex or Gemini CLI whose text has the words of a permission request no longer reaches the queue as a permission. There, allowing it could pick the highlighted answer.
- "Recruit again" resumes the conversation of a Codex agent, when only one conversation started in its folder while it ran and no other Codex of Argos was there. Otherwise it starts a new one, as before. While the agent has no conversation yet, one that you start outside Argos in the same folder can be taken for its own ([#26](https://github.com/The-Hades-Organization/Argos/issues/26)).
- The context and the state of a Codex agent no longer come from a Codex that runs in another folder.
- The cost of the day, and the limit that warns about it, include the coordinator while it runs, and after it ends until you close the app. An agent that ended on another day and is still on the canvas no longer counts ([#27](https://github.com/The-Hades-Organization/Argos/issues/27)).

### Changed

- The READMEs open with what Argos is and the first steps, and say what each built-in adapter recognizes, which ones report the cost, and what was not tested.

## [1.0.0] - 2026-12-27

The first stable version, with the code of 1.0.0-rc.3. From here on, every 1.x keeps your scripts, adapters, squads and saved state working, as [COMPATIBILITY.md](https://github.com/The-Hades-Organization/Argos/blob/main/COMPATIBILITY.md) says. The items below are what changed since 0.3.1.

### Added

- `--json` has codes in English that do not change with the language: `state`, `reason`, `source`, `kind`, `choice`, `action`, `target` and `scope`. The keys and values that were there stay.
- [COMPATIBILITY.md](https://github.com/The-Hades-Organization/Argos/blob/main/COMPATIBILITY.md): what 1.x keeps and what can change.

### Changed

- The app and `argos squad show` say that the budget of a squad (`orcamento`) is only a reference. It never limited anything, although the app said "up to US$ 5.00".
- [SECURITY.md](https://github.com/The-Hades-Organization/Argos/blob/main/SECURITY.md) and the READMEs say in full what the approval does not hold, and what you can do about it. Only the latest 1.x release receives security fixes, and the way to report a problem in private without the GitHub form is explained.

### Fixed

- An agent that failed while the app was closed, or before it reconnected, comes back as ended, and not with a "Dismiss" that the supervisor refuses.
- The banner no longer covers the title of the first group on the canvas.
- In a narrow window, the focus header shows the whole state of an ended agent and of one that waits for you.
- Texts that were cut or repeated in the focus header, in Squads, in the search of History and in Adapters, and words that stayed in Portuguese in the English screens and in the demo.

### Known limits

- Argos asks for your approval; it does not isolate. An agent can still act through a program that already runs outside Argos, such as your systemd. After a `kill -9` of the supervisor, a program that an agent left behind and that dropped its environment counts as yours with the next supervisor. See [the limits](https://github.com/The-Hades-Organization/Argos/blob/main/SECURITY.md#limits).
- The budget of a squad is not enforced: Argos does not stop or warn above it.
- Linux x86_64 only.
- The app uses versions of zbus with [RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724.html): another program on your session bus can cut the app off from the bus. The CLI and the supervisor do not use zbus. 1.0.1 is planned to update what already has a fixed version ([#21](https://github.com/The-Hades-Organization/Argos/issues/21)).

### Upgrading from 0.3.x

1. Replace both binaries, `argos` and `argos-app`. From 1.0.0-rc.3 the code is the same, and only the version changes.
2. Run `argos stop` when your agents can end, and open the app again. A supervisor that is already running keeps working with the new binaries, but without the fixes of the new version. If it is 0.3.0 or older, do not wait long: it does not have the security fix of [0.3.1](https://github.com/The-Hades-Organization/Argos/releases/tag/v0.3.1).

- **Files.** The canvas, history, preferences, squads, squad waits and adapters are read as they are. There is nothing to convert.
- **Scripts.** The commands, options, exit codes and `--json` keys of 0.3.x are the same. Prefer the new codes to the texts, which follow the language. Since 0.3.1, a command that runs inside an agent, or in a terminal opened in Argos, proposes and waits for you: to act at once, run it in a terminal outside Argos.
- **From 0.2.0.** Read also [Upgrading from 0.2.0](https://github.com/The-Hades-Organization/Argos/blob/main/CHANGELOG.md#upgrading-from-020).
- **Going back.** It is not promised.

## [1.0.0-rc.3] - 2026-12-27

The third candidate for 1.0. To update from 1.0.0-rc.2, replace both binaries and run `argos stop` when your agents can end. The formats on disk and the commands are the same. Both fixes are for defects that 0.3.1 has too.

### Changed

- The budget of a squad (`orcamento`) never limited anything: Argos did not stop or warn when the cost went over it, although the app said "up to US$ 5.00". The app now says "budget US$ 5.00, not a limit", and `argos squad show`, the READMEs and the squad format say that it is only a reference. Nothing is enforced, as before.
- The READMEs link to the page of Argos, [argos-hades.vercel.app](https://argos-hades.vercel.app).

### Fixed

- An agent that failed while the app was closed came back as an error that waits for you, with a "Dismiss" that the supervisor refused, since the agent had already ended. The same could happen when the app reconnected. It now comes back as ended and leaves the canvas for the History after 10 minutes. An agent with an error that is still running keeps "Dismiss". With a supervisor from before 0.3.1, this fix only works after `argos stop`.

## [1.0.0-rc.2] - 2026-12-27

The second candidate for 1.0. To update from 1.0.0-rc.1, replace both binaries and run `argos stop` when your agents can end. The formats on disk and the commands are the same.

### Changed

- [SECURITY.md](https://github.com/The-Hades-Organization/Argos/blob/main/SECURITY.md#limits) and the READMEs say it in full: the approval does not hold an agent that acts through any program that already runs outside Argos and can start a command with your account, and not only the user's systemd. They also say what you can do about it. This limit is not new: 0.3.1 and 1.0.0-rc.1 have it too.

### Fixed

- The canvas is framed below the banner: the group selector no longer covers the title of the first group.
- In a narrow window, the focus header shows the whole state of an ended agent and of one that waits for you.
- The coordinator and the roles of the demo have English names in the English screens.

## [1.0.0-rc.1] - 2026-12-27

The candidate for 1.0. What 1.x keeps is in [COMPATIBILITY.md](https://github.com/The-Hades-Organization/Argos/blob/main/COMPATIBILITY.md). To update, replace both binaries and run `argos stop` when your agents can end. Files saved by 0.2.0 and later are read as they are.

### Added

- `--json` has codes in English that do not change with the language: `state`, `reason`, `source`, `kind`, `choice`, `action`, `target` and `scope`. The keys and values that were there stay.

### Fixed

- Words that stayed in Portuguese in the English screens: the link to set up a program in Recruit, the state of a squad proposal and the source of an adapter signal.
- In Squads, the button to summon left the task panel, the worktree label was repeated and the frame line crossed the title.
- Texts that were cut in the focus header, in the search of History and in the parts an adapter does not declare.

## [0.3.1] - 2026-12-27

A security release. Versions 0.1.0, 0.2.0 and 0.3.0 are affected: update, and run `argos stop` when your agents can end, because a supervisor that is already running stays on the old version until then.

### Security

- A program inside an agent could act as the owner: accept proposals, recruit and dismiss agents, answer permission requests and write in terminals without your approval. Only the coordinator was held to proposals. Any other agent, and a terminal opened in Argos, was the owner just by running `argos`. The coordinator could get there too, with a command started apart from it (`setsid -f`, `nohup`, a double fork) or sent with `argos prompt` to another agent. Now whatever runs below the supervisor is inside, also after its parent ends, and a client whose origin cannot be determined is not the owner. No use of it is known. It was found in our own audit.
- What remains: every agent has your user account, so a program that acts through something outside Argos (the user's systemd, for example), or that ends the supervisor by force, is not covered. See [SECURITY.md](https://github.com/The-Hades-Organization/Argos/blob/main/SECURITY.md#limits).
- Ending an agent checks that the process is still the same one before the forced end.

### Changed

- What runs inside an agent proposes, and you decide, for every agent and not only for the coordinator. This includes the terminals you open in Argos: for a command to act at once, run it in a terminal outside Argos or use the app.
- `argos stop` also ends what the agents left running in the background.
- `argos prompt` from inside an agent is refused while the other one is starting or shows a request for you.
- `argos stop` and `argos squad retire` from inside any agent are refused, as they already were from the coordinator.

### Fixed

- **Tab** reaches the buttons, the options of a decision and the rail, with the focus ring, and **Enter** on one of them only presses it. Before, Enter answered the agent of the open decision, whatever had the focus.
- A squad member is not lost when the supervisor goes down between registering it and opening its terminal: it starts when the supervisor is back. If that happens twice, it waits for you to recruit it again, and says so.
- `argos recruit --name <name> --dir <folder>` uses that folder when it brings back a squad member that went down with the supervisor. A relative `--dir` starts from the folder where you run the command.
- Two windows, or two choices in a row, no longer erase each other's preferences.
- Agents no longer get the `ARGOS_LANG` of whoever started the supervisor. The `argos` commands they run follow Settings.

## [0.3.0] - 2026-12-27

The app and the CLI are now in English, with Brazilian Portuguese to choose. See [Upgrading from 0.2.0](#upgrading-from-020).

### Added

- **Language.** English by default, and Brazilian Portuguese in Settings or with `ARGOS_LANG=pt-BR`. The choice in Settings is the same for the app, the CLI, the supervisor and the coordinator's brief.
- **Settings screen** (at the foot of the rail): theme, motion, the coordinator's adapter, the language and a daily cost limit that warns in the status bar. The choices are applied and saved at once in `<state>/preferencias.json`, next to what 0.2.0 already kept there.

### Changed

- Commands, options and their values have English names: `argos list`, `argos recruit --model`, `argos adapters test`, `argos answer <agent> allow`. The Portuguese names of 0.2.0 are still accepted, and are no longer in `--help`. The same goes for the options of `argos-app` (`--theme`, `--gallery`, `--size`, `--scroll`).
- The descriptions of the commands in the built-in adapters are in English in the TOML files, and shown in the language you picked.
- **Ctrl+Shift+T** remembers the theme for the next time the app opens.
- `ARGOS_MOVIMENTO=0` also stops the pulse of who waits for you and the spinners inside buttons and lists.
- A squad member waiting for a deliverable (`depende_de`) survives a supervisor crash. If the deliverable is there, the member is recruited as soon as the supervisor is back. If the agent that owed it went down too, the wait stays for 24 h, says so, and goes on when that agent is recruited again, from the canvas or with `argos recruit --name` and the name the wait shows. It gets the same folder and brief, unless it resumes its session. `argos stop` cancels the waits, which are kept in `<state>/convocacoes.json`.

### Fixed

- A `preferencias.json` that cannot be read is left alone instead of being replaced.
- Reopening the app brings back each terminal's scrollback (up to 5000 lines), not only the visible screen. It needs the supervisor of this version; with an older one still running, the terminals come back as before. An agent that is on the alternate screen (a full-screen editor, for example) comes back without it.
- `argos screen <agent> --lines N` reads the scrollback when N is larger than the screen, as the README said.
- A canvas saved by a newer Argos is refused with a clear message instead of being read as the current format or reported as unreadable. Nothing writes over it, not even "keep this one" or the last good copy. Canvas files from 0.1.0 and 0.2.0 open as before.

### Upgrading from 0.2.0

1. Replace both binaries, `argos` and `argos-app`.
2. Run `argos stop` when your agents can end, and open the app again. A supervisor of 0.2.0 that is still running keeps working, but in Portuguese and without the fixes for the waits and the scrollback.
3. For Portuguese, pick it in Settings or set `ARGOS_LANG=pt-BR`.

- **Scripts.** The old commands, options and values still work. The keys of `--json` are the same, but texts inside the values follow the language, and so do the messages: for example, `origem` in `argos adapters list --json` is now `built-in` instead of `de fábrica`. A script that reads these texts needs Portuguese chosen in Settings (`"language": "pt-BR"` in `<state>/preferencias.json`) to see what 0.2.0 printed. `ARGOS_LANG=pt-BR` does it for the command alone, not for what a supervisor that is already running writes. Exit codes are the same.
- **Files.** Everything 0.2.0 saved is read: canvas, history, preferences, squads and your adapters. What was written in Portuguese, such as an old reason in the history, stays as it is.
- **Going back.** 0.2.0 opens the canvas saved by this version.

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

[Unreleased]: https://github.com/The-Hades-Organization/Argos/compare/v1.1.0...HEAD
[1.1.0]: https://github.com/The-Hades-Organization/Argos/compare/v1.0.1...v1.1.0
[1.0.1]: https://github.com/The-Hades-Organization/Argos/compare/v1.0.0...v1.0.1
[1.0.0]: https://github.com/The-Hades-Organization/Argos/compare/v1.0.0-rc.3...v1.0.0
[1.0.0-rc.3]: https://github.com/The-Hades-Organization/Argos/compare/v1.0.0-rc.2...v1.0.0-rc.3
[1.0.0-rc.2]: https://github.com/The-Hades-Organization/Argos/compare/v1.0.0-rc.1...v1.0.0-rc.2
[1.0.0-rc.1]: https://github.com/The-Hades-Organization/Argos/compare/v0.3.1...v1.0.0-rc.1
[0.3.1]: https://github.com/The-Hades-Organization/Argos/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/The-Hades-Organization/Argos/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/The-Hades-Organization/Argos/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/The-Hades-Organization/Argos/tree/v0.1.0
