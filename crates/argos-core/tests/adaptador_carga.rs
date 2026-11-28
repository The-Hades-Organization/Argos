//! Carga do contrato v1: os seis de fábrica e cada tipo de erro de carga.

use argos_core::adapter::contrato::{ModoDePrompt, ResultadoDeTela};
use argos_core::adapter::fabrica::ADAPTADORES_DE_FABRICA;
use argos_core::adapter::{Adaptador, CodigoDeCarga};

const MINIMO: &str = "[identidade]\nid = \"x\"\nnome = \"X\"\ncontrato = 1\n\n[iniciar]\ncomando = \"x\"\n";

fn com(extra: &str) -> String {
    format!("{MINIMO}{extra}")
}

fn erro_de(arquivo: &str, texto: &str) -> argos_core::adapter::ErroDeCarga {
    Adaptador::carregar(arquivo, texto).expect_err("devia recusar o arquivo")
}

#[test]
fn os_seis_de_fabrica_carregam() {
    assert_eq!(ADAPTADORES_DE_FABRICA.len(), 6);
    for (arquivo, texto) in ADAPTADORES_DE_FABRICA {
        let adaptador = Adaptador::carregar(arquivo, texto).unwrap_or_else(|e| panic!("{arquivo}: {e}"));
        assert_eq!(format!("{}.toml", adaptador.identidade.id), *arquivo);
        assert_eq!(adaptador.identidade.contrato, 1);
    }
}

#[test]
fn fabrica_declara_o_que_foi_conferido() {
    let carregar = |nome: &str| {
        let (_, texto) = ADAPTADORES_DE_FABRICA.iter().find(|(a, _)| *a == nome).unwrap();
        Adaptador::carregar(nome, texto).unwrap()
    };
    let claude = carregar("claude-code.toml");
    let estado = claude.estado.as_ref().unwrap();
    assert!(claude.custo.is_some());
    assert!(estado.tela.iter().any(|p| p.verificado));
    assert!(
        estado
            .tela
            .iter()
            .filter(|p| matches!(p.resultado, ResultadoDeTela::EsperandoVoce(_)))
            .all(|p| !p.verificado),
        "o diálogo de permissão não foi visto na máquina"
    );
    for nome in ["codex.toml", "gemini-cli.toml", "opencode.toml"] {
        let adaptador = carregar(nome);
        let estado = adaptador.estado.as_ref().unwrap();
        assert!(estado.tela.iter().all(|p| !p.verificado), "{nome} não está instalado para conferir");
        assert!(adaptador.custo.is_none());
    }
    let shell = carregar("shell.toml");
    assert_eq!(shell.iniciar.comando, "/bin/sh");
    assert!(shell.config_da_maquina().saida_prova_pronto);
}

#[test]
fn so_identidade_e_iniciar_sao_obrigatorias() {
    let a = Adaptador::carregar("x.toml", MINIMO).unwrap();
    assert!(a.prompt.is_none() && a.comandos.is_none() && a.estado.is_none());
    assert!(a.responder.is_none() && a.custo.is_none());
}

#[test]
fn marcadores_validos_e_chaves_literais() {
    let texto = MINIMO.replace("comando = \"x\"", "comando = \"x\"\nargumentos = [\"{prompt_inicial}\", \"--em={dir}\", \"{{literal}}\"]");
    let a = Adaptador::carregar("x.toml", &texto).unwrap();
    assert_eq!(a.iniciar.argumentos[2], "{{literal}}");
}

#[test]
fn prompt_por_argumento_e_arquivo() {
    let a = Adaptador::carregar("x.toml", &com("[prompt]\nmodo = \"argumento\"\nargumento = \"--prompt\"\n")).unwrap();
    assert_eq!(a.prompt.unwrap().modo, ModoDePrompt::Argumento { argumento: "--prompt".into() });
    let a = Adaptador::carregar("x.toml", &com("[prompt]\nmodo = \"arquivo\"\narquivo = \"{dir}/p.md\"\n")).unwrap();
    assert!(matches!(a.prompt.unwrap().modo, ModoDePrompt::Arquivo { .. }));
}

#[test]
fn erro_de_sintaxe_diz_arquivo_e_linha() {
    let e = erro_de("x.toml", "[identidade\nid = \"x\"\n");
    assert_eq!(e.codigo, CodigoDeCarga::Sintaxe);
    assert_eq!(e.arquivo, "x.toml");
    assert_eq!(e.linha, Some(1));
    assert!(e.to_string().starts_with("x.toml:1:"));
}

#[test]
fn campo_ausente() {
    let e = erro_de("x.toml", "[identidade]\nid = \"x\"\nnome = \"X\"\ncontrato = 1\n\n[iniciar]\n");
    assert_eq!(e.codigo, CodigoDeCarga::CampoAusente);
    assert!(e.detalhe.contains("comando"));
}

#[test]
fn parte_obrigatoria_ausente() {
    let e = erro_de("x.toml", "[identidade]\nid = \"x\"\nnome = \"X\"\ncontrato = 1\n");
    assert_eq!(e.codigo, CodigoDeCarga::CampoAusente);
    assert!(e.detalhe.contains("iniciar"));
}

#[test]
fn campo_desconhecido_na_versao_conhecida_e_erro_com_linha() {
    let texto = MINIMO.replace("comando = \"x\"", "comando = \"x\"\nargumentoz = []");
    let e = erro_de("x.toml", &texto);
    assert_eq!(e.codigo, CodigoDeCarga::CampoDesconhecido);
    assert_eq!(e.linha, Some(8));
    assert!(e.detalhe.contains("argumentoz"));
}

#[test]
fn tipo_invalido() {
    let e = erro_de("x.toml", &MINIMO.replace("nome = \"X\"", "nome = 3"));
    assert_eq!(e.codigo, CodigoDeCarga::TipoInvalido);
    assert_eq!(e.linha, Some(3));
}

#[test]
fn ambiente_guarda_o_nome_nunca_o_valor() {
    let texto = MINIMO.replace("comando = \"x\"", "comando = \"x\"\nambiente = [\"CHAVE=segredo\"]");
    let e = erro_de("x.toml", &texto);
    assert_eq!(e.codigo, CodigoDeCarga::ValorInvalido);
    assert!(!e.detalhe.contains("segredo"), "o erro não repete o valor");
    let ok = MINIMO.replace("comando = \"x\"", "comando = \"x\"\nambiente = [\"CHAVE_DA_API\"]");
    assert_eq!(Adaptador::carregar("x.toml", &ok).unwrap().iniciar.ambiente, ["CHAVE_DA_API"]);
}

#[test]
fn marcador_desconhecido_e_chave_solta() {
    for argumento in ["{xyz}", "{prompt_inicial", "solta}"] {
        let texto = MINIMO.replace("comando = \"x\"", &format!("comando = \"x\"\nargumentos = [\"{argumento}\"]"));
        let e = erro_de("x.toml", &texto);
        assert_eq!(e.codigo, CodigoDeCarga::MarcadorDesconhecido, "{argumento}");
    }
    // `{sessao}` só vale em `retomar`.
    let e = erro_de("x.toml", &MINIMO.replace("comando = \"x\"", "comando = \"x\"\nargumentos = [\"{sessao}\"]"));
    assert_eq!(e.codigo, CodigoDeCarga::MarcadorDesconhecido);
}

#[test]
fn padrao_de_tela_invalido_ou_grande_demais() {
    let tela = |padrao: &str| com(&format!("[estado]\n[[estado.tela]]\npadrao = '{padrao}'\nresultado = \"ocioso\"\n"));
    assert_eq!(erro_de("x.toml", &tela("(")).codigo, CodigoDeCarga::PadraoInvalido);
    assert_eq!(erro_de("x.toml", &tela(&"a".repeat(600))).codigo, CodigoDeCarga::PadraoInvalido);
    assert_eq!(erro_de("x.toml", &tela("")).codigo, CodigoDeCarga::PadraoInvalido);
    // Repetição que estoura o teto de memória do autômato.
    assert_eq!(erro_de("x.toml", &tela(r"\w{1000}{1000}")).codigo, CodigoDeCarga::PadraoInvalido);
}

#[test]
fn resultado_de_tela_desconhecido() {
    let e = erro_de("x.toml", &com("[estado]\n[[estado.tela]]\npadrao = 'a'\nresultado = \"dormindo\"\n"));
    assert_eq!(e.codigo, CodigoDeCarga::ValorInvalido);
}

#[test]
fn versao_invalida() {
    assert_eq!(erro_de("x.toml", &MINIMO.replace("contrato = 1", "contrato = 0")).codigo, CodigoDeCarga::VersaoInvalida);
    assert_eq!(erro_de("x.toml", &MINIMO.replace("contrato = 1", "contrato = \"um\"")).codigo, CodigoDeCarga::VersaoInvalida);
    assert_eq!(erro_de("x.toml", &MINIMO.replace("contrato = 1\n", "")).codigo, CodigoDeCarga::VersaoInvalida);
}

#[test]
fn id_diferente_do_arquivo() {
    let e = erro_de("outro.toml", MINIMO);
    assert_eq!(e.codigo, CodigoDeCarga::IdDiferenteDoArquivo);
}

#[test]
fn contrato_maior_tolera_campo_novo_mas_nao_valor_invalido() {
    let v2 = MINIMO.replace("contrato = 1", "contrato = 2\nfuturo = true");
    let a = Adaptador::carregar("x.toml", &v2).unwrap();
    assert_eq!(a.identidade.contrato, 2);
    let invalido = v2.replace("comando = \"x\"", "comando = 7");
    assert_eq!(erro_de("x.toml", &invalido).codigo, CodigoDeCarga::TipoInvalido);
}

#[test]
fn arquivo_grande_demais_nao_carrega() {
    let texto = format!("{MINIMO}# {}\n", "x".repeat(300 * 1024));
    assert_eq!(erro_de("x.toml", &texto).codigo, CodigoDeCarga::ValorInvalido);
}
