# Argos

[English](README.md) · **Português (Brasil)**

O Argos é um app de desktop para Linux, feito para quem roda vários agentes de código de linha de comando ao mesmo
tempo. Cada agente tem o terminal dele ao vivo num canvas só, e os pedidos que o Argos reconhece vão para uma fila única,
onde você responde sem procurar o terminal certo. Um supervisor em segundo plano é dono dos terminais: fechar o app não
encerra os agentes, e o comando `argos` recruta, lista e responde por um shell ou script.

Traz adaptadores para Claude Code, Codex, Gemini CLI, OpenCode, agy e qualquer shell, e aceita outros agentes de linha
de comando por um arquivo TOML. O que ele reconhece em cada um está em [Agentes e adaptadores](#agentes-e-adaptadores). Faz parte das
ferramentas do Hades e também funciona sem elas.

Conheça em [argos-hades.vercel.app](https://argos-hades.vercel.app/pt-br/).

Se esta ferramenta foi útil para você, considere deixar uma ⭐: ajuda outras pessoas a encontrá-la.

## Instalar

### Pela release

As [releases](https://github.com/The-Hades-Organization/Argos/releases) trazem os dois binários para Linux x86_64:

```sh
V=1.1.0
P=argos-$V-x86_64-unknown-linux-gnu
curl -fLO "https://github.com/The-Hades-Organization/Argos/releases/download/v$V/$P.tar.gz"
curl -fLO "https://github.com/The-Hades-Organization/Argos/releases/download/v$V/SHA256SUMS"
sha256sum --check SHA256SUMS
tar -xzf "$P.tar.gz"
install -Dm755 -t ~/.local/bin "$P/argos" "$P/argos-app"     # qualquer pasta do PATH
argos --version     # argos 1.1.0
```

Se o shell não achar o `argos`, o `~/.local/bin` ainda não está no seu `PATH`: acrescente-o ou, no Ubuntu, entre de novo
na sessão.

Para atualizar, instale a versão nova por cima da antiga e rode `argos stop` quando os seus agentes puderem encerrar: um
supervisor que já está rodando fica na versão antiga até lá. Se você vem da 0.x, leia o
[changelog](CHANGELOG.md#upgrading-from-03x), em inglês.

Os binários são compilados no Ubuntu 22.04 e pedem glibc 2.35 ou mais nova. A CLI e o supervisor não precisam de mais
nada. O app também carrega do sistema o xcb, o xkbcommon (com a parte de X11), o cliente Wayland e o carregador do
Vulkan, e precisa de um driver Vulkan e de uma fonte. No Ubuntu 22.04 (`mesa-vulkan-drivers` atende AMD e Intel; a
NVIDIA tem driver próprio):

```sh
sudo apt install libxcb1 libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libvulkan1 mesa-vulkan-drivers fonts-dejavu-core
```

No Arch: `libxcb libxkbcommon libxkbcommon-x11 wayland vulkan-icd-loader` e o driver Vulkan da sua placa. Se o app não
abrir, `ldd "$(command -v argos-app)" | grep "not found"` mostra o que falta (menos o cliente Wayland e o Vulkan,
que o app só abre em execução).

### Pelo código

Precisa do [rustup](https://rustup.rs) (o `rust-toolchain.toml` escolhe a versão do Rust) e, para o app, das bibliotecas
que o `scripts/linux-deps.sh` instala no Debian e no Ubuntu.

```sh
cargo install --locked --path crates/argos-cli     # binário `argos`: CLI e supervisor
cargo install --locked --path crates/argos-app     # binário `argos-app`: o canvas
```

Deixe os dois binários na mesma pasta, ou o `argos` no `PATH`: o app sobe o supervisor (`argos serve`) quando não acha um
vivo.

## Primeiro uso

1. Rode `argos-app --demo` para conhecer as telas. Os dados são de mentira, nenhum agente inicia e nada é cobrado.
2. Rode `argos-app`. Ele abre o canvas e sobe o supervisor, se não houver um.
3. Para usar em português, abra **Settings**, no pé do trilho, e escolha **Português (Brasil)**.
4. Aperte **R**, digite duas letras do agente (`cl` para o Claude Code) e aperte **Enter**. O programa do agente precisa
   estar instalado e com a conta conectada; os tipos cujo programa não está no `PATH` aparecem desativados, com o motivo.
5. Quando um pedido aparecer na coluna da esquerda, **Enter** aceita a opção recomendada e **1** a **9** escolhem outra.
   Num erro, **Enter** recruta o agente de novo.

## O app

Este texto usa os nomes das telas em português.

- **R** abre o Recrutar: duas letras filtram o tipo, **Enter** recruta com os campos do último agente daquele tipo no
  projeto, **Tab** edita antes.
- Cada agente é um nó com o terminal dele. Clicar no terminal dá o teclado a ele (todas as teclas vão ao agente,
  inclusive **Esc**); **Ctrl+]** devolve o teclado ao canvas. **P** abre o campo de prompt do nó selecionado
  (**Enter** quebra a linha, **Ctrl+Enter** envia, **Esc** fecha).
- A caixa de decisões, na coluna da esquerda, junta os pedidos, os erros e as propostas, do mais antigo ao mais novo:
  **J**/**K** andam, **Enter** aceita a recomendada, **1**–**9** escolhem a opção. **T** abre o terminal do agente da
  decisão.
- **F** abre o agente em foco, no lugar do canvas; **Esc** volta ao canvas no mesmo enquadramento. No foco, **D**
  dispensa (5 s para desfazer).
- O agente que você dispensou vai para o **Histórico** assim que acabam os 5 s para desfazer. O que terminou sozinho,
  ou com erro, fica 10 minutos no canvas, apagado, com as últimas linhas que deixou (ou o motivo do fim, quando não
  deixou nada na tela); o **X** ou o **Delete** dele o tira na hora. No **Histórico** ficam o motivo do fim, o tempo que
  rodou e, quando o Argos sabe, o custo e o começo da última resposta (Claude Code e Codex).
- A seleção segue o tldraw: clique seleciona, **Shift** ou **Ctrl** + clique soma ou tira, arrastar no fundo faz um
  retângulo de seleção, **Ctrl+A** seleciona todos e **Esc** limpa. Arrastar um nó selecionado move a seleção inteira;
  arrastar uma borda ou um canto redimensiona o nó. Pan com **Espaço** + arrastar, botão do meio, roda ou a ferramenta
  mão (**H**; **V** volta); **Ctrl** + roda (ou pinça) dá zoom. **Delete** ou **Backspace**, com o teclado no canvas,
  dispensa os agentes e apaga as notas selecionados, com 5 s para desfazer tudo (**Ctrl+Z**).
- **N** cria uma nota no mouse (ou a barra no pé, no meio). Duplo clique ou **Enter** edita, **Esc** salva; **L**, ou
  arrastar a alça de cabo da borda direita até um agente, liga a nota a ele.
- **[** recolhe a coluna do coordenador numa faixa estreita, que continua mostrando no rosa quantos esperam você; o
  Argos lembra o estado.
- "Peça ao time", no topo da coluna, vai ao coordenador (**Enter** envia, **Shift+Enter** quebra a linha; um clique
  em qualquer ponto da caixa, ou **/**, dá o teclado a ela). Ele nasce no primeiro pedido (adaptador `claude-code`, ou o
  escolhido na Configuração ou em `ARGOS_COORDENADOR`), e não antes: abrir o app não liga agente pago. O custo dele
  entra no custo do dia e também aparece à parte na barra. A coluna mostra a conversa (o que você pediu e o que ele
  respondeu, lida do arquivo de sessão dele) e o que ele faz agora ("Pensando…", "Esperando você nas decisões: …"); a
  conversa inteira sai em `argos conversation Coordenador`.
- O coordenador trabalha numa pasta própria, `<estado>/coordenador`, nunca na pasta de onde o app abriu (que pode ser a
  sua casa). A raiz do projeto de onde o app abriu vai no brief dele, para ele propor o `--dir` certo.
- Fechar a janela, ou **Ctrl+Q**, encerra o app; o supervisor e os agentes continuam rodando.
- **Adaptadores** (trilho) mostra o contrato de cada adaptador, recarrega quando o arquivo muda e testa (**T**): um
  agente de prova sobe à parte, os passos do contrato aparecem um a um e o custo vem no fim; **Esc** para o teste.
- **Squads**: na tela Squads, **S** abre a paleta; escolher um squad e soltar no quadro pede a tarefa; a confirmação
  mostra o custo estimado antes de convocar. O `orcamento` do manifesto (em US$) só aparece: o Argos não para nem
  avisa quando o custo passa dele. Quem tem `depende_de` espera a entrega declarada (o arquivo existir e não estar
  vazio). A espera sobrevive à queda do supervisor: se quem deve a entrega caiu junto, recrute-o de novo em até 24 h.
  `argos stop` cancela as esperas.
- **Configuração** (no pé do trilho) tem o tema, o movimento, o adaptador do coordenador, um limite de custo por dia,
  que só avisa na barra de estado, e o idioma. **↑**/**↓** andam pelas linhas e **←**/**→** trocam a escolha, que vale
  e é gravada na hora em `<estado>/preferencias.json`. `--theme`, `ARGOS_COORDENADOR`, `ARGOS_MOVIMENTO=0` e
  `ARGOS_LANG` vencem o arquivo (no supervisor, o arquivo vence `ARGOS_LANG`).

O canvas fica em `<estado do Argos>/canvas.json` (com a última cópia boa ao lado) e o histórico em
`<estado>/historico.jsonl`. Pastas: `ARGOS_CONFIG_DIR` (padrão `~/.config/argos`) e `ARGOS_STATE_DIR` (padrão
`~/.local/state/argos`). O arquivo do canvas leva o número do formato: o salvo por um Argos mais novo é recusado e nunca
é gravado por cima.

### Idioma

O app e a CLI começam em inglês. Para usar em português, escolha **Português (Brasil)** em **Settings** (Configuração),
no pé do trilho, ou ponha `ARGOS_LANG=pt-BR` num comando ou na sessão inteira. A escolha da Configuração vale também
para a CLI, para o supervisor e para o brief do próximo coordenador. O supervisor responde a todos num idioma só: o
escolhido na Configuração ou, sem escolha, o do `ARGOS_LANG` com que ele subiu. Os comandos e as opções são os mesmos
nos dois idiomas, e os nomes em português da 0.2.0 (`argos listar`, `argos adaptadores testar`, `--texto`) seguem
aceitos. O que vai dentro dos arquivos (`depende_de`, as seções do brief de squad, as chaves do `--json`) não muda com o
idioma.

### Dentro do painel do Hades

O painel do Hades (`hades-panel-app`, compilado com a feature `argos`) mostra o Argos dentro da própria janela, num
grupo Argos do trilho: Canvas, Squads, Histórico, Adaptadores e Configuração. Ele fala com o mesmo supervisor do app e
da CLI, e sair dele fecha só essa conexão. Ali o Argos não tem trilho nem barra de estado próprios, segue o tema do
painel (a linha de tema da Configuração diz isso e não troca) e começa em português, como o painel, a menos que o
`ARGOS_LANG` ou o idioma escolhido na Configuração diga outro. Os atalhos dele só valem com o foco no Argos; os do
painel (**Ctrl+K**, **Ctrl+B**) continuam valendo ali.

## Agentes e adaptadores

Um adaptador é um arquivo TOML que diz como iniciar um agente, ler o estado dele e responder a ele. O Argos traz seis:

| Adaptador | Pedidos que reconhece | Custo e contexto |
| --- | --- | --- |
| `claude-code` | permissão, plano e os diálogos de início: confiança na pasta, modo sem permissões, tema e login da primeira vez | o contexto e, para os modelos da tabela de preços dele, o custo |
| `codex` | permissão e perguntas com opções | só o contexto |
| `gemini` | permissão e uma pergunta só, com opções e uma resposta | nenhum dos dois |
| `opencode` | permissão | nenhum dos dois |
| `agy` | permissão, só com o hook do Hades gravando no diário do Hades-Core | nenhum dos dois |
| `shell` | nenhum: iniciando, trabalhando, ocioso e encerrado | nenhum dos dois |

- Um pedido que o Argos não reconhece não chega à fila. Responda no terminal do agente. É o caso das perguntas com opções
  do Claude Code e do OpenCode, e de uma resposta sua, em texto, a uma pergunta do Codex ou do Gemini CLI.
- A maior parte dos pedidos é lida do texto na tela. Eles aparecem com "(inferido)" e um botão para abrir o terminal e
  conferir antes. Uma versão nova de um agente pode mudar esse texto.
- Os adaptadores `codex`, `gemini` e `opencode` foram escritos pela documentação e pelo código desses programas, sem
  rodá-los. O que eles leem de uma pergunta só foi conferido com as telas de exemplo do código do Codex 0.180.0 e do
  Gemini CLI 0.74.1. `argos adapters test <id>` confere um adaptador com um agente de verdade, o que pode custar dinheiro.
  Os testes automáticos usam o shell e um agente falso, não os programas de verdade.
- "Recrutar de novo" continua a mesma conversa no Claude Code e no Gemini CLI, e no Codex quando o Argos sabe qual era:
  só uma conversa começou naquela pasta enquanto o agente rodava, e nenhum outro Codex do Argos estava nela. Fora disso,
  o Codex começa uma nova. Enquanto um agente do Codex ainda não tem conversa, uma que você começar fora do Argos, na
  mesma pasta, pode ser tomada pela dele. O OpenCode sempre começa uma nova.
- Para mudar um adaptador ou criar outro, ponha `<id>.toml` em `<config>/adapters`. Um arquivo com o id de um adaptador de
  fábrica vale no lugar dele. Os [arquivos de fábrica](crates/argos-core/src/adaptador/fabrica) servem de exemplo.

Um squad é uma pasta com um `squad.toml` e um `membros/<papel>.md` para cada membro. `argos squad save <pasta>` confere e
grava para você (em `<config>/squads`) ou, com `--scope project`, para o projeto (em `.argos/squads`).

## Supervisor e CLI

O supervisor (`argos serve`) é dono dos terminais dos agentes: abre os PTYs, guarda a tela e o histórico de rolagem de
cada um, lê o estado (diário do Hades-Core, arquivo de sessão, padrões de tela e saída do processo) e entrega tudo ao
app e à CLI por um socket Unix só do dono (`<estado do Argos>/argos.sock`). Fechar o app não derruba agente; parar o
supervisor encerra todos, com o motivo.

```sh
argos serve                      # sobe desacoplado do terminal (log em <estado>/argos-serve.log)
argos serve --foreground         # roda neste terminal
argos stop                       # encerra o supervisor e os agentes
```

A CLI sobe o supervisor sozinha quando um comando precisa dele (`recruit`, `coordinator`, `squad summon`,
`adapters test` e os que propõem).

```sh
argos recruit claude-code --dir ~/proj --model sonnet --prompt "revise a PR 12"
argos recruit shell --prompt -  < roteiro.txt     # `-` lê da entrada padrão
argos list [--json]
argos state <agente> [--json]    # estado, pendência e opções numeradas
argos screen <agente> [--lines 20]
argos prompt <agente> "texto"   # agente iniciando ou num diálogo: o prompt espera na fila
argos conversation <agente> [--json]   # a conversa lida do arquivo de sessão
argos answer <agente> recommended | 2 | allow | always | deny | approve | decline
argos answer <agente> --text "azul"           # pergunta com texto livre
argos dismiss <agente>           # 5 s para desfazer
argos undo [token]
argos switch-model <agente> opus
argos frame agent|project|summons <id>
argos adapters list | test <id>
argos squad list | show <id> | save <pasta> | retire <id> | summon <id> --task "…"
argos coordinator [--adapter claude-code]       # um só vivo, em <estado>/coordenador; --show-brief imprime o brief
argos proposal list | decide <id> accept|change|cancel [--text …]
argos proposal recruit <tipo> --count 3 --cost 2.5 | dismiss … | frame … | summon … | save-squad …
```

`<agente>` aceita o id da sessão, o nome do nó ou o começo de um deles. Códigos de saída: 0 ok, 1 falha, 2 uso
inválido, 3 supervisor fora, 4 não achou, 5 recusado (o adaptador não declara, a janela venceu, só o dono pode).
Com o que um script pode contar, e os códigos do `--json`: [COMPATIBILITY.md](COMPATIBILITY.md#compatibilidade).

Regras do supervisor:

- **Um por usuário.** O pidfile (`<estado>/argos-serve.pid`) fica com lock enquanto ele vive. Lock solto é supervisor
  morto; lock preso com socket mudo é supervisor que não responde (os agentes seguem vivos).
- **Tamanho do terminal.** O PTY tem um tamanho, o do último cliente que pediu `redimensionar` entre os conectados (o
  app pede quando um terminal ganha o foco); quando ele sai, volta o do anterior. Cada cliente pede o trecho visível no
  próprio tamanho: linhas a mais vêm do histórico de rolagem (10 mil linhas por agente).
- **Quem propõe.** O supervisor confere o processo de quem conecta (`SO_PEERCRED`). Se ele roda dentro de um agente (o
  coordenador, outro agente, um terminal aberto no Argos), tudo o que muda o canvas ou o disco (recrutar, dispensar,
  enquadrar, salvar ou convocar squad) vira proposta na caixa de decisões e só executa depois de **Aceitar**. Responder
  pendências, escrever no terminal de outro agente, mandar prompt a um agente que está iniciando ou espera você,
  aposentar squad, `argos stop`, trocar modelo e decidir propostas são recusados. Para um comando agir na hora, rode num
  terminal fora do Argos. Isso pede a sua aprovação; não segura um programa que queira dar a volta. Há caminhos
  conhecidos que continuam abertos, entre eles rodar o comando por qualquer programa que já rode fora do Argos e possa
  iniciar um comando com a sua conta (o seu systemd, com `systemd-run --user`, cron ou atd, D-Bus, um tmux ou screen
  aberto, um servidor MCP iniciado antes) e matar o supervisor (`kill -9`) para agir com o próximo. Para um agente em
  que você não confia, rode o Argos em outra conta de usuário, um contêiner ou uma máquina virtual. Mais em [os
  limites](SECURITY.md#limites).
- **Processos em segundo plano** que um agente deixa rodando ficam sob o supervisor e terminam com `argos stop`.
- **Prompt só com o agente pronto.** O prompt inicial e todo prompt esperam numa fila da sessão enquanto o agente está
  iniciando, esperando você (inclusive num diálogo de início) ou acabou de desenhar a tela; antes de mandar, o
  supervisor relê a tela daquele instante. A resposta é `na_fila` com a posição e o motivo. Assim um Enter nunca
  confirma um diálogo por acidente (o de confiança do Claude Code deixa o cursor em "No, exit"). Agente em erro com o
  processo vivo recebe o prompt: é assim que ele sai do erro.
- **Diálogos de início** viram pergunta na fila pelos padrões de tela do adaptador. Menu de cursor (`menu = true` no
  padrão) se responde com as setas da opção marcada até a escolhida e Enter (`responder.pergunta.menu`), nunca pelo
  número nem por Enter às cegas; `recomendada` no padrão escolhe a recomendada quando não é a marcada.
- **Recarga de adaptadores.** A pasta `<config>/adapters` é conferida a cada segundo. Ler estado, Responder, Comandos,
  Custo e contexto e Trocar modelo valem na hora para os vivos; Identidade, Iniciar e Mandar prompt, para os próximos
  recrutas. Versão que não carrega deixa os vivos na última válida, e o app recebe o erro.
- **Cliente lento** não trava ninguém: cada cliente tem fila limitada; cheia, as mensagens são descartadas e ele recebe
  `ressincronizar`. Um agente que cai não derruba os outros.
- **Hades-Core.** Com work root, o supervisor grava `argos.*` no diário e registra o agente em
  `<orch>/agents/argos-<sessão>.json` (`"origem": "argos"`, sem `worktree`, para o hook não desviar o diário de outras
  sessões do mesmo diretório).

## Limites conhecidos

- O Argos pede a sua aprovação; ele não é isolamento. Todo agente roda com a sua conta: pode gravar nos arquivos do
  Argos, encerrar o supervisor ou agir por um programa de fora do Argos. Veja o [SECURITY.md](SECURITY.md#limites).
- Depois de um `kill -9` no supervisor, um programa que um agente deixou para trás e que limpou o próprio ambiente
  conta como seu para o supervisor seguinte.
- Só Linux x86_64: não há binários para outros sistemas ou arquiteturas, e o Argos não é testado neles.
- O orçamento de um squad (`orcamento`) é só referência: o Argos não para nem avisa acima dele.
- O custo, e o limite por dia que avisa sobre ele, só contam os agentes cujo adaptador tem preços. Entre os de
  fábrica, é o Claude Code. O custo de um coordenador que terminou conta até você fechar o app.
- O app ainda usa uma versão do zbus (5.19.0) com o
  [RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724.html), que não tem correção no zbus 5: outro
  programa no barramento da sua sessão pode desligar o app do barramento. A CLI e o supervisor não usam o zbus
  ([#21](https://github.com/The-Hades-Organization/Argos/issues/21)).
- O coordenador precisa do adaptador `claude-code` disponível (ou outro, escolhido na Configuração ou em
  `ARGOS_COORDENADOR`); sem ele, a coluna diz por quê e o resto do app funciona.
- Não há: mandar prompt por argumento (recriar o processo a cada prompt; nenhum adaptador de fábrica usa), acesso pelo
  celular e o backend herdr.

## Estado

Versão 1.1.0, estável, com binários para Linux x86_64. Toda 1.x mantém funcionando os seus comandos, as chaves do
`--json`, os adaptadores, os squads e o estado salvo, salvo correção de segurança que não possa ser feita de outro
jeito. A volta a uma versão mais antiga não é prometida. Os detalhes estão no
[COMPATIBILITY.md](COMPATIBILITY.md#compatibilidade).

O supervisor, a CLI e o app têm testes de integração em terminais reais, e a CI atualiza a CLI e o supervisor da 0.2.0 e
de cada versão depois dela para esta. A release é experimentada num Ubuntu 22.04 limpo; outras distribuições não fazem parte dos testes.

## Mais

- [CHANGELOG.md](CHANGELOG.md): o que mudou em cada versão e como atualizar, em inglês.
- [SECURITY.md](SECURITY.md#política-de-segurança): os limites por extenso e como relatar uma vulnerabilidade em privado.
- [CONTRIBUTING.md](CONTRIBUTING.md#contribuindo-com-o-argos): como relatar um bug, compilar e mandar uma mudança.

O código está em quatro crates: `crates/argos-core` (regras, sem interface), `crates/argos-cli` (o binário `argos`: CLI e
supervisor), `crates/argos-sessao` (cliente do supervisor) e `crates/argos-app` (o app em gpui). A galeria de componentes
(`argos-app --gallery`) serve ao desenvolvimento e tem os dados de exemplo em português.

O Argos reescreve em Rust o canvas de agentes do [Hades-Skill](https://github.com/The-Hades-Organization/Hades-Skill), que
mantém a própria versão até passar a chamar este binário.

## Licença

GPL-3.0-or-later. Veja [LICENSE](LICENSE).
