//! Squads: times salvos em disco (`squad.toml` + `membros/<papel>.md`), globais ou do projeto (o do projeto vence o
//! global de mesmo id). A carga confere tudo e nunca entrega um squad pela metade.
//!
//! - [`carregar_squad`], [`biblioteca`]: ler e validar.
//! - [`gravar_squad`], [`aposentar`], [`conferir_edicao`]: gravar a pasta de forma atômica, com lock e `revisao`.
//! - [`planejar_convocacao`]: ordem por `depende_de`, briefs preenchidos, pasta da convocação, evento do diário.

mod convocacao;
mod gravar;

use crate::lang::tr;
use crate::trf;
pub use convocacao::{
    Convocacao, KIND_CONVOCACAO, MembroConvocado, PedidoConvocacao, estourou_orcamento,
    evento_convocacao, novo_id_convocacao, ordem_topologica, pasta_convocacoes,
    planejar_convocacao, preencher_brief,
};
pub use gravar::{SquadTexto, aposentar, assinatura, conferir_edicao, gravar_squad};

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::adaptador::{ErroCarga, RefEnv, Trecho, erro_em, parece_segredo, toml_estrito};
pub use crate::proposta::Escopo;

/// Versão do formato do squad.
pub const CONTRATO_SQUAD: u32 = 1;
/// Seções obrigatórias do brief, na ordem.
pub const SECOES_BRIEF: [&str; 5] = [
    "Objetivo",
    "O que lê",
    "O que entrega",
    tr("Done when", "Pronto quando"),
    "Limites",
];

/// Estado do squad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoSquad {
    Ativo,
    Aposentado,
}

/// O que a convocação pede.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Entrada {
    /// Como descrever a tarefa ("o issue ou o bug").
    pub tarefa: String,
    /// Que diretório ("raiz do repositório").
    pub dir: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub referencias: Option<String>,
}

/// O que o membro entrega.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Entrega {
    pub descricao: String,
    /// Arquivo relativo à pasta da convocação.
    pub arquivo: String,
}

/// Um membro do squad.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Membro {
    pub papel: String,
    pub adaptador: String,
    pub modelo: String,
    #[serde(default)]
    pub esforco: Option<String>,
    /// Caminho do brief: `membros/<papel>.md`.
    pub brief: String,
    pub le: Vec<String>,
    pub entrega: Entrega,
    #[serde(default)]
    pub depende_de: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, RefEnv>,
}

/// `squad.toml`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Manifesto {
    pub contrato: u32,
    pub id: String,
    pub nome: String,
    pub especialidade: String,
    pub estado: EstadoSquad,
    pub revisao: u64,
    pub entrada: Entrada,
    pub membros: Vec<Membro>,
    pub pronto_quando: String,
    /// Custo máximo estimado por convocação, em US$.
    #[serde(default)]
    pub orcamento: Option<f64>,
}

/// Um squad carregado e válido.
#[derive(Clone, Debug, PartialEq)]
pub struct Squad {
    pub manifesto: Manifesto,
    /// Texto de cada brief, por papel.
    pub briefs: BTreeMap<String, String>,
    pub pasta: PathBuf,
    pub escopo: Escopo,
}

impl Squad {
    pub fn id(&self) -> &str {
        &self.manifesto.id
    }
}

/// Por que um squad não carrega.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErroSquad {
    pub arquivo: Option<PathBuf>,
    pub linha: Option<usize>,
    pub coluna: Option<usize>,
    pub mensagem: String,
}

impl ErroSquad {
    pub fn novo(mensagem: impl Into<String>) -> ErroSquad {
        ErroSquad {
            arquivo: None,
            linha: None,
            coluna: None,
            mensagem: mensagem.into(),
        }
    }

    fn em(mut self, arquivo: &Path) -> ErroSquad {
        self.arquivo = Some(arquivo.to_path_buf());
        self
    }
}

impl From<ErroCarga> for ErroSquad {
    fn from(e: ErroCarga) -> Self {
        ErroSquad {
            arquivo: e.arquivo,
            linha: e.linha,
            coluna: e.coluna,
            mensagem: e.mensagem,
        }
    }
}

impl fmt::Display for ErroSquad {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(a) = &self.arquivo {
            write!(f, "{}:", a.display())?;
            if let Some(l) = self.linha {
                write!(f, "{l}:")?;
            }
            f.write_str(" ")?;
        }
        f.write_str(&self.mensagem)
    }
}

impl std::error::Error for ErroSquad {}

fn id_valido(s: &str) -> bool {
    (1..=60).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
}

fn membro(i: usize, campo: &str) -> Vec<Trecho> {
    vec![
        Trecho::Chave("membros".into()),
        Trecho::Indice(i),
        Trecho::Chave(campo.into()),
    ]
}

/// Lê e confere o manifesto (sem os briefs).
pub fn ler_manifesto(texto: &str) -> Result<Manifesto, ErroCarga> {
    let m: Manifesto = toml_estrito(texto, CONTRATO_SQUAD)?;
    let raiz = |k: &str| vec![Trecho::Chave(k.into())];
    if !id_valido(&m.id) {
        return Err(erro_em(
            texto,
            &raiz("id"),
            trf!(
                "invalid id `{}`: lowercase letters, digits and `-`",
                "id `{}` inválido: letras minúsculas, dígitos e `-`",
                m.id
            ),
        ));
    }
    for (k, v) in [
        ("nome", &m.nome),
        ("especialidade", &m.especialidade),
        ("pronto_quando", &m.pronto_quando),
    ] {
        if v.trim().is_empty() {
            return Err(erro_em(
                texto,
                &raiz(k),
                trf!("`{k}` is empty", "`{k}` vazio"),
            ));
        }
    }
    if m.revisao == 0 {
        return Err(erro_em(
            texto,
            &raiz("revisao"),
            tr("`revisao` starts at 1", "`revisao` começa em 1"),
        ));
    }
    if m.entrada.tarefa.trim().is_empty() || m.entrada.dir.trim().is_empty() {
        return Err(erro_em(
            texto,
            &raiz("entrada"),
            tr(
                "`entrada` needs `tarefa` and `dir`",
                "`entrada` precisa de `tarefa` e `dir`",
            ),
        ));
    }
    if m.orcamento.is_some_and(|o| o.is_nan() || o < 0.0) {
        return Err(erro_em(
            texto,
            &raiz("orcamento"),
            tr(
                "`orcamento` has to be US$ from 0 on",
                "`orcamento` precisa ser US$ a partir de 0",
            ),
        ));
    }
    if m.membros.is_empty() {
        return Err(erro_em(
            texto,
            &raiz("membros"),
            tr(
                "the squad needs at least one member",
                "o squad precisa de ao menos um membro",
            ),
        ));
    }
    let papeis: BTreeSet<&str> = m.membros.iter().map(|x| x.papel.as_str()).collect();
    let mut vistos = BTreeSet::new();
    for (i, mb) in m.membros.iter().enumerate() {
        if !id_valido(&mb.papel) {
            return Err(erro_em(
                texto,
                &membro(i, "papel"),
                trf!(
                    "invalid role `{}`: lowercase letters, digits and `-`",
                    "papel `{}` inválido: letras minúsculas, dígitos e `-`",
                    mb.papel
                ),
            ));
        }
        if !vistos.insert(mb.papel.as_str()) {
            return Err(erro_em(
                texto,
                &membro(i, "papel"),
                trf!("the role `{}` is repeated", "papel `{}` repetido", mb.papel),
            ));
        }
        let esperado = format!("membros/{}.md", mb.papel);
        if mb.brief != esperado {
            return Err(erro_em(
                texto,
                &membro(i, "brief"),
                trf!(
                    "the brief of `{}` is `{esperado}`",
                    "o brief de `{}` é `{esperado}`",
                    mb.papel
                ),
            ));
        }
        if mb.adaptador.trim().is_empty() || mb.modelo.trim().is_empty() {
            return Err(erro_em(
                texto,
                &membro(i, "adaptador"),
                tr(
                    "a member needs `adaptador` and `modelo`",
                    "membro precisa de `adaptador` e `modelo`",
                ),
            ));
        }
        let arq = Path::new(&mb.entrega.arquivo);
        if mb.entrega.arquivo.trim().is_empty()
            || arq.is_absolute()
            || arq
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(erro_em(
                texto,
                &membro(i, "entrega"),
                tr(
                    "`entrega.arquivo` is relative to the folder of the summons, without `..`",
                    "`entrega.arquivo` é relativo à pasta da convocação, sem `..`",
                ),
            ));
        }
        for d in &mb.depende_de {
            if d == &mb.papel {
                return Err(erro_em(
                    texto,
                    &membro(i, "depende_de"),
                    tr(
                        "a member does not depend on itself",
                        "membro não depende de si mesmo",
                    ),
                ));
            }
            if !papeis.contains(d.as_str()) {
                return Err(erro_em(
                    texto,
                    &membro(i, "depende_de"),
                    trf!(
                        "`depende_de` names `{d}`, which is not a role of the squad",
                        "`depende_de` cita `{d}`, que não é papel do squad"
                    ),
                ));
            }
        }
        for (k, r) in &mb.env {
            if matches!(r, RefEnv::Fixo(_)) && parece_segredo(k) {
                return Err(erro_em(
                    texto,
                    &membro(i, "env"),
                    trf!(
                        "`{k}` looks like a secret: use `{{ de = \"{k}\" }}`",
                        "`{k}` parece segredo: use `{{ de = \"{k}\" }}`"
                    ),
                ));
            }
        }
    }
    if let Err(ciclo) = ordem_topologica(&m.membros) {
        return Err(erro_em(
            texto,
            &raiz("membros"),
            trf!(
                "`depende_de` has a cycle: {}",
                "`depende_de` tem ciclo: {}",
                ciclo.join(" → ")
            ),
        ));
    }
    Ok(m)
}

fn marcadores(texto: &str) -> impl Iterator<Item = (usize, &str, Option<&str>)> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r"\{([A-Za-z_][A-Za-z0-9_-]*)(?::([^{}\s]*))?\}").expect("fixed regex")
    });
    re.captures_iter(texto).map(|c| {
        let m = c.get(0).expect("group 0");
        (
            m.start(),
            c.get(1).map_or("", |x| x.as_str()),
            c.get(2).map(|x| x.as_str()),
        )
    })
}

/// Confere o brief: as cinco seções e só os marcadores `{tarefa}`, `{dir}`, `{entrega:<papel>}`.
pub fn validar_brief(texto: &str, papeis: &BTreeSet<&str>) -> Result<(), ErroSquad> {
    let titulos: Vec<String> = texto
        .lines()
        .filter_map(|l| {
            let t = l.trim_start();
            t.starts_with('#')
                .then(|| t.trim_start_matches('#').trim().to_lowercase())
        })
        .collect();
    for s in SECOES_BRIEF {
        if !titulos.iter().any(|t| t == &s.to_lowercase()) {
            return Err(ErroSquad::novo(trf!(
                "the section `## {s}` is missing",
                "falta a seção `## {s}`"
            )));
        }
    }
    for (pos, nome, arg) in marcadores(texto) {
        let ok = match (nome, arg) {
            ("tarefa" | "dir", None) => true,
            ("entrega", Some(p)) => papeis.contains(p),
            _ => false,
        };
        if !ok {
            let (linha, coluna) = crate::adaptador::linha_coluna(texto, pos);
            let bruto = match arg {
                Some(a) => format!("{{{nome}:{a}}}"),
                None => format!("{{{nome}}}"),
            };
            let msg = if nome == "entrega" {
                trf!(
                    "`{bruto}` names a role that is not of the squad",
                    "`{bruto}` cita um papel que não é do squad"
                )
            } else {
                trf!(
                    "unknown placeholder `{bruto}`; accepted: {{tarefa}}, {{dir}}, {{entrega:<role>}}",
                    "marcador desconhecido `{bruto}`; aceitos: {{tarefa}}, {{dir}}, {{entrega:<papel>}}"
                )
            };
            return Err(ErroSquad {
                arquivo: None,
                linha: Some(linha),
                coluna: Some(coluna),
                mensagem: msg,
            });
        }
    }
    Ok(())
}

/// Confere manifesto e briefs juntos, sem tocar o disco.
pub fn validar_squad(
    manifesto_texto: &str,
    briefs: &BTreeMap<String, String>,
) -> Result<Manifesto, ErroSquad> {
    let m = ler_manifesto(manifesto_texto)?;
    let papeis: BTreeSet<&str> = m.membros.iter().map(|x| x.papel.as_str()).collect();
    for mb in &m.membros {
        let texto = briefs.get(&mb.papel).ok_or_else(|| {
            ErroSquad::novo(trf!(
                "the brief `{}` is missing",
                "falta o brief `{}`",
                mb.brief
            ))
        })?;
        validar_brief(texto, &papeis).map_err(|e| ErroSquad {
            arquivo: Some(PathBuf::from(&mb.brief)),
            ..e
        })?;
    }
    if let Some(extra) = briefs.keys().find(|k| !papeis.contains(k.as_str())) {
        return Err(ErroSquad::novo(trf!(
            "the brief `membros/{extra}.md` has no member in the manifest",
            "brief `membros/{extra}.md` sem membro no manifesto"
        )));
    }
    Ok(m)
}

/// Carrega o squad da pasta. Só `squad.toml` e `membros/<papel>.md` são lidos.
pub fn carregar_squad(pasta: &Path, escopo: Escopo) -> Result<Squad, ErroSquad> {
    let arq = pasta.join("squad.toml");
    let texto = std::fs::read_to_string(&arq).map_err(|e| {
        ErroSquad::novo(trf!("could not read it: {e}", "não deu para ler: {e}")).em(&arq)
    })?;
    let m = ler_manifesto(&texto).map_err(|e| ErroSquad::from(e).em(&arq))?;
    let nome_pasta = pasta.file_name().map(|n| n.to_string_lossy().into_owned());
    if nome_pasta.as_deref() != Some(m.id.as_str()) {
        return Err(ErroSquad::novo(trf!(
            "the id `{}` differs from the name of the folder `{}`",
            "o id `{}` difere do nome da pasta `{}`",
            m.id,
            nome_pasta.unwrap_or_default()
        ))
        .em(&arq));
    }
    let mut briefs = BTreeMap::new();
    for mb in &m.membros {
        let p = pasta.join(&mb.brief);
        let t = std::fs::read_to_string(&p).map_err(|e| {
            ErroSquad::novo(trf!(
                "could not read the brief: {e}",
                "não deu para ler o brief: {e}"
            ))
            .em(&p)
        })?;
        briefs.insert(mb.papel.clone(), t);
    }
    validar_squad(&texto, &briefs).map_err(|e| match &e.arquivo {
        Some(rel) if rel.is_relative() => {
            let a = pasta.join(rel);
            ErroSquad {
                arquivo: Some(a),
                ..e
            }
        }
        _ => e.em(&arq),
    })?;
    Ok(Squad {
        manifesto: m,
        briefs,
        pasta: pasta.to_path_buf(),
        escopo,
    })
}

/// `<raiz do projeto>/.argos/squads`.
pub fn pasta_squads_projeto(raiz: &Path) -> PathBuf {
    raiz.join(".argos").join("squads")
}

/// Um item da biblioteca.
#[derive(Clone, Debug)]
pub struct EntradaBiblioteca {
    pub id: String,
    pub escopo: Escopo,
    pub pasta: PathBuf,
    pub squad: Result<Squad, ErroSquad>,
    /// Este squad do projeto esconde um global de mesmo id.
    pub vence_global: bool,
}

fn listar(base: &Path, escopo: Escopo) -> Vec<EntradaBiblioteca> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(base)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_dir()
                        && !p
                            .file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                })
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    dirs.into_iter()
        .map(|p| EntradaBiblioteca {
            id: p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            escopo,
            squad: carregar_squad(&p, escopo),
            pasta: p,
            vence_global: false,
        })
        .collect()
}

/// A biblioteca: squads globais (`<config>/squads`) e do projeto (`<raiz>/.argos/squads`); o do projeto vence o
/// global de mesmo id. Squads com erro aparecem com o erro.
pub fn biblioteca(global: &Path, raiz_projeto: Option<&Path>) -> Vec<EntradaBiblioteca> {
    let proj = raiz_projeto
        .map(|r| listar(&pasta_squads_projeto(r), Escopo::Projeto))
        .unwrap_or_default();
    let ids: BTreeSet<String> = proj.iter().map(|e| e.id.clone()).collect();
    let mut out: Vec<EntradaBiblioteca> = Vec::new();
    let globais = listar(global, Escopo::Global);
    let escondidos: BTreeSet<String> = globais
        .iter()
        .filter(|g| ids.contains(&g.id))
        .map(|g| g.id.clone())
        .collect();
    out.extend(globais.into_iter().filter(|g| !ids.contains(&g.id)));
    out.extend(proj.into_iter().map(|mut e| {
        e.vence_global = escondidos.contains(&e.id);
        e
    }));
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const MANIFESTO: &str = r#"contrato = 1
id = "conc"
nome = "Concorrência"
especialidade = "Bugs de concorrência no hades-core"
estado = "ativo"
revisao = 1
pronto_quando = "Correção com teste que falhava antes"
orcamento = 5.0

[entrada]
tarefa = "O issue"
dir = "Raiz do repositório"

[[membros]]
papel = "investigador"
adaptador = "claude-code"
modelo = "opus"
brief = "membros/investigador.md"
le = ["crates/hades-core/src/lock.rs"]
entrega = { descricao = "Causa", arquivo = "causa.md" }

[[membros]]
papel = "autor"
adaptador = "codex"
modelo = "gpt-5"
brief = "membros/autor.md"
le = ["{entrega:investigador}"]
entrega = { descricao = "PR", arquivo = "pr.md" }
depende_de = ["investigador"]
"#;

    pub fn brief(extra: &str) -> String {
        format!(
            "# Brief\n\n## Objetivo\nResolver {{tarefa}} em {{dir}}.\n\n## O que lê\n{extra}\n\n## O que entrega\nArquivo.\n\n## Pronto quando\nTeste passa.\n\n## Limites\nNão toca a main.\n"
        )
    }

    pub fn briefs() -> BTreeMap<String, String> {
        let mut b = BTreeMap::new();
        b.insert("investigador".into(), brief("O código."));
        b.insert("autor".into(), brief("A causa em {entrega:investigador}."));
        b
    }

    pub fn escrever(
        base: &Path,
        id: &str,
        manifesto: &str,
        briefs: &BTreeMap<String, String>,
    ) -> PathBuf {
        let p = base.join(id);
        std::fs::create_dir_all(p.join("membros")).unwrap();
        std::fs::write(p.join("squad.toml"), manifesto).unwrap();
        for (k, v) in briefs {
            std::fs::write(p.join(format!("membros/{k}.md")), v).unwrap();
        }
        p
    }

    #[test]
    fn carrega_squad_valido() {
        let d = tempfile::tempdir().unwrap();
        let p = escrever(d.path(), "conc", MANIFESTO, &briefs());
        let s = carregar_squad(&p, Escopo::Global).unwrap();
        assert_eq!(s.id(), "conc");
        assert_eq!(s.manifesto.membros.len(), 2);
        assert_eq!(s.manifesto.orcamento, Some(5.0));
    }

    #[test]
    fn brief_sem_secao_ou_com_marcador_desconhecido_impede_a_carga() {
        let papeis: BTreeSet<&str> = ["a"].into();
        let e = validar_brief("## Objetivo\nx", &papeis).unwrap_err();
        assert!(e.mensagem.contains("O que lê"), "{e}");
        let t = brief("{nome_do_dono}");
        let e = validar_brief(&t, &papeis).unwrap_err();
        assert!(e.mensagem.contains("{nome_do_dono}"), "{e}");
        assert_eq!(e.linha, Some(7));
        let e = validar_brief(&brief("{entrega:b}"), &papeis).unwrap_err();
        assert!(e.mensagem.contains("papel"), "{e}");
        assert!(validar_brief(&brief("código `fn x() {}` e { a }"), &papeis).is_ok());
    }

    #[test]
    fn erros_do_manifesto_com_posicao() {
        let e = ler_manifesto(&MANIFESTO.replace(
            "depende_de = [\"investigador\"]",
            "depende_de = [\"ninguem\"]",
        ))
        .unwrap_err();
        assert!(e.mensagem.contains("ninguem"), "{e}");
        assert!(e.linha.is_some());
        let e = ler_manifesto(
            &MANIFESTO.replace("brief = \"membros/autor.md\"", "brief = \"outro.md\""),
        )
        .unwrap_err();
        assert!(e.mensagem.contains("membros/autor.md"), "{e}");
        let ciclo = MANIFESTO.replace(
            "entrega = { descricao = \"Causa\", arquivo = \"causa.md\" }",
            "entrega = { descricao = \"Causa\", arquivo = \"causa.md\" }\ndepende_de = [\"autor\"]",
        );
        let e = ler_manifesto(&ciclo).unwrap_err();
        assert!(e.mensagem.contains("ciclo"), "{e}");
        let e = ler_manifesto(&MANIFESTO.replace("arquivo = \"pr.md\"", "arquivo = \"../pr.md\""))
            .unwrap_err();
        assert!(e.mensagem.contains(".."), "{e}");
        let e = ler_manifesto(&format!("{MANIFESTO}\nsegredo = 1\n")).unwrap_err();
        assert!(e.mensagem.contains("campo desconhecido"), "{e}");
    }

    #[test]
    fn falta_brief_ou_sobra_brief() {
        let mut b = briefs();
        b.remove("autor");
        assert!(
            validar_squad(MANIFESTO, &b)
                .unwrap_err()
                .mensagem
                .contains("autor")
        );
        let mut b = briefs();
        b.insert("extra".into(), brief(""));
        assert!(
            validar_squad(MANIFESTO, &b)
                .unwrap_err()
                .mensagem
                .contains("extra")
        );
    }

    #[test]
    fn id_diferente_da_pasta() {
        let d = tempfile::tempdir().unwrap();
        let p = escrever(d.path(), "outro", MANIFESTO, &briefs());
        let e = carregar_squad(&p, Escopo::Global).unwrap_err();
        assert!(e.mensagem.contains("difere"), "{e}");
    }

    #[test]
    fn projeto_vence_global_e_erro_aparece() {
        let d = tempfile::tempdir().unwrap();
        let global = d.path().join("g");
        let raiz = d.path().join("repo");
        escrever(&global, "conc", MANIFESTO, &briefs());
        escrever(&global, "quebrado", "contrato = 1\n", &BTreeMap::new());
        escrever(&pasta_squads_projeto(&raiz), "conc", MANIFESTO, &briefs());
        let b = biblioteca(&global, Some(&raiz));
        assert_eq!(b.len(), 2);
        let conc = b.iter().find(|e| e.id == "conc").unwrap();
        assert_eq!(conc.escopo, Escopo::Projeto);
        assert!(conc.vence_global);
        assert!(
            b.iter()
                .find(|e| e.id == "quebrado")
                .unwrap()
                .squad
                .is_err()
        );
    }
}
