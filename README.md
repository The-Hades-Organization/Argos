# Argos

Argos: canvas de agentes do Hades, reescrito em Rust.

## Crates

- `crates/argos-core`: regra de negócio, sem interface.
- `crates/argos-cli`: binário `argos` (clap).
- `crates/argos-app`: view gpui exportada e binário `argos-app`.

## Estado

Em construção. O núcleo (`argos-core`) já tem o contrato de adaptador (oito partes, com os de fábrica de Claude Code,
Codex, Gemini CLI, OpenCode, agy e shell), a máquina de estados do agente e os leitores das três fontes, o responder,
o modelo e o arquivo do canvas, os squads e a convocação, e os tipos do protocolo do supervisor. Ainda faltam o
supervisor (`argos serve`), a CLI e o app gpui. A proposta aprovada está em `docs/proposta/` e no `DESIGN.md`.

## Relação com o Hades-Skill

Faz parte da reescrita em Rust das ferramentas do [Hades-Skill](https://github.com/The-Hades-Organization/Hades-Skill). O Hades-Skill continua sendo a fonte até o corte, quando passa a chamar o binário.

## Licença

GPL-3.0. Veja `LICENSE`.
