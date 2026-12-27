//! Synchronous connection to the supervisor: a request, its answer; the events that come in between are kept.

use argos_core::tr;
use argos_core::trf;
use std::collections::VecDeque;
use std::fmt;
use std::io::{self, Read};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use argos_core::caminhos::Caminhos;
use argos_core::protocolo::{
    self, CodigoErro, CorpoPedido, CorpoServidor, LINHA_MAXIMA, MensagemServidor, Pedido,
    TipoCliente,
};

use crate::vida::{Vida, vida};

/// Why the request did not work.
#[derive(Debug)]
pub enum ErroCliente {
    /// There is no live supervisor.
    SemSupervisor,
    /// There is a live supervisor, but it did not take the connection or did not answer in time.
    NaoResponde(String),
    /// The supervisor went down in the middle of the conversation.
    Caiu,
    /// The supervisor answered with an error.
    Servidor {
        codigo: CodigoErro,
        mensagem: String,
    },
    /// Message outside the protocol.
    Protocolo(String),
}

impl fmt::Display for ErroCliente {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroCliente::SemSupervisor => f.write_str(tr(
                "the supervisor is not running",
                "o supervisor não está rodando",
            )),
            ErroCliente::NaoResponde(m) => write!(
                f,
                "{}",
                trf!(
                    "the supervisor does not respond: {m}",
                    "o supervisor não responde: {m}"
                )
            ),
            ErroCliente::Caiu => f.write_str(tr(
                "the connection with the supervisor dropped",
                "a conexão com o supervisor caiu",
            )),
            ErroCliente::Servidor { mensagem, .. } => f.write_str(mensagem),
            ErroCliente::Protocolo(m) => write!(
                f,
                "{}",
                trf!(
                    "unexpected answer from the supervisor: {m}",
                    "resposta inesperada do supervisor: {m}"
                )
            ),
        }
    }
}

impl std::error::Error for ErroCliente {}

fn de_io(e: io::Error) -> ErroCliente {
    match e.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => {
            ErroCliente::NaoResponde(tr("no answer in time", "passou do prazo sem resposta").into())
        }
        io::ErrorKind::BrokenPipe
        | io::ErrorKind::ConnectionReset
        | io::ErrorKind::ConnectionAborted
        | io::ErrorKind::UnexpectedEof => ErroCliente::Caiu,
        _ => ErroCliente::NaoResponde(e.to_string()),
    }
}

/// Line reader that keeps the rest between readings: a deadline in the middle of a line loses nothing.
pub(crate) struct Linhas {
    s: UnixStream,
    resto: Vec<u8>,
}

impl Linhas {
    pub(crate) fn sem_prazo(&self) -> io::Result<()> {
        self.s.set_read_timeout(None)
    }

    /// The next message. A line that does not decode (known type with a changed field) is skipped.
    pub(crate) fn proxima(&mut self) -> Result<MensagemServidor, ErroCliente> {
        loop {
            while let Some(i) = self.resto.iter().position(|b| *b == b'\n') {
                let linha: Vec<u8> = self.resto.drain(..=i).collect();
                if let Ok(m) = protocolo::decodificar(&String::from_utf8_lossy(&linha)) {
                    return Ok(m);
                }
            }
            if self.resto.len() > LINHA_MAXIMA {
                return Err(ErroCliente::Protocolo(
                    tr("message too large", "mensagem grande demais").into(),
                ));
            }
            let mut buf = [0u8; 64 * 1024];
            let n = self.s.read(&mut buf).map_err(de_io)?;
            if n == 0 {
                return Err(ErroCliente::Caiu);
            }
            self.resto.extend_from_slice(&buf[..n]);
        }
    }
}

/// Synchronous connection.
pub struct Conexao {
    leitor: Linhas,
    escritor: UnixStream,
    proximo_id: u64,
    /// Pid of the supervisor.
    pub pid: u32,
    /// Protocol version of the supervisor.
    pub versao: u32,
    /// The supervisor places this process inside an agent. `None`: it does not say.
    pub inside: Option<bool>,
    eventos: VecDeque<CorpoServidor>,
}

impl Conexao {
    /// Connects and introduces itself. `prazo` holds for each read and write.
    pub fn conectar(
        c: &Caminhos,
        cliente: TipoCliente,
        nome: Option<&str>,
        prazo: Duration,
    ) -> Result<Conexao, ErroCliente> {
        let s = UnixStream::connect(c.socket()).map_err(|e| match vida(c) {
            Vida::Morto => ErroCliente::SemSupervisor,
            Vida::Vivo { pid } => ErroCliente::NaoResponde(trf!(
                "the process {} is alive, but the socket refused ({e})",
                "o processo {} está vivo, mas o socket recusou ({e})",
                pid.map_or_else(|| "?".to_owned(), |p| p.to_string())
            )),
        })?;
        s.set_read_timeout(Some(prazo)).map_err(de_io)?;
        s.set_write_timeout(Some(prazo)).map_err(de_io)?;
        let escritor = s.try_clone().map_err(de_io)?;
        let mut conn = Conexao {
            leitor: Linhas {
                s,
                resto: Vec::new(),
            },
            escritor,
            proximo_id: 1,
            pid: 0,
            versao: 0,
            inside: None,
            eventos: VecDeque::new(),
        };
        match conn.pedir(CorpoPedido::Ola {
            cliente,
            nome: nome.map(str::to_owned),
        })? {
            CorpoServidor::Ola {
                versao,
                pid,
                inside,
            } => {
                conn.versao = versao;
                conn.inside = inside;
                conn.pid = pid;
                Ok(conn)
            }
            outro => Err(ErroCliente::Protocolo(format!("{outro:?}"))),
        }
    }

    /// Changes the deadline of the reads (`None`: waits without one).
    pub fn definir_prazo(&self, prazo: Option<Duration>) -> Result<(), ErroCliente> {
        self.leitor.s.set_read_timeout(prazo).map_err(de_io)
    }

    /// Sends a request without waiting for the answer; returns the id.
    pub fn enviar(&mut self, corpo: CorpoPedido) -> Result<u64, ErroCliente> {
        let id = self.proximo_id;
        self.proximo_id += 1;
        protocolo::escrever(&mut self.escritor, &Pedido::novo(id, corpo)).map_err(de_io)?;
        Ok(id)
    }

    fn ler(&mut self) -> Result<MensagemServidor, ErroCliente> {
        self.leitor.proxima()
    }

    /// Manda o pedido e espera a resposta. Resposta `erro` vira [`ErroCliente::Servidor`].
    pub fn pedir(&mut self, corpo: CorpoPedido) -> Result<CorpoServidor, ErroCliente> {
        let id = self.enviar(corpo)?;
        loop {
            let m = self.ler()?;
            match m.id {
                Some(i) if i == id => {
                    return match m.corpo {
                        CorpoServidor::Erro { codigo, mensagem } => {
                            Err(ErroCliente::Servidor { codigo, mensagem })
                        }
                        c => Ok(c),
                    };
                }
                Some(_) => {}
                None => self.eventos.push_back(m.corpo),
            }
        }
    }

    /// The next pushed event (the kept ones first). `Ok(None)` when the read deadline passes with nothing.
    pub fn proximo_evento(&mut self) -> Result<Option<CorpoServidor>, ErroCliente> {
        if let Some(e) = self.eventos.pop_front() {
            return Ok(Some(e));
        }
        loop {
            match self.ler() {
                Ok(m) if m.id.is_none() => return Ok(Some(m.corpo)),
                Ok(_) => {}
                Err(ErroCliente::NaoResponde(_)) => return Ok(None),
                Err(e) => return Err(e),
            }
        }
    }

    /// Splits the connection for a reader in another thread.
    pub(crate) fn partes(self) -> (Linhas, UnixStream) {
        (self.leitor, self.escritor)
    }
}
