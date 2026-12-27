# Argos

**English** · [Português (Brasil)](README.pt-BR.md)

Argos: the Hades agent canvas, rewritten in Rust. See it at [argos-hades.vercel.app](https://argos-hades.vercel.app).

## Crates

- `crates/argos-core`: business rules, no interface.
- `crates/argos-cli`: the `argos` binary (clap): the CLI and the session supervisor (`argos serve`).
- `crates/argos-sessao`: supervisor client, without gpui (used by the app and the CLI).
- `crates/argos-app`: exported gpui view and the `argos-app` binary.

## Install

### From the release

The [releases](https://github.com/The-Hades-Organization/Argos/releases) carry both binaries for Linux x86_64:

```sh
V=1.0.0
P=argos-$V-x86_64-unknown-linux-gnu
curl -fLO "https://github.com/The-Hades-Organization/Argos/releases/download/v$V/$P.tar.gz"
curl -fLO "https://github.com/The-Hades-Organization/Argos/releases/download/v$V/SHA256SUMS"
sha256sum --check SHA256SUMS
tar -xzf "$P.tar.gz"
install -Dm755 -t ~/.local/bin "$P/argos" "$P/argos-app"     # any folder on the PATH
argos --version     # argos 1.0.0
```

If the shell does not find `argos`, `~/.local/bin` is not on your `PATH` yet: add it, or log in again on Ubuntu.

The binaries are built on Ubuntu 22.04 and need glibc 2.35 or newer. The CLI and the supervisor need nothing else. The app also
loads xcb, xkbcommon (with its X11 part), the Wayland client and the Vulkan loader from the system, and needs a Vulkan
driver and a font. On Ubuntu 22.04 (`mesa-vulkan-drivers` covers AMD and Intel; NVIDIA has its own driver):

```sh
sudo apt install libxcb1 libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libvulkan1 mesa-vulkan-drivers fonts-dejavu-core
```

On Arch: `libxcb libxkbcommon libxkbcommon-x11 wayland vulkan-icd-loader` and your card's Vulkan driver. If the app does
not open, `ldd "$(command -v argos-app)" | grep "not found"` shows what is missing (it does not list the
Wayland client and Vulkan, which the app opens at run time).

### From the source

You need [rustup](https://rustup.rs) (`rust-toolchain.toml` picks the Rust version) and, for the app, the libraries that
`scripts/linux-deps.sh` installs on Debian and Ubuntu.

```sh
cargo install --locked --path crates/argos-cli     # `argos` binary: CLI and supervisor
cargo install --locked --path crates/argos-app     # `argos-app` binary: the canvas
```

Keep the two binaries in the same folder, or `argos` on the `PATH`: the app starts the supervisor (`argos serve`) when it
does not find one alive.

## Use the app

```sh
argos-app                 # opens the canvas on the real supervisor (starts one if needed)
argos-app --demo          # fake data, no supervisor or agents: for getting to know the screens
```

- **R** opens Recruit: two letters filter the type, **Enter** recruits with the fields of the last agent of
  that type in the project, **Tab** edits first.
- Each agent is a node with its own terminal. Clicking the terminal gives it the keyboard (all keys go to the agent,
  including **Esc**); **Ctrl+]** gives the keyboard back to the canvas. **P** opens the prompt field of the selected
  node (**Enter** breaks the line, **Ctrl+Enter** sends, **Esc** closes).
- The decision box, in the left column, gathers everyone waiting for you: **J**/**K** move, **Enter** accepts the
  recommended option, **1** to **9** choose an option. **T** opens the terminal of the agent behind the decision.
- **F** opens the agent in focus (full screen); **Esc** goes back to the canvas with the same framing. In focus, **D**
  dismisses the agent (5 s to undo).
- Dragging the background pans; **Ctrl** + wheel (or pinch) zooms; dragging a node's header moves the node.
- "Ask the team", at the top of the column, goes to the coordinator. It is created on the first request
  (`claude-code` adapter, or the one chosen in Settings or in `ARGOS_COORDENADOR`), and not before: opening the app does not start a paid
  agent. Its cost appears separately in the bar.
- **Adapters** (in the rail) shows the contract of each adapter, reloads when the file changes and tests it
  (**T**): a trial agent starts separately, the contract steps appear one by one and the cost comes at the end; **Esc**
  stops the test.
- **Squads**: **S** opens the palette; choosing a squad and dropping it on the board asks for the task; the confirmation
  shows the estimated cost before summoning. The manifest's `orcamento` (budget, in US$) is only shown: Argos does not
  stop or warn when the cost goes over it. Members with `depende_de` (depends on) wait for the declared deliverable
  (the file must exist and not be empty). The wait survives a supervisor crash: if the agent that owes the deliverable went
  down with it, recruit it again within 24 h. `argos stop` cancels the waits.
- **Settings** (at the foot of the rail) has the theme, the motion, the coordinator's adapter, a daily cost limit, which
  only warns in the status bar, and the language. **Up**/**Down** move between rows and **Left**/**Right** change the
  choice, applied and saved at once in `<state>/preferencias.json`. `--theme`, `ARGOS_COORDENADOR`,
  `ARGOS_MOVIMENTO=0` and `ARGOS_LANG` win over the file (in the supervisor, the file wins over
  `ARGOS_LANG`).

The canvas is stored in `<Argos state>/canvas.json` (with the last good copy next to it) and the history in
`<state>/historico.jsonl`. Folders: `ARGOS_CONFIG_DIR` (default `~/.config/argos`) and `ARGOS_STATE_DIR` (default
`~/.local/state/argos`). The canvas file carries a format number: a file saved by a newer Argos is refused and never
overwritten.

### Language

The app and the CLI start in English. For Brazilian Portuguese, pick it in **Settings**, or set `ARGOS_LANG=pt-BR` for
one command or for the whole session. The choice in Settings also applies to the CLI, to the supervisor and to the brief
of the next coordinator. The supervisor answers every client in one language: the one chosen in Settings or, if there is
none, the `ARGOS_LANG` it was started with. Commands and options are the same in both languages, and the Portuguese
names that 0.2.0 had (`argos listar`, `argos adaptadores testar`, `--texto`) still work. The names inside files
(`depende_de`, the sections of a squad brief, the keys of `--json`) do not change with the language.

## Supervisor and CLI

The supervisor (`argos serve`) owns the agents' terminals: it opens the PTYs, keeps the screen and scrollback of each
one, reads the state (Hades-Core journal, session file, screen patterns and process exit) and delivers everything to
the app and the CLI through a Unix socket that only the owner can use (`<Argos state>/argos.sock`). Closing the app does
not bring down any agent; stopping the supervisor ends them all, with the reason.

```sh
argos serve                      # starts detached from the terminal (log in <state>/argos-serve.log)
argos serve --foreground         # runs in this terminal
argos stop                       # ends the supervisor and the agents
```

The CLI starts the supervisor by itself when a command needs it (`recruit`, `coordinator`, `summon`).

```sh
argos recruit claude-code --dir ~/proj --model sonnet --prompt "review PR 12"
argos recruit shell --prompt -  < script.txt     # `-` reads from standard input
argos list [--json]
argos state <agent> [--json]    # state, pending request and numbered options
argos screen <agent> [--lines 20]
argos prompt <agent> "text"
argos answer <agent> recommended | 2 | allow | always | deny | approve | decline
argos answer <agent> --text "blue"           # question with a free-text answer
argos dismiss <agent>           # 5 s to undo
argos undo [token]
argos switch-model <agent> opus
argos frame agent|project|summons <id>
argos adapters list | test <id>
argos squad list | show <id> | save <folder> | retire <id> | summon <id> --task "…"
argos coordinator [--adapter claude-code]       # only one alive; --show-brief prints the brief
argos proposal list | decide <id> accept|change|cancel [--text …]
argos proposal recruit <type> --count 3 --cost 2.5 | dismiss … | frame … | summon … | save-squad …
```

`<agent>` accepts the session id, the node name or the beginning of either. Exit codes: 0 ok, 1 failure, 2 invalid
usage, 3 supervisor down, 4 not found, 5 refused (the adapter does not declare it, the window expired, only the owner
can do it). What scripts can count on, with the codes in `--json`: [COMPATIBILITY.md](COMPATIBILITY.md).

Supervisor rules:

- **One per user.** The pidfile (`<state>/argos-serve.pid`) stays locked while the supervisor is alive. A free lock means
  a dead supervisor; a held lock with a silent socket means a supervisor that does not respond (the agents stay alive).
- **Terminal size.** The PTY has one size, that of the last client that asked for `redimensionar` (resize) among the
  connected ones (the app asks when a terminal gains focus); when that client leaves, the previous one's size returns.
  Each client asks for the visible section in its own size: extra lines come from the scrollback (10 thousand lines per
  agent).
- **Who proposes.** The supervisor checks the process of whoever connects (`SO_PEERCRED`). If it runs inside an agent
  (the coordinator, another agent, a terminal opened in Argos), everything that changes the canvas or the disk
  (recruiting, dismissing, framing, saving or summoning a squad) becomes a proposal in the decision box and only runs
  after **Accept**. Answering pending requests, writing to another agent's terminal, sending a prompt to an agent that
  is starting or waits for you, retiring a squad, `argos stop`, switching models and deciding proposals are refused. For
  a command to act at once, run it in a terminal outside Argos. This asks for your approval; it does not hold a program
  that wants to go around it. Known ways stay open, among them running the command through any program that already runs
  outside Argos and can start a command with your account (your systemd with `systemd-run --user`, cron or atd, D-Bus,
  an open tmux or screen, an MCP server started before), and killing the supervisor (`kill -9`) to act with the next
  one. For an agent you do not trust, run Argos in another user account, a container or a virtual machine. More in [the
  limits](SECURITY.md#limits).
- **Background processes** that an agent leaves running stay under the supervisor and end with `argos stop`.
- **Adapter reload.** The `<config>/adapters` folder is checked every second. Read state, Answer, Commands, Cost and
  context and Switch model apply at once to live agents; Identity, Start and Send prompt apply to the next recruits. If a
  version does not load, live agents stay on the last valid one, and the app receives the error.
- **A slow client** does not block anyone: each client has a limited queue; when it is full, messages are dropped and
  the client receives `ressincronizar` (resync). An agent that crashes does not bring down the others.
- **Hades-Core.** With a work root, the supervisor writes `argos.*` to the journal and registers the agent in
  `<orch>/agents/argos-<session>.json` (`"origem": "argos"`, without `worktree`, so that the hook does not divert the
  journal of other sessions in the same directory).

## Status

Version 1.0.0, with binaries for Linux x86_64. What every 1.x keeps is in [COMPATIBILITY.md](COMPATIBILITY.md), and how
to update is in the [changelog](CHANGELOG.md#upgrading-from-03x). The interface and the CLI are in English,
with Brazilian Portuguese to choose. The core (`argos-core`) has the adapter contract (eight parts, with the built-in ones
for Claude Code, Codex, Gemini CLI, OpenCode, agy and shell), the agent state machine and the readers of the three
sources, the responder, the canvas model and file, squads and summoning, and the supervisor protocol. The supervisor,
the CLI and the client (`argos-sessao`) have integration tests on real PTYs. The app opens on the real supervisor: the
canvas, the terminals, the decision box, focus, Recruit, Adapters (with testing through the supervisor and reload),
Squads (summoning that waits for `depende_de`), History and Settings read and write through the supervisor and the
disk, off the interface thread. There are gpui interaction tests (keyboard and mouse) and end-to-end tests of the app
with the supervisor in temporary folders.

Known limits:

- Argos is not isolation. Every agent runs with your user account: it can write Argos's files, end the supervisor, or
  act through a program outside Argos. See [SECURITY.md](SECURITY.md#limits).
- After a `kill -9` of the supervisor, a program that an agent left behind and that dropped its environment counts as
  yours with the next supervisor.
- Linux x86_64 only: there are no binaries for other systems or architectures, and Argos is not tested on them.
- The budget of a squad (`orcamento`) is only a reference: Argos does not stop or warn above it.
- The coordinator needs the `claude-code` adapter to be available (or another one chosen in Settings or in
  `ARGOS_COORDENADOR`); without it, the column says why and the rest of the app works.
- The component gallery (`argos-app --gallery`, for development) has its sample data in Portuguese.
- Not available: sending a prompt by argument (recreating the process on each prompt; no built-in adapter uses it),
  access from a phone and the herdr backend.

## Relationship with Hades-Skill

This is part of the Rust rewrite of the [Hades-Skill](https://github.com/The-Hades-Organization/Hades-Skill) tools. Hades-Skill remains the source until the cutover, when it starts calling the binary.

## License

GPL-3.0. See `LICENSE`.
