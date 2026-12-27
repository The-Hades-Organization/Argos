//! `argos squad`: library, save, retire and summon.
//!
//! List and show read the disk directly. Save and retire write directly for the owner; inside an agent, save becomes
//! a proposal (the supervisor writes after the ok) and retire is refused (it belongs to the library, to the owner).
//! Summon always goes through the supervisor, which recruits the members.

use argos_core::tr;
use argos_core::trf;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use argos_core::proposta::{Escopo, Proposta};
use argos_core::squad::{
    EntradaBiblioteca, EstadoSquad, SquadTexto, aposentar, biblioteca, gravar_squad,
    pasta_squads_projeto,
};
use clap::{Args, Subcommand, ValueEnum};

use super::agentes::executar;
use super::{Falha, Resultado, caminhos, codigo, conectar, imprimir_json, inside_an_agent, tabela};
use crate::servidor::raiz_projeto;

#[derive(Subcommand)]
pub enum ComandoSquad {
    /// The library: global squads and the project's (the project's one wins over a global one with the same id).
    #[command(name = "list", alias = "listar")]
    Listar {
        /// Directory of the project (default: the current one).
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Manifest and members of a squad.
    #[command(name = "show", alias = "mostrar")]
    Mostrar {
        id: String,
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Saves a squad from a folder (`squad.toml` and `membros/<role>.md`).
    #[command(name = "save", alias = "salvar")]
    Salvar {
        #[command(flatten)]
        salvar: OpcoesSalvar,
    },
    /// Retires a squad (the files stay).
    #[command(name = "retire", alias = "aposentar")]
    Aposentar {
        id: String,
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Summons a squad: one agent per member, in the order of `depende_de`.
    #[command(name = "summon", alias = "convocar")]
    Convocar {
        id: String,
        #[command(flatten)]
        convocar: OpcoesConvocar,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum EscopoArg {
    Global,
    #[value(name = "project", alias = "projeto")]
    Projeto,
}

#[derive(Args)]
pub struct OpcoesSalvar {
    /// Folder with `squad.toml` and `membros/<role>.md`.
    #[arg(value_name = "FOLDER")]
    pub pasta: PathBuf,
    #[arg(
        long = "scope",
        alias = "escopo",
        value_name = "SCOPE",
        value_enum,
        default_value_t = EscopoArg::Global
    )]
    pub escopo: EscopoArg,
    /// Revision that was edited (left out: a new squad).
    #[arg(long = "base-revision", alias = "revisao-base", value_name = "N")]
    pub revisao_base: Option<u64>,
    /// Directory of the project, for the scope `project` (default: the current one).
    #[arg(long)]
    pub dir: Option<PathBuf>,
}

impl OpcoesSalvar {
    fn escopo(&self) -> Escopo {
        match self.escopo {
            EscopoArg::Global => Escopo::Global,
            EscopoArg::Projeto => Escopo::Projeto,
        }
    }

    fn texto(&self) -> Result<SquadTexto, Falha> {
        ler_pasta(&self.pasta)
    }

    pub fn proposta(&self) -> Result<Proposta, Falha> {
        let t = self.texto()?;
        let m = argos_core::squad::validar_squad(&t.manifesto, &t.briefs)
            .map_err(|e| Falha::nova(codigo::RECUSADO, e.to_string()))?;
        Ok(Proposta::SalvarSquad {
            escopo: self.escopo(),
            id: m.id,
            manifesto: t.manifesto,
            briefs: t.briefs,
            revisao_base: self.revisao_base,
        })
    }
}

#[derive(Args)]
pub struct OpcoesConvocar {
    /// The task, as text.
    #[arg(long = "task", alias = "tarefa", value_name = "TASK")]
    pub tarefa: String,
    /// Directory (default: the current one).
    #[arg(long)]
    pub dir: Option<PathBuf>,
    #[arg(long)]
    pub branch: Option<String>,
    /// Reference (can be repeated).
    #[arg(long = "ref", value_name = "REFERENCE")]
    pub referencias: Vec<String>,
}

impl OpcoesConvocar {
    pub fn proposta(&self, squad: String) -> Result<Proposta, Falha> {
        if self.tarefa.trim().is_empty() {
            return Err(Falha::uso(tr(
                "A summons needs the task (`--task`)",
                "A convocação precisa da tarefa (`--task`)",
            )));
        }
        Ok(Proposta::Convocar {
            squad,
            tarefa: self.tarefa.clone(),
            dir: dir(self.dir.clone())?.to_string_lossy().into_owned(),
            branch: self.branch.clone(),
            referencias: self.referencias.clone(),
        })
    }
}

fn dir(d: Option<PathBuf>) -> Result<PathBuf, Falha> {
    let d = match d {
        Some(d) => d,
        None => std::env::current_dir().map_err(|e| {
            Falha::nova(
                codigo::FALHA,
                trf!("current directory: {e}", "diretório atual: {e}"),
            )
        })?,
    };
    std::fs::canonicalize(&d)
        .map_err(|e| Falha::nova(codigo::NAO_ACHOU, format!("{}: {e}", d.display())))
}

/// Reads `squad.toml` and `membros/*.md` from a folder.
pub fn ler_pasta(p: &Path) -> Result<SquadTexto, Falha> {
    let manifesto = std::fs::read_to_string(p.join("squad.toml")).map_err(|e| {
        Falha::nova(
            codigo::NAO_ACHOU,
            format!("{}: {e}", p.join("squad.toml").display()),
        )
    })?;
    let mut briefs = BTreeMap::new();
    let membros = p.join("membros");
    let rd = std::fs::read_dir(&membros)
        .map_err(|e| Falha::nova(codigo::NAO_ACHOU, format!("{}: {e}", membros.display())))?;
    for e in rd.flatten() {
        let a = e.path();
        if a.extension().is_some_and(|x| x == "md")
            && let Some(papel) = a.file_stem().map(|s| s.to_string_lossy().into_owned())
        {
            let t = std::fs::read_to_string(&a)
                .map_err(|e| Falha::nova(codigo::FALHA, format!("{}: {e}", a.display())))?;
            briefs.insert(papel, t);
        }
    }
    Ok(SquadTexto { manifesto, briefs })
}

fn achar_squad(id: &str, d: Option<PathBuf>) -> Result<EntradaBiblioteca, Falha> {
    let raiz = raiz_projeto(&dir(d)?);
    let (_, c) = caminhos();
    biblioteca(&c.squads_globais(), Some(&raiz))
        .into_iter()
        .find(|e| e.id == id)
        .ok_or_else(|| {
            Falha::nova(
                codigo::NAO_ACHOU,
                trf!(
                    "There is no squad `{id}`; see `argos squad list`",
                    "Não há squad `{id}`; veja `argos squad list`"
                ),
            )
        })
}

/// For the eyes; `--json` has [`escopo_nome`].
fn scope_label(e: Escopo) -> &'static str {
    match e {
        Escopo::Global => "global",
        Escopo::Projeto => tr("project", "projeto"),
    }
}

fn escopo_nome(e: Escopo) -> &'static str {
    match e {
        Escopo::Global => "global",
        Escopo::Projeto => "projeto",
    }
}

pub fn rodar(c: ComandoSquad) -> Resultado {
    match c {
        ComandoSquad::Listar { dir: d, json } => listar(d, json),
        ComandoSquad::Mostrar { id, dir: d } => mostrar(&id, d),
        ComandoSquad::Salvar { salvar } => {
            if inside_an_agent() {
                let p = salvar.proposta()?;
                let mut c = conectar(false)?;
                return executar(&mut c, p);
            }
            let t = salvar.texto()?;
            let escopo = salvar.escopo();
            let (_, cam) = caminhos();
            let base = match escopo {
                Escopo::Global => cam.squads_globais(),
                Escopo::Projeto => pasta_squads_projeto(&raiz_projeto(&dir(salvar.dir.clone())?)),
            };
            let s = gravar_squad(&base, escopo, &t, salvar.revisao_base)
                .map_err(|e| Falha::nova(codigo::RECUSADO, e.to_string()))?;
            println!(
                "{}",
                trf!(
                    "Squad {} saved in {} (revision {}).",
                    "Squad {} salvo em {} (revisão {}).",
                    s.manifesto.id,
                    s.pasta.display(),
                    s.manifesto.revisao
                )
            );
            Ok(())
        }
        ComandoSquad::Aposentar { id, dir: d } => {
            if inside_an_agent() {
                return Err(Falha::nova(
                    codigo::RECUSADO,
                    tr(
                        "Retiring is for the owner, in the library; agents do not retire squads",
                        "Aposentar é do dono, pela biblioteca; agentes não aposentam squads",
                    ),
                ));
            }
            let e = achar_squad(&id, d)?;
            let s = aposentar(&e.pasta, e.escopo)
                .map_err(|e| Falha::nova(codigo::RECUSADO, e.to_string()))?;
            println!(
                "{}",
                trf!(
                    "Squad {} retired (revision {}).",
                    "Squad {} aposentado (revisão {}).",
                    s.manifesto.id,
                    s.manifesto.revisao
                )
            );
            Ok(())
        }
        ComandoSquad::Convocar { id, convocar } => {
            let p = convocar.proposta(id)?;
            let mut c = conectar(true)?;
            executar(&mut c, p)
        }
    }
}

fn listar(d: Option<PathBuf>, json: bool) -> Resultado {
    let raiz = raiz_projeto(&dir(d)?);
    let (_, c) = caminhos();
    let b = biblioteca(&c.squads_globais(), Some(&raiz));
    if json {
        let v: Vec<serde_json::Value> = b
            .iter()
            .map(|e| match &e.squad {
                Ok(s) => serde_json::json!({
                    "id": e.id,
                    "escopo": escopo_nome(e.escopo),
                    "pasta": e.pasta,
                    "nome": s.manifesto.nome,
                    "especialidade": s.manifesto.especialidade,
                    "estado": if s.manifesto.estado == EstadoSquad::Ativo { "ativo" } else { "aposentado" },
                    "revisao": s.manifesto.revisao,
                    "membros": s.manifesto.membros.iter().map(|m| &m.papel).collect::<Vec<_>>(),
                    "vence_global": e.vence_global,
                }),
                Err(err) => serde_json::json!({
                    "id": e.id,
                    "escopo": escopo_nome(e.escopo),
                    "pasta": e.pasta,
                    "erro": err.to_string(),
                    "state": "invalid",
                }),
            })
            .collect();
        return imprimir_json(&v);
    }
    if b.is_empty() {
        println!(
            "{}",
            tr(
                "No squads. The coordinator proposes one, or save one with `argos squad save <folder>`.",
                "Nenhum squad. O coordenador propõe um, ou grave com `argos squad save <pasta>`."
            )
        );
        return Ok(());
    }
    let linhas: Vec<Vec<String>> = b
        .iter()
        .map(|e| match &e.squad {
            Ok(s) => vec![
                e.id.clone(),
                scope_label(e.escopo).into(),
                if s.manifesto.estado == EstadoSquad::Ativo {
                    tr("active", "ativo").into()
                } else {
                    tr("retired", "aposentado").into()
                },
                s.manifesto.revisao.to_string(),
                s.manifesto.membros.len().to_string(),
                s.manifesto.especialidade.clone(),
            ],
            Err(err) => vec![
                e.id.clone(),
                scope_label(e.escopo).into(),
                tr("error", "erro").into(),
                "—".into(),
                "—".into(),
                err.to_string(),
            ],
        })
        .collect();
    println!(
        "{}",
        tabela(
            &[
                "SQUAD",
                tr("SCOPE", "ESCOPO"),
                tr("STATE", "ESTADO"),
                "REV",
                tr("MEMBERS", "MEMBROS"),
                tr("SPECIALTY", "ESPECIALIDADE")
            ],
            &linhas
        )
    );
    Ok(())
}

fn mostrar(id: &str, d: Option<PathBuf>) -> Resultado {
    let e = achar_squad(id, d)?;
    let s = e.squad.map_err(|err| {
        Falha::nova(
            codigo::RECUSADO,
            trf!(
                "The squad `{id}` does not load: {err}",
                "O squad `{id}` não carrega: {err}"
            ),
        )
    })?;
    let m = &s.manifesto;
    println!(
        "{}",
        trf!(
            "{} ({}) · {} · revision {}",
            "{} ({}) · {} · revisão {}",
            m.nome,
            m.id,
            scope_label(s.escopo),
            m.revisao
        )
    );
    println!(
        "{}",
        trf!("Specialty: {}", "Especialidade: {}", m.especialidade)
    );
    println!(
        "{}",
        trf!("Done when: {}", "Pronto quando: {}", m.pronto_quando)
    );
    if let Some(o) = m.orcamento {
        println!(
            "{}",
            trf!(
                "Budget: {} (for reference: Argos does not stop or warn above it)",
                "Orçamento: {} (só referência: o Argos não para nem avisa acima dele)",
                super::dolares(o)
            )
        );
    }
    println!("{}", trf!("Folder: {}", "Pasta: {}", s.pasta.display()));
    println!("{}", tr("Members:", "Membros:"));
    for mb in &m.membros {
        let dep = if mb.depende_de.is_empty() {
            String::new()
        } else {
            trf!(
                " · depends on {}",
                " · depende de {}",
                mb.depende_de.join(", ")
            )
        };
        println!(
            "{}",
            trf!(
                "  {} · {} {}{} · delivers {}{dep}",
                "  {} · {} {}{} · entrega {}{dep}",
                mb.papel,
                mb.adaptador,
                mb.modelo,
                mb.esforco
                    .as_deref()
                    .map(|e| format!(" ({e})"))
                    .unwrap_or_default(),
                mb.entrega.arquivo
            )
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_a_pasta_do_squad() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("membros")).unwrap();
        std::fs::write(d.path().join("squad.toml"), "id = \"x\"\n").unwrap();
        std::fs::write(d.path().join("membros/autor.md"), "# brief").unwrap();
        std::fs::write(d.path().join("membros/nota.txt"), "fora").unwrap();
        let t = ler_pasta(d.path()).unwrap();
        assert_eq!(t.briefs.keys().collect::<Vec<_>>(), vec!["autor"]);
        assert_eq!(
            ler_pasta(&d.path().join("nada")).unwrap_err().codigo,
            codigo::NAO_ACHOU
        );
    }
}
