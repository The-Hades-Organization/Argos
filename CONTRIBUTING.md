# Contributing to Argos

**English** · [Português (Brasil)](#contribuindo-com-o-argos)

Issues and pull requests are welcome in English or Brazilian Portuguese.

## Before you start

- For a bug, open an issue with what you did, what you got, what you expected and the output of `argos --version`. For the app, add the distribution and whether you use Wayland or X11. Remove tokens and private terminal output first.
- For a new feature or a behavior change, open an issue first so we can agree on the design before you write code.
- Security problems go through [SECURITY.md](SECURITY.md), never through a public issue.

## Development

`rust-toolchain.toml` pins the Rust version and installs `clippy` and `rustfmt`. The app also needs the system libraries that `scripts/linux-deps.sh` installs on Debian and Ubuntu. The CLI and the supervisor do not. The commands CI runs:

```sh
cargo fmt --all --check
cargo clippy --workspace --exclude argos-app --all-targets --locked -- -D warnings
cargo test --workspace --exclude argos-app --locked
cargo clippy -p argos-app --all-targets --locked -- -D warnings
```

CI does not run the app's tests. If you change `crates/argos-app`, run `cargo build -p argos-cli --locked` and then `cargo test -p argos-app --locked` too: the app's tests start the `argos` binary from `target/`.

To try a change without touching your own canvas and agents, set `ARGOS_CONFIG_DIR`, `ARGOS_STATE_DIR` and `HADES_WORK_ROOT` (the Hades-Core journal) to temporary folders, or open the app with `argos-app --demo`. An adapter test (`argos adaptadores testar`) starts the real agent and can cost money; the `shell` adapter does not.

## Releases

A release is its own pull request, made by a maintainer:

1. Move `Unreleased` in `CHANGELOG.md` to `## [x.y.z] - YYYY-MM-DD`, leave an empty `Unreleased` and update the links at the end of the file.
2. Set the version under `[workspace.package]` in `Cargo.toml` and in `Cargo.lock`, and in both READMEs (install commands and Status).
3. After the merge, tag `vx.y.z` on `main`. The release workflow checks the tag, builds and tries the binaries, and publishes the GitHub release with that changelog section.

## Pull requests

- Keep each pull request to one change, with tests for the behavior it adds or fixes.
- A change to the canvas file, the adapter contract, the squad files or the supervisor protocol must keep reading what the previous version wrote.
- Update both READMEs (`README.md` and `README.pt-BR.md`) when you change something they describe, and add a line to `CHANGELOG.md` under `Unreleased`.
- The interface, the CLI and the code comments are in Brazilian Portuguese; follow the language of the file you edit.
- Commit messages follow `<type>(<scope>): <description>`, with `type` one of `feat`, `fix`, `refactor`, `test`, `docs`, `chore`, `ci` or `perf`.

By contributing you agree that your contribution is licensed under the GPL-3.0-or-later (see [LICENSE](LICENSE)).

---

# Contribuindo com o Argos

Issues e pull requests são bem-vindos em português ou inglês.

- **Bug:** abra uma issue com o que você fez, o que saiu, o que era esperado e a saída de `argos --version`. Para o app, diga a distribuição e se usa Wayland ou X11. Tire antes tokens e saídas privadas de terminal.
- **Funcionalidade nova ou mudança de comportamento:** abra uma issue antes, para combinarmos o desenho antes do código.
- **Segurança:** pelo [SECURITY.md](SECURITY.md), nunca por issue pública.
- **Desenvolvimento:** o `rust-toolchain.toml` fixa a versão do Rust. Só o app precisa das bibliotecas de sistema que o `scripts/linux-deps.sh` instala no Debian e no Ubuntu. Os comandos que a CI roda estão na seção em inglês acima. A CI não roda os testes do app: se mexer em `crates/argos-app`, rode também `cargo build -p argos-cli --locked` e depois `cargo test -p argos-app --locked`: os testes do app iniciam o binário `argos` de `target/`.
- **Testar sem tocar no seu canvas:** aponte `ARGOS_CONFIG_DIR`, `ARGOS_STATE_DIR` e `HADES_WORK_ROOT` (o diário do Hades-Core) para pastas temporárias ou abra o app com `argos-app --demo`. O teste de adaptador (`argos adaptadores testar`) inicia o agente de verdade e pode custar dinheiro; o adaptador `shell` não custa.
- **Pull request:** uma mudança por PR, com testes. Mudança no arquivo do canvas, no contrato de adaptador, nos arquivos de squad ou no protocolo do supervisor precisa continuar lendo o que a versão anterior gravou. Atualize os dois READMEs quando mexer no que eles descrevem e acrescente uma linha ao `CHANGELOG.md` em `Unreleased`. A interface, a CLI e os comentários do código ficam em português.
- **Release:** uma PR só dela, feita por quem mantém: `Unreleased` do `CHANGELOG.md` vira `## [x.y.z] - AAAA-MM-DD`, com os links do fim do arquivo atualizados, e a versão sobe no `Cargo.toml`, no `Cargo.lock` e nos dois READMEs (comandos de instalação e Estado). Depois do merge, a tag `vx.y.z` na `main` dispara o workflow que compila, confere e publica.
- **Commits:** `<tipo>(<escopo>): <descrição>`, com tipo `feat`, `fix`, `refactor`, `test`, `docs`, `chore`, `ci` ou `perf`.

Ao contribuir, você concorda que sua contribuição fica sob a GPL-3.0-or-later (veja [LICENSE](LICENSE)).
