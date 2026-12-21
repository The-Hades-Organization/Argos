//! `argos squad`: biblioteca, gravar, aposentar e convocar.
//!
//! Listar e mostrar leem o disco direto. Salvar e aposentar gravam direto quando é o dono; dentro do coordenador,
//! salvar vira proposta (o supervisor grava depois do ok) e aposentar é recusado (é da biblioteca, do dono).
//! Convocar sempre passa pelo supervisor, que recruta os membros.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use argos_core::proposta::{Escopo, Proposta};
use argos_core::squad::{
    EntradaBiblioteca, EstadoSquad, SquadTexto, aposentar, biblioteca, gravar_squad,
    pasta_squads_projeto,
};
use clap::{Args, Subcommand, ValueEnum};

use super::agentes::executar;
use super::{Falha, Resultado, caminhos, codigo, conectar, imprimir_json, no_coordenador, tabela};
use crate::servidor::raiz_projeto;

#[derive(Subcommand)]
pub enum ComandoSquad {
    /// A biblioteca: squads globais e do projeto (o do projeto vence o global de mesmo id).
    Listar {
        /// Diretório do projeto (padrão: o atual).
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Manifesto e membros de um squad.
    Mostrar {
        id: String,
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Grava um squad a partir de uma pasta (`squad.toml` e `membros/<papel>.md`).
    Salvar {
        #[command(flatten)]
        salvar: OpcoesSalvar,
    },
    /// Aposenta um squad (os arquivos ficam).
    Aposentar {
        id: String,
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Convoca um squad: um agente por membro, na ordem de `depende_de`.
    Convocar {
        id: String,
        #[command(flatten)]
        convocar: OpcoesConvocar,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum EscopoArg {
    Global,
    Projeto,
}

#[derive(Args)]
pub struct OpcoesSalvar {
    /// Pasta com `squad.toml` e `membros/<papel>.md`.
    pub pasta: PathBuf,
    #[arg(long, value_enum, default_value_t = EscopoArg::Global)]
    pub escopo: EscopoArg,
    /// Revisão sobre a qual a edição foi feita (omitida: squad novo).
    #[arg(long)]
    pub revisao_base: Option<u64>,
    /// Diretório do projeto, para o escopo `projeto` (padrão: o atual).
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
    /// A tarefa em texto.
    #[arg(long)]
    pub tarefa: String,
    /// Diretório (padrão: o atual).
    #[arg(long)]
    pub dir: Option<PathBuf>,
    #[arg(long)]
    pub branch: Option<String>,
    /// Referência (pode repetir).
    #[arg(long = "ref")]
    pub referencias: Vec<String>,
}

impl OpcoesConvocar {
    pub fn proposta(&self, squad: String) -> Result<Proposta, Falha> {
        if self.tarefa.trim().is_empty() {
            return Err(Falha::uso("A convocação precisa da tarefa (`--tarefa`)"));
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
        None => std::env::current_dir()
            .map_err(|e| Falha::nova(codigo::FALHA, format!("diretório atual: {e}")))?,
    };
    std::fs::canonicalize(&d)
        .map_err(|e| Falha::nova(codigo::NAO_ACHOU, format!("{}: {e}", d.display())))
}

/// Lê `squad.toml` e `membros/*.md` de uma pasta.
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
                format!("Não há squad `{id}`; veja `argos squad listar`"),
            )
        })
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
            if no_coordenador() {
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
                "Squad {} salvo em {} (revisão {}).",
                s.manifesto.id,
                s.pasta.display(),
                s.manifesto.revisao
            );
            Ok(())
        }
        ComandoSquad::Aposentar { id, dir: d } => {
            if no_coordenador() {
                return Err(Falha::nova(
                    codigo::RECUSADO,
                    "Aposentar é do dono, pela biblioteca; o coordenador não aposenta squads",
                ));
            }
            let e = achar_squad(&id, d)?;
            let s = aposentar(&e.pasta, e.escopo)
                .map_err(|e| Falha::nova(codigo::RECUSADO, e.to_string()))?;
            println!(
                "Squad {} aposentado (revisão {}).",
                s.manifesto.id, s.manifesto.revisao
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
                }),
            })
            .collect();
        return imprimir_json(&v);
    }
    if b.is_empty() {
        println!(
            "Nenhum squad. O coordenador propõe um, ou grave com `argos squad salvar <pasta>`."
        );
        return Ok(());
    }
    let linhas: Vec<Vec<String>> = b
        .iter()
        .map(|e| match &e.squad {
            Ok(s) => vec![
                e.id.clone(),
                escopo_nome(e.escopo).into(),
                if s.manifesto.estado == EstadoSquad::Ativo {
                    "ativo".into()
                } else {
                    "aposentado".into()
                },
                s.manifesto.revisao.to_string(),
                s.manifesto.membros.len().to_string(),
                s.manifesto.especialidade.clone(),
            ],
            Err(err) => vec![
                e.id.clone(),
                escopo_nome(e.escopo).into(),
                "erro".into(),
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
                "ESCOPO",
                "ESTADO",
                "REV",
                "MEMBROS",
                "ESPECIALIDADE"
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
            format!("O squad `{id}` não carrega: {err}"),
        )
    })?;
    let m = &s.manifesto;
    println!(
        "{} ({}) · {} · revisão {}",
        m.nome,
        m.id,
        escopo_nome(s.escopo),
        m.revisao
    );
    println!("Especialidade: {}", m.especialidade);
    println!("Pronto quando: {}", m.pronto_quando);
    if let Some(o) = m.orcamento {
        println!("Orçamento: {}", super::dolares(o));
    }
    println!("Pasta: {}", s.pasta.display());
    println!("Membros:");
    for mb in &m.membros {
        let dep = if mb.depende_de.is_empty() {
            String::new()
        } else {
            format!(" · depende de {}", mb.depende_de.join(", "))
        };
        println!(
            "  {} · {} {}{} · entrega {}{dep}",
            mb.papel,
            mb.adaptador,
            mb.modelo,
            mb.esforco
                .as_deref()
                .map(|e| format!(" ({e})"))
                .unwrap_or_default(),
            mb.entrega.arquivo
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
