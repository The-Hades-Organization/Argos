//! Convocação: um agente por membro, na ordem de `depende_de`, com o brief preenchido como prompt inicial e as
//! entregas em `<raiz>/.argos/convocacoes/<id>/`.

use crate::lang::{decimal, tr};
use crate::trf;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use hades_core::journal::{JournalEvent, Source, SourceFields, event_of_source, iso_ms};
use serde::{Deserialize, Serialize};

use super::{ErroSquad, EstadoSquad, Membro, Squad};
use crate::estado::{Escolha, Opcao, Pendencia, TipoPendencia};
use crate::proposta::{Escopo, PedidoRecrutar};

/// `kind` do diário para convocações.
pub const KIND_CONVOCACAO: &str = "argos.convocacao";

/// O que o dono (ou o coordenador) dá ao convocar.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedidoConvocacao {
    pub tarefa: String,
    pub dir: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub referencias: Vec<String>,
}

/// Um membro pronto para recrutar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MembroConvocado {
    pub papel: String,
    pub recrutar: PedidoRecrutar,
    /// Caminho da entrega deste membro.
    pub entrega: PathBuf,
    pub depende_de: Vec<String>,
}

/// Uma convocação planejada.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Convocacao {
    pub id: String,
    pub squad: String,
    pub revisao: u64,
    pub escopo: Escopo,
    pub pasta: PathBuf,
    pub pedido: PedidoConvocacao,
    /// Membros na ordem em que nascem (os de que outros dependem primeiro).
    pub membros: Vec<MembroConvocado>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orcamento: Option<f64>,
}

/// Ordem topológica dos papéis por `depende_de` (estável: empata pela ordem do manifesto). Erro: os papéis do ciclo.
pub fn ordem_topologica(membros: &[Membro]) -> Result<Vec<String>, Vec<String>> {
    let mut feitos: Vec<String> = Vec::new();
    let mut restantes: Vec<&Membro> = membros.iter().collect();
    while !restantes.is_empty() {
        let pronto = restantes.iter().position(|m| {
            m.depende_de
                .iter()
                .all(|d| feitos.contains(d) || !membros.iter().any(|x| &x.papel == d))
        });
        match pronto {
            Some(i) => feitos.push(restantes.remove(i).papel.clone()),
            None => return Err(restantes.iter().map(|m| m.papel.clone()).collect()),
        }
    }
    Ok(feitos)
}

/// `<raiz do projeto>/.argos/convocacoes`.
pub fn pasta_convocacoes(raiz: &Path) -> PathBuf {
    raiz.join(".argos").join("convocacoes")
}

/// Id de convocação: `<squad>-<AAAAMMDD-HHMMSS>` em UTC.
pub fn novo_id_convocacao(squad: &str, agora_ms: i64) -> String {
    let iso = iso_ms(agora_ms);
    let compacto: String = iso
        .chars()
        .take(19)
        .filter(|c| c.is_ascii_digit() || *c == 'T')
        .map(|c| if c == 'T' { '-' } else { c })
        .collect();
    format!("{squad}-{compacto}")
}

/// Preenche `{tarefa}`, `{dir}` e `{entrega:<papel>}`.
pub fn preencher_brief(
    texto: &str,
    tarefa: &str,
    dir: &Path,
    entregas: &BTreeMap<String, PathBuf>,
) -> String {
    let mut out = texto
        .replace("{tarefa}", tarefa)
        .replace("{dir}", &dir.to_string_lossy());
    for (papel, p) in entregas {
        out = out.replace(&format!("{{entrega:{papel}}}"), &p.to_string_lossy());
    }
    out
}

/// Planeja a convocação: confere o squad (ativo, adaptadores conhecidos), ordena e preenche os briefs. Não toca o
/// disco; [`Convocacao::preparar_pasta`] cria a pasta.
pub fn planejar_convocacao(
    squad: &Squad,
    pedido: &PedidoConvocacao,
    raiz_projeto: &Path,
    id: &str,
    adaptadores_conhecidos: &[&str],
) -> Result<Convocacao, ErroSquad> {
    let m = &squad.manifesto;
    if m.estado == EstadoSquad::Aposentado {
        return Err(ErroSquad::novo(trf!(
            "the squad `{}` is retired",
            "o squad `{}` está aposentado",
            m.id
        )));
    }
    if pedido.tarefa.trim().is_empty() {
        return Err(ErroSquad::novo(tr(
            "the summons needs the task",
            "a convocação precisa da tarefa",
        )));
    }
    for mb in &m.membros {
        if !adaptadores_conhecidos.contains(&mb.adaptador.as_str()) {
            return Err(ErroSquad::novo(trf!(
                "the member `{}` uses the adapter `{}`, which is not loaded",
                "o membro `{}` usa o adaptador `{}`, que não está carregado",
                mb.papel,
                mb.adaptador
            )));
        }
    }
    let ordem = ordem_topologica(&m.membros).map_err(|c| {
        ErroSquad::novo(trf!(
            "`depende_de` has a cycle: {}",
            "`depende_de` tem ciclo: {}",
            c.join(" → ")
        ))
    })?;
    let pasta = pasta_convocacoes(raiz_projeto).join(id);
    let entregas: BTreeMap<String, PathBuf> = m
        .membros
        .iter()
        .map(|mb| (mb.papel.clone(), pasta.join(&mb.entrega.arquivo)))
        .collect();
    let mut extra = String::new();
    if let Some(b) = &pedido.branch {
        extra.push_str(&format!("\n\nBranch: {b}"));
    }
    if !pedido.referencias.is_empty() {
        extra.push_str(&trf!(
            "\n\nReferences: {}",
            "\n\nReferências: {}",
            pedido.referencias.join(", ")
        ));
    }
    let membros = ordem
        .iter()
        .map(|papel| {
            let mb = m.membros.iter().find(|x| &x.papel == papel).expect("papel");
            let brief = squad.briefs.get(papel).map(String::as_str).unwrap_or("");
            let prompt = preencher_brief(brief, &pedido.tarefa, &pedido.dir, &entregas) + &extra;
            MembroConvocado {
                papel: papel.clone(),
                recrutar: PedidoRecrutar {
                    adaptador: mb.adaptador.clone(),
                    dir: pedido.dir.to_string_lossy().into_owned(),
                    dir_chosen: false,
                    prompt_inicial: Some(prompt),
                    modelo: Some(mb.modelo.clone()),
                    esforco: mb.esforco.clone(),
                    nome: Some(format!("{} · {}", m.id, papel)),
                    retomar_sessao: None,
                    projeto: None,
                    convocacao: Some(id.to_owned()),
                },
                entrega: entregas[papel].clone(),
                depende_de: mb.depende_de.clone(),
            }
        })
        .collect();
    Ok(Convocacao {
        id: id.to_owned(),
        squad: m.id.clone(),
        revisao: m.revisao,
        escopo: squad.escopo,
        pasta,
        pedido: pedido.clone(),
        membros,
        orcamento: m.orcamento,
    })
}

impl Convocacao {
    /// Cria a pasta da convocação e grava `convocacao.json` (squad, revisão, pedido, membros).
    pub fn preparar_pasta(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.pasta)?;
        let mut t = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        t.push('\n');
        hades_core::atomic::write_file_atomic(&self.pasta.join("convocacao.json"), t.as_bytes())
    }

    /// Papéis que já podem nascer, dado o conjunto dos que entregaram.
    pub fn liberados(&self, entregues: &BTreeSet<String>) -> Vec<&MembroConvocado> {
        self.membros
            .iter()
            .filter(|m| !entregues.contains(&m.papel))
            .filter(|m| m.depende_de.iter().all(|d| entregues.contains(d)))
            .collect()
    }
}

/// Evento do diário da convocação (fonte `orch`): squad, revisão e custo.
pub fn evento_convocacao(c: &Convocacao, custo_usd: Option<f64>, agora_ms: i64) -> JournalEvent {
    let custo = custo_usd.map_or_else(
        || tr("cost still unknown", "custo ainda desconhecido").to_owned(),
        |v| trf!("cost US$ {}", "custo US$ {}", decimal(v, 2)),
    );
    event_of_source(
        Source::Orch,
        KIND_CONVOCACAO,
        &trf!(
            "summons {} of the squad {} (revision {}), {} members, {custo}",
            "convocação {} do squad {} (revisão {}), {} membros, {custo}",
            c.id,
            c.squad,
            c.revisao,
            c.membros.len()
        ),
        SourceFields {
            cwd: Some(c.pedido.dir.to_string_lossy().into_owned()),
            ..Default::default()
        },
        agora_ms,
    )
}

/// Passou do orçamento: pendência para o dono (Continuar ou Dispensar o squad).
pub fn estourou_orcamento(c: &Convocacao, custo_usd: f64, agora_ms: i64) -> Option<Pendencia> {
    let o = c.orcamento?;
    if custo_usd <= o {
        return None;
    }
    let br = |v: f64| decimal(v, 2);
    let mut p = Pendencia::padrao(
        format!("orcamento-{}", c.id),
        TipoPendencia::Pergunta,
        trf!(
            "The summons {} went over its budget: US$ {} of US$ {}",
            "A convocação {} passou do orçamento: US$ {} de US$ {}",
            c.id,
            br(custo_usd),
            br(o)
        ),
        agora_ms,
        false,
    );
    p.opcoes = vec![
        Opcao {
            rotulo: tr("Go on", "Continuar").into(),
            escolha: Escolha::Opcao(1),
        },
        Opcao {
            rotulo: tr("Dismiss the squad", "Dispensar o squad").into(),
            escolha: Escolha::Opcao(2),
        },
    ];
    p.aceita_texto = false;
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::squad::carregar_squad;
    use crate::squad::tests::{MANIFESTO, briefs, escrever};

    fn squad(d: &Path) -> Squad {
        let p = escrever(d, "conc", MANIFESTO, &briefs());
        carregar_squad(&p, Escopo::Global).unwrap()
    }

    #[test]
    fn ordem_por_dependencia_e_ciclo() {
        let d = tempfile::tempdir().unwrap();
        let s = squad(d.path());
        let mut membros = s.manifesto.membros.clone();
        membros.reverse();
        assert_eq!(
            ordem_topologica(&membros).unwrap(),
            ["investigador", "autor"]
        );
        membros[1].depende_de = vec!["autor".into()];
        assert_eq!(ordem_topologica(&membros).unwrap_err().len(), 2);
    }

    #[test]
    fn planeja_com_briefs_preenchidos_e_pasta() {
        let d = tempfile::tempdir().unwrap();
        let s = squad(d.path());
        let raiz = d.path().join("repo");
        let pedido = PedidoConvocacao {
            tarefa: "issue #212".into(),
            dir: raiz.clone(),
            branch: Some("fix/212".into()),
            referencias: vec![],
        };
        let id = novo_id_convocacao("conc", 1_795_176_000_000);
        assert_eq!(id, "conc-20261120-120000");
        let c = planejar_convocacao(&s, &pedido, &raiz, &id, &["claude-code", "codex"]).unwrap();
        assert_eq!(c.membros[0].papel, "investigador");
        let p = c.membros[1].recrutar.prompt_inicial.as_ref().unwrap();
        assert!(p.contains("Resolver issue #212 em"));
        let causa = raiz.join(".argos/convocacoes").join(&id).join("causa.md");
        assert!(p.contains(&*causa.to_string_lossy()));
        assert!(p.ends_with("Branch: fix/212"));
        assert_eq!(
            c.membros[1].recrutar.convocacao.as_deref(),
            Some(id.as_str())
        );
        assert_eq!(c.membros[1].recrutar.modelo.as_deref(), Some("gpt-5"));
        c.preparar_pasta().unwrap();
        assert!(c.pasta.join("convocacao.json").exists());
        let liberados: Vec<_> = c
            .liberados(&BTreeSet::new())
            .iter()
            .map(|m| m.papel.clone())
            .collect();
        assert_eq!(liberados, ["investigador"]);
        let ev = evento_convocacao(&c, Some(1.5), 0);
        assert_eq!(ev.kind, KIND_CONVOCACAO);
        assert!(ev.summary.contains("revisão 1"));
        assert!(ev.summary.contains("US$ 1,50"));
    }

    #[test]
    fn adaptador_desconhecido_aposentado_e_orcamento() {
        let d = tempfile::tempdir().unwrap();
        let mut s = squad(d.path());
        let pedido = PedidoConvocacao {
            tarefa: "x".into(),
            dir: d.path().into(),
            ..Default::default()
        };
        assert!(planejar_convocacao(&s, &pedido, d.path(), "c", &["claude-code"]).is_err());
        let c = planejar_convocacao(&s, &pedido, d.path(), "c", &["claude-code", "codex"]).unwrap();
        assert!(estourou_orcamento(&c, 5.0, 0).is_none());
        let p = estourou_orcamento(&c, 5.01, 0).unwrap();
        assert!(p.resumo.contains("US$ 5,01 de US$ 5,00"));
        assert_eq!(p.opcoes.len(), 2);
        s.manifesto.estado = EstadoSquad::Aposentado;
        assert!(
            planejar_convocacao(&s, &pedido, d.path(), "c", &["claude-code", "codex"]).is_err()
        );
    }
}
