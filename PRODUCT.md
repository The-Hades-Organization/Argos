# Product

<!-- impeccable:product-schema 1 -->

> Gerado a partir da proposta aprovada (`docs/proposta/*.md`) e do `DESIGN.md`, sem entrevista, por decisão do dono
> em 21/12. O que não está escrito nesses documentos vem marcado como **(suposição)**. Visual, tokens e componentes
> ficam no `DESIGN.md` e em `design/design-system/`; este arquivo guarda só a verdade de produto.

## Platform

Desktop nativo em gpui (Linux; Wayland e X11). Não é `web`: o Argos é um app gpui da família Hades, embutível no
Hades-Panel. Celular fora desta rodada (`docs/proposta/perguntas-abertas.md`).

## Users

Um dev só, o dono: técnico, na mesa, com nove ou mais agentes de linha de comando vivos ao mesmo tempo e de tipos
diferentes (Claude Code, Codex, Gemini CLI, OpenCode, agy e os que vierem). Lê texto técnico em pt-BR e quer a
interface curta e direta. Acompanha muito pelo celular quando sai da mesa (como responder de lá ainda não está
decidido).

O trabalho dele na tela principal: ver quem precisa dele e responder.

## Product Purpose

Acompanhar muitos agentes num canvas e responder, sem abrir o terminal, o que cada um pede (permissão, pergunta,
plano, proposta). Recrutar, acompanhar e dispensar com menos passos que no Argos atual. Montar squads: times salvos
em disco, propostos pelo coordenador, aprovados pelo dono e convocados de novo para tarefas futuras.

Sucesso: com nove ou mais agentes vivos, achar quem espera e responder deixa de ser o gargalo. Responder a
recomendada custa uma tecla; recrutar custa três (`R`, duas letras, `Enter`).

## Positioning

Uma caixa de decisões sempre à vista ao lado de um canvas espacial, sobre um supervisor próprio (`argos serve`) que
mantém as sessões vivas quando o app fecha, e um contrato de adaptador em arquivo que aceita qualquer agente de linha
de comando sem código por agente. O estado vem do contrato (eventos, arquivo de sessão, padrão de tela), com
"(inferido)" quando só a tela o sustenta.

## Operating Context

- Mesa com monitor de 1440 px ou mais; janela redimensionável até 1024 px.
- Teclado primeiro: tudo por teclado, mouse opcional. Atalhos da tela principal em `docs/proposta/uso.md`.
- Convive com as outras ferramentas da Hades (Hades-Core para paths, work root, registro e diário; Hades-Panel, que
  pode embutir a view). Sem o work root do Hades, funciona para agentes avulsos com uma faixa de aviso.
- O Argos Rust entra **lado a lado** com o canvas web atual: nada do que existe (Hades-Skill, canvas web,
  Hades-Panel) muda nesta rodada.

## Capabilities and Constraints

- Coluna fixa do coordenador (pedido ao time em texto + caixa de decisões) e canvas à direita, enquadrado no grupo de
  que se está falando; zoom semântico com nove ou mais agentes.
- Terminal próprio, desenhado pelo app, sobre sessões do supervisor.
- Adaptadores de fábrica e do dono, só leitura na tela (edita-se o arquivo); oito partes no contrato: as sete da
  proposta mais a troca de modelo, opcional, decidida pelo dono em 21/12.
- Dispensar sem confirmação, com 5 s para desfazer; encerrado sai do canvas para o Histórico depois de 10 min.
- Erros do sistema numa faixa no topo do canvas, com a causa e a ação.
- Em aberto: custo em `US$` (suposição da proposta: os agentes cobram em dólar); atalhos do Argos atual que
  continuam; acesso pelo celular.

## Brand Commitments

- Família Hades; design system de referência é o Hades-UI v0.3.1. Voz: inglês, com pt-BR à escolha; direta, "ferramenta de operação, não
  vitrine". Um nome por conceito (agente, recrutar, dispensar, esperando você).
- Formatos em pt-BR: data `28/11`, hora `14h05` (24 h), decimal com vírgula, custo `US$ 0,42`. Em inglês: `Nov 28`,
  `14:05`, decimal com ponto, `US$ 0.42`.
- Ícones só do Hades-UI (Lucide ISC + próprios MIT, com `argos`). Ícone de marca de terceiro não entra no app.

## Evidence on Hand

- Proposta aprovada: `docs/proposta/` (produto, conceitos, arquitetura, uso, decisões, perguntas abertas, páginas).
- Telas aprovadas: `design/telas/*.html`, `design/direcoes/squads-planta.html`.
- Design system: `design/design-system/project/` (tokens, componentes com README e preview, ícones).
- Não há usuários além do dono, métricas de uso ou depoimentos; nada disso deve ser inventado.

## Product Principles

1. Quem espera o dono aparece primeiro, e responder fica a um passo.
2. Estado primeiro e nunca adivinhado em silêncio: o que é inferido diz que é.
3. Nada do que o dono arrumou some sozinho (canvas ilegível não é regravado, conflito não se mescla sozinho).
4. Menos passos que o Argos atual em cada fluxo repetido.
5. O canvas ocupa a janela; controles flutuam, sem barras empilhadas.

## Accessibility & Inclusion

WCAG AA nos pares de texto dos dois temas; nome acessível em todo controle; estado nunca só por cor (cor + forma +
palavra); foco visível só por teclado (anel azul); movimento só com sentido e todo desligável.
