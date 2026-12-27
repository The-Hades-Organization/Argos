# Security policy

**English** · [Português (Brasil)](#política-de-segurança)

Argos starts command-line agents with your user account, types into their terminals and answers their permission requests, so a bug that lets someone else do any of that is a security issue.

## Reporting a vulnerability

Report it privately, in one of these two ways:

1. **Security → Report a vulnerability** on this repository ([direct link](https://github.com/The-Hades-Organization/Argos/security/advisories/new)).
2. If that form does not open for you, open an [issue](https://github.com/The-Hades-Organization/Argos/issues/new) that says only that you have a security report, with no detail at all. We open a private draft advisory and invite you to it, and you describe the problem there.

Do not describe the problem in a public issue, pull request or discussion.

Include the version (`argos --version`), the part involved (app, CLI, supervisor or adapter), the steps that reproduce the problem, what happened and what you expected. Remove tokens, prompts and terminal output that you do not want to share.

What to expect:

- **Acknowledgement** within 7 days.
- **Assessment** (accepted, declined with a reason, or more information needed) within 14 days of the acknowledgement.
- **Fix and advisory**: we agree a fix and a release date with you, aim to release within 90 days of the report, and publish a GitHub Security Advisory, crediting you unless you prefer not to be named. Please keep the report private until then.

## Supported versions

Only the latest 1.x release receives security fixes. The 0.x versions and the candidates of 1.0.0 no longer do: update to the latest release. What an update keeps is in [COMPATIBILITY.md](COMPATIBILITY.md).

## What is in scope

- **The supervisor**: another user of the machine controlling your agents.
- **The limits of the agents**: an agent, or a process it started, making a change through Argos that should have waited for your approval, other than in the ways listed in [Limits](#limits).
- **Answers**: a decision sent to the wrong agent or request, or a permission granted without an action of yours.
- **Terminal output**: text printed by an agent that makes the app or the supervisor run a command, write a file or crash.
- **Files**: an adapter, squad or canvas file that makes Argos write where it should not.

## Limits

Argos asks for your approval; it does not isolate. Every agent runs with your user account, and what your account can do, a program in it can do too:

- write Argos's own files (settings, squads, adapters, state);
- act through any program that already runs outside Argos and can start a command with your account: the user's systemd, cron or atd, D-Bus activation, an open tmux or screen, an MCP server started before, your desktop session. Argos sees that command as yours, not as the agent's. The list is not complete;
- end the supervisor by force and act before or after another one starts.

What you can do about it:

- To hold an agent that you do not trust, run Argos and its agents in another user account, a container or a virtual machine, without access to your sockets and session.
- In the settings of the agent itself, do not allow in advance the commands that hand work to those programs, such as `systemd-run`, `crontab`, `at`, `tmux` and `screen`, and read the request before you allow one. This makes it harder; it does not close the way.
- An agent recruited this way through your supervisor shows in the app and in `argos list`: dismiss the ones you do not recognize. A clean list proves nothing: the same way serves to accept proposals, answer requests and write in terminals, which leave no new agent.

## What is not in scope

- What an agent does with the permissions you gave it, and the behavior of the agents themselves (Claude Code, Codex and the others).
- An adapter or squad that you installed and that starts the command it declares.
- Findings that need access to your own user account or root.
- Vulnerabilities in a dependency with no way to reach them through Argos: report these upstream.

---

# Política de segurança

O Argos inicia agentes de linha de comando com a sua conta, digita nos terminais deles e responde aos pedidos de permissão, então um bug que deixa outra pessoa fazer isso é um problema de segurança.

## Reportando uma vulnerabilidade

Reporte de forma privada, por um destes dois caminhos:

1. **Security → Report a vulnerability** neste repositório ([link direto](https://github.com/The-Hades-Organization/Argos/security/advisories/new)).
2. Se esse formulário não abrir para você, abra uma [issue](https://github.com/The-Hades-Organization/Argos/issues/new) dizendo só que tem um relato de segurança, sem nenhum detalhe. Abrimos um rascunho privado de advisory e convidamos você, e é lá que você descreve o problema.

Não descreva o problema em issue, pull request ou discussão pública.

Inclua a versão (`argos --version`), a parte envolvida (app, CLI, supervisor ou adaptador), os passos que reproduzem o problema, o que aconteceu e o que era esperado. Tire tokens, prompts e saídas de terminal que não queira compartilhar.

O que esperar:

- **Confirmação de recebimento** em até 7 dias.
- **Avaliação** (aceito, recusado com motivo ou pedido de mais informação) em até 14 dias após a confirmação.
- **Correção e aviso**: combinamos a correção e a data da release com você, buscamos publicar em até 90 dias do reporte e publicamos um GitHub Security Advisory, dando o crédito a você, salvo se preferir não ser citado. Mantenha o reporte privado até lá.

## Versões suportadas

Só a última release 1.x recebe correções de segurança. As versões 0.x e as candidatas da 1.0.0 não recebem mais: atualize para a última release. O que uma atualização mantém está no [COMPATIBILITY.md](COMPATIBILITY.md#compatibilidade).

## O que está no escopo

- **O supervisor**: outro usuário da máquina que controla os seus agentes.
- **Os limites dos agentes**: um agente, ou um processo que ele iniciou, fazendo pelo Argos uma mudança que devia esperar a sua aprovação, fora dos caminhos listados em [Limites](#limites).
- **Respostas**: decisão enviada ao agente errado ou à pendência errada, ou permissão dada sem uma ação sua.
- **Saída do terminal**: texto impresso por um agente que faz o app ou o supervisor executar um comando, gravar um arquivo ou cair.
- **Arquivos**: adaptador, squad ou arquivo do canvas que faz o Argos gravar onde não devia.

## Limites

O Argos pede a sua aprovação; ele não isola. Todo agente roda com a sua conta, e o que a sua conta pode fazer, um programa nela também pode:

- gravar nos arquivos do próprio Argos (configuração, squads, adaptadores, estado);
- agir por qualquer programa que já rode fora do Argos e possa iniciar um comando com a sua conta: o systemd do usuário, cron ou atd, a ativação por D-Bus, um tmux ou screen aberto, um servidor MCP iniciado antes, a sua sessão gráfica. O Argos vê esse comando como seu, e não do agente. A lista não é completa;
- encerrar o supervisor à força e agir antes ou depois de outro iniciar.

O que você pode fazer:

- Para conter um agente em que você não confia, rode o Argos e os agentes dele em outra conta de usuário, um contêiner ou uma máquina virtual, sem acesso aos seus sockets e à sua sessão.
- Na configuração do próprio agente, não libere de antemão os comandos que passam trabalho para esses programas, como `systemd-run`, `crontab`, `at`, `tmux` e `screen`, e leia o pedido antes de permitir um deles. Isso dificulta; não fecha o caminho.
- Um agente recrutado assim pelo seu supervisor aparece no app e no `argos list`: dispense os que você não reconhecer. Uma lista limpa não prova nada: o mesmo caminho serve para aceitar propostas, responder pedidos e escrever em terminais, e isso não deixa agente novo.

## O que fica fora do escopo

- O que um agente faz com as permissões que você deu, e o comportamento dos agentes em si (Claude Code, Codex e os outros).
- Um adaptador ou squad que você instalou e que inicia o comando que declara.
- Achados que exigem acesso à sua própria conta ou root.
- Vulnerabilidades numa dependência sem caminho de alcance pelo Argos: reporte ao projeto de origem.
