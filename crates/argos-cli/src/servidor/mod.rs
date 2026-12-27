//! Session supervisor (`argos serve`): owns the PTYs of the agents, and talks to the app and the CLI over a Unix
//! socket.
//!
//! - One per user: the pidfile (`<state>/argos-serve.pid`) stays under `flock` while the supervisor lives.
//! - Socket in `<state>/argos.sock`, only for the owner (0600, and the `uid` of who connects is checked).
//! - Protocol: `argos_core::protocolo` (JSON by line, with a version; an unknown request gets an error).
//! - Without `--foreground`, starts a copy detached from the terminal (`setsid`), with the log in
//!   `<state>/argos-serve.log`, and returns when the socket answers.
//! - `SIGTERM`/`SIGINT`: clean stop (agents ended with the reason, `SIGHUP` to the processes). `SIGHUP` is ignored.

mod hades;
mod nucleo;
mod origin;
mod processo;
pub mod tela;

use argos_core::trf;
use std::io::{BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use argos_core::Env;
use argos_core::caminhos::Caminhos;
use argos_core::protocolo::{
    self, CodigoErro, CorpoServidor, ErroProtocolo, MensagemServidor, Pedido,
};

use nucleo::{Compartilhado, FILA_CLIENTE, Nucleo, Reply, travar};

pub use nucleo::agora;
pub use processo::raiz_projeto;

/// Name of the log of the detached supervisor.
pub const LOG: &str = "argos-serve.log";

/// Como rodar o supervisor.
pub struct OpcoesServe {
    pub primeiro_plano: bool,
    /// Internal use: the detached copy calls `setsid` when it starts.
    pub desacoplar: bool,
}

/// Roda o supervisor. Erro em pt-BR.
pub fn serve(o: OpcoesServe) -> Result<(), String> {
    let env = Env::from_process();
    let caminhos = Caminhos::do_ambiente(&env);
    argos_core::lang::load_shared(&env, &caminhos.preferencias());
    caminhos.garantir().map_err(|e| {
        trf!(
            "could not create {}: {e}",
            "não deu para criar {}: {e}",
            caminhos.estado.display()
        )
    })?;
    if !o.primeiro_plano {
        return desacoplar(&caminhos);
    }
    if o.desacoplar {
        let _ = rustix::process::setsid();
    }
    // Before anything is started: whoever connects is placed by what is above it.
    origin::adopt_orphans().map_err(|e| {
        trf!(
            "could not keep the processes of the agents together: {e}",
            "não deu para manter juntos os processos dos agentes: {e}"
        )
    })?;
    let guarda = tomar_pidfile(&caminhos)?;
    let ouvinte = abrir_socket(&caminhos.socket())?;
    let parar = Arc::new(AtomicBool::new(false));
    for s in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        signal_hook::flag::register(s, parar.clone()).map_err(|e| {
            trf!(
                "could not handle signals: {e}",
                "não deu para tratar sinais: {e}"
            )
        })?;
    }
    let ignorar = Arc::new(AtomicBool::new(false));
    let _ = signal_hook::flag::register(signal_hook::consts::SIGHUP, ignorar);
    eprintln!(
        "argos serve: up (pid {}), socket {}",
        std::process::id(),
        caminhos.socket().display()
    );
    let n: Compartilhado = Arc::new(Mutex::new(Nucleo::novo(env, caminhos.clone())));
    let n_aceitar = n.clone();
    let state_dir: Arc<Path> = caminhos.estado.clone().into();
    std::thread::Builder::new()
        .name("argos-aceitar".into())
        .spawn(move || aceitar(ouvinte, n_aceitar, state_dir))
        .map_err(|e| {
            trf!(
                "could not start the socket thread: {e}",
                "não deu para abrir a thread do socket: {e}"
            )
        })?;
    let _ = std::thread::Builder::new()
        .name("argos-orphans".into())
        .spawn(|| {
            let mut seen = Default::default();
            loop {
                std::thread::sleep(origin::REAP_EVERY);
                origin::reap(&mut seen);
            }
        });
    while !parar.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(100));
        travar(&n).tique(&n);
    }
    eprintln!("argos serve: stopping");
    travar(&n).encerrar_tudo();
    // Still answering the socket: whoever is left is inside until the end.
    origin::end_descendants(Duration::from_secs(3));
    // gives the queues of the clients time to take the "ended"
    std::thread::sleep(Duration::from_millis(200));
    let _ = std::fs::remove_file(caminhos.socket());
    // Still holding the pidfile: the next supervisor only reads the file after this.
    nucleo::waits::drop_cancelled(&caminhos);
    drop(guarda);
    Ok(())
}

fn tomar_pidfile(c: &Caminhos) -> Result<hades_core::lock::FlockGuard, String> {
    let p = c.pidfile();
    // a client may be checking the lock at this moment: tries for half a second
    for _ in 0..10 {
        match hades_core::lock::try_lock(&p) {
            Ok(Some(g)) => {
                std::fs::write(&p, format!("{}\n", std::process::id())).map_err(|e| {
                    trf!(
                        "could not write {}: {e}",
                        "não deu para gravar {}: {e}",
                        p.display()
                    )
                })?;
                return Ok(g);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                return Err(trf!(
                    "could not open {}: {e}",
                    "não deu para abrir {}: {e}",
                    p.display()
                ));
            }
        }
    }
    Err(trf!(
        "there is already a supervisor running (pid {})",
        "já há um supervisor no ar (pid {})",
        argos_sessao::ler_pid(c).map_or_else(|| "?".into(), |p| p.to_string())
    ))
}

fn abrir_socket(caminho: &Path) -> Result<UnixListener, String> {
    // we have the lock of the pidfile: a socket left there is of a dead supervisor
    let _ = std::fs::remove_file(caminho);
    let antes = rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o177));
    let r = UnixListener::bind(caminho);
    rustix::process::umask(antes);
    let l = r.map_err(|e| {
        trf!(
            "could not open the socket {}: {e}",
            "não deu para abrir o socket {}: {e}",
            caminho.display()
        )
    })?;
    let _ = std::fs::set_permissions(caminho, std::fs::Permissions::from_mode(0o600));
    Ok(l)
}

/// Starts the detached copy and waits until the socket answers.
fn desacoplar(c: &Caminhos) -> Result<(), String> {
    if let argos_sessao::Vida::Vivo { pid } = argos_sessao::vida(c) {
        eprintln!(
            "{}",
            trf!(
                "The supervisor is already running (pid {}).",
                "O supervisor já está no ar (pid {}).",
                pid.map_or_else(|| "?".into(), |p| p.to_string())
            )
        );
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| {
        trf!(
            "could not find the binary itself: {e}",
            "não achei o próprio binário: {e}"
        )
    })?;
    let log_caminho = c.estado.join(LOG);
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_caminho)
        .map_err(|e| {
            trf!(
                "could not open {}: {e}",
                "não deu para abrir {}: {e}",
                log_caminho.display()
            )
        })?;
    let log2 = log.try_clone().map_err(|e| {
        trf!(
            "could not open {}: {e}",
            "não deu para abrir {}: {e}",
            log_caminho.display()
        )
    })?;
    let mut filho = Command::new(exe)
        .args(["serve", "--foreground", "--detach"])
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(log2)
        .spawn()
        .map_err(|e| {
            trf!(
                "the supervisor did not start: {e}",
                "o supervisor não subiu: {e}"
            )
        })?;
    let fim = Instant::now() + Duration::from_secs(10);
    while Instant::now() < fim {
        if let Ok(Some(st)) = filho.try_wait() {
            return Err(trf!(
                "the supervisor exited ({st}) while starting:\n{}",
                "o supervisor saiu ({st}) ao subir:\n{}",
                fim_do_log(&log_caminho)
            ));
        }
        if UnixStream::connect(c.socket()).is_ok() {
            eprintln!(
                "{}",
                trf!(
                    "Supervisor running (pid {}).",
                    "Supervisor no ar (pid {}).",
                    filho.id()
                )
            );
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(trf!(
        "the supervisor did not answer in 10 s; see {}",
        "o supervisor não atendeu em 10 s; veja {}",
        log_caminho.display()
    ))
}

fn fim_do_log(p: &Path) -> String {
    let t = std::fs::read_to_string(p).unwrap_or_default();
    let linhas: Vec<&str> = t.lines().collect();
    linhas[linhas.len().saturating_sub(10)..].join("\n")
}

fn aceitar(ouvinte: UnixListener, n: Compartilhado, state_dir: Arc<Path>) {
    let meu_uid = rustix::process::getuid();
    for conexao in ouvinte.incoming() {
        let Ok(s) = conexao else { continue };
        let Ok(cred) = rustix::net::sockopt::socket_peercred(&s) else {
            continue;
        };
        if cred.uid != meu_uid {
            continue;
        }
        let pid = u32::try_from(cred.pid.as_raw_nonzero().get()).ok();
        let (n, state_dir) = (n.clone(), state_dir.clone());
        let _ = std::thread::Builder::new()
            .name("argos-cliente".into())
            .spawn(move || atender(s, pid, n, &state_dir));
    }
}

fn atender(s: UnixStream, pid: Option<u32>, n: Compartilhado, state_dir: &Path) {
    // Once, and before anything that may wait: it holds for the whole connection, whoever is using it later.
    let origin = origin::of(pid, std::process::id(), state_dir);
    let (tx, rx) = std::sync::mpsc::sync_channel::<Arc<str>>(FILA_CLIENTE);
    let Ok(mut escritor) = s.try_clone() else {
        return;
    };
    let _ = escritor.set_write_timeout(Some(Duration::from_secs(30)));
    let _ = std::thread::Builder::new()
        .name("argos-cliente-escrita".into())
        .spawn(move || {
            for linha in rx {
                if escritor.write_all(linha.as_bytes()).is_err() {
                    break;
                }
            }
            let _ = escritor.shutdown(std::net::Shutdown::Both);
        });
    let id = travar(&n).novo_cliente(tx.clone(), origin);
    let mut leitor = BufReader::new(s);
    loop {
        let r = match protocolo::ler::<_, Pedido>(&mut leitor) {
            Ok(Some(p)) => Nucleo::tratar(&n, id, p),
            Ok(None) | Err(ErroProtocolo::Io(_) | ErroProtocolo::LinhaGrande) => break,
            Err(ErroProtocolo::Json(e)) => {
                Reply::Send(Box::new(MensagemServidor::evento(CorpoServidor::Erro {
                    codigo: CodigoErro::PedidoInvalido,
                    mensagem: trf!(
                        "Line outside the protocol: {e}",
                        "Linha fora do protocolo: {e}"
                    ),
                })))
            }
        };
        let m = match r {
            Reply::Send(m) => m,
            Reply::Sent => continue,
            Reply::Close => break,
        };
        // outside the lock: if this client does not read, only it waits
        if tx.send(Arc::from(protocolo::codificar(&*m))).is_err() {
            break;
        }
    }
    travar(&n).tirar_cliente(id);
    let _ = leitor.get_ref().shutdown(std::net::Shutdown::Read);
}
