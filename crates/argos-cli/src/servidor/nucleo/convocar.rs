//! Summons that wait for deliverables: a member is only born once the roles in its `depende_de` delivered (the
//! deliverable's file exists and is not empty). The supervisor checks the deliverables every second and recruits
//! whoever was released. A role that ends without delivering blocks those who depend on it, with the reason in sight;
//! nothing is silently left half done.
//!
//! The waits are kept on disk ([`super::waits`]) and survive the supervisor.

use argos_core::trf;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use argos_core::protocolo::{CorpoServidor, MembroDaConvocacao, ResumoConvocacao};
use argos_core::squad::Convocacao;
use serde::{Deserialize, Serialize};

use super::{Compartilhado, Nucleo};

/// A summons in course.
#[derive(Serialize, Deserialize)]
pub struct EmCurso {
    pub c: Convocacao,
    pub nome: String,
    pub inicio_ms: i64,
    /// Role → session, of those already born.
    pub sessoes: BTreeMap<String, String>,
    pub entregues: BTreeSet<String>,
    /// Role → reason, of those that will not be born on their own.
    pub bloqueios: BTreeMap<String, String>,
    /// Role → since when, of those that went down with a previous supervisor and did not deliver.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub interrupted: BTreeMap<String, i64>,
    /// Roles already born a second time, after a fall before their terminal opened.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub tried_again: BTreeSet<String>,
}

/// The deliverable exists and has content.
pub fn entregou(p: &Path) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0)
}

impl EmCurso {
    /// Roles that `papel` depends on and that exist in the squad (an unknown dependency holds nobody).
    fn deps(&self, papel: &str) -> Vec<String> {
        let papeis: BTreeSet<&str> = self.c.membros.iter().map(|m| m.papel.as_str()).collect();
        self.c
            .membros
            .iter()
            .find(|m| m.papel == papel)
            .map(|m| {
                m.depende_de
                    .iter()
                    .filter(|d| papeis.contains(d.as_str()) && d.as_str() != papel)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Those not yet born that may be born now.
    pub fn liberados(&self) -> Vec<String> {
        self.c
            .membros
            .iter()
            .filter(|m| {
                !self.sessoes.contains_key(&m.papel) && !self.bloqueios.contains_key(&m.papel)
            })
            .filter(|m| {
                self.deps(&m.papel)
                    .iter()
                    .all(|d| self.entregues.contains(d))
            })
            .map(|m| m.papel.clone())
            .collect()
    }

    /// What the clients see. A member waiting for an interrupted role says so, since only the owner can bring the
    /// role back.
    pub fn summary_at(&self, now_ms: i64) -> ResumoConvocacao {
        let unopened = |role: &str| {
            let name = self.agent_name(role);
            (self.is_unopened(role) && self.is_interrupted(role, now_ms)).then(|| {
                trf!(
                    "the supervisor stopped before it opened; recruit it again with the name \"{name}\"",
                    "o supervisor parou antes de ele abrir; recrute de novo com o nome \"{name}\""
                )
            })
        };
        let lost = |role: &str| {
            let d = self
                .deps(role)
                .into_iter()
                .find(|d| !self.entregues.contains(d) && self.is_interrupted(d, now_ms))?;
            let name = self.agent_name(&d);
            (!self.sessoes.contains_key(role)).then(|| {
                trf!(
                    "waits for {d}, which stopped with the supervisor; recruit it again with the name \"{name}\"",
                    "espera {d}, que parou com o supervisor; recrute de novo com o nome \"{name}\""
                )
            })
        };
        ResumoConvocacao {
            convocacao: self.c.id.clone(),
            squad: self.c.squad.clone(),
            nome: self.nome.clone(),
            revisao: self.c.revisao,
            tarefa: self.c.pedido.tarefa.clone(),
            dir: self.c.pedido.dir.to_string_lossy().into_owned(),
            inicio_ms: self.inicio_ms,
            orcamento_usd: self.c.orcamento,
            membros: self
                .c
                .membros
                .iter()
                .map(|m| MembroDaConvocacao {
                    papel: m.papel.clone(),
                    adaptador: m.recrutar.adaptador.clone(),
                    sessao: self
                        .sessoes
                        .get(&m.papel)
                        .filter(|s| !s.is_empty())
                        .cloned(),
                    aguarda: self
                        .deps(&m.papel)
                        .into_iter()
                        .filter(|d| !self.entregues.contains(d))
                        .collect(),
                    entregue: self.entregues.contains(&m.papel),
                    entrega: m.entrega.to_string_lossy().into_owned(),
                    bloqueio: self
                        .bloqueios
                        .get(&m.papel)
                        .cloned()
                        .or_else(|| unopened(&m.papel))
                        .or_else(|| lost(&m.papel)),
                })
                .collect(),
        }
    }
}

impl Nucleo {
    /// Recruits the released members of a summons; returns the sessions that were born.
    pub(super) fn nascer_liberados(&mut self, n: &Compartilhado, conv: &str) -> Vec<String> {
        let mut nasceram = Vec::new();
        while let Some(ec) = self.convocacoes.get(conv) {
            let Some(papel) = ec.liberados().into_iter().next() else {
                break;
            };
            let pedido =
                ec.c.membros
                    .iter()
                    .find(|m| m.papel == papel)
                    .map(|m| m.recrutar.clone())
                    .expect("the released role exists");
            // On disk before the agent exists, and again with its session: after a crash in between, the role is born
            // once more, and then left to the owner (`try_unopened_again`).
            if !self.save_birth(conv, &papel) {
                break;
            }
            match self.recrutar(n, pedido, false) {
                Ok(s) => {
                    nasceram.push(s.clone());
                    if let Some(ec) = self.convocacoes.get_mut(conv) {
                        ec.sessoes.insert(papel, s);
                    }
                    self.save_waits();
                }
                Err((_, m)) => {
                    if let Some(ec) = self.convocacoes.get_mut(conv) {
                        ec.sessoes.remove(&papel);
                        ec.bloqueios
                            .insert(papel, trf!("did not start: {m}", "não nasceu: {m}"));
                    }
                }
            }
        }
        nasceram
    }

    /// Checks deliverables, blocks and who was released (every second, in the tick).
    pub(super) fn andar_convocacoes(&mut self, n: &Compartilhado) {
        let now_ms = self.agora();
        let ids: Vec<String> = self.convocacoes.keys().cloned().collect();
        for id in ids {
            let antes = self.convocacoes.get(&id).map(|s| s.summary_at(now_ms));
            {
                let vivas: BTreeSet<String> = self
                    .sessoes
                    .values()
                    .filter(|s| s.viva())
                    .map(|s| s.id.clone())
                    .collect();
                let Some(ec) = self.convocacoes.get_mut(&id) else {
                    continue;
                };
                for m in &ec.c.membros {
                    if !ec.entregues.contains(&m.papel) && entregou(&m.entrega) {
                        ec.entregues.insert(m.papel.clone());
                    }
                }
                // Whoever depends on a role that ended without delivering is blocked, with the reason. An interrupted
                // role did not end by itself: it may still be recruited again.
                let papeis: Vec<String> = ec.c.membros.iter().map(|m| m.papel.clone()).collect();
                for p in &papeis {
                    if ec.sessoes.contains_key(p) || ec.bloqueios.contains_key(p) {
                        continue;
                    }
                    let morto = ec.deps(p).into_iter().find(|d| {
                        !ec.entregues.contains(d)
                            && !ec.is_interrupted(d, now_ms)
                            && (ec.bloqueios.contains_key(d)
                                || ec.sessoes.get(d).is_some_and(|s| !vivas.contains(s)))
                    });
                    if let Some(d) = morto {
                        ec.bloqueios.insert(
                            p.clone(),
                            trf!(
                                "waits for the deliverable of {d}, which ended without delivering",
                                "espera a entrega de {d}, que encerrou sem entregar"
                            ),
                        );
                    }
                }
            }
            self.nascer_liberados(n, &id);
            let Some(ec) = self.convocacoes.get(&id) else {
                continue;
            };
            let depois = ec.summary_at(now_ms);
            // Over: nobody else waits to be born, and everyone who was born has ended. A member that never opened left
            // no node behind, so the summons stays while the owner can bring it back.
            let ninguem_espera = ec.c.membros.iter().all(|m| {
                (ec.sessoes.contains_key(&m.papel) || ec.bloqueios.contains_key(&m.papel))
                    && !(ec.is_unopened(&m.papel) && ec.is_interrupted(&m.papel, now_ms))
            });
            let todos_encerrados = ec
                .sessoes
                .values()
                .all(|s| self.sessoes.get(s).is_none_or(|s| !s.viva()));
            if ninguem_espera && todos_encerrados {
                self.convocacoes.remove(&id);
                self.gerais(CorpoServidor::ConvocacaoTerminou { convocacao: id });
                continue;
            }
            if antes.as_ref() != Some(&depois) {
                self.gerais(CorpoServidor::ConvocacaoMudou { convocacao: depois });
            }
        }
        self.save_waits();
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use argos_core::proposta::{Escopo, PedidoRecrutar};
    use argos_core::squad::{MembroConvocado, PedidoConvocacao};

    fn membro(papel: &str, deps: &[&str], entrega: &Path) -> MembroConvocado {
        MembroConvocado {
            papel: papel.into(),
            recrutar: PedidoRecrutar {
                adaptador: "shell".into(),
                nome: Some(format!("s · {papel}")),
                ..Default::default()
            },
            entrega: entrega.to_path_buf(),
            depende_de: deps.iter().map(|d| (*d).to_owned()).collect(),
        }
    }

    /// `autor`, who depends on a role that does not exist, and `revisor`, who depends on `autor`; nobody born yet.
    pub(crate) fn summons(d: &Path) -> EmCurso {
        EmCurso {
            c: Convocacao {
                id: "c".into(),
                squad: "s".into(),
                revisao: 1,
                escopo: Escopo::Global,
                pasta: d.to_path_buf(),
                pedido: PedidoConvocacao::default(),
                membros: vec![
                    membro("autor", &["fantasma"], &d.join("a.md")),
                    membro("revisor", &["autor"], &d.join("r.md")),
                ],
                orcamento: None,
            },
            nome: "S".into(),
            inicio_ms: 0,
            sessoes: BTreeMap::new(),
            entregues: BTreeSet::new(),
            bloqueios: BTreeMap::new(),
            interrupted: BTreeMap::new(),
            tried_again: BTreeSet::new(),
        }
    }

    #[test]
    fn a_member_waiting_for_an_interrupted_role_says_so() {
        let d = tempfile::tempdir().unwrap();
        let mut s = summons(d.path());
        s.sessoes.insert("autor".into(), "old".into());
        assert_eq!(s.summary_at(0).membros[1].bloqueio, None);
        s.interrupted.insert("autor".into(), 0);
        let r = s.summary_at(0);
        let reason = r.membros[1].bloqueio.as_deref().unwrap();
        assert!(reason.contains("autor"), "{reason}");
        assert_eq!(r.membros[0].bloqueio, None);
    }

    #[test]
    fn only_releases_who_has_the_deliverables_and_ignores_an_unknown_role() {
        let d = tempfile::tempdir().unwrap();
        let ec = summons(d.path());
        assert_eq!(ec.liberados(), vec!["autor".to_string()]);
        let r = ec.summary_at(0);
        assert_eq!(r.membros[1].aguarda, vec!["autor".to_string()]);
        assert!(!entregou(&d.path().join("a.md")));
        std::fs::write(d.path().join("a.md"), "").unwrap();
        assert!(
            !entregou(&d.path().join("a.md")),
            "an empty file is no deliverable"
        );
        std::fs::write(d.path().join("a.md"), "ok").unwrap();
        assert!(entregou(&d.path().join("a.md")));
    }
}
