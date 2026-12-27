# Argos

[English](README.md) · **Português (Brasil)**

Argos: canvas de agentes do Hades, reescrito em Rust. Conheça em [argos-hades.vercel.app](https://argos-hades.vercel.app/pt-br/).

## Crates

- `crates/argos-core`: regra de negócio, sem interface.
- `crates/argos-cli`: binário `argos` (clap): a CLI e o supervisor de sessões (`argos serve`).
- `crates/argos-sessao`: cliente do supervisor, sem gpui (o app e a CLI usam).
- `crates/argos-app`: view gpui exportada e binário `argos-app`.

## Instalar

### Pela release

As [releases](https://github.com/The-Hades-Organization/Argos/releases) trazem os dois binários para Linux x86_64:

```sh
V=1.0.0
P=argos-$V-x86_64-unknown-linux-gnu
curl -fLO "https://github.com/The-Hades-Organization/Argos/releases/download/v$V/$P.tar.gz"
curl -fLO "https://github.com/The-Hades-Organization/Argos/releases/download/v$V/SHA256SUMS"
sha256sum --check SHA256SUMS
tar -xzf "$P.tar.gz"
install -Dm755 -t ~/.local/bin "$P/argos" "$P/argos-app"     # qualquer pasta do PATH
argos --version     # argos 1.0.0
```

Se o shell não achar o `argos`, o `~/.local/bin` ainda não está no seu `PATH`: acrescente-o ou, no Ubuntu, entre de novo
na sessão.

Os binários são compilados no Ubuntu 22.04 e pedem glibc 2.35 ou mais nova. A CLI e o supervisor não precisam de mais nada. O app
também carrega do sistema o xcb, o xkbcommon (com a parte de X11), o cliente Wayland e o carregador do Vulkan, e precisa
de um driver Vulkan e de uma fonte. No Ubuntu 22.04 (`mesa-vulkan-drivers` atende AMD e Intel; a NVIDIA tem driver próprio):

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

## Usar o app

```sh
argos-app                 # abre o canvas sobre o supervisor de verdade (sobe um se preciso)
argos-app --demo          # dados de mentira, sem supervisor nem agentes: para conhecer as telas
```

- **R** abre o Recrutar: duas letras filtram o tipo, **Enter** recruta com os campos do último agente daquele tipo
  no projeto, **Tab** edita antes.
- Cada agente é um nó com o terminal dele. Clicar no terminal dá o teclado a ele (todas as teclas vão ao agente,
  inclusive **Esc**); **Ctrl+]** devolve o teclado ao canvas. **P** abre o campo de prompt do nó selecionado
  (**Enter** quebra a linha, **Ctrl+Enter** envia, **Esc** fecha).
- A caixa de decisões, na coluna da esquerda, junta quem espera você: **J**/**K** andam, **Enter** aceita a
  recomendada, **1**–**9** escolhem a opção. **T** abre o terminal do agente da decisão.
- **F** abre o agente em foco (tela cheia); **Esc** volta ao canvas no mesmo enquadramento. No foco, **D** dispensa
  (5 s para desfazer).
- Arrastar o fundo faz pan; **Ctrl** + roda (ou pinça) dá zoom; arrastar o cabeçalho de um nó move o nó.
- "Peça ao time", no topo da coluna, vai ao coordenador. Ele nasce no primeiro pedido (adaptador `claude-code`, ou o
  escolhido na Configuração ou em `ARGOS_COORDENADOR`), e não antes: abrir o app não liga agente pago. O custo dele aparece à parte na barra.
- **Adaptadores** (trilho) mostra o contrato de cada adaptador, recarrega quando o arquivo muda e testa (**T**): um
  agente de prova sobe à parte, os passos do contrato aparecem um a um e o custo vem no fim; **Esc** para o teste.
- **Squads**: **S** abre a paleta; escolher um squad e soltar no quadro pede a tarefa; a confirmação mostra o custo
  estimado antes de convocar. O `orcamento` do manifesto (em US$) só aparece: o Argos não para nem avisa quando o
  custo passa dele. Quem tem `depende_de` espera a entrega declarada (o arquivo existir e não estar vazio).
  A espera sobrevive à queda do supervisor: se quem deve a entrega caiu junto, recrute-o de novo em até 24 h. `argos stop`
  cancela as esperas.
- **Configuração** (no pé do trilho) tem o tema, o movimento, o adaptador do coordenador, um limite de custo por dia,
  que só avisa na barra de estado, e o idioma. **↑**/**↓** andam pelas linhas e **←**/**→** trocam a escolha, que vale e é gravada na
  hora em `<estado>/preferencias.json`. `--theme`, `ARGOS_COORDENADOR`, `ARGOS_MOVIMENTO=0` e `ARGOS_LANG` vencem o
  arquivo (no supervisor, o arquivo vence `ARGOS_LANG`).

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

Este texto usa os nomes das telas em português.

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

A CLI sobe o supervisor sozinha quando um comando precisa dele (`recruit`, `coordinator`, `summon`).

```sh
argos recruit claude-code --dir ~/proj --model sonnet --prompt "revise a PR 12"
argos recruit shell --prompt -  < roteiro.txt     # `-` lê da entrada padrão
argos list [--json]
argos state <agente> [--json]    # estado, pendência e opções numeradas
argos screen <agente> [--lines 20]
argos prompt <agente> "texto"
argos answer <agente> recommended | 2 | allow | always | deny | approve | decline
argos answer <agente> --text "azul"           # pergunta com texto livre
argos dismiss <agente>           # 5 s para desfazer
argos undo [token]
argos switch-model <agente> opus
argos frame agent|project|summons <id>
argos adapters list | test <id>
argos squad list | show <id> | save <pasta> | retire <id> | summon <id> --task "…"
argos coordinator [--adapter claude-code]       # um só vivo; --show-brief imprime o brief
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
- **Recarga de adaptadores.** A pasta `<config>/adapters` é conferida a cada segundo. Ler estado, Responder, Comandos,
  Custo e contexto e Trocar modelo valem na hora para os vivos; Identidade, Iniciar e Mandar prompt, para os próximos
  recrutas. Versão que não carrega deixa os vivos na última válida, e o app recebe o erro.
- **Cliente lento** não trava ninguém: cada cliente tem fila limitada; cheia, as mensagens são descartadas e ele recebe
  `ressincronizar`. Um agente que cai não derruba os outros.
- **Hades-Core.** Com work root, o supervisor grava `argos.*` no diário e registra o agente em
  `<orch>/agents/argos-<sessão>.json` (`"origem": "argos"`, sem `worktree`, para o hook não desviar o diário de outras
  sessões do mesmo diretório).

## Estado

Versão 1.0.0, com binários para Linux x86_64. O que toda 1.x mantém está no
[COMPATIBILITY.md](COMPATIBILITY.md#compatibilidade), e como atualizar está no [changelog](CHANGELOG.md#upgrading-from-03x),
em inglês. A interface e a CLI são em
inglês, com português do Brasil à escolha. O núcleo (`argos-core`) tem o contrato de adaptador (oito partes, com os de fábrica de
Claude Code, Codex, Gemini CLI, OpenCode, agy e shell), a máquina de estados do agente e os leitores das três fontes,
o responder, o modelo e o arquivo do canvas, os squads e a convocação, e o protocolo do supervisor. O supervisor, a CLI
e o cliente (`argos-sessao`) têm testes de integração sobre PTYs reais. O app abre sobre o supervisor de verdade: o
canvas, os terminais, a caixa de decisões, o foco, o Recrutar, os Adaptadores (com teste pelo supervisor e recarga),
os Squads (convocação com espera de `depende_de`), o Histórico e a Configuração leem e escrevem pelo supervisor e pelo disco, fora da
thread de interface. Há testes de interação do gpui (teclado e mouse) e testes ponta a ponta do app com o supervisor
em pastas temporárias.

Limites conhecidos:

- O Argos não é isolamento. Todo agente roda com a sua conta: pode gravar nos arquivos do Argos, encerrar o supervisor
  ou agir por um programa de fora do Argos. Veja o [SECURITY.md](SECURITY.md#limites).
- Depois de um `kill -9` no supervisor, um programa que um agente deixou para trás e que limpou o próprio ambiente conta
  como seu para o supervisor seguinte.
- Só Linux x86_64: não há binários para outros sistemas ou arquiteturas, e o Argos não é testado neles.
- O orçamento de um squad (`orcamento`) é só referência: o Argos não para nem avisa acima dele.
- O coordenador precisa do adaptador `claude-code` disponível (ou outro, escolhido na Configuração ou em
  `ARGOS_COORDENADOR`); sem ele, a coluna diz por quê e o resto do app funciona.
- A galeria de componentes (`argos-app --gallery`, para desenvolvimento) tem os dados de exemplo em português.
- Não há: mandar prompt por argumento (recriar o processo a cada prompt; nenhum adaptador de fábrica usa), acesso pelo
  celular e o backend herdr.

## Relação com o Hades-Skill

Faz parte da reescrita em Rust das ferramentas do [Hades-Skill](https://github.com/The-Hades-Organization/Hades-Skill). O Hades-Skill continua sendo a fonte até o corte, quando passa a chamar o binário.

## Licença

GPL-3.0. Veja `LICENSE`.
