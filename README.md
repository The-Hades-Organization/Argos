# Argos

**English** · [Português (Brasil)](README.pt-BR.md)

Argos: the Hades agent canvas, rewritten in Rust.

## Crates

- `crates/argos-core`: business rules, no interface.
- `crates/argos-cli`: the `argos` binary (clap): the CLI and the session supervisor (`argos serve`).
- `crates/argos-sessao`: supervisor client, without gpui (used by the app and the CLI).
- `crates/argos-app`: exported gpui view and the `argos-app` binary.

## Install

### From the release

The [releases](https://github.com/The-Hades-Organization/Argos/releases) carry both binaries for Linux x86_64:

```sh
V=0.2.0
P=argos-$V-x86_64-unknown-linux-gnu
curl -fLO "https://github.com/The-Hades-Organization/Argos/releases/download/v$V/$P.tar.gz"
curl -fLO "https://github.com/The-Hades-Organization/Argos/releases/download/v$V/SHA256SUMS"
sha256sum --check SHA256SUMS
tar -xzf "$P.tar.gz"
install -Dm755 -t ~/.local/bin "$P/argos" "$P/argos-app"     # any folder on the PATH
argos --version     # argos 0.2.0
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

- **R** opens Recrutar (recruit): two letters filter the type, **Enter** recruits with the fields of the last agent of
  that type in the project, **Tab** edits first.
- Each agent is a node with its own terminal. Clicking the terminal gives it the keyboard (all keys go to the agent,
  including **Esc**); **Ctrl+]** gives the keyboard back to the canvas. **P** opens the prompt field of the selected
  node (**Enter** breaks the line, **Ctrl+Enter** sends, **Esc** closes).
- The decision box, in the left column, gathers everyone waiting for you: **J**/**K** move, **Enter** accepts the
  recommended option, **1** to **9** choose an option. **T** opens the terminal of the agent behind the decision.
- **F** opens the agent in focus (full screen); **Esc** goes back to the canvas with the same framing. In focus, **D**
  dismisses the agent (5 s to undo).
- Dragging the background pans; **Ctrl** + wheel (or pinch) zooms; dragging a node's header moves the node.
- "Peça ao time" (ask the team), at the top of the column, goes to the coordinator. It is created on the first request
  (`claude-code` adapter, or the one in `ARGOS_COORDENADOR`), and not before: opening the app does not start a paid
  agent. Its cost appears separately in the bar.
- **Adaptadores** (adapters, in the rail) shows the contract of each adapter, reloads when the file changes and tests it
  (**T**): a trial agent starts separately, the contract steps appear one by one and the cost comes at the end; **Esc**
  stops the test.
- **Squads**: **S** opens the palette; choosing a squad and dropping it on the board asks for the task; the confirmation
  shows the estimated cost before summoning. Members with `depende_de` (depends on) wait for the declared deliverable
  (the file must exist and not be empty).

The canvas is stored in `<Argos state>/canvas.json` (with the last good copy next to it) and the history in
`<state>/historico.jsonl`. Folders: `ARGOS_CONFIG_DIR` (default `~/.config/argos`) and `ARGOS_STATE_DIR` (default
`~/.local/state/argos`). The canvas file carries a format
number: a file saved by a newer Argos is refused and never overwritten.

## Supervisor and CLI

The supervisor (`argos serve`) owns the agents' terminals: it opens the PTYs, keeps the screen and scrollback of each
one, reads the state (Hades-Core journal, session file, screen patterns and process exit) and delivers everything to
the app and the CLI through a Unix socket that only the owner can use (`<Argos state>/argos.sock`). Closing the app does
not bring down any agent; stopping the supervisor ends them all, with the reason.

```sh
argos serve                      # starts detached from the terminal (log in <state>/argos-serve.log)
argos serve --primeiro-plano     # runs in this terminal
argos parar                      # ends the supervisor and the agents
```

The CLI starts the supervisor by itself when a command needs it (`recrutar`, `coordenador`, `convocar`).

```sh
argos recrutar claude-code --dir ~/proj --modelo sonnet --prompt "review PR 12"
argos recrutar shell --prompt -  < roteiro.txt     # `-` reads from standard input
argos listar [--json]
argos estado <agent> [--json]    # state, pending request and numbered options
argos tela <agent> [--linhas 20]
argos prompt <agent> "text"
argos responder <agent> recomendada | 2 | permitir | sempre | negar | aprovar | recusar
argos responder <agent> --texto "blue"           # question with a free-text answer
argos dispensar <agent>          # 5 s to undo
argos desfazer [token]
argos trocar-modelo <agent> opus
argos enquadrar agente|projeto|convocacao <id>
argos adaptadores listar | testar <id>
argos squad listar | mostrar <id> | salvar <folder> | aposentar <id> | convocar <id> --tarefa "…"
argos coordenador [--adaptador claude-code]       # only one alive; --mostrar-brief prints the brief
argos proposta listar | decidir <id> aceitar|mudar|cancelar [--texto …]
argos proposta recrutar <type> --quantos 3 --custo 2.5 | dispensar … | enquadrar … | convocar … | salvar-squad …
```

`<agent>` accepts the session id, the node name or the beginning of either. Exit codes: 0 ok, 1 failure, 2 invalid
usage, 3 supervisor down, 4 not found, 5 refused (the adapter does not declare it, the window expired, only the owner
can do it).

Supervisor rules:

- **One per user.** The pidfile (`<state>/argos-serve.pid`) stays locked while the supervisor is alive. A free lock means
  a dead supervisor; a held lock with a silent socket means a supervisor that does not respond (the agents stay alive).
- **Terminal size.** The PTY has one size, that of the last client that asked for `redimensionar` (resize) among the
  connected ones (the app asks when a terminal gains focus); when that client leaves, the previous one's size returns.
  Each client asks for the visible section in its own size: extra lines come from the scrollback (10 thousand lines per
  agent).
- **Coordinator.** The supervisor checks the process of whoever connects (`SO_PEERCRED`): if it descends from the
  coordinator's process, everything that changes the canvas or the disk (recruiting, dismissing, framing, saving or
  summoning a squad) becomes a proposal in the decision box and only runs after **Aceitar** (accept). Answering pending
  requests, writing to another agent's terminal, switching models and deciding proposals are refused. `ARGOS_SESSAO` and
  `ARGOS_PAPEL` go into the agents' environment only as information.
- **Adapter reload.** The `<config>/adapters` folder is checked every second. Ler estado (read state), Responder
  (answer), Comandos (commands), Custo e contexto (cost and context) and Trocar modelo (switch model) apply at once to
  live agents; Identidade (identity), Iniciar (start) and Mandar prompt (send prompt) apply to the next recruits. If a
  version does not load, live agents stay on the last valid one, and the app receives the error.
- **A slow client** does not block anyone: each client has a limited queue; when it is full, messages are dropped and
  the client receives `ressincronizar` (resync). An agent that crashes does not bring down the others.
- **Hades-Core.** With a work root, the supervisor writes `argos.*` to the journal and registers the agent in
  `<orch>/agents/argos-<session>.json` (`"origem": "argos"`, without `worktree`, so that the hook does not divert the
  journal of other sessions in the same directory).

## Status

Version 0.2.0, the first with published binaries, for Linux x86_64. Argos is pre-1.0: commands and file formats can still
change between versions, and [CHANGELOG.md](CHANGELOG.md) says what did. The interface and the CLI are in Brazilian
Portuguese. The core (`argos-core`) has the adapter contract (eight parts, with the built-in ones
for Claude Code, Codex, Gemini CLI, OpenCode, agy and shell), the agent state machine and the readers of the three
sources, the responder, the canvas model and file, squads and summoning, and the supervisor protocol. The supervisor,
the CLI and the client (`argos-sessao`) have integration tests on real PTYs. The app opens on the real supervisor: the
canvas, the terminals, the decision box, focus, Recrutar, Adaptadores (with testing through the supervisor and reload),
Squads (summoning that waits for `depende_de`) and Histórico (history) read and write through the supervisor and the
disk, off the interface thread. There are gpui interaction tests (keyboard and mouse) and end-to-end tests of the app
with the supervisor in temporary folders.

Known limits:

- The `depende_de` wait lives in the supervisor's memory: if it crashes midway, the members that were waiting are not
  created; the summoning disappears from the strip and you have to summon again.
- When you reopen the app, each terminal comes back with the visible screen (the section the supervisor keeps); earlier
  scrollback stays in the supervisor (`argos tela <agent> --linhas N`), but it is not repainted in the app.
- The coordinator needs the `claude-code` adapter to be available (or `ARGOS_COORDENADOR`); without it, the column says
  why and the rest of the app works.
- Configuração (settings, in the rail) has no screen yet.
- Not available: sending a prompt by argument (recreating the process on each prompt; no built-in adapter uses it),
  access from a phone and the herdr backend.

## Relationship with Hades-Skill

This is part of the Rust rewrite of the [Hades-Skill](https://github.com/The-Hades-Organization/Hades-Skill) tools. Hades-Skill remains the source until the cutover, when it starts calling the binary.

## License

GPL-3.0. See `LICENSE`.
