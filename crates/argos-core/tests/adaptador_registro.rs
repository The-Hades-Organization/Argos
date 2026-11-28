//! Registro: usuário vence fábrica, estado de cada tipo, recarga e observação da pasta.

use std::fs;
use std::path::Path;
use std::time::Duration;

use argos_core::adapter::registro::ProgramaNoPath;
use argos_core::adapter::{CodigoDeCarga, Observador, OrigemDoTipo, Parte, Registro, SituacaoDoTipo};

struct Programas(&'static [&'static str]);

impl ProgramaNoPath for Programas {
    fn existe(&self, comando: &str) -> bool {
        self.0.contains(&comando)
    }
}

const TODOS: Programas = Programas(&["claude", "codex", "gemini", "opencode", "agy", "/bin/sh"]);

fn arquivo(id: &str, comando: &str, resto: &str) -> String {
    format!(
        "[identidade]\nid = \"{id}\"\nnome = \"Meu {id}\"\ncontrato = 1\n\n[iniciar]\ncomando = \"{comando}\"\n{resto}"
    )
}

fn gravar(pasta: &Path, id: &str, texto: &str) -> std::path::PathBuf {
    let caminho = pasta.join(format!("{id}.toml"));
    fs::write(&caminho, texto).unwrap();
    caminho
}

#[test]
fn seis_de_fabrica_prontos_sem_pasta_do_usuario() {
    let pasta = tempfile::tempdir().unwrap();
    let registro = Registro::carregar(&pasta.path().join("nao-existe"), &TODOS);
    let ids: Vec<&str> = registro.tipos().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["agy", "claude-code", "codex", "gemini-cli", "opencode", "shell"]);
    for tipo in registro.tipos() {
        assert_eq!(tipo.origem, OrigemDoTipo::Fabrica);
        assert!(tipo.recrutavel(), "{}", tipo.id);
    }
}

#[test]
fn programa_fora_do_path_diz_o_motivo_e_shell_sempre_funciona() {
    let pasta = tempfile::tempdir().unwrap();
    let registro = Registro::carregar(pasta.path(), &Programas(&[]));
    let codex = registro.tipo("codex").unwrap();
    assert_eq!(codex.situacao, SituacaoDoTipo::ProgramaForaDoPath { programa: "codex".into() });
    assert!(!codex.recrutavel());
    assert!(codex.adaptador.is_some());
    // `/bin/sh` não está no PATH injetado e mesmo assim o shell é recrutável.
    assert!(registro.tipo("shell").unwrap().recrutavel());
}

#[test]
fn usuario_vence_a_fabrica_de_mesmo_id() {
    let pasta = tempfile::tempdir().unwrap();
    gravar(pasta.path(), "codex", &arquivo("codex", "meu-codex", ""));
    let registro = Registro::carregar(pasta.path(), &Programas(&["meu-codex"]));
    let tipo = registro.tipo("codex").unwrap();
    assert_eq!(tipo.origem, OrigemDoTipo::Usuario);
    assert_eq!(tipo.adaptador.as_ref().unwrap().iniciar.comando, "meu-codex");
    assert!(tipo.recrutavel());
}

#[test]
fn tipo_novo_do_usuario_aparece_ao_lado_dos_de_fabrica() {
    let pasta = tempfile::tempdir().unwrap();
    gravar(pasta.path(), "aider", &arquivo("aider", "aider", ""));
    let registro = Registro::carregar(pasta.path(), &TODOS);
    assert_eq!(registro.tipos().count(), 7);
    assert_eq!(registro.tipo("aider").unwrap().situacao, SituacaoDoTipo::ProgramaForaDoPath { programa: "aider".into() });
}

#[test]
fn usuario_invalido_nao_cai_na_fabrica_em_silencio() {
    let pasta = tempfile::tempdir().unwrap();
    gravar(pasta.path(), "codex", "[identidade\n");
    let registro = Registro::carregar(pasta.path(), &TODOS);
    let tipo = registro.tipo("codex").unwrap();
    assert!(matches!(tipo.situacao, SituacaoDoTipo::ErroDeCarga(_)));
    assert!(!tipo.recrutavel());
    assert_eq!(tipo.erro().unwrap().codigo, CodigoDeCarga::Sintaxe);
}

#[test]
fn recarga_invalida_mantem_a_ultima_valida_e_expoe_o_erro() {
    let pasta = tempfile::tempdir().unwrap();
    let caminho = gravar(pasta.path(), "aider", &arquivo("aider", "aider", ""));
    let mut registro = Registro::carregar(pasta.path(), &TODOS);

    fs::write(&caminho, arquivo("aider", "aider", "argumentos = [\"{errado}\"]\n")).unwrap();
    let recarga = registro.aplicar_arquivo(&caminho, &TODOS).unwrap();
    assert_eq!(recarga.erro.as_ref().unwrap().codigo, CodigoDeCarga::MarcadorDesconhecido);
    assert!(recarga.partes.vazio());

    let tipo = registro.tipo("aider").unwrap();
    assert_eq!(tipo.erro_da_versao_nova.as_ref().unwrap().codigo, CodigoDeCarga::MarcadorDesconhecido);
    assert!(tipo.adaptador.as_ref().unwrap().iniciar.argumentos.is_empty(), "continua a última válida");

    // Salvar de novo, agora válido, limpa o erro.
    fs::write(&caminho, arquivo("aider", "aider", "argumentos = [\"--ok\"]\n")).unwrap();
    let recarga = registro.aplicar_arquivo(&caminho, &TODOS).unwrap();
    assert!(recarga.erro.is_none());
    let tipo = registro.tipo("aider").unwrap();
    assert!(tipo.erro().is_none());
    assert_eq!(tipo.adaptador.as_ref().unwrap().iniciar.argumentos, ["--ok"]);
}

#[test]
fn partes_que_valem_na_hora_e_so_para_novos() {
    let pasta = tempfile::tempdir().unwrap();
    let base = arquivo("aider", "aider", "[estado]\nsaida_prova_pronto = true\n");
    let caminho = gravar(pasta.path(), "aider", &base);
    let mut registro = Registro::carregar(pasta.path(), &TODOS);

    let novo = arquivo("aider", "aider2", "[estado]\nsaida_prova_pronto = false\n");
    fs::write(&caminho, novo).unwrap();
    let recarga = registro.aplicar_arquivo(&caminho, &TODOS).unwrap();
    assert_eq!(recarga.partes.todas(), [Parte::Iniciar, Parte::LerEstado]);
    assert_eq!(recarga.partes.na_hora(), [Parte::LerEstado]);
    assert_eq!(recarga.partes.so_para_novos(), [Parte::Iniciar]);
    assert!(!Parte::Identidade.vale_na_hora() && !Parte::MandarPrompt.vale_na_hora());
    assert!(Parte::Comandos.vale_na_hora() && Parte::Responder.vale_na_hora() && Parte::CustoEContexto.vale_na_hora());
}

#[test]
fn apagar_o_arquivo_do_usuario_devolve_a_fabrica() {
    let pasta = tempfile::tempdir().unwrap();
    let caminho = gravar(pasta.path(), "codex", &arquivo("codex", "meu-codex", ""));
    let mut registro = Registro::carregar(pasta.path(), &TODOS);
    fs::remove_file(&caminho).unwrap();
    let recarga = registro.aplicar_arquivo(&caminho, &TODOS).unwrap();
    assert!(recarga.removido);
    assert_eq!(registro.tipo("codex").unwrap().origem, OrigemDoTipo::Fabrica);
}

#[test]
fn caminho_fora_da_pasta_ou_sem_toml_e_ignorado() {
    let pasta = tempfile::tempdir().unwrap();
    let outra = tempfile::tempdir().unwrap();
    let mut registro = Registro::carregar(pasta.path(), &TODOS);
    let fora = gravar(outra.path(), "aider", &arquivo("aider", "aider", ""));
    assert!(registro.aplicar_arquivo(&fora, &TODOS).is_none());
    let nota = pasta.path().join("notas.txt");
    fs::write(&nota, "oi").unwrap();
    assert!(registro.aplicar_arquivo(&nota, &TODOS).is_none());
}

#[test]
fn observador_avisa_quando_o_arquivo_e_salvo() {
    let pasta = tempfile::tempdir().unwrap();
    let observador = Observador::novo(pasta.path()).unwrap();
    let caminho = gravar(pasta.path(), "aider", &arquivo("aider", "aider", ""));
    let tocados = observador.arquivos_alterados(Duration::from_secs(5));
    assert!(tocados.iter().any(|c| c.file_name() == caminho.file_name()), "{tocados:?}");
    assert!(observador.arquivos_alterados(Duration::from_millis(300)).is_empty());
}
