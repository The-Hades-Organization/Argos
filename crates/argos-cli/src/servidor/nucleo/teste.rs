//! Teste de adaptador pelo supervisor: um agente de prova sobe à parte (`teste = true`, fora do canvas) e cada passo
//! do contrato é conferido na passagem do tempo ([`Nucleo::tique`]): iniciou o processo, sinal de pronto, mandou o
//! prompt de prova, leu o estado, leu custo e contexto. O fim traz o custo lido e encerra o agente de prova.

use argos_core::tr;
use argos_core::trf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use argos_core::adaptador::{Adaptador, Disponibilidade, disponibilidade};
use argos_core::estado::{Estado, Sinal};
use argos_core::proposta::PedidoRecrutar;
use argos_core::protocolo::{
    CodigoErro, CorpoServidor, PASSOS_DO_TESTE, PassoTeste, SituacaoPasso,
};

use super::{Compartilhado, Falha, Nucleo, falha, processo};

/// O prompt de prova: curto, que qualquer agente responde e que num shell só imprime uma linha.
pub const PROMPT_DE_PROVA: &str = "echo reply only: ok";
/// Quanto esperar o estado mudar depois do prompt de prova.
const PRAZO_ESTADO: Duration = Duration::from_secs(30);
/// Quanto esperar custo ou contexto aparecerem, quando o adaptador declara.
const PRAZO_CUSTO: Duration = Duration::from_secs(15);

/// Um teste em curso.
pub struct Teste {
    pub id: String,
    pub sessao: String,
    adaptador: Arc<Adaptador>,
    inicio: Instant,
    /// Passo atual (0 a 4) e desde quando.
    passo: usize,
    passo_desde: Instant,
    /// `desde_ms` do estado quando o prompt foi mandado: o estado "mudou" quando ele passa disso.
    estado_no_prompt: Option<i64>,
}

fn passo(
    indice: usize,
    situacao: SituacaoPasso,
    desde: Option<Instant>,
    detalhe: Option<String>,
) -> PassoTeste {
    PassoTeste {
        indice: indice as u8,
        situacao,
        tempo_ms: desde.map(|d| d.elapsed().as_millis() as u64),
        detalhe,
        ultimas: Vec::new(),
    }
}

fn segundos(d: Duration) -> String {
    format!("{} s", argos_core::decimal(d.as_secs_f64(), 1))
}

/// Resultado de olhar o teste uma vez.
enum Andou {
    Nada,
    Passos(Vec<PassoTeste>),
    Fim {
        passos: Vec<PassoTeste>,
        ok: bool,
        mensagem: String,
    },
}

impl Nucleo {
    /// Começa o teste: confere identidade e disponibilidade, recruta o agente de prova (passo 0).
    pub(super) fn testar_adaptador(
        &mut self,
        n: &Compartilhado,
        adaptador: &str,
        dir: Option<String>,
    ) -> Result<CorpoServidor, Falha> {
        if let Some(t) = self.testes.values().find(|t| t.adaptador.id() == adaptador) {
            return Ok(CorpoServidor::TesteIniciado {
                teste: t.id.clone(),
                sessao: t.sessao.clone(),
            });
        }
        let a = self.adaptador(adaptador)?;
        let path = self.env.get("PATH").map(str::to_owned);
        if let Disponibilidade::Indisponivel { motivo } = disponibilidade(&a, path.as_deref()) {
            return Err(falha(CodigoErro::AdaptadorIndisponivel, motivo));
        }
        let dir = match dir.filter(|d| !d.trim().is_empty()) {
            Some(d) => d,
            None => {
                let d = self.caminhos.estado.join("testes").join(adaptador);
                std::fs::create_dir_all(&d).map_err(|e| {
                    falha(
                        CodigoErro::Interno,
                        trf!(
                            "Could not create {}: {e}",
                            "Não deu para criar {}: {e}",
                            d.display()
                        ),
                    )
                })?;
                d.to_string_lossy().into_owned()
            }
        };
        let inicio = Instant::now();
        let pedido = PedidoRecrutar {
            adaptador: adaptador.to_owned(),
            dir,
            nome: Some(trf!("test of {adaptador}", "teste de {adaptador}")),
            ..Default::default()
        };
        let sessao = self.recrutar_com(n, pedido, false, true)?;
        self.seq_teste += 1;
        let id = format!("teste-{}-{}", self.seq_teste, sessao);
        let t = Teste {
            id: id.clone(),
            sessao: sessao.clone(),
            adaptador: a,
            inicio,
            passo: 1,
            passo_desde: Instant::now(),
            estado_no_prompt: None,
        };
        self.testes.insert(id.clone(), t);
        self.mandar_passo(
            &id,
            passo(
                0,
                SituacaoPasso::Feito,
                Some(inicio),
                Some(trf!("session {sessao}", "sessão {sessao}")),
            ),
        );
        self.mandar_passo(&id, passo(1, SituacaoPasso::Rodando, None, None));
        Ok(CorpoServidor::TesteIniciado { teste: id, sessao })
    }

    /// Para o teste: o passo em curso falha com "Parado por você".
    pub(super) fn parar_teste(&mut self, teste: &str) -> Result<CorpoServidor, Falha> {
        let Some(t) = self.testes.get(teste) else {
            return Err(falha(
                CodigoErro::PedidoInvalido,
                trf!(
                    "There is no test `{teste}` in course",
                    "Não há teste `{teste}` em curso"
                ),
            ));
        };
        let mut passos = vec![passo(
            t.passo,
            SituacaoPasso::Falhou,
            Some(t.passo_desde),
            Some(tr("Stopped by you", "Parado por você").into()),
        )];
        passos.extend(
            ((t.passo + 1)..PASSOS_DO_TESTE)
                .map(|i| passo(i, SituacaoPasso::NaoTestado, None, None)),
        );
        self.terminar_teste(teste, passos, false, tr("Stopped", "Parado").into());
        Ok(CorpoServidor::Ok)
    }

    fn mandar_passo(&mut self, teste: &str, p: PassoTeste) {
        self.gerais(CorpoServidor::PassoDoTeste {
            teste: teste.to_owned(),
            passo: p,
        });
    }

    fn ultimas_linhas(&self, sessao: &str) -> Vec<String> {
        let Some(s) = self.sessoes.get(sessao) else {
            return Vec::new();
        };
        let t = super::tela::texto(&s.tela);
        let v: Vec<&str> = t
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.is_empty())
            .collect();
        v[v.len().saturating_sub(8)..]
            .iter()
            .map(|l| (*l).to_owned())
            .collect()
    }

    fn terminar_teste(&mut self, teste: &str, passos: Vec<PassoTeste>, ok: bool, mensagem: String) {
        let Some(t) = self.testes.remove(teste) else {
            return;
        };
        let ultimas = if ok {
            Vec::new()
        } else {
            self.ultimas_linhas(&t.sessao)
        };
        for mut p in passos {
            if p.situacao == SituacaoPasso::Falhou && p.ultimas.is_empty() {
                p.ultimas = ultimas.clone();
            }
            self.mandar_passo(teste, p);
        }
        let custo_usd = self
            .sessoes
            .get(&t.sessao)
            .and_then(|s| s.maquina.estado().custo_usd);
        let agora_ms = self.agora();
        if let Some(s) = self.sessoes.get_mut(&t.sessao) {
            // Encerrado por nós, não "interrompido por um sinal".
            s.maquina.aplicar(Sinal::Dispensado, agora_ms);
            s.escrita = None;
            if let Some(pid) = s.pid {
                processo::encerrar(pid, super::PRAZO_ENCERRAR);
            }
        }
        self.publicar(&t.sessao);
        self.encerrar_sessao(&t.sessao, tr("End of the test", "Fim do teste").into());
        self.gerais(CorpoServidor::FimDoTeste {
            teste: teste.to_owned(),
            adaptador: t.adaptador.id().to_owned(),
            ok,
            duracao_ms: t.inicio.elapsed().as_millis() as u64,
            custo_usd,
            mensagem,
        });
    }

    /// Anda os testes em curso (chamado no tique).
    pub(super) fn andar_testes(&mut self) {
        let ids: Vec<String> = self.testes.keys().cloned().collect();
        for id in ids {
            match self.olhar_teste(&id) {
                Andou::Nada => {}
                Andou::Passos(v) => {
                    for p in v {
                        self.mandar_passo(&id, p);
                    }
                }
                Andou::Fim {
                    passos,
                    ok,
                    mensagem,
                } => self.terminar_teste(&id, passos, ok, mensagem),
            }
        }
    }

    fn olhar_teste(&mut self, id: &str) -> Andou {
        let Some(t) = self.testes.get(id) else {
            return Andou::Nada;
        };
        let (sessao, a, desde) = (t.sessao.clone(), t.adaptador.clone(), t.passo_desde);
        let Some(s) = self.sessoes.get(&sessao) else {
            return self.falhar(
                id,
                tr(
                    "the trial agent disappeared from the supervisor",
                    "o agente de prova sumiu do supervisor",
                )
                .into(),
            );
        };
        let e = s.maquina.estado().clone();
        if let Estado::Erro { motivo } | Estado::Encerrado { motivo } = &e.estado
            && t.passo < 4
        {
            return self.falhar(id, motivo.clone());
        }
        match t.passo {
            1 => {
                if matches!(e.estado, Estado::Iniciando) {
                    let prazo = Duration::from_secs(a.iniciar.prazo_pronto_s.max(1) + 2);
                    if desde.elapsed() > prazo {
                        return self.falhar(
                            id,
                            trf!(
                                "no ready signal in {} s",
                                "sem sinal de pronto em {} s",
                                a.iniciar.prazo_pronto_s
                            ),
                        );
                    }
                    return Andou::Nada;
                }
                let feito = passo(
                    1,
                    SituacaoPasso::Feito,
                    Some(desde),
                    Some(trf!(
                        "ready in {}",
                        "pronto em {}",
                        segundos(desde.elapsed())
                    )),
                );
                if a.mandar_prompt.is_none() {
                    // Sem "Mandar prompt" não há como provocar o estado: os passos seguintes não se testam.
                    return Andou::Fim {
                        passos: vec![
                            feito,
                            passo(
                                2,
                                SituacaoPasso::NaoTestado,
                                None,
                                Some(
                                    tr("not declared by the adapter", "o adaptador não declara")
                                        .into(),
                                ),
                            ),
                            passo(3, SituacaoPasso::NaoTestado, None, None),
                            passo(4, SituacaoPasso::NaoTestado, None, None),
                        ],
                        ok: true,
                        mensagem: tr("Passed (without Send prompt)", "Passou (sem Mandar prompt)")
                            .into(),
                    };
                }
                let agora = Instant::now();
                if let Err((_, m)) = self.mandar_prompt(&sessao, PROMPT_DE_PROVA) {
                    return Andou::Fim {
                        passos: vec![
                            feito,
                            PassoTeste {
                                indice: 2,
                                situacao: SituacaoPasso::Falhou,
                                tempo_ms: Some(0),
                                detalhe: Some(m),
                                ultimas: Vec::new(),
                            },
                            passo(3, SituacaoPasso::NaoTestado, None, None),
                            passo(4, SituacaoPasso::NaoTestado, None, None),
                        ],
                        ok: false,
                        mensagem: tr("Failed", "Falhou").into(),
                    };
                }
                let t = self.testes.get_mut(id).expect("teste");
                t.estado_no_prompt = Some(e.desde_ms);
                t.passo = 3;
                t.passo_desde = Instant::now();
                Andou::Passos(vec![
                    feito,
                    passo(
                        2,
                        SituacaoPasso::Feito,
                        Some(agora),
                        Some(format!("\"{PROMPT_DE_PROVA}\"")),
                    ),
                    passo(3, SituacaoPasso::Rodando, None, None),
                ])
            }
            3 => {
                let mudou = t.estado_no_prompt.is_some_and(|d| e.desde_ms > d);
                if !mudou {
                    if desde.elapsed() > PRAZO_ESTADO {
                        return self.falhar(
                            id,
                            trf!(
                                "the state did not change in {} s after the prompt",
                                "o estado não mudou em {} s depois do prompt",
                                PRAZO_ESTADO.as_secs()
                            ),
                        );
                    }
                    return Andou::Nada;
                }
                let palavra = match &e.estado {
                    Estado::Trabalhando => tr("working", "trabalhando"),
                    Estado::Ocioso => tr("idle", "ocioso"),
                    Estado::EsperandoVoce { .. } => tr("waiting for you", "esperando você"),
                    _ => tr("other", "outro"),
                };
                let detalhe = if e.inferido {
                    trf!("{palavra} (inferred)", "{palavra} (inferido)")
                } else {
                    palavra.to_owned()
                };
                let feito = passo(3, SituacaoPasso::Feito, Some(desde), Some(detalhe));
                if a.custo_contexto.is_none() {
                    return Andou::Fim {
                        passos: vec![
                            feito,
                            passo(
                                4,
                                SituacaoPasso::NaoTestado,
                                None,
                                Some(
                                    tr("not declared by the adapter", "o adaptador não declara")
                                        .into(),
                                ),
                            ),
                        ],
                        ok: true,
                        mensagem: tr("Passed", "Passou").into(),
                    };
                }
                let t = self.testes.get_mut(id).expect("teste");
                t.passo = 4;
                t.passo_desde = Instant::now();
                Andou::Passos(vec![feito, passo(4, SituacaoPasso::Rodando, None, None)])
            }
            _ => {
                if e.custo_usd.is_some() || e.contexto.is_some() {
                    let d = match (e.custo_usd, e.contexto.as_ref()) {
                        (Some(c), _) => format!("US$ {}", argos_core::decimal(c, 3)),
                        (None, Some(_)) => tr("context read", "contexto lido").into(),
                        _ => String::new(),
                    };
                    return Andou::Fim {
                        passos: vec![passo(4, SituacaoPasso::Feito, Some(desde), Some(d))],
                        ok: true,
                        mensagem: tr("Passed", "Passou").into(),
                    };
                }
                if desde.elapsed() > PRAZO_CUSTO {
                    return Andou::Fim {
                        passos: vec![passo(
                            4,
                            SituacaoPasso::Falhou,
                            Some(desde),
                            Some(trf!(
                                "declares cost and context, but nothing was read in {} s",
                                "declara custo e contexto, mas nada foi lido em {} s",
                                PRAZO_CUSTO.as_secs()
                            )),
                        )],
                        ok: false,
                        mensagem: tr("Failed", "Falhou").into(),
                    };
                }
                Andou::Nada
            }
        }
    }

    fn falhar(&self, id: &str, motivo: String) -> Andou {
        let Some(t) = self.testes.get(id) else {
            return Andou::Nada;
        };
        let mut passos = vec![passo(
            t.passo,
            SituacaoPasso::Falhou,
            Some(t.passo_desde),
            Some(motivo),
        )];
        passos.extend(
            ((t.passo + 1)..PASSOS_DO_TESTE)
                .map(|i| passo(i, SituacaoPasso::NaoTestado, None, None)),
        );
        Andou::Fim {
            passos,
            ok: false,
            mensagem: tr("Failed", "Falhou").into(),
        }
    }
}
