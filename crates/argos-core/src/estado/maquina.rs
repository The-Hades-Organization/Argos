//! State machine of the agent.
//!
//! Each source (event, session, screen) keeps its own opinion and the instant it changed. The opinion of the most
//! reliable source holds, with one exception: a request seen by a less reliable source after the last change of the
//! more reliable one wins (the session file does not see a permission request, the screen does). Without an opinion,
//! the universal signal of output holds: working if there was output in the last N seconds, idle otherwise. The life
//! cycle of the process and the deadlines win over everything. The clock is always given (`agora_ms`), from
//! `hades_core::clock`.

use crate::lang::tr;
use crate::trf;
use serde::{Deserialize, Serialize};

use super::leitores::{LeituraSessao, OpiniaoSessao, casar_tela};
use super::{
    Contexto, Escolha, Estado, EstadoAgente, Fonte, Opcao, Pendencia, Reason, TipoPendencia,
};
use crate::adaptador::{Adaptador, ConfirmarTroca, EstadoTela, LerEstado, ProntoPor};

/// Signal from a structured event (journal), already translated by the `ler_estado.eventos` of the adapter.
#[derive(Clone, Debug, PartialEq)]
pub enum SinalEvento {
    Trabalhando,
    Ocioso,
    Pendencia {
        tipo: TipoPendencia,
        resumo: String,
    },
    Erro {
        motivo: String,
    },
    /// The agent closed the activity (`orch` `agent.end`): clears an open request.
    Encerrou,
}

/// A signal for the machine.
#[derive(Clone, Debug, PartialEq)]
pub enum Sinal {
    /// The process wrote to the screen.
    Saida,
    /// Fonte 1.
    Evento(SinalEvento),
    /// Fonte 2.
    Sessao(LeituraSessao),
    /// Source 3: the last lines of the screen, as text.
    Tela(String),
    /// O processo saiu.
    ProcessoSaiu { codigo: Option<i32> },
    /// The owner dismissed it (after the time to undo).
    Dispensado,
    /// The owner answered the request: the agent goes back to working.
    Respondido,
    /// The owner asked for a model switch.
    PediuTroca { modelo: String },
    /// The supervisor died with the agent.
    SupervisorMorreu,
}

/// Model switch waiting for confirmation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrocaEmCurso {
    pub modelo: String,
    pub desde_ms: i64,
    pub prazo_ms: i64,
}

/// Switch that was not confirmed in time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AvisoTroca {
    pub mensagem: String,
    pub em_ms: i64,
}

#[derive(Clone, Debug, PartialEq)]
enum Opiniao {
    Trabalhando,
    Ocioso,
    Esperando(Pendencia),
    Erro(String),
}

#[derive(Clone, Debug)]
struct Voto {
    opiniao: Opiniao,
    desde_ms: i64,
}

/// The machine of an agent.
#[derive(Clone, Debug)]
pub struct MaquinaEstado {
    ler: LerEstado,
    prazo_pronto_ms: i64,
    sempre: bool,
    /// A question takes free text (`responder.pergunta.texto`).
    free_text: bool,
    troca_confirmar: Option<(ConfirmarTroca, i64)>,
    inicio_ms: i64,
    pronto: bool,
    ultima_saida_ms: Option<i64>,
    ultimo_sinal_ms: i64,
    votos: [Option<Voto>; 3],
    fim: Option<Estado>,
    /// Goes with `fim`.
    end_reason: Option<Reason>,
    erro_prazo: bool,
    seq: u64,
    modelo: Option<String>,
    custo_usd: Option<f64>,
    contexto: Option<Contexto>,
    trocando: Option<TrocaEmCurso>,
    avisos: Vec<AvisoTroca>,
    last_answer: Option<String>,
    atual: EstadoAgente,
}

const EVENTO: usize = 2;
const SESSAO: usize = 1;
const TELA: usize = 0;

fn fonte_de(i: usize) -> Fonte {
    match i {
        EVENTO => Fonte::Evento,
        SESSAO => Fonte::Sessao,
        _ => Fonte::Tela,
    }
}

impl MaquinaEstado {
    /// Machine of an agent that was just born (starting).
    pub fn nova(adaptador: &Adaptador, agora_ms: i64) -> MaquinaEstado {
        let mut m = MaquinaEstado {
            ler: LerEstado::default(),
            prazo_pronto_ms: 0,
            sempre: false,
            free_text: true,
            troca_confirmar: None,
            inicio_ms: agora_ms,
            pronto: false,
            ultima_saida_ms: None,
            ultimo_sinal_ms: agora_ms,
            votos: [None, None, None],
            fim: None,
            end_reason: None,
            erro_prazo: false,
            seq: 0,
            modelo: None,
            custo_usd: None,
            contexto: None,
            trocando: None,
            avisos: Vec::new(),
            last_answer: None,
            atual: EstadoAgente {
                estado: Estado::Iniciando,
                reason: None,
                fonte: Fonte::Processo,
                inferido: false,
                desde_ms: agora_ms,
                ultimo_sinal_ms: agora_ms,
                modelo: None,
                custo_usd: None,
                contexto: None,
                trocando: None,
                avisos: Vec::new(),
                ultima_resposta: None,
            },
        };
        m.prazo_pronto_ms = adaptador.iniciar.prazo_pronto_s as i64 * 1000;
        m.usar_adaptador(adaptador);
        m
    }

    /// Adapter reload: applies the parts that hold at once (read state, answer, switch model). The deadline to be
    /// ready belongs to Start and stays as it was at birth.
    pub fn usar_adaptador(&mut self, adaptador: &Adaptador) {
        self.ler = adaptador.ler_estado.clone();
        self.sempre = adaptador
            .responder
            .as_ref()
            .and_then(|r| r.permissao.as_ref())
            .is_some_and(|p| p.sempre.is_some());
        self.free_text = adaptador
            .responder
            .as_ref()
            .and_then(|r| r.pergunta.as_ref())
            .is_none_or(|p| p.texto);
        self.troca_confirmar = adaptador
            .trocar_modelo
            .as_ref()
            .map(|t| (t.confirmar.clone(), t.prazo_s as i64 * 1000));
    }

    /// Model the agent was born with, when the recruitment chose it.
    pub fn com_modelo(mut self, modelo: Option<String>) -> MaquinaEstado {
        self.modelo = modelo;
        self.recalcular(self.inicio_ms);
        self
    }

    /// Current picture.
    pub fn estado(&self) -> &EstadoAgente {
        &self.atual
    }

    fn proximo_id(&mut self) -> String {
        self.seq += 1;
        format!("p{}", self.seq)
    }

    fn votar(&mut self, i: usize, opiniao: Option<Opiniao>, agora_ms: i64) {
        let mesma = match (&self.votos[i], &opiniao) {
            (Some(v), Some(o)) => match (&v.opiniao, o) {
                (Opiniao::Esperando(a), Opiniao::Esperando(b)) => {
                    // The options too: a screen read halfway through a redraw has fewer.
                    a.tipo == b.tipo && a.resumo == b.resumo && a.opcoes == b.opcoes
                }
                (a, b) => a == b,
            },
            (None, None) => true,
            _ => false,
        };
        if mesma {
            // the same request: the cursor of a menu may have moved (the owner used the terminal); the rest stays
            if let (
                Some(Voto {
                    opiniao: Opiniao::Esperando(a),
                    ..
                }),
                Some(Opiniao::Esperando(b)),
            ) = (&mut self.votos[i], opiniao)
            {
                a.cursor = b.cursor;
            }
            return;
        }
        if opiniao.is_some() {
            self.marcar_pronto();
        }
        self.votos[i] = opiniao.map(|opiniao| Voto {
            opiniao,
            desde_ms: agora_ms,
        });
    }

    fn marcar_pronto(&mut self) {
        self.pronto = true;
        self.erro_prazo = false;
    }

    /// Applies a signal. Returns `true` if the picture changed.
    pub fn aplicar(&mut self, sinal: Sinal, agora_ms: i64) -> bool {
        if self.fim.is_some() {
            return false;
        }
        self.ultimo_sinal_ms = agora_ms;
        match sinal {
            Sinal::Saida => {
                self.ultima_saida_ms = Some(agora_ms);
                if self.ler.pronto_por == ProntoPor::PrimeiraSaida {
                    self.marcar_pronto();
                }
            }
            Sinal::Evento(e) => {
                let op = match e {
                    SinalEvento::Trabalhando => Some(Opiniao::Trabalhando),
                    SinalEvento::Ocioso => Some(Opiniao::Ocioso),
                    SinalEvento::Erro { motivo } => Some(Opiniao::Erro(motivo)),
                    SinalEvento::Encerrou => Some(Opiniao::Ocioso),
                    SinalEvento::Pendencia { tipo, resumo } => {
                        let id = self.proximo_id();
                        Some(Opiniao::Esperando(Pendencia::padrao(
                            id,
                            tipo,
                            resumo,
                            agora_ms,
                            self.sempre,
                        )))
                    }
                };
                self.votar(EVENTO, op, agora_ms);
            }
            Sinal::Sessao(l) => {
                if let Some(m) = &l.modelo {
                    if let Some(t) = &self.trocando
                        && matches!(self.troca_confirmar, Some((ConfirmarTroca::Sessao, _)))
                        && m.to_lowercase().contains(&t.modelo.to_lowercase())
                    {
                        self.trocando = None;
                    }
                    self.modelo = Some(m.clone());
                }
                if l.custo_usd.is_some() {
                    self.custo_usd = l.custo_usd;
                }
                if l.contexto.is_some() {
                    self.contexto = l.contexto;
                }
                if l.last_answer.is_some() {
                    self.last_answer = l.last_answer;
                }
                if let Some(o) = l.estado {
                    let op = match o {
                        OpiniaoSessao::Trabalhando => Opiniao::Trabalhando,
                        OpiniaoSessao::Ocioso => Opiniao::Ocioso,
                    };
                    self.votar(SESSAO, Some(op), agora_ms);
                }
            }
            Sinal::Tela(texto) => {
                self.confirmar_troca_tela(&texto);
                let op = casar_tela(&self.ler.tela, &texto).map(|c| match c.estado {
                    EstadoTela::Pronto | EstadoTela::Ocioso => Opiniao::Ocioso,
                    EstadoTela::Trabalhando => Opiniao::Trabalhando,
                    EstadoTela::Erro => Opiniao::Erro(c.trecho.clone()),
                    EstadoTela::Esperando => {
                        let tipo = c.pendencia.unwrap_or(TipoPendencia::Pergunta);
                        let mut p =
                            Pendencia::padrao("", tipo, c.trecho.clone(), agora_ms, self.sempre);
                        p.inferida = true;
                        if tipo == TipoPendencia::Pergunta {
                            p.aceita_texto = self.free_text;
                        }
                        if tipo == TipoPendencia::Pergunta && !c.opcoes.is_empty() {
                            p.opcoes = c
                                .opcoes
                                .iter()
                                .map(|o| Opcao {
                                    rotulo: o.rotulo.clone(),
                                    escolha: Escolha::Opcao(o.n),
                                })
                                .collect();
                            p.recomendada = c.recomendada;
                            if c.menu {
                                p.cursor = c
                                    .opcoes
                                    .iter()
                                    .find(|o| o.marcada)
                                    .and_then(|o| u16::try_from(o.n).ok());
                                p.aceita_texto = false;
                            }
                        }
                        Opiniao::Esperando(p)
                    }
                });
                self.votar(TELA, op, agora_ms);
                let precisa_id = matches!(
                    &self.votos[TELA],
                    Some(Voto { opiniao: Opiniao::Esperando(p), .. }) if p.id.is_empty()
                );
                if precisa_id {
                    let id = self.proximo_id();
                    if let Some(Voto {
                        opiniao: Opiniao::Esperando(p),
                        ..
                    }) = &mut self.votos[TELA]
                    {
                        p.id = id;
                    }
                }
            }
            Sinal::ProcessoSaiu { codigo } => {
                self.end_reason = Some(match codigo {
                    Some(0) => Reason::Finished,
                    Some(_) => Reason::ExitCode,
                    None => Reason::Signal,
                });
                self.fim = Some(match codigo {
                    Some(0) => Estado::Encerrado {
                        motivo: tr("Finished", "Terminou").into(),
                    },
                    Some(c) => Estado::Erro {
                        motivo: trf!(
                            "The process exited with code {c}",
                            "O processo saiu com código {c}"
                        ),
                    },
                    None => Estado::Erro {
                        motivo: tr(
                            "The process was interrupted by a signal",
                            "O processo foi interrompido por um sinal",
                        )
                        .into(),
                    },
                });
            }
            Sinal::Dispensado => {
                self.end_reason = Some(Reason::Dismissed);
                self.fim = Some(Estado::Encerrado {
                    motivo: tr("Dismissed", "Dispensado").into(),
                });
            }
            Sinal::SupervisorMorreu => {
                self.end_reason = Some(Reason::SupervisorStopped);
                self.fim = Some(Estado::Encerrado {
                    motivo: tr("The supervisor stopped", "O supervisor parou").into(),
                });
            }
            Sinal::Respondido => {
                for v in self.votos.iter_mut() {
                    if matches!(
                        v,
                        Some(Voto {
                            opiniao: Opiniao::Esperando(_),
                            ..
                        })
                    ) {
                        *v = Some(Voto {
                            opiniao: Opiniao::Trabalhando,
                            desde_ms: agora_ms,
                        });
                    }
                }
                self.ultima_saida_ms = Some(agora_ms);
            }
            Sinal::PediuTroca { modelo } => {
                let prazo = self.troca_confirmar.as_ref().map_or(20_000, |(_, p)| *p);
                self.trocando = Some(TrocaEmCurso {
                    modelo,
                    desde_ms: agora_ms,
                    prazo_ms: agora_ms + prazo,
                });
            }
        }
        self.recalcular(agora_ms)
    }

    fn confirmar_troca_tela(&mut self, texto: &str) {
        let (Some(t), Some((ConfirmarTroca::Tela { regex }, _))) =
            (&self.trocando, &self.troca_confirmar)
        else {
            return;
        };
        if let Some(c) = regex.0.captures(texto) {
            let ok = c
                .name("modelo")
                .is_none_or(|m| m.as_str().to_lowercase().contains(&t.modelo.to_lowercase()));
            if ok {
                self.modelo = Some(t.modelo.clone());
                self.trocando = None;
            }
        }
    }

    /// Passage of time: deadline to be ready, end of "working" by output and deadline of the model switch. Returns
    /// `true` if the picture changed.
    pub fn tique(&mut self, agora_ms: i64) -> bool {
        if self.fim.is_none() && !self.pronto && agora_ms - self.inicio_ms >= self.prazo_pronto_ms {
            self.erro_prazo = true;
        }
        if let Some(t) = &self.trocando
            && agora_ms >= t.prazo_ms
        {
            self.avisos.push(AvisoTroca {
                mensagem: trf!(
                    "The switch to {} was not confirmed in {} s",
                    "A troca para {} não confirmou em {} s",
                    t.modelo,
                    (t.prazo_ms - t.desde_ms) / 1000
                ),
                em_ms: agora_ms,
            });
            self.trocando = None;
        }
        self.recalcular(agora_ms)
    }

    /// Drops the warnings already shown.
    pub fn limpar_avisos(&mut self) -> bool {
        let mudou = !self.avisos.is_empty();
        self.avisos.clear();
        self.atual.avisos.clear();
        mudou
    }

    fn efetivo(&self, agora_ms: i64) -> (Estado, Fonte) {
        if let Some(f) = &self.fim {
            return (f.clone(), Fonte::Processo);
        }
        if self.erro_prazo {
            return (
                Estado::Erro {
                    motivo: trf!(
                        "No ready signal in {} s",
                        "Não deu sinal de pronto em {} s",
                        self.prazo_pronto_ms / 1000
                    ),
                },
                Fonte::Processo,
            );
        }
        let topo = (0..3).rev().find(|i| self.votos[*i].is_some());
        let escolhido = topo.map(|t| {
            let vt = self.votos[t].as_ref().expect("voto");
            let fura = (0..t)
                .rev()
                .filter_map(|i| self.votos[i].as_ref().map(|v| (i, v)))
                .filter(|(_, v)| {
                    matches!(v.opiniao, Opiniao::Esperando(_)) && v.desde_ms > vt.desde_ms
                })
                .max_by_key(|(_, v)| v.desde_ms);
            match (&vt.opiniao, fura) {
                (Opiniao::Trabalhando | Opiniao::Ocioso, Some((i, v))) => (i, v),
                _ => (t, vt),
            }
        });
        if let Some((i, v)) = escolhido {
            let estado = match &v.opiniao {
                Opiniao::Trabalhando => Estado::Trabalhando,
                Opiniao::Ocioso => Estado::Ocioso,
                Opiniao::Esperando(p) => Estado::EsperandoVoce {
                    pendencia: p.clone(),
                },
                Opiniao::Erro(m) => Estado::Erro { motivo: m.clone() },
            };
            return (estado, fonte_de(i));
        }
        if !self.pronto {
            return (Estado::Iniciando, Fonte::Processo);
        }
        let janela = self.ler.saida_trabalhando_s as i64 * 1000;
        match self.ultima_saida_ms {
            Some(t) if agora_ms - t < janela => (Estado::Trabalhando, Fonte::Saida),
            _ => (Estado::Ocioso, Fonte::Saida),
        }
    }

    /// The code of the reason that [`Self::efetivo`] gave.
    fn reason(&self, state: &Estado) -> Option<Reason> {
        match state {
            Estado::Encerrado { .. } | Estado::Erro { .. } => {
                Some(match (&self.end_reason, self.erro_prazo) {
                    (Some(r), _) => *r,
                    (None, true) => Reason::NotReady,
                    (None, false) => Reason::Agent,
                })
            }
            _ => None,
        }
    }

    fn recalcular(&mut self, agora_ms: i64) -> bool {
        let (estado, fonte) = self.efetivo(agora_ms);
        let reason = self.reason(&estado);
        let novo_estado = estado != self.atual.estado;
        let novo = EstadoAgente {
            desde_ms: if novo_estado {
                agora_ms
            } else {
                self.atual.desde_ms
            },
            inferido: fonte == Fonte::Tela,
            estado,
            reason,
            fonte,
            ultimo_sinal_ms: self.ultimo_sinal_ms,
            modelo: self.modelo.clone(),
            custo_usd: self.custo_usd,
            contexto: self.contexto,
            trocando: self.trocando.clone(),
            avisos: self.avisos.clone(),
            ultima_resposta: self.last_answer.clone(),
        };
        let mudou = novo != self.atual;
        self.atual = novo;
        mudou
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptador::carregar;

    fn adaptador(extra: &str) -> Adaptador {
        carregar(&format!(
            "contrato = 1\n[identidade]\nid = \"t\"\nnome = \"T\"\n[iniciar]\nprograma = \"sh\"\nprazo_pronto_s = 10\nmodelos = [\"a\", \"b\"]\n{extra}"
        ))
        .unwrap()
    }

    const TELA_PERM: &str = "[[ler_estado.tela]]\nestado = \"esperando\"\npendencia = \"permissao\"\nregex = \"Allow command\\\\?\"\n[responder.permissao]\npermitir = \"y\"\nsempre = \"a\"\nnegar = \"<esc>\"\n";

    #[test]
    fn nasce_iniciando_e_fica_pronto_na_primeira_saida() {
        let mut m = MaquinaEstado::nova(&adaptador(""), 0);
        assert_eq!(m.estado().estado, Estado::Iniciando);
        assert!(m.aplicar(Sinal::Saida, 100));
        assert_eq!(m.estado().estado, Estado::Trabalhando);
        assert_eq!(m.estado().fonte, Fonte::Saida);
        m.tique(3_099);
        assert_eq!(m.estado().estado, Estado::Trabalhando);
        assert!(m.tique(3_100));
        assert_eq!(m.estado().estado, Estado::Ocioso);
        assert_eq!(m.estado().desde_ms, 3_100);
    }

    #[test]
    fn prazo_de_pronto_vencido_vira_erro_e_sinal_tira_do_erro() {
        let mut m = MaquinaEstado::nova(&adaptador(""), 0);
        m.tique(9_999);
        assert_eq!(m.estado().estado, Estado::Iniciando);
        m.tique(10_000);
        assert_eq!(
            m.estado().estado,
            Estado::Erro {
                motivo: "Não deu sinal de pronto em 10 s".into()
            }
        );
        assert_eq!(m.estado().reason, Some(Reason::NotReady));
        m.aplicar(Sinal::Saida, 11_000);
        assert_eq!(m.estado().estado, Estado::Trabalhando);
    }

    #[test]
    fn pronto_por_sinal_ignora_saida() {
        let a = adaptador("[ler_estado]\npronto_por = \"sinal\"\n");
        let mut m = MaquinaEstado::nova(&a, 0);
        m.aplicar(Sinal::Saida, 1);
        assert_eq!(m.estado().estado, Estado::Iniciando);
        m.aplicar(Sinal::Evento(SinalEvento::Ocioso), 2);
        assert_eq!(m.estado().estado, Estado::Ocioso);
        assert_eq!(m.estado().fonte, Fonte::Evento);
    }

    #[test]
    fn evento_vence_tela_e_tela_marca_inferido() {
        let mut m = MaquinaEstado::nova(&adaptador(TELA_PERM), 0);
        m.aplicar(Sinal::Saida, 1);
        m.aplicar(Sinal::Tela("$ rm -rf x\nAllow command?".into()), 2);
        let e = m.estado().clone();
        assert!(e.inferido);
        let Estado::EsperandoVoce { pendencia } = &e.estado else {
            panic!("{e:?}")
        };
        assert_eq!(pendencia.tipo, TipoPendencia::Permissao);
        assert!(pendencia.inferida);
        assert_eq!(pendencia.opcoes.len(), 3);
        m.aplicar(Sinal::Evento(SinalEvento::Trabalhando), 3);
        assert_eq!(m.estado().estado, Estado::Trabalhando);
        assert!(!m.estado().inferido);
    }

    #[test]
    fn pendencia_mais_nova_da_tela_fura_sessao_que_nao_ve_pendencia() {
        let mut m = MaquinaEstado::nova(&adaptador(TELA_PERM), 0);
        m.aplicar(
            Sinal::Sessao(LeituraSessao {
                estado: Some(OpiniaoSessao::Trabalhando),
                ..Default::default()
            }),
            1,
        );
        assert_eq!(m.estado().fonte, Fonte::Sessao);
        m.aplicar(Sinal::Tela("Allow command?".into()), 2);
        assert!(matches!(m.estado().estado, Estado::EsperandoVoce { .. }));
        // a screen that no longer matches clears its opinion
        m.aplicar(Sinal::Tela("ok".into()), 3);
        assert_eq!(m.estado().estado, Estado::Trabalhando);
    }

    #[test]
    fn respondido_volta_a_trabalhando() {
        let mut m = MaquinaEstado::nova(&adaptador(""), 0);
        m.aplicar(
            Sinal::Evento(SinalEvento::Pendencia {
                tipo: TipoPendencia::Permissao,
                resumo: "Bash".into(),
            }),
            1,
        );
        assert!(m.estado().estado.precisa_de_voce());
        m.aplicar(Sinal::Respondido, 2);
        assert_eq!(m.estado().estado, Estado::Trabalhando);
    }

    #[test]
    fn saida_do_processo_e_dispensa() {
        let mut m = MaquinaEstado::nova(&adaptador(""), 0);
        m.aplicar(Sinal::ProcessoSaiu { codigo: Some(2) }, 5);
        assert_eq!(
            m.estado().estado,
            Estado::Erro {
                motivo: "O processo saiu com código 2".into()
            }
        );
        assert_eq!(m.estado().reason, Some(Reason::ExitCode));
        assert!(!m.aplicar(Sinal::Saida, 6));
        let mut m = MaquinaEstado::nova(&adaptador(""), 0);
        m.aplicar(Sinal::ProcessoSaiu { codigo: Some(0) }, 5);
        assert!(m.estado().estado.terminal());
        let mut m = MaquinaEstado::nova(&adaptador(""), 0);
        m.aplicar(Sinal::Dispensado, 5);
        assert_eq!(
            m.estado().estado,
            Estado::Encerrado {
                motivo: "Dispensado".into()
            }
        );
        assert_eq!(m.estado().reason, Some(Reason::Dismissed));
    }

    #[test]
    fn sessao_traz_modelo_custo_e_contexto() {
        let mut m = MaquinaEstado::nova(&adaptador(""), 0);
        m.aplicar(
            Sinal::Sessao(LeituraSessao {
                estado: None,
                modelo: Some("opus".into()),
                custo_usd: Some(1.5),
                contexto: Some(Contexto {
                    usados: 10,
                    janela: Some(100),
                }),
                last_answer: Some("done".into()),
                falas: Vec::new(),
            }),
            1,
        );
        // Reading that says nothing new about it keeps it, and so does the end.
        m.aplicar(Sinal::Sessao(LeituraSessao::default()), 2);
        m.aplicar(Sinal::Dispensado, 3);
        assert_eq!(m.estado().ultima_resposta.as_deref(), Some("done"));
        let e = m.estado();
        assert_eq!(e.modelo.as_deref(), Some("opus"));
        assert_eq!(e.custo_usd, Some(1.5));
        assert_eq!(e.contexto.unwrap().usados, 10);
    }

    #[test]
    fn troca_confirmada_pela_tela_e_troca_que_vence_vira_aviso() {
        let a = adaptador(
            "[trocar_modelo]\npedir = { modo = \"comando\", comando = \"/model {modelo}\" }\nconfirmar = { por = \"tela\", regex = \"Set model to (?P<modelo>\\\\w+)\" }\nprazo_s = 5\n",
        );
        let mut m = MaquinaEstado::nova(&a, 0);
        m.aplicar(Sinal::PediuTroca { modelo: "b".into() }, 1_000);
        assert_eq!(m.estado().trocando.as_ref().unwrap().prazo_ms, 6_000);
        m.aplicar(Sinal::Tela("Set model to a".into()), 2_000);
        assert!(m.estado().trocando.is_some());
        m.aplicar(Sinal::Tela("Set model to b".into()), 3_000);
        assert!(m.estado().trocando.is_none());
        assert_eq!(m.estado().modelo.as_deref(), Some("b"));

        m.aplicar(Sinal::PediuTroca { modelo: "a".into() }, 10_000);
        m.tique(15_000);
        assert!(m.estado().trocando.is_none());
        assert_eq!(
            m.estado().avisos[0].mensagem,
            "A troca para a não confirmou em 5 s"
        );
        assert!(m.limpar_avisos());
    }

    #[test]
    fn troca_confirmada_pela_sessao() {
        let a = adaptador(
            "[ler_estado.sessao]\narquivo = \"/x\"\nleitor = \"claude-jsonl\"\n[trocar_modelo]\npedir = { modo = \"comando\", comando = \"/model {modelo}\" }\nconfirmar = { por = \"sessao\" }\n",
        );
        let mut m = MaquinaEstado::nova(&a, 0);
        m.aplicar(
            Sinal::PediuTroca {
                modelo: "sonnet".into(),
            },
            0,
        );
        m.aplicar(
            Sinal::Sessao(LeituraSessao {
                modelo: Some("claude-sonnet-5-5".into()),
                ..Default::default()
            }),
            1,
        );
        assert!(m.estado().trocando.is_none());
    }

    #[test]
    fn pergunta_da_tela_traz_opcoes_e_recomendada() {
        let a = adaptador(
            "[[ler_estado.tela]]\nestado = \"esperando\"\npendencia = \"pergunta\"\nregex = \"Escolha:\"\nopcoes = '''^\\s*(?P<marca>❯)?\\s*(?P<n>\\d)\\.\\s+(?P<rotulo>.+)$'''\n",
        );
        let mut m = MaquinaEstado::nova(&a, 0);
        m.aplicar(
            Sinal::Tela("Escolha:\n  1. Um\n❯ 2. Dois\n  3. Três".into()),
            1,
        );
        let Estado::EsperandoVoce { pendencia } = &m.estado().estado else {
            panic!()
        };
        assert_eq!(pendencia.opcoes.len(), 3);
        assert_eq!(pendencia.opcoes[1].escolha, Escolha::Opcao(2));
        assert_eq!(pendencia.recomendada, Some(1));
    }

    #[test]
    fn a_question_whose_options_change_is_another_request() {
        let a = adaptador(
            "[[ler_estado.tela]]\nestado = \"esperando\"\npendencia = \"pergunta\"\nregex = \"Pick:\"\nopcoes = '''^(?P<n>\\d)\\. (?P<rotulo>.+)$'''\n[responder.pergunta]\nopcao = \"{n}\"\ntexto = false\n",
        );
        let mut m = MaquinaEstado::nova(&a, 0);
        let mut see = |screen: &str, at| {
            m.aplicar(Sinal::Tela(screen.into()), at);
            let Estado::EsperandoVoce { pendencia } = &m.estado().estado else {
                panic!()
            };
            pendencia.clone()
        };
        let half = see("Pick:\n1. One", 1);
        assert!(!half.aceita_texto, "the adapter takes no text");
        let whole = see("Pick:\n1. One\n2. Two", 2);
        assert_eq!(whole.opcoes.len(), 2);
        assert_ne!(half.id, whole.id);
        assert_eq!(see("Pick:\n1. One\n2. Two\n", 3).id, whole.id);
    }
}
