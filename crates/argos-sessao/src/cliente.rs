//! Cliente em segundo plano para o app: uma thread dona da conexão, outra lendo o socket, e canais.
//!
//! Regras (as do `uso.md`, "Quando algo falha"):
//! - Supervisor que **não responde** (o processo vive, mas o socket recusa ou um `ping` passa do prazo): evento
//!   [`EventoCliente::NaoResponde`] uma vez por queda, nova tentativa a cada `intervalo` (5 s). Os agentes estão vivos.
//! - Supervisor que **morreu** (lock do pidfile solto): [`EventoCliente::SupervisorMorreu`] e, com `subir`, sobe
//!   outro ([`EventoCliente::Subindo`]). Os agentes do anterior morreram com ele.
//! - Ao (re)conectar: [`EventoCliente::Conectado`], com `novo = true` quando o pid mudou. O cliente reenvia sozinho as
//!   assinaturas e os tamanhos pedidos antes; o app relista as sessões e as propostas.
//! - Pedido feito sem conexão volta na hora como resposta `erro` (código `interno`).

use argos_core::tr;
use argos_core::trf;
use std::collections::{BTreeMap, HashSet};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use argos_core::caminhos::Caminhos;
use argos_core::protocolo::{
    self, CodigoErro, CorpoPedido, CorpoServidor, MensagemServidor, Pedido, TipoCliente,
};

use crate::conexao::{Conexao, ErroCliente, Linhas};
use crate::vida::{Vida, programa_argos, subir, vida};

/// Opções do cliente.
#[derive(Clone)]
pub struct OpcoesCliente {
    pub caminhos: Caminhos,
    /// Nome mostrado ao supervisor (`argos-app`).
    pub nome: String,
    pub tipo: TipoCliente,
    /// Programa que sobe o supervisor quando não há um vivo; `None` não sobe.
    pub subir: Option<PathBuf>,
    /// Intervalo entre tentativas de reconexão (5 s).
    pub intervalo: Duration,
    /// Silêncio até mandar `ping`, e quanto esperar pela resposta dele (5 s).
    pub prazo: Duration,
    /// Chamado depois de cada evento entregue (o app acorda a thread de interface).
    pub acordar: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl OpcoesCliente {
    /// Padrões do app: sobe o supervisor com [`programa_argos`], reconecta a cada 5 s.
    pub fn novas(caminhos: Caminhos, nome: impl Into<String>) -> OpcoesCliente {
        OpcoesCliente {
            caminhos,
            nome: nome.into(),
            tipo: TipoCliente::App,
            subir: Some(programa_argos()),
            intervalo: Duration::from_secs(5),
            prazo: Duration::from_secs(5),
            acordar: None,
        }
    }
}

/// O que o cliente entrega ao app.
#[derive(Clone, Debug, PartialEq)]
pub enum EventoCliente {
    /// Conectado (ou reconectado). `novo`: é outro supervisor (o anterior morreu).
    Conectado { pid: u32, versao: u32, novo: bool },
    /// O supervisor vive mas não responde; os agentes seguem vivos. Nova tentativa a cada `intervalo`.
    NaoResponde { pid: Option<u32>, motivo: String },
    /// Não há supervisor vivo (morreu ou nunca subiu). `pid_anterior`: o que estava conectado, se havia.
    SupervisorMorreu { pid_anterior: Option<u32> },
    /// Subindo um supervisor novo.
    Subindo,
    /// O supervisor novo não subiu; tenta de novo no próximo intervalo.
    FalhaAoSubir { mensagem: String },
    /// Resposta a [`Cliente::pedir`].
    Resposta { id: u64, corpo: CorpoServidor },
    /// Evento empurrado pelo supervisor.
    Evento(CorpoServidor),
}

enum Interno {
    Pedir(u64, Box<CorpoPedido>),
    TentarJa,
    Mensagem(u64, Box<MensagemServidor>),
    Caiu(u64),
    Encerrar,
}

/// Alça do cliente; barata de clonar.
#[derive(Clone)]
pub struct Cliente {
    tx: Sender<Interno>,
    proximo: Arc<AtomicU64>,
    conectado: Arc<AtomicBool>,
}

impl Cliente {
    /// Começa em segundo plano; os eventos chegam pelo receptor.
    pub fn iniciar(o: OpcoesCliente) -> (Cliente, Receiver<EventoCliente>) {
        let (tx, rx) = mpsc::channel();
        let (etx, erx) = mpsc::channel();
        let c = Cliente {
            tx: tx.clone(),
            proximo: Arc::new(AtomicU64::new(1)),
            conectado: Arc::new(AtomicBool::new(false)),
        };
        let mut dono = Dono {
            o,
            rx,
            tx,
            eventos: etx,
            proximo: c.proximo.clone(),
            conectado: c.conectado.clone(),
            ligacao: None,
            geracao: 0,
            ultimo_pid: None,
            avisou: Aviso::Nada,
            internos: HashSet::new(),
            assinaturas: BTreeMap::new(),
            tamanhos: BTreeMap::new(),
            proxima_tentativa: Instant::now(),
            ultimo_recebido: Instant::now(),
            ping_desde: None,
        };
        thread::Builder::new()
            .name("argos-cliente".into())
            .spawn(move || dono.rodar())
            .expect("client thread");
        (c, erx)
    }

    /// Manda um pedido; a resposta chega como [`EventoCliente::Resposta`] com o id devolvido.
    pub fn pedir(&self, corpo: CorpoPedido) -> u64 {
        let id = self.proximo.fetch_add(1, Ordering::Relaxed);
        let _ = self.tx.send(Interno::Pedir(id, Box::new(corpo)));
        id
    }

    /// Há conexão agora?
    pub fn conectado(&self) -> bool {
        self.conectado.load(Ordering::Relaxed)
    }

    /// Sem conexão: tenta de novo já, sem esperar o intervalo ("Tentar de novo" da faixa).
    pub fn tentar_agora(&self) {
        let _ = self.tx.send(Interno::TentarJa);
    }

    /// Fecha a conexão e para a thread (o supervisor segue vivo).
    pub fn encerrar(&self) {
        let _ = self.tx.send(Interno::Encerrar);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Aviso {
    Nada,
    NaoResponde,
    Morreu,
}

struct Ligacao {
    escritor: UnixStream,
}

struct Dono {
    o: OpcoesCliente,
    rx: Receiver<Interno>,
    tx: Sender<Interno>,
    eventos: Sender<EventoCliente>,
    proximo: Arc<AtomicU64>,
    conectado: Arc<AtomicBool>,
    ligacao: Option<Ligacao>,
    geracao: u64,
    ultimo_pid: Option<u32>,
    avisou: Aviso,
    internos: HashSet<u64>,
    assinaturas: BTreeMap<String, (bool, bool)>,
    tamanhos: BTreeMap<String, (u16, u16)>,
    proxima_tentativa: Instant,
    ultimo_recebido: Instant,
    ping_desde: Option<Instant>,
}

impl Dono {
    fn emitir(&self, e: EventoCliente) {
        let _ = self.eventos.send(e);
        if let Some(a) = &self.o.acordar {
            a();
        }
    }

    fn rodar(&mut self) {
        loop {
            if self.ligacao.is_none() && Instant::now() >= self.proxima_tentativa {
                self.tentar();
            }
            match self.rx.recv_timeout(Duration::from_millis(200)) {
                Ok(Interno::Pedir(id, corpo)) => self.pedir(id, *corpo),
                Ok(Interno::TentarJa) => self.proxima_tentativa = Instant::now(),
                Ok(Interno::Mensagem(g, m)) if g == self.geracao => self.receber(*m),
                Ok(Interno::Caiu(g)) if g == self.geracao && self.ligacao.is_some() => {
                    self.cair(tr("the connection dropped", "a conexão caiu").into())
                }
                Ok(Interno::Mensagem(..) | Interno::Caiu(_)) => {}
                Ok(Interno::Encerrar) | Err(RecvTimeoutError::Disconnected) => {
                    if let Some(l) = &mut self.ligacao {
                        let _ = protocolo::escrever(
                            &mut l.escritor,
                            &Pedido::novo(0, CorpoPedido::Tchau),
                        );
                        let _ = l.escritor.shutdown(std::net::Shutdown::Both);
                    }
                    self.conectado.store(false, Ordering::Relaxed);
                    return;
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.vigiar();
        }
    }

    fn vigiar(&mut self) {
        if self.ligacao.is_none() {
            return;
        }
        match self.ping_desde {
            Some(t) if t.elapsed() >= self.o.prazo => {
                self.cair(trf!(
                    "no answer in {} s",
                    "não respondeu em {} s",
                    self.o.prazo.as_secs_f32().round()
                ));
            }
            None if self.ultimo_recebido.elapsed() >= self.o.prazo => {
                let id = self.proximo.fetch_add(1, Ordering::Relaxed);
                self.internos.insert(id);
                self.ping_desde = Some(Instant::now());
                self.escrever(id, CorpoPedido::Ping);
            }
            _ => {}
        }
    }

    fn escrever(&mut self, id: u64, corpo: CorpoPedido) -> bool {
        let Some(l) = &mut self.ligacao else {
            return false;
        };
        if protocolo::escrever(&mut l.escritor, &Pedido::novo(id, corpo)).is_ok() {
            return true;
        }
        self.cair(
            tr(
                "could not write to the socket",
                "não deu para escrever no socket",
            )
            .into(),
        );
        false
    }

    fn pedir(&mut self, id: u64, corpo: CorpoPedido) {
        match &corpo {
            CorpoPedido::Assinar {
                sessao,
                saida,
                estado,
            } => {
                self.assinaturas.insert(sessao.clone(), (*saida, *estado));
            }
            CorpoPedido::Desassinar { sessao } => {
                self.assinaturas.remove(sessao);
            }
            CorpoPedido::Redimensionar {
                sessao,
                colunas,
                linhas,
            } => {
                self.tamanhos.insert(sessao.clone(), (*colunas, *linhas));
            }
            _ => {}
        }
        if !self.escrever(id, corpo) {
            self.emitir(EventoCliente::Resposta {
                id,
                corpo: CorpoServidor::Erro {
                    codigo: CodigoErro::Interno,
                    mensagem: tr(
                        "No connection with the supervisor; trying again",
                        "Sem conexão com o supervisor; tentando de novo",
                    )
                    .into(),
                },
            });
        }
    }

    fn receber(&mut self, m: MensagemServidor) {
        self.ultimo_recebido = Instant::now();
        self.ping_desde = None;
        match m.id {
            Some(id) if self.internos.remove(&id) => {}
            Some(id) => self.emitir(EventoCliente::Resposta { id, corpo: m.corpo }),
            None => self.emitir(EventoCliente::Evento(m.corpo)),
        }
    }

    fn cair(&mut self, motivo: String) {
        if let Some(l) = self.ligacao.take() {
            let _ = l.escritor.shutdown(std::net::Shutdown::Both);
        }
        self.conectado.store(false, Ordering::Relaxed);
        self.geracao += 1;
        self.internos.clear();
        self.ping_desde = None;
        self.proxima_tentativa = Instant::now() + self.o.intervalo;
        match vida(&self.o.caminhos) {
            Vida::Vivo { pid } => self.avisar_nao_responde(pid, motivo),
            Vida::Morto => {
                // tenta já: é aqui que o app sobe outro supervisor
                self.proxima_tentativa = Instant::now();
            }
        }
    }

    fn avisar_nao_responde(&mut self, pid: Option<u32>, motivo: String) {
        if self.avisou != Aviso::NaoResponde {
            self.avisou = Aviso::NaoResponde;
            self.emitir(EventoCliente::NaoResponde { pid, motivo });
        }
    }

    fn tentar(&mut self) {
        self.proxima_tentativa = Instant::now() + self.o.intervalo;
        if vida(&self.o.caminhos) == Vida::Morto {
            if self.avisou != Aviso::Morreu {
                self.avisou = Aviso::Morreu;
                self.emitir(EventoCliente::SupervisorMorreu {
                    pid_anterior: self.ultimo_pid,
                });
            }
            let Some(prog) = self.o.subir.clone() else {
                return;
            };
            self.emitir(EventoCliente::Subindo);
            if let Err(mensagem) = subir(&self.o.caminhos, &prog) {
                self.emitir(EventoCliente::FalhaAoSubir { mensagem });
                return;
            }
        }
        match Conexao::conectar(
            &self.o.caminhos,
            self.o.tipo,
            Some(&self.o.nome),
            self.o.prazo,
        ) {
            Ok(c) => self.ligar(c),
            Err(ErroCliente::SemSupervisor) => {
                // morreu entre a conferência e o connect: a próxima volta sobe outro
                self.proxima_tentativa = Instant::now();
            }
            Err(e) => {
                let pid = match vida(&self.o.caminhos) {
                    Vida::Vivo { pid } => pid,
                    Vida::Morto => None,
                };
                self.avisar_nao_responde(pid, e.to_string());
            }
        }
    }

    fn ligar(&mut self, c: Conexao) {
        let (pid, versao) = (c.pid, c.versao);
        let (leitor, escritor) = c.partes();
        if leitor.sem_prazo().is_err() {
            return;
        }
        self.geracao += 1;
        let g = self.geracao;
        let tx = self.tx.clone();
        let lido = thread::Builder::new()
            .name("argos-cliente-leitor".into())
            .spawn(move || ler(leitor, g, tx));
        if lido.is_err() {
            return;
        }
        let novo = self.ultimo_pid.is_some_and(|p| p != pid);
        self.ultimo_pid = Some(pid);
        self.ligacao = Some(Ligacao { escritor });
        self.conectado.store(true, Ordering::Relaxed);
        self.avisou = Aviso::Nada;
        self.ultimo_recebido = Instant::now();
        self.ping_desde = None;
        self.emitir(EventoCliente::Conectado { pid, versao, novo });
        let refazer: Vec<CorpoPedido> =
            self.assinaturas
                .iter()
                .map(|(s, (saida, estado))| CorpoPedido::Assinar {
                    sessao: s.clone(),
                    saida: *saida,
                    estado: *estado,
                })
                .chain(self.tamanhos.iter().map(|(s, (colunas, linhas))| {
                    CorpoPedido::Redimensionar {
                        sessao: s.clone(),
                        colunas: *colunas,
                        linhas: *linhas,
                    }
                }))
                .collect();
        for corpo in refazer {
            let id = self.proximo.fetch_add(1, Ordering::Relaxed);
            self.internos.insert(id);
            if !self.escrever(id, corpo) {
                return;
            }
        }
    }
}

fn ler(mut leitor: Linhas, geracao: u64, tx: Sender<Interno>) {
    loop {
        match leitor.proxima() {
            Ok(m) => {
                if tx.send(Interno::Mensagem(geracao, Box::new(m))).is_err() {
                    return;
                }
            }
            Err(_) => {
                let _ = tx.send(Interno::Caiu(geracao));
                return;
            }
        }
    }
}
