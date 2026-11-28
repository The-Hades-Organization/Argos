//! Hooks do Claude Code como sinais da máquina de estados.

use argos_core::adapter::eventos::{EventoLido, aviso_pede_permissao};
use argos_core::adapter::fabrica::ADAPTADORES_DE_FABRICA;
use argos_core::adapter::Adaptador;
use argos_core::estado::Estado;
use argos_core::pendencia::TipoPendencia;

fn adaptador(nome: &str) -> Adaptador {
    let (_, texto) = ADAPTADORES_DE_FABRICA.iter().find(|(a, _)| *a == nome).unwrap();
    Adaptador::carregar(nome, texto).unwrap()
}

#[test]
fn cada_evento_diz_o_estado() {
    let a = adaptador("claude-code.toml");
    let estado = |tipo: &str| a.sinal_do_evento(tipo, 7).map(|s| s.estado);
    assert_eq!(estado("tool_pre"), Some(Estado::Trabalhando));
    assert_eq!(estado("PostToolUse"), Some(Estado::Trabalhando));
    assert_eq!(estado("permission"), Some(Estado::EsperandoVoce(TipoPendencia::Permissao)));
    assert_eq!(estado("stop"), Some(Estado::Ocioso));
    assert_eq!(estado("Stop"), Some(Estado::Ocioso));
    assert_eq!(estado("notification"), None);
    assert_eq!(estado("qualquer-coisa"), None);
    assert_eq!(a.sinal_do_evento("stop", 7).unwrap().em_ms, 7);
}

#[test]
fn adaptador_sem_fonte_de_eventos_nao_gera_sinal() {
    assert!(adaptador("codex.toml").sinal_do_evento("stop", 1).is_none());
}

#[test]
fn o_evento_mais_recente_vale_em_qualquer_ordem() {
    let a = adaptador("claude-code.toml");
    let eventos = vec![
        EventoLido { tipo: "tool_post".into(), em_ms: 30 },
        EventoLido { tipo: "permission".into(), em_ms: 20 },
        EventoLido { tipo: "notification".into(), em_ms: 99 },
        EventoLido { tipo: "tool_pre".into(), em_ms: 10 },
    ];
    // `tool_post` depois de `permission` já resolveu a espera.
    assert_eq!(a.sinal_dos_eventos(&eventos).unwrap().estado, Estado::Trabalhando);
    assert!(a.sinal_dos_eventos(&[]).is_none());
}

#[test]
fn aviso_de_permissao() {
    assert!(aviso_pede_permissao("Claude needs your permission to use Bash"));
    assert!(!aviso_pede_permissao("Claude is waiting for your input"));
}
