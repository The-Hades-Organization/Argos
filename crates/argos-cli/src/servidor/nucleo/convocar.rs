//! Convocação com espera por entrega: só nascem os membros cujos papéis de `depende_de` já entregaram (o arquivo de
//! entrega existe e não está vazio). O supervisor confere as entregas a cada segundo e recruta quem ficou liberado. Um
//! papel que encerra sem entregar bloqueia quem depende dele, com o motivo à vista; nada nasce pela metade em
//! silêncio.
//!
//! Limite conhecido: a espera vive na memória do supervisor. Se ele parar, os membros que ainda esperavam não nascem
//! sozinhos depois; a convocação fica registrada na pasta dela (`convocacao.json`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use argos_core::protocolo::{CorpoServidor, MembroDaConvocacao, ResumoConvocacao};
use argos_core::squad::Convocacao;

use super::{Compartilhado, Nucleo};

/// Uma convocação em curso.
pub struct EmCurso {
    pub c: Convocacao,
    pub nome: String,
    pub inicio_ms: i64,
    /// Papel → sessão, dos que já nasceram.
    pub sessoes: BTreeMap<String, String>,
    pub entregues: BTreeSet<String>,
    /// Papel → motivo, dos que não vão nascer sozinhos.
    pub bloqueios: BTreeMap<String, String>,
}

/// A entrega existe e tem conteúdo.
pub fn entregou(p: &Path) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0)
}

impl EmCurso {
    /// Papéis de que `papel` depende e que existem no squad (dependência desconhecida não segura ninguém).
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

    /// Os que ainda não nasceram e já podem nascer.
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

    pub fn resumo(&self) -> ResumoConvocacao {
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
                    sessao: self.sessoes.get(&m.papel).cloned(),
                    aguarda: self
                        .deps(&m.papel)
                        .into_iter()
                        .filter(|d| !self.entregues.contains(d))
                        .collect(),
                    entregue: self.entregues.contains(&m.papel),
                    entrega: m.entrega.to_string_lossy().into_owned(),
                    bloqueio: self.bloqueios.get(&m.papel).cloned(),
                })
                .collect(),
        }
    }
}

impl Nucleo {
    /// Recruta os liberados de uma convocação; devolve as sessões que nasceram.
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
                    .expect("papel liberado existe");
            match self.recrutar(n, pedido, false) {
                Ok(s) => {
                    nasceram.push(s.clone());
                    if let Some(ec) = self.convocacoes.get_mut(conv) {
                        ec.sessoes.insert(papel, s);
                    }
                }
                Err((_, m)) => {
                    if let Some(ec) = self.convocacoes.get_mut(conv) {
                        ec.bloqueios.insert(papel, format!("não nasceu: {m}"));
                    }
                }
            }
        }
        nasceram
    }

    /// Confere entregas, bloqueios e quem ficou liberado (a cada segundo, no tique).
    pub(super) fn andar_convocacoes(&mut self, n: &Compartilhado) {
        let ids: Vec<String> = self.convocacoes.keys().cloned().collect();
        for id in ids {
            let antes = self.convocacoes.get(&id).map(EmCurso::resumo);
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
                // Quem depende de um papel que encerrou sem entregar fica bloqueado, com o motivo.
                let papeis: Vec<String> = ec.c.membros.iter().map(|m| m.papel.clone()).collect();
                for p in &papeis {
                    if ec.sessoes.contains_key(p) || ec.bloqueios.contains_key(p) {
                        continue;
                    }
                    let morto = ec.deps(p).into_iter().find(|d| {
                        !ec.entregues.contains(d)
                            && (ec.bloqueios.contains_key(d)
                                || ec.sessoes.get(d).is_some_and(|s| !vivas.contains(s)))
                    });
                    if let Some(d) = morto {
                        ec.bloqueios.insert(
                            p.clone(),
                            format!("espera a entrega de {d}, que encerrou sem entregar"),
                        );
                    }
                }
            }
            self.nascer_liberados(n, &id);
            let Some(ec) = self.convocacoes.get(&id) else {
                continue;
            };
            let depois = ec.resumo();
            // Terminou: ninguém mais espera nascer e todos os que nasceram encerraram.
            let ninguem_espera =
                ec.c.membros.iter().all(|m| {
                    ec.sessoes.contains_key(&m.papel) || ec.bloqueios.contains_key(&m.papel)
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use argos_core::proposta::{Escopo, PedidoRecrutar};
    use argos_core::squad::{MembroConvocado, PedidoConvocacao};

    fn membro(papel: &str, deps: &[&str], entrega: &Path) -> MembroConvocado {
        MembroConvocado {
            papel: papel.into(),
            recrutar: PedidoRecrutar {
                adaptador: "shell".into(),
                ..Default::default()
            },
            entrega: entrega.to_path_buf(),
            depende_de: deps.iter().map(|d| (*d).to_owned()).collect(),
        }
    }

    #[test]
    fn so_libera_quem_tem_as_entregas_e_ignora_papel_desconhecido() {
        let d = tempfile::tempdir().unwrap();
        let ec = EmCurso {
            c: Convocacao {
                id: "c".into(),
                squad: "s".into(),
                revisao: 1,
                escopo: Escopo::Global,
                pasta: d.path().to_path_buf(),
                pedido: PedidoConvocacao::default(),
                membros: vec![
                    membro("autor", &["fantasma"], &d.path().join("a.md")),
                    membro("revisor", &["autor"], &d.path().join("r.md")),
                ],
                orcamento: None,
            },
            nome: "S".into(),
            inicio_ms: 0,
            sessoes: BTreeMap::new(),
            entregues: BTreeSet::new(),
            bloqueios: BTreeMap::new(),
        };
        assert_eq!(ec.liberados(), vec!["autor".to_string()]);
        let r = ec.resumo();
        assert_eq!(r.membros[1].aguarda, vec!["autor".to_string()]);
        assert!(!entregou(&d.path().join("a.md")));
        std::fs::write(d.path().join("a.md"), "").unwrap();
        assert!(!entregou(&d.path().join("a.md")), "vazio não é entrega");
        std::fs::write(d.path().join("a.md"), "ok").unwrap();
        assert!(entregou(&d.path().join("a.md")));
    }
}
