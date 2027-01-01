# Argos

**English** · [Português (Brasil)](README.pt-BR.md)

Argos is a Linux desktop app for people who run several command-line coding agents at once. Each agent has its live
terminal on one canvas, and the requests that Argos recognizes go to a single queue, where you answer them without looking
for the right terminal. A supervisor in the background owns the terminals, so closing the app does not end the agents,
and the `argos` command recruits, lists and answers them from a shell or a script.

It comes with adapters for Claude Code, Codex, Gemini CLI, OpenCode, agy and any shell, and takes other command-line
agents through a TOML file. What it recognizes in each one is in [Agents and adapters](#agents-and-adapters). It is part of the Hades tools
and also works without them.

See it at [argos-hades.vercel.app](https://argos-hades.vercel.app).

If this tool is useful to you, consider leaving a ⭐: it helps other people find it.

## Install

### From the release

The [releases](https://github.com/The-Hades-Organization/Argos/releases) carry both binaries for Linux x86_64:

```sh
V=1.1.0
P=argos-$V-x86_64-unknown-linux-gnu
curl -fLO "https://github.com/The-Hades-Organization/Argos/releases/download/v$V/$P.tar.gz"
curl -fLO "https://github.com/The-Hades-Organization/Argos/releases/download/v$V/SHA256SUMS"
sha256sum --check SHA256SUMS
tar -xzf "$P.tar.gz"
install -Dm755 -t ~/.local/bin "$P/argos" "$P/argos-app"     # any folder on the PATH
argos --version     # argos 1.1.0
```

If the shell does not find `argos`, `~/.local/bin` is not on your `PATH` yet: add it, or log in again on Ubuntu.

To update, install the new version over the old one and run `argos stop` when your agents can end: a supervisor that is
already running stays on the old version until then. Coming from 0.x, read the
[changelog](CHANGELOG.md#upgrading-from-03x).

The binaries are built on Ubuntu 22.04 and need glibc 2.35 or newer. The CLI and the supervisor need nothing else. The
app also loads xcb, xkbcommon (with its X11 part), the Wayland client and the Vulkan loader from the system, and needs
a Vulkan driver and a font. On Ubuntu 22.04 (`mesa-vulkan-drivers` covers AMD and Intel; NVIDIA has its own driver):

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

## First use

1. Run `argos-app --demo` to look around. The data is fake, no agent starts and nothing is charged.
2. Run `argos-app`. It opens the canvas and starts the supervisor if there is none.
3. Press **R**, type two letters of the agent you want (`cl` for Claude Code) and press **Enter**. The agent's own program
   has to be installed and signed in; the types whose program is not on the `PATH` appear disabled, with the reason.
4. When a request appears in the left column, **Enter** accepts the recommended option and **1** to **9** choose
   another one. On an error, **Enter** recruits the agent again.
5. For Brazilian Portuguese, open **Settings**, at the foot of the rail.

## The app

- **R** opens Recruit: two letters filter the type, **Enter** recruits with the fields of the last agent of that type
  in the project, **Tab** edits first.
- Each agent is a node with its own terminal. Clicking the terminal gives it the keyboard (all keys go to the agent,
  including **Esc**); **Ctrl+]** gives the keyboard back to the canvas. **P** opens the prompt field of the selected
  node (**Enter** breaks the line, **Ctrl+Enter** sends, **Esc** closes).
- The decision box, in the left column, gathers the requests, the errors and the proposals, the oldest first:
  **J**/**K** move, **Enter** accepts the recommended option, **1** to **9** choose an option. **T** opens the
  terminal of the agent behind the decision.
- **F** opens the agent in focus, in the place of the canvas; **Esc** goes back to the canvas with the same framing.
  In focus, **D** dismisses the agent (5 s to undo).
- An agent you dismissed goes to **History** as soon as the 5 s to undo are over. One that ended on its own, or with an
  error, stays on the canvas for 10 minutes, greyed out, with the last lines it left (or the reason it ended, when it
  left nothing on its screen); its **X** or **Delete** takes it off at once. In **History** you find the reason it
  ended, how long it ran and, when Argos knows them, the cost and the start of its last answer (Claude Code and
  Codex).
- Selection follows tldraw: a click selects, **Shift** or **Ctrl** + click adds or removes, dragging the background
  draws a selection rectangle, **Ctrl+A** selects all and **Esc** clears. Dragging a selected node moves the whole
  selection; dragging an edge or a corner resizes the node. Pan with **Space** + drag, the middle button, the wheel or
  the hand tool (**H**; **V** goes back); **Ctrl** + wheel (or pinch) zooms. **Delete** or **Backspace**, with the
  keyboard on the canvas, dismisses the selected agents and deletes the selected notes, with 5 s to undo them all
  (**Ctrl+Z**).
- **N** adds a note at the mouse (or the bar at the bottom, in the middle). Double-click or **Enter** edits it, **Esc**
  saves; **L**, or dragging the cable handle on its right edge to an agent, links the note to that agent.
- **[** collapses the coordinator's column into a narrow strip that still shows, in pink, how many are waiting for
  you; Argos remembers it.
- "Ask the team", at the top of the column, goes to the coordinator (**Enter** sends, **Shift+Enter** breaks the
  line; a click anywhere in the box, or **/**, gives it the keyboard). It is created on the first request (`claude-code`
  adapter, or the one chosen in Settings or in `ARGOS_COORDENADOR`), and not before: opening the app does not start a
  paid agent. Its cost is part of the cost of the day, and also appears separately in the bar. The column shows the
  conversation (what you asked and what it answered, read from its session file) and what it does now ("Thinking…",
  "Waiting for you in the decisions: …"); the whole conversation is in `argos conversation Coordinator`.
- The coordinator works in its own folder, `<state>/coordenador`, never in the folder the app was opened from (which
  may be your home). The root of the project the app was opened from goes in its brief, so it proposes the right
  `--dir`.
- Closing the window, or **Ctrl+Q**, quits the app; the supervisor and the agents keep running.
- **Adapters** (in the rail) shows the contract of each adapter, reloads when the file changes and tests it (**T**): a
  trial agent starts separately, the contract steps appear one by one and the cost comes at the end; **Esc** stops the
  test.
- **Squads**: on the Squads screen, **S** opens the palette; choosing a squad and dropping it on the board asks for
  the task; the confirmation shows the estimated cost before summoning. The manifest's `orcamento` (budget, in US$) is
  only shown: Argos does not stop or warn when the cost goes over it. Members with `depende_de` (depends on) wait for
  the declared deliverable (the file must exist and not be empty). The wait survives a supervisor crash: if the agent
  that owes the deliverable went down with it, recruit it again within 24 h. `argos stop` cancels the waits.
- **Settings** (at the foot of the rail) has the theme, the motion, the coordinator's adapter, a daily cost limit,
  which only warns in the status bar, and the language. **Up**/**Down** move between rows and **Left**/**Right**
  change the choice, applied and saved at once in `<state>/preferencias.json`. `--theme`, `ARGOS_COORDENADOR`,
  `ARGOS_MOVIMENTO=0` and `ARGOS_LANG` win over the file (in the supervisor, the file wins over `ARGOS_LANG`).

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

### Inside the Hades panel

The Hades panel (`hades-panel-app`, built with its `argos` feature) shows Argos inside its own window, in an Argos
group of its rail: Canvas, Squads, History, Adapters and Settings. It talks to the same supervisor as the app and the
CLI, and leaving it closes only that connection. There, Argos has no rail nor status bar of its own, follows the
panel's theme (the theme row of Settings says so and cannot change it), and starts in Brazilian Portuguese, like the
panel, unless `ARGOS_LANG` or the language chosen in Settings says otherwise. Its keys only work while Argos has the
focus; the panel's own (**Ctrl+K**, **Ctrl+B**) keep working there.

## Agents and adapters

An adapter is a TOML file that says how to start an agent, read its state and answer it. Six come with Argos:

| Adapter | Requests it recognizes | Cost and context |
| --- | --- | --- |
| `claude-code` | permission, plan, and the start dialogs: whether to trust the folder, the mode without permissions, the theme and the login of the first run | context, and the cost for the models in its price table |
| `codex` | permission, and questions with options | context only |
| `gemini` | permission, and a single question with options that takes one answer | neither |
| `opencode` | permission | neither |
| `agy` | permission, only with the Hades hook writing to the Hades-Core journal | neither |
| `shell` | none: starting, working, idle and ended | neither |

- A request that Argos does not recognize does not reach the queue. Answer it in the agent's terminal. That includes the
  questions with options of Claude Code and OpenCode, and an answer of your own to a question of Codex or Gemini CLI.
- Most requests are read from the text on the screen. They are marked "(inferred)", with a button to open the terminal
  and check first. A new version of an agent can change that text.
- The `codex`, `gemini` and `opencode` adapters were written from the documentation and the code of those programs,
  without running them. What they read of a question was checked only against the sample screens in the code of Codex
  0.180.0 and Gemini CLI 0.74.1. `argos adapters test <id>` checks an adapter with a real agent, which can cost money.
  The automated tests use the shell and a fake agent, not the real programs.
- "Recruit again" goes on with the same conversation in Claude Code and Gemini CLI, and in Codex when Argos can tell
  which one it was: only one conversation started in that folder while the agent ran, and no other Codex of Argos was
  there. Otherwise, Codex starts a new one. While a Codex agent has no conversation yet, one that you start outside Argos
  in the same folder can be taken for its own. OpenCode always starts a new one.
- To change an adapter or add one, put `<id>.toml` in `<config>/adapters`. A file with the id of a built-in adapter is
  used instead of it. The [built-in files](crates/argos-core/src/adaptador/fabrica) are the examples to start from.

A squad is a folder with a `squad.toml` and one `membros/<role>.md` for each member. `argos squad save <folder>` checks it
and saves it for you (in `<config>/squads`) or, with `--scope project`, for the project (in `.argos/squads`).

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

The CLI starts the supervisor by itself when a command needs it (`recruit`, `coordinator`, `squad summon`,
`adapters test` and the ones that propose).

```sh
argos recruit claude-code --dir ~/proj --model sonnet --prompt "review PR 12"
argos recruit shell --prompt -  < script.txt     # `-` reads from standard input
argos list [--json]
argos state <agent> [--json]    # state, pending request and numbered options
argos screen <agent> [--lines 20]
argos prompt <agent> "text"     # an agent that is starting or in a dialog: the prompt waits in a queue
argos conversation <agent> [--json]   # the conversation read from the session file
argos answer <agent> recommended | 2 | allow | always | deny | approve | decline
argos answer <agent> --text "blue"           # question with a free-text answer
argos dismiss <agent>           # 5 s to undo
argos undo [token]
argos switch-model <agent> opus
argos frame agent|project|summons <id>
argos adapters list | test <id>
argos squad list | show <id> | save <folder> | retire <id> | summon <id> --task "…"
argos coordinator [--adapter claude-code]       # only one alive, in <state>/coordenador; --show-brief prints the brief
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
- **A prompt only to a ready agent.** The first prompt and every prompt wait in the session's queue while the agent is
  starting, waits for you (a start dialog included) or has just drawn its screen; before sending, the supervisor reads
  the screen of that moment. The answer is `na_fila` (queued) with the position and the reason. So an Enter never
  confirms a dialog by accident (the trust dialog of Claude Code leaves the cursor on "No, exit"). An agent in error
  whose process is alive does take the prompt: that is how it leaves the error.
- **Start dialogs** become a question in the queue through the adapter's screen patterns. A cursor menu (`menu = true`
  in the pattern) is answered with the arrows from the marked option to the chosen one and Enter
  (`responder.pergunta.menu`), never by number or by a blind Enter; `recomendada` in the pattern picks the recommended
  option when it is not the marked one.
- **Adapter reload.** The `<config>/adapters` folder is checked every second. Read state, Answer, Commands, Cost and
  context and Switch model apply at once to live agents; Identity, Start and Send prompt apply to the next recruits. If a
  version does not load, live agents stay on the last valid one, and the app receives the error.
- **A slow client** does not block anyone: each client has a limited queue; when it is full, messages are dropped and
  the client receives `ressincronizar` (resync). An agent that crashes does not bring down the others.
- **Hades-Core.** With a work root, the supervisor writes `argos.*` to the journal and registers the agent in
  `<orch>/agents/argos-<session>.json` (`"origem": "argos"`, without `worktree`, so that the hook does not divert the
  journal of other sessions in the same directory).

## Known limits

- Argos asks for your approval; it is not isolation. Every agent runs with your user account: it can write Argos's files,
  end the supervisor, or act through a program outside Argos. See [SECURITY.md](SECURITY.md#limits).
- After a `kill -9` of the supervisor, a program that an agent left behind and that dropped its environment counts as
  yours with the next supervisor.
- Linux x86_64 only: there are no binaries for other systems or architectures, and Argos is not tested on them.
- The budget of a squad (`orcamento`) is only a reference: Argos does not stop or warn above it.
- The cost, and the daily limit that warns about it, only count the agents whose adapter has prices. Of the built-in ones,
  that is Claude Code. The cost of a coordinator that ended counts until you close the app.
- The app still uses one version of zbus (5.19.0) with
  [RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724.html), which has no fix for zbus 5: another
  program on your session bus can cut the app off from the bus. The CLI and the supervisor do not use zbus
  ([#21](https://github.com/The-Hades-Organization/Argos/issues/21)).
- The coordinator needs the `claude-code` adapter to be available (or another one chosen in Settings or in
  `ARGOS_COORDENADOR`); without it, the column says why and the rest of the app works.
- Not available: sending a prompt by argument (recreating the process on each prompt; no built-in adapter uses it),
  access from a phone and the herdr backend.

## Status

Version 1.1.0, stable, with binaries for Linux x86_64. Every 1.x keeps your commands, `--json` keys, adapters, squads and
saved state working, except for a security fix that cannot be done otherwise. Going back to an older version is not
promised. The details are in [COMPATIBILITY.md](COMPATIBILITY.md).

The supervisor, the CLI and the app have integration tests on real terminals, and CI updates the CLI and the supervisor
from 0.2.0 and each version after it to this one. The release is tried on a clean Ubuntu 22.04; other distributions are not part of the tests.

## More

- [CHANGELOG.md](CHANGELOG.md): what changed in each version, and how to update.
- [SECURITY.md](SECURITY.md): the limits in full, and how to report a vulnerability in private.
- [CONTRIBUTING.md](CONTRIBUTING.md): how to report a bug, build and send a change.

The code is in four crates: `crates/argos-core` (rules, no interface), `crates/argos-cli` (the `argos` binary: CLI and
supervisor), `crates/argos-sessao` (supervisor client) and `crates/argos-app` (the gpui app). The component gallery
(`argos-app --gallery`) is for development and has its sample data in Portuguese.

Argos rewrites in Rust the agent canvas of [Hades-Skill](https://github.com/The-Hades-Organization/Hades-Skill), which
keeps its own version until it starts calling this binary.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
