# Security policy

**English** · [Português (Brasil)](#política-de-segurança)

Argos starts command-line agents with your user account, types into their terminals and answers their permission requests, so a bug that lets someone else do any of that is a security issue.

## Reporting a vulnerability

Report it privately through GitHub Security Advisories: **Security → Report a vulnerability** on this repository ([direct link](https://github.com/The-Hades-Organization/Argos/security/advisories/new)). If that button is not available to you, open an issue that only says you have a security report and asks for a private contact. Do not describe the problem in a public issue, pull request or discussion.

Include the version (`argos --version`), the part involved (app, CLI, supervisor or adapter), the steps that reproduce the problem, what happened and what you expected. Remove tokens, prompts and terminal output that you do not want to share.

What to expect:

- **Acknowledgement** within 7 days.
- **Assessment** (accepted, declined with a reason, or more information needed) within 14 days of the acknowledgement.
- **Fix and advisory**: we agree a fix and a release date with you, aim to release within 90 days of the report, and publish a GitHub Security Advisory, crediting you unless you prefer not to be named. Please keep the report private until then.

## Supported versions

Argos is pre-1.0: only the latest release receives security fixes.

## What is in scope

- **The supervisor**: another user of the machine controlling your agents.
- **The coordinator's limits**: the coordinator, or a process it started, making a change that should have waited for your approval.
- **Answers**: a decision sent to the wrong agent or request, or a permission granted without an action of yours.
- **Terminal output**: text printed by an agent that makes the app or the supervisor run a command, write a file or crash.
- **Files**: an adapter, squad or canvas file that makes Argos write where it should not.

## What is not in scope

- What an agent does with the permissions you gave it, and the behavior of the agents themselves (Claude Code, Codex and the others).
- An adapter or squad that you installed and that starts the command it declares.
- Findings that need access to your own user account or root.
- Vulnerabilities in a dependency with no way to reach them through Argos: report these upstream.

---

# Política de segurança

O Argos inicia agentes de linha de comando com a sua conta, digita nos terminais deles e responde aos pedidos de permissão, então um bug que deixa outra pessoa fazer isso é um problema de segurança.

## Reportando uma vulnerabilidade

Reporte de forma privada pelos GitHub Security Advisories: **Security → Report a vulnerability** neste repositório ([link direto](https://github.com/The-Hades-Organization/Argos/security/advisories/new)). Se esse botão não aparecer para você, abra uma issue dizendo só que tem um relato de segurança e pedindo um contato privado. Não descreva o problema em issue, pull request ou discussão pública.

Inclua a versão (`argos --version`), a parte envolvida (app, CLI, supervisor ou adaptador), os passos que reproduzem o problema, o que aconteceu e o que era esperado. Tire tokens, prompts e saídas de terminal que não queira compartilhar.

O que esperar:

- **Confirmação de recebimento** em até 7 dias.
- **Avaliação** (aceito, recusado com motivo ou pedido de mais informação) em até 14 dias após a confirmação.
- **Correção e aviso**: combinamos a correção e a data da release com você, buscamos publicar em até 90 dias do reporte e publicamos um GitHub Security Advisory, dando o crédito a você, salvo se preferir não ser citado. Mantenha o reporte privado até lá.

## Versões suportadas

O Argos está antes da 1.0: só a última release recebe correções de segurança.

## O que está no escopo

- **O supervisor**: outro usuário da máquina que controla os seus agentes.
- **Os limites do coordenador**: o coordenador, ou um processo que ele iniciou, fazendo uma mudança que devia esperar a sua aprovação.
- **Respostas**: decisão enviada ao agente errado ou à pendência errada, ou permissão dada sem uma ação sua.
- **Saída do terminal**: texto impresso por um agente que faz o app ou o supervisor executar um comando, gravar um arquivo ou cair.
- **Arquivos**: adaptador, squad ou arquivo do canvas que faz o Argos gravar onde não devia.

## O que fica fora do escopo

- O que um agente faz com as permissões que você deu, e o comportamento dos agentes em si (Claude Code, Codex e os outros).
- Um adaptador ou squad que você instalou e que inicia o comando que declara.
- Achados que exigem acesso à sua própria conta ou root.
- Vulnerabilidades numa dependência sem caminho de alcance pelo Argos: reporte ao projeto de origem.
