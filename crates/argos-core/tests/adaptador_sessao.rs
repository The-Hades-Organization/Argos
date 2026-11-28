//! Leitor do arquivo de sessão do Claude Code (JSONL pequeno e sintético; o formato é o do arquivo real).

use std::io::Cursor;
use std::path::Path;

use argos_core::adapter::contrato::{Custo, LeitorDeSessao, PrecoPorModelo};
use argos_core::adapter::sessao::{ErroDeSessao, caminho_da_sessao_claude_code};

fn custo(janela: Option<u64>, com_preco: bool) -> Custo {
    Custo {
        leitor: LeitorDeSessao::ClaudeCode,
        janela_de_contexto: janela,
        precos: if com_preco {
            vec![PrecoPorModelo {
                modelo_prefixo: "modelo-x".into(),
                entrada: 1.0,
                saida: 2.0,
                cache_leitura: 0.5,
                cache_escrita: 1.5,
            }]
        } else {
            Vec::new()
        },
    }
}

fn linha(id: &str, modelo: &str, entrada: u64, saida: u64, lido: u64, escrito: u64, quando: &str) -> String {
    format!(
        "{{\"type\":\"assistant\",\"timestamp\":\"{quando}\",\"message\":{{\"id\":\"{id}\",\"model\":\"{modelo}\",\"usage\":{{\"input_tokens\":{entrada},\"output_tokens\":{saida},\"cache_read_input_tokens\":{lido},\"cache_creation_input_tokens\":{escrito}}}}}}}\n"
    )
}

#[test]
fn dedupe_por_id_modelo_e_contexto_da_ultima_chamada() {
    let mut jsonl = String::new();
    jsonl += &linha("m1", "modelo-x", 100, 10, 0, 1_000, "2026-11-28T10:00:00.000Z");
    // A mesma resposta aparece em várias linhas do arquivo (um bloco por linha): vale uma vez, a última.
    jsonl += &linha("m2", "modelo-x", 5, 20, 1_000, 200, "2026-11-28T10:00:01.000Z");
    jsonl += &linha("m2", "modelo-x", 5, 40, 1_000, 200, "2026-11-28T10:00:02.000Z");
    jsonl += "{\"type\":\"user\",\"message\":{\"content\":\"oi\"}}\nnão é json\n\n";
    jsonl += "{\"type\":\"assistant\",\"isSidechain\":true,\"message\":{\"id\":\"lateral\",\"model\":\"modelo-x\",\"usage\":{\"input_tokens\":999999}}}\n";

    let custo = custo(Some(10_000), true);
    let leitura = LeitorDeSessao::ClaudeCode.ler(Cursor::new(jsonl), Some(&custo)).unwrap();

    assert_eq!(leitura.modelo.as_deref(), Some("modelo-x"));
    assert_eq!(leitura.tokens.entrada, 105);
    assert_eq!(leitura.tokens.saida, 50);
    assert_eq!(leitura.tokens.cache_leitura, 1_000);
    assert_eq!(leitura.tokens.cache_escrita, 1_200);
    assert_eq!(leitura.contexto_usado, Some(5 + 1_000 + 200));
    assert!((leitura.contexto_percentual.unwrap() - 12.05).abs() < 1e-9);
    assert_eq!(leitura.linhas_ilegiveis, 1);
    let esperado = (105.0 * 1.0 + 50.0 * 2.0 + 1_000.0 * 0.5 + 1_200.0 * 1.5) / 1_000_000.0;
    assert!((leitura.custo_usd.unwrap() - esperado).abs() < 1e-12);
    assert!(leitura.ultima_acao_em_ms.is_some());
}

#[test]
fn sem_preco_declarado_nao_ha_custo_inventado() {
    let jsonl = linha("m1", "modelo-x", 10, 10, 0, 0, "2026-11-28T10:00:00.000Z");
    let sem_preco = custo(None, false);
    let leitura = LeitorDeSessao::ClaudeCode.ler(Cursor::new(jsonl.clone()), Some(&sem_preco)).unwrap();
    assert!(leitura.custo_usd.is_none());
    assert!(leitura.contexto_percentual.is_none());
    assert_eq!(leitura.contexto_usado, Some(10));
    // Modelo sem preço declarado também não custa nada inventado.
    let outro = linha("m1", "outro-modelo", 10, 10, 0, 0, "2026-11-28T10:00:00.000Z");
    let com_preco = custo(None, true);
    assert!(LeitorDeSessao::ClaudeCode.ler(Cursor::new(outro), Some(&com_preco)).unwrap().custo_usd.is_none());
    assert!(LeitorDeSessao::ClaudeCode.ler(Cursor::new(jsonl), None).unwrap().custo_usd.is_none());
}

#[test]
fn arquivo_vazio_nao_tem_leitura() {
    let leitura = LeitorDeSessao::ClaudeCode.ler(Cursor::new(""), None).unwrap();
    assert!(leitura.modelo.is_none() && leitura.contexto_usado.is_none() && leitura.custo_usd.is_none());
}

#[test]
fn caminho_da_sessao_e_confinado() {
    let c = caminho_da_sessao_claude_code(Path::new("/home/u"), Path::new("/home/u/meu projeto"), "abc-123").unwrap();
    assert_eq!(c, Path::new("/home/u/.claude/projects/-home-u-meu-projeto/abc-123.jsonl"));
    for ruim in ["", "../x", "a/b", "a\u{0}b"] {
        assert!(matches!(
            caminho_da_sessao_claude_code(Path::new("/h"), Path::new("/d"), ruim),
            Err(ErroDeSessao::SessaoInvalida)
        ));
    }
}
