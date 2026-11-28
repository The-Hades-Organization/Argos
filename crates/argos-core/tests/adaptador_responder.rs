//! Responder: da pendência e da resposta escolhida às teclas que o adaptador declara.

use argos_core::adapter::fabrica::ADAPTADORES_DE_FABRICA;
use argos_core::adapter::responder::{OPCAO_NAO, OPCAO_SEMPRE, OPCAO_SIM};
use argos_core::adapter::{Adaptador, ErroDeResposta};
use argos_core::pendencia::{Opcao, Pendencia, Resposta, TipoPendencia};

fn de_fabrica(nome: &str) -> Adaptador {
    let (_, texto) = ADAPTADORES_DE_FABRICA.iter().find(|(a, _)| *a == nome).unwrap();
    Adaptador::carregar(nome, texto).unwrap()
}

fn permissao() -> Pendencia {
    let opcoes = vec![Opcao::nova(OPCAO_SIM, "Sim"), Opcao::nova(OPCAO_SEMPRE, "Sempre"), Opcao::nova(OPCAO_NAO, "Não")];
    Pendencia::nova("p1", "a1", TipoPendencia::Permissao, "Rodar?", opcoes, 0).unwrap()
}

#[test]
fn permissao_sim_nao_sempre() {
    let a = de_fabrica("claude-code.toml");
    let p = permissao();
    let teclas = |id: &str| a.teclas_da_resposta(&p, &Resposta::Opcao(id.into())).unwrap();
    assert_eq!(teclas(OPCAO_SIM), b"1");
    assert_eq!(teclas(OPCAO_SEMPRE), b"2");
    assert_eq!(teclas(OPCAO_NAO), b"\x1b");
}

#[test]
fn sempre_nao_declarado_e_recusado() {
    let codex = de_fabrica("codex.toml");
    let e = codex.teclas_da_resposta(&permissao(), &Resposta::Opcao(OPCAO_SEMPRE.into())).unwrap_err();
    assert!(matches!(e, ErroDeResposta::RespostaNaoDeclarada(_)));
}

#[test]
fn opcao_desconhecida_e_pendencia_ja_respondida() {
    let a = de_fabrica("claude-code.toml");
    let p = permissao();
    assert!(matches!(
        a.teclas_da_resposta(&p, &Resposta::Opcao("talvez".into())),
        Err(ErroDeResposta::OpcaoDesconhecida(_))
    ));
    let mut respondida = p;
    respondida.responder(Resposta::Opcao(OPCAO_SIM.into()), 5).unwrap();
    assert!(matches!(
        a.teclas_da_resposta(&respondida, &Resposta::Opcao(OPCAO_SIM.into())),
        Err(ErroDeResposta::PendenciaJaRespondida)
    ));
}

#[test]
fn pergunta_por_numero_e_por_texto_com_enter() {
    let a = de_fabrica("claude-code.toml");
    let opcoes = vec![Opcao::nova("a", "A"), Opcao::nova("b", "B")];
    let p = Pendencia::nova("p2", "a1", TipoPendencia::Pergunta, "Qual?", opcoes, 0).unwrap();
    assert_eq!(a.teclas_da_resposta(&p, &Resposta::Opcao("b".into())).unwrap(), b"2");
    assert_eq!(a.teclas_da_resposta(&p, &Resposta::Texto("use o b".into())).unwrap(), b"use o b\r");
}

#[test]
fn texto_com_controle_ou_vazio_nao_vira_teclas() {
    let a = de_fabrica("claude-code.toml");
    let p = Pendencia::nova("p2", "a1", TipoPendencia::Pergunta, "Qual?", vec![], 0).unwrap();
    assert!(matches!(a.teclas_da_resposta(&p, &Resposta::Texto("  ".into())), Err(ErroDeResposta::TextoVazio)));
    assert!(matches!(
        a.teclas_da_resposta(&p, &Resposta::Texto("x\u{1b}[31m".into())),
        Err(ErroDeResposta::TextoComControle)
    ));
}

#[test]
fn tipo_sem_resposta_declarada() {
    let a = de_fabrica("claude-code.toml");
    let p = Pendencia::nova("p3", "a1", TipoPendencia::Plano, "Plano", vec![], 0).unwrap();
    assert!(matches!(
        a.teclas_da_resposta(&p, &Resposta::Texto("muda".into())),
        Err(ErroDeResposta::TipoNaoDeclarado(_))
    ));
}
