# Argos

Argos: canvas de agentes do Hades, reescrito em Rust.

## Crates

- `crates/argos-core`: regra de negócio, sem interface.
- `crates/argos-cli`: binário `argos` (clap): a CLI e o supervisor de sessões (`argos serve`).
- `crates/argos-sessao`: cliente do supervisor, sem gpui (o app e a CLI usam).
- `crates/argos-app`: view gpui exportada e binário `argos-app`.

## Supervisor e CLI

O supervisor (`argos serve`) é dono dos terminais dos agentes: abre os PTYs, guarda a tela e o histórico de rolagem de
cada um, lê o estado (diário do Hades-Core, arquivo de sessão, padrões de tela e saída do processo) e entrega tudo ao
app e à CLI por um socket Unix só do dono (`<estado do Argos>/argos.sock`). Fechar o app não derruba agente; parar o
supervisor encerra todos, com o motivo.

```sh
argos serve                      # sobe desacoplado do terminal (log em <estado>/argos-serve.log)
argos serve --primeiro-plano     # roda neste terminal
argos parar                      # encerra o supervisor e os agentes
```

A CLI sobe o supervisor sozinha quando um comando precisa dele (recrutar, coordenador, convocar).

```sh
argos recrutar claude-code --dir ~/proj --modelo sonnet --prompt "revise a PR 12"
argos recrutar shell --prompt -  < roteiro.txt     # `-` lê da entrada padrão
argos listar [--json]
argos estado <agente> [--json]   # estado, pendência e opções numeradas
argos tela <agente> [--linhas 20]
argos prompt <agente> "texto"
argos responder <agente> recomendada | 2 | permitir | sempre | negar | aprovar | recusar
argos responder <agente> --texto "azul"          # pergunta com texto livre
argos dispensar <agente>         # 5 s para desfazer
argos desfazer [token]
argos trocar-modelo <agente> opus
argos enquadrar agente|projeto|convocacao <id>
argos adaptadores listar | testar <id>
argos squad listar | mostrar <id> | salvar <pasta> | aposentar <id> | convocar <id> --tarefa "…"
argos coordenador [--adaptador claude-code]       # um só vivo; --mostrar-brief imprime o brief
argos proposta listar | decidir <id> aceitar|mudar|cancelar [--texto …]
argos proposta recrutar <tipo> --quantos 3 --custo 2.5 | dispensar … | enquadrar … | convocar … | salvar-squad …
```

`<agente>` aceita o id da sessão, o nome do nó ou o começo de um deles. Códigos de saída: 0 ok, 1 falha, 2 uso
inválido, 3 supervisor fora, 4 não achou, 5 recusado (o adaptador não declara, a janela venceu, só o dono pode).

Regras do supervisor:

- **Um por usuário.** O pidfile (`<estado>/argos-serve.pid`) fica com lock enquanto ele vive. Lock solto é supervisor
  morto; lock preso com socket mudo é supervisor que não responde (os agentes seguem vivos).
- **Tamanho do terminal.** O PTY tem um tamanho, o do último cliente que pediu `redimensionar` entre os conectados (o
  app pede quando um terminal ganha o foco); quando ele sai, volta o do anterior. Cada cliente pede o trecho visível no
  próprio tamanho: linhas a mais vêm do histórico de rolagem (10 mil linhas por agente).
- **Coordenador.** O supervisor confere o processo de quem conecta (`SO_PEERCRED`): se ele descende do processo do
  coordenador, tudo o que muda o canvas ou o disco (recrutar, dispensar, enquadrar, salvar ou convocar squad) vira
  proposta na caixa de decisões e só executa depois de **Aceitar**; responder pendências, escrever no terminal de
  outro agente, trocar modelo e decidir propostas são recusados. `ARGOS_SESSAO` e `ARGOS_PAPEL` entram no ambiente dos
  agentes só como informação.
- **Recarga de adaptadores.** A pasta `<config>/adapters` é conferida a cada segundo. Ler estado, Responder, Comandos,
  Custo e contexto e Trocar modelo valem na hora para os vivos; Identidade, Iniciar e Mandar prompt, para os próximos
  recrutas. Versão que não carrega deixa os vivos na última válida, e o app recebe o erro.
- **Cliente lento** não trava ninguém: cada cliente tem fila limitada; cheia, as mensagens são descartadas e ele recebe
  `ressincronizar`. Um agente que cai não derruba os outros.
- **Hades-Core.** Com work root, o supervisor grava `argos.*` no diário e registra o agente em
  `<orch>/agents/argos-<sessão>.json` (`"origem": "argos"`, sem `worktree`, para o hook não desviar o diário de outras
  sessões do mesmo diretório).

## Estado

Em construção. O núcleo (`argos-core`) tem o contrato de adaptador (oito partes, com os de fábrica de Claude Code,
Codex, Gemini CLI, OpenCode, agy e shell), a máquina de estados do agente e os leitores das três fontes, o responder,
o modelo e o arquivo do canvas, os squads e a convocação, e o protocolo do supervisor. O supervisor (`argos serve`), a
CLI `argos` e o cliente para o app (`argos-sessao`) estão prontos, com testes de integração sobre PTYs reais. Falta o
app gpui. A proposta aprovada está em `docs/proposta/` e no `DESIGN.md`.

Ainda não: mandar prompt por argumento (recriar o processo a cada prompt; nenhum adaptador de fábrica usa), acesso pelo
celular (fora desta rodada) e o backend herdr.

## Relação com o Hades-Skill

Faz parte da reescrita em Rust das ferramentas do [Hades-Skill](https://github.com/The-Hades-Organization/Hades-Skill). O Hades-Skill continua sendo a fonte até o corte, quando passa a chamar o binário.

## Licença

GPL-3.0. Veja `LICENSE`.
