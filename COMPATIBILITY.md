# Compatibility

**English** · [Português (Brasil)](#compatibilidade)

What stays the same from 1.0.0 to the last 1.x, so that scripts, adapters, squads and saved state keep working. A change that breaks one of these needs a 2.0.0, except for a security fix that cannot be done otherwise; the changelog says when that happens.

## What is kept

- **Commands.** The commands, options and values of `argos` that `--help` shows, and the options of `argos-app`, except `--demo`, `--gallery` and `--scroll`, which are for looking at the app and for its development. The Portuguese names of 0.2.0 (`argos listar`, `argos recrutar --nome`) are accepted for the whole 1.x.
- **Exit codes.** 0 ok, 1 failure, 2 invalid usage, 3 supervisor down, 4 not found, 5 refused.
- **`--json`.** Every key that 1.0.0 prints, and the codes below. New keys and new codes can appear in any version: ignore the keys you do not know, and expect codes you do not know.
- **Environment.** `ARGOS_CONFIG_DIR`, `ARGOS_STATE_DIR`, `ARGOS_LANG`, `ARGOS_COORDENADOR` and `ARGOS_MOVIMENTO`.
- **Your files.** An adapter or squad with `contrato = 1` that loads in 1.0.0 loads in every 1.x. If the format changes, the new one is `contrato = 2` and 1 is still read.
- **State.** Every 1.x reads what 0.2.0, 0.3.x and any earlier 1.x saved: canvas, history, preferences, squads and squad waits.
- **App, CLI and supervisor of different versions.** So that an update does not end your agents, a 1.x CLI or app works with the supervisor of the version you updated from, 0.2.0 or later, without what only the newer one has. After updating, run `argos stop` when your agents can end.

## What can change

- Texts for people: messages, tables, `--help` and the texts inside `--json` listed below. They also follow the language.
- The socket protocol, the format of the files in the state folder and the Rust crates. They are internal: use the CLI.
- The built-in adapters, which follow the programs they start.
- The look of the app and its shortcuts.
- Going back to an older version. It is not promised. A canvas in a format that the older version does not know is refused, and nothing writes over it.

## `--json`

`argos list`, `argos state`, `argos proposal list`, `argos adapters list` and `argos squad list` take it. The first keys were in Portuguese and stay. The codes in English are next to them, and are the ones to use:

| Key | Where | Codes |
| --- | --- | --- |
| `state` | inside `estado` of an agent | `starting`, `working`, `idle`, `waiting`, `error`, `ended` |
| `reason` | inside `estado`, in `error` and `ended` | `finished`, `dismissed`, `supervisor_stopped`, `exit_code`, `signal`, `not_ready`, `agent`, `other` (from a newer supervisor) |
| `source` | inside `estado` of an agent | `output`, `screen`, `session`, `event`, `process` |
| `kind` | `pendencia` | `permission`, `question`, `plan`, `proposal` |
| `choice` | `opcoes` of a `pendencia` | `allow`, `always`, `deny`, `option`, `text`, `approve_plan`, `ask_for_changes`, `decline_plan`, `accept`, `change`, `cancel` |
| `action` | `proposta` | `recruit`, `dismiss`, `save_squad`, `summon`, `frame` |
| `target` | `alvo` of a `frame` proposal | `agent`, `project`, `summons` |
| `scope` | squads, and `proposta` to save one | `global`, `project` |
| `state` | adapters | `ready`, `unavailable`, `invalid` |
| `source` | adapters | `built_in`, `user`, `user_override` |
| `state` | squads | `active`, `retired`, `invalid` |

`reason` is absent when the supervisor is older than 1.0.0. These are texts for people, not codes: `motivo`, `resumo`, `rotulo`, `mensagem`, `erro`, `ultima_resposta`, and `origem` of an adapter.

## How it is checked

CI leaves state with the released binaries of 0.2.0, 0.3.0, 0.3.1, the three candidates of 1.0.0 and 1.0.0, and goes on with the new one: [`scripts/upgrade-test.sh`](scripts/upgrade-test.sh). It covers the CLI and the supervisor. The canvas, the history and the preferences are checked by unit tests with files in the format of 0.2.0.

---

# Compatibilidade

O que fica igual da 1.0.0 até a última 1.x, para que scripts, adaptadores, squads e o estado salvo continuem funcionando. Uma mudança que quebre algo daqui exige uma 2.0.0, salvo correção de segurança que não possa ser feita de outro jeito; o changelog avisa quando isso acontecer.

## O que se mantém

- **Comandos.** Os comandos, opções e valores do `argos` que o `--help` mostra, e as opções do `argos-app`, menos `--demo`, `--gallery` e `--scroll`, que servem para conhecer o app e para o desenvolvimento dele. Os nomes em português da 0.2.0 (`argos listar`, `argos recrutar --nome`) são aceitos em toda a 1.x.
- **Códigos de saída.** 0 ok, 1 falha, 2 uso inválido, 3 supervisor fora, 4 não achou, 5 recusado.
- **`--json`.** Toda chave que a 1.0.0 imprime e os códigos abaixo. Chaves e códigos novos podem aparecer em qualquer versão: ignore as chaves que não conhece e conte com códigos que não conhece.
- **Ambiente.** `ARGOS_CONFIG_DIR`, `ARGOS_STATE_DIR`, `ARGOS_LANG`, `ARGOS_COORDENADOR` e `ARGOS_MOVIMENTO`.
- **Seus arquivos.** Um adaptador ou squad com `contrato = 1` que carrega na 1.0.0 carrega em toda 1.x. Se o formato mudar, o novo é `contrato = 2` e o 1 continua sendo lido.
- **Estado.** Toda 1.x lê o que a 0.2.0, a 0.3.x e qualquer 1.x anterior salvaram: canvas, histórico, preferências, squads e esperas de squad.
- **App, CLI e supervisor de versões diferentes.** Para que atualizar não encerre os seus agentes, uma CLI ou app 1.x funciona com o supervisor da versão de que você atualizou, da 0.2.0 em diante, sem o que só o mais novo tem. Depois de atualizar, rode `argos stop` quando os seus agentes puderem encerrar.

## O que pode mudar

- Textos para pessoas: mensagens, tabelas, `--help` e os textos dentro do `--json` listados abaixo. Eles também seguem o idioma.
- O protocolo do socket, o formato dos arquivos na pasta de estado e os crates Rust. São internos: use a CLI.
- Os adaptadores de fábrica, que acompanham os programas que iniciam.
- A aparência do app e os atalhos.
- A volta a uma versão mais antiga. Não é prometida. Um canvas em formato que a versão antiga não conhece é recusado, e nada grava por cima dele.

## Códigos do `--json`

Vale em `argos list`, `argos state`, `argos proposal list`, `argos adapters list` e `argos squad list`. As primeiras chaves eram em português e ficam. Os códigos em inglês vão ao lado delas e são os que se deve usar: a [tabela em inglês](#--json) lista todos. `reason` não aparece quando o supervisor é anterior à 1.0.0. São textos para pessoas, e não códigos: `motivo`, `resumo`, `rotulo`, `mensagem`, `erro`, `ultima_resposta` e a `origem` de um adaptador.

## Como é conferido

A CI deixa estado com os binários publicados da 0.2.0, da 0.3.0, da 0.3.1, das três candidatas da 1.0.0 e da 1.0.0, e segue com o novo: [`scripts/upgrade-test.sh`](scripts/upgrade-test.sh). Ele cobre a CLI e o supervisor. O canvas, o histórico e as preferências são conferidos por testes de unidade com arquivos no formato da 0.2.0.
