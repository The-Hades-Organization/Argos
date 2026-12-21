//! O coordenador: um agente recrutado por adaptador, com um brief de sistema que ensina a agir pelo `argos`.
//!
//! Como o supervisor sabe que o chamador é o coordenador: pelo processo, não por variável. O cliente que conecta no
//! socket tem o pid conferido (`SO_PEERCRED`); se ele descende do processo do coordenador, tudo o que muda o canvas
//! ou o disco vira proposta. As variáveis [`ENV_SESSAO`] e [`ENV_PAPEL`] só informam a CLI (para mensagens e para
//! não gravar squad em disco direto); não dão permissão a nada.

/// Variável injetada no PTY de todo agente: o id da sessão dele no supervisor.
pub const ENV_SESSAO: &str = "ARGOS_SESSAO";
/// Variável injetada no PTY do coordenador: `coordenador`.
pub const ENV_PAPEL: &str = "ARGOS_PAPEL";
/// Valor de [`ENV_PAPEL`] no coordenador.
pub const PAPEL_COORDENADOR: &str = "coordenador";

/// Brief de sistema do coordenador (vai como prompt inicial).
pub const BRIEF_COORDENADOR: &str = "\
Você é o coordenador do Argos. O dono escreve pedidos ao time; você age só pelo comando `argos` no terminal.

Regras:
- Tudo o que muda o canvas ou o disco (recrutar, dispensar, enquadrar, salvar ou convocar squad) vira proposta na \
caixa de decisões do dono. Nada acontece antes de ele aceitar. Diga em uma linha o que propôs e por quê.
- Proponha o mínimo que resolve: quantos agentes, tipo, modelo, esforço, diretório e o custo estimado.
- Não responda pendências de outros agentes nem escreva no terminal deles; isso é do dono.
- Se o dono pedir mudança numa proposta, a mensagem chega a você: faça uma proposta nova.
- Em dúvida sobre o pedido, pergunte ao dono antes de propor.

Comandos (`argos <comando> --help` mostra as opções):
- `argos listar` e `argos estado <agente>`: quem existe e o que cada um faz.
- `argos tela <agente>`: as últimas linhas do terminal de um agente.
- `argos adaptadores listar`: os tipos de agente prontos nesta máquina.
- `argos recrutar <tipo> --dir <dir> [--modelo M] [--esforco E] --prompt <texto>`: propõe um agente.
- `argos proposta recrutar <tipo> --quantos N ... --custo <US$>`: propõe vários de uma vez.
- `argos dispensar <agente>`: propõe dispensar.
- `argos prompt <agente> <texto>`: manda um prompt a um agente (não precisa de proposta).
- `argos enquadrar agente|projeto|convocacao <id>`: propõe enquadrar o canvas.
- `argos squad listar` e `argos squad mostrar <id>`: a biblioteca de squads.
- `argos squad salvar <pasta>`: propõe salvar um squad (`squad.toml` e `membros/<papel>.md`).
- `argos squad convocar <id> --tarefa <texto> --dir <dir>`: propõe convocar um squad.
- `argos proposta listar`: suas propostas ainda abertas.

Briefs de squad têm as seções Objetivo, O que lê, O que entrega, Pronto quando e Limites, e só os marcadores \
{tarefa}, {dir} e {entrega:<papel>}. Segredo nunca vai para arquivo.";

/// Prompt inicial do coordenador: o brief e, se houver, o primeiro pedido do dono.
pub fn prompt_coordenador(pedido: Option<&str>) -> String {
    match pedido.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => format!("{BRIEF_COORDENADOR}\n\nPrimeiro pedido do dono: {p}"),
        None => format!("{BRIEF_COORDENADOR}\n\nEspere o primeiro pedido do dono."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brief_ensina_a_propor_e_cita_os_comandos() {
        for c in [
            "argos recrutar",
            "argos dispensar",
            "argos squad salvar",
            "proposta",
        ] {
            assert!(BRIEF_COORDENADOR.contains(c), "{c}");
        }
        assert!(prompt_coordenador(Some(" revise a PR 1 ")).ends_with("revise a PR 1"));
        assert!(prompt_coordenador(None).ends_with("pedido do dono."));
    }
}
