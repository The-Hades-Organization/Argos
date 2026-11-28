//! Padrões de tela sobre capturas de terminal reais do Claude Code 2.1.332 (pty 120x40) e sobre texto sintético
//! onde a captura real não existe (o diálogo de permissão não foi visto na máquina).

use argos_core::adapter::fabrica::ADAPTADORES_DE_FABRICA;
use argos_core::adapter::tela::limpar_terminal;
use argos_core::adapter::Adaptador;
use argos_core::estado::Estado;
use argos_core::pendencia::TipoPendencia;

fn fabrica(nome: &str) -> Adaptador {
    let (_, texto) = ADAPTADORES_DE_FABRICA.iter().find(|(a, _)| *a == nome).unwrap();
    Adaptador::carregar(nome, texto).unwrap()
}

fn captura(nome: &str) -> String {
    let bruto = std::fs::read(format!("{}/tests/fixtures/adaptador/{nome}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    limpar_terminal(&String::from_utf8_lossy(&bruto))
}

#[test]
fn captura_real_trabalhando_comeca_no_spinner() {
    let claude = fabrica("claude-code.toml");
    let tela = captura("claude-code-trabalhando-e-fim.raw");
    // Só o trecho até o spinner: a captura inteira termina de volta na caixa de entrada.
    let ate_o_spinner = &tela[..tela.find("esc to interrupt").unwrap() + "esc to interrupt".len()];
    let leitura = claude.ler_tela(ate_o_spinner).expect("o spinner é lido");
    assert_eq!(leitura.estado, Estado::Trabalhando);
}

#[test]
fn captura_real_ociosa_le_ocioso() {
    let claude = fabrica("claude-code.toml");
    let leitura = claude.ler_tela(&captura("claude-code-ocioso.raw")).expect("a caixa de entrada é lida");
    assert_eq!(leitura.estado, Estado::Ocioso);
}

#[test]
fn captura_real_do_fim_do_trabalho_volta_a_ocioso() {
    let claude = fabrica("claude-code.toml");
    let tela = captura("claude-code-trabalhando-e-fim.raw");
    let leitura = claude.ler_tela(&tela).expect("a tela termina na caixa de entrada");
    assert_eq!(leitura.estado, Estado::Ocioso);
}

#[test]
fn texto_sintetico_de_permissao_vira_pendencia_com_opcoes() {
    // Sintético: o diálogo de permissão do Claude Code não foi capturado na máquina.
    let claude = fabrica("claude-code.toml");
    let tela = "Bash command\n\n  rm -rf build\n\n Do you want to proceed?\n 1. Yes\n 2. No\n";
    let leitura = claude.ler_tela(tela).unwrap();
    assert_eq!(leitura.estado, Estado::EsperandoVoce(TipoPendencia::Permissao));
    assert_eq!(leitura.descricao.as_deref(), Some("Do you want to proceed?"));
    let pendencia = claude.pendencia_da_leitura(&leitura, "p1", "agente-1", 10).unwrap().unwrap();
    assert_eq!(pendencia.tipo, TipoPendencia::Permissao);
    let ids: Vec<&str> = pendencia.opcoes.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(ids, ["sim", "sempre", "nao"]);
}

#[test]
fn sem_padrao_que_case_nao_ha_sinal() {
    let claude = fabrica("claude-code.toml");
    assert!(claude.ler_tela("compilando...\n3 arquivos\n").is_none());
    assert!(fabrica("shell.toml").ler_tela("$ ls\n").is_none());
}

#[test]
fn so_as_ultimas_linhas_valem() {
    let claude = fabrica("claude-code.toml");
    let mut tela = String::from("Do you want to proceed?\n");
    for i in 0..60 {
        tela.push_str(&format!("linha {i}\n"));
    }
    assert!(claude.ler_tela(&tela).is_none(), "a pergunta antiga ficou fora das 30 últimas linhas");
}

#[test]
fn linha_enorme_e_cortada_e_nao_trava() {
    let claude = fabrica("claude-code.toml");
    let tela = format!("{}\n", "a".repeat(5_000_000));
    assert!(claude.ler_tela(&tela).is_none());
}

#[test]
fn limpar_terminal_tira_escapes_e_controles() {
    assert_eq!(limpar_terminal("\u{1b}[38;2;1;2;3mola\u{1b}[39m\r\n\u{7}x"), "ola\nx");
    assert_eq!(limpar_terminal("\u{1b}]0;titulo\u{7}texto"), "texto");
}
