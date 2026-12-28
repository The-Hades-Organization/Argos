//! Comandos sobre agentes: recrutar, coordenador, prompt, responder, dispensar, desfazer, listar, estado, tela,
//! trocar modelo, enquadrar e parar o supervisor.

use argos_core::tr;
use argos_core::trf;
use std::time::{Duration, Instant};

use argos_core::estado::{Escolha, Estado, Pendencia, TipoPendencia};
use argos_core::proposta::{AlvoEnquadrar, PedidoRecrutar, Proposta};
use argos_core::protocolo::{CorpoPedido, CorpoServidor};
use clap::{Args, ValueEnum};

use super::{
    Falha, Resultado, achar, codigo, conectar, conectar_e_achar, dolares, ha, imprimir_json,
    inesperada, inside_an_agent, palavra_do_estado, sessoes, tabela, texto_ou_stdin,
};
use crate::servidor::tela::texto_do_trecho;

/// Where the last dismissal token stays (for `argos undo` without an argument).
fn arquivo_ultimo_token() -> std::path::PathBuf {
    super::caminhos().1.estado.join("ultima-dispensa")
}

/// The folder of the agent, complete: the supervisor runs in another one, and would read a relative path from there.
/// `~` is left for it to expand.
pub(super) fn dir_ou_atual(dir: Option<String>) -> Result<String, Falha> {
    let dir = match dir {
        Some(d) if d.starts_with('~') => return Ok(d),
        Some(d) => std::path::absolute(d),
        None => std::env::current_dir(),
    };
    dir.map(|d| d.to_string_lossy().into_owned()).map_err(|e| {
        Falha::nova(
            codigo::FALHA,
            trf!("current directory: {e}", "diretório atual: {e}"),
        )
    })
}

/// Explains the proposal registered in place of the action (when the request came from inside an agent).
fn proposta_registrada(id: &str) {
    println!(
        "{}",
        trf!(
            "Proposal {id} sent to the owner; nothing happens until they accept it.",
            "Proposta {id} enviada ao dono; nada acontece até ele aceitar."
        )
    );
}

#[derive(Args)]
pub struct OpcoesRecrutar {
    /// Type of agent (id of the adapter: claude-code, codex, shell…).
    #[arg(value_name = "TYPE")]
    pub tipo: String,
    /// Working directory (default: the current one).
    #[arg(long)]
    pub dir: Option<String>,
    #[arg(long = "model", alias = "modelo", value_name = "MODEL")]
    pub modelo: Option<String>,
    #[arg(long = "effort", alias = "esforco", value_name = "EFFORT")]
    pub esforco: Option<String>,
    /// First prompt; `-` reads it from the standard input.
    #[arg(long)]
    pub prompt: Option<String>,
    /// Name of the node (default: type and number).
    #[arg(long = "name", alias = "nome", value_name = "NAME")]
    pub nome: Option<String>,
    /// Resumes this session of the agent (when the adapter knows how to resume).
    #[arg(long = "resume", alias = "retomar", value_name = "SESSION")]
    pub retomar: Option<String>,
    /// Project (groups on the canvas).
    #[arg(long = "project", alias = "projeto", value_name = "PROJECT")]
    pub projeto: Option<String>,
    /// Prints only the id of the session.
    #[arg(long = "quiet", alias = "quieto")]
    pub quieto: bool,
}

impl OpcoesRecrutar {
    pub fn pedido(&self) -> Result<PedidoRecrutar, Falha> {
        Ok(PedidoRecrutar {
            adaptador: self.tipo.clone(),
            dir: dir_ou_atual(self.dir.clone())?,
            dir_chosen: self.dir.is_some(),
            prompt_inicial: self.prompt.as_deref().map(texto_ou_stdin).transpose()?,
            modelo: self.modelo.clone(),
            esforco: self.esforco.clone(),
            nome: self.nome.clone(),
            retomar_sessao: self.retomar.clone(),
            projeto: self.projeto.clone(),
            convocacao: None,
        })
    }
}

pub fn recrutar(a: OpcoesRecrutar) -> Resultado {
    let pedido = a.pedido()?;
    let mut c = conectar(true)?;
    match c.pedir(CorpoPedido::Recrutar { pedido })? {
        CorpoServidor::Recrutado { sessao } if a.quieto => println!("{sessao}"),
        CorpoServidor::Recrutado { sessao } => {
            println!("{}", trf!("Recruited: {sessao}", "Recrutado: {sessao}"))
        }
        CorpoServidor::PropostaRegistrada { proposta } => proposta_registrada(&proposta),
        outro => return Err(inesperada(&outro)),
    }
    Ok(())
}

#[derive(Args)]
pub struct Coordenador {
    /// Type of agent of the coordinator.
    #[arg(
        long = "adapter",
        alias = "adaptador",
        value_name = "ADAPTER",
        default_value = "claude-code"
    )]
    pub adaptador: String,
    /// Directory (default: `<Argos state>/coordenador`, its own folder).
    #[arg(long)]
    pub dir: Option<String>,
    #[arg(long = "model", alias = "modelo", value_name = "MODEL")]
    pub modelo: Option<String>,
    #[arg(long = "effort", alias = "esforco", value_name = "EFFORT")]
    pub esforco: Option<String>,
    /// First request of the owner, sent with the brief.
    #[arg(long = "request", alias = "pedido", value_name = "TEXT")]
    pub pedido: Option<String>,
    /// Does not send the system brief (to test with the shell).
    #[arg(long = "no-brief", alias = "sem-brief")]
    pub sem_brief: bool,
    /// Prints the system brief and leaves.
    #[arg(long = "show-brief", alias = "mostrar-brief")]
    pub mostrar_brief: bool,
}

pub fn coordenador(a: Coordenador) -> Resultado {
    if a.mostrar_brief {
        println!("{}", argos_sessao::prompt_coordenador(None, None));
        return Ok(());
    }
    let prompt = if a.sem_brief {
        a.pedido.clone()
    } else {
        let aqui = dir_ou_atual(None).ok();
        Some(argos_sessao::prompt_coordenador(
            a.pedido.as_deref(),
            a.dir.as_deref().or(aqui.as_deref()),
        ))
    };
    let pedido = PedidoRecrutar {
        adaptador: a.adaptador,
        // empty: the supervisor uses the coordinator's own folder
        dir: a.dir.unwrap_or_default(),
        prompt_inicial: prompt,
        modelo: a.modelo,
        esforco: a.esforco,
        nome: Some(tr("Coordinator", "Coordenador").into()),
        ..Default::default()
    };
    let mut c = conectar(true)?;
    match c.pedir(CorpoPedido::Coordenador { pedido })? {
        CorpoServidor::Recrutado { sessao } => {
            println!("{}", trf!("Coordinator: {sessao}", "Coordenador: {sessao}"))
        }
        outro => return Err(inesperada(&outro)),
    }
    Ok(())
}

pub fn prompt(agente: &str, texto: &str) -> Resultado {
    let texto = texto_ou_stdin(texto)?;
    let (mut c, s) = conectar_e_achar(agente, false)?;
    if let CorpoServidor::NaFila {
        posicao, motivo, ..
    } = c.pedir(CorpoPedido::MandarPrompt {
        sessao: s.sessao,
        texto,
    })? {
        println!(
            "{}",
            trf!(
                "Queued ({posicao}) until {} can take it: {motivo}",
                "Na fila ({posicao}º) até {} poder receber: {motivo}",
                s.nome
            )
        );
    }
    Ok(())
}

/// The agent's conversation read from its session file.
pub fn conversa(agente: &str, json: bool) -> Resultado {
    let (mut c, s) = conectar_e_achar(agente, false)?;
    let falas = match c.pedir(CorpoPedido::Conversa {
        sessao: s.sessao.clone(),
    })? {
        CorpoServidor::Conversa { falas, .. } => falas,
        outro => return Err(inesperada(&outro)),
    };
    if json {
        let v: Vec<_> = falas
            .iter()
            .map(|f| serde_json::json!({"quem": f.quem, "texto": f.texto, "em_ms": f.em_ms}))
            .collect();
        println!("{}", serde_json::Value::Array(v));
        return Ok(());
    }
    if falas.is_empty() {
        println!(
            "{}",
            trf!(
                "{} has no conversation in its session file yet.",
                "{} ainda não tem conversa no arquivo de sessão.",
                s.nome
            )
        );
    }
    for f in falas {
        let quem = match f.quem {
            argos_core::estado::QuemFala::Dono => tr("You", "Você"),
            argos_core::estado::QuemFala::Agente => s.nome.as_str(),
        };
        println!("{quem}: {}\n", f.texto);
    }
    Ok(())
}

/// Translates the choice written on the command line to the current request.
pub fn traduzir_escolha(
    p: &Pendencia,
    escolha: Option<&str>,
    texto: Option<String>,
) -> Result<Escolha, Falha> {
    let e = escolha.map(|e| e.trim().to_lowercase());
    let precisa_texto = |t: Option<String>| {
        t.filter(|t| !t.trim().is_empty()).ok_or_else(|| {
            Falha::uso(tr(
                "That choice needs `--text`",
                "Essa escolha precisa de `--text`",
            ))
        })
    };
    let por_palavra = match e.as_deref() {
        None => {
            return match (p.tipo, texto) {
                (TipoPendencia::Pergunta, Some(t)) => Ok(Escolha::Texto(t)),
                (TipoPendencia::Plano, Some(t)) => Ok(Escolha::PedirMudanca(t)),
                (TipoPendencia::Proposta, Some(t)) => Ok(Escolha::Mudar(t)),
                _ => Err(Falha::uso(tr(
                    "Say the choice: recommended, a number, allow, always, deny, approve, decline…",
                    "Diga a escolha: recomendada, um número, permitir, sempre, negar, aprovar, recusar…",
                ))),
            };
        }
        Some("recommended" | "recomendada" | "enter") => {
            return p
                .opcao_recomendada()
                .map(|o| o.escolha.clone())
                .ok_or_else(|| {
                    Falha::nova(
                        codigo::RECUSADO,
                        tr(
                            "This request has no recommended option",
                            "Esta pendência não tem opção recomendada",
                        ),
                    )
                });
        }
        Some("allow" | "permitir") => Escolha::Permitir,
        Some("always" | "sempre") => Escolha::Sempre,
        Some("deny" | "negar") => Escolha::Negar,
        Some("approve" | "aprovar") => Escolha::AprovarPlano,
        Some("decline" | "recusar") => Escolha::RecusarPlano,
        Some("accept" | "aceitar") => Escolha::Aceitar,
        Some("cancel" | "cancelar") => Escolha::Cancelar,
        Some("change" | "mudar" | "mudanca" | "mudança") => match p.tipo {
            TipoPendencia::Proposta => Escolha::Mudar(precisa_texto(texto)?),
            _ => Escolha::PedirMudanca(precisa_texto(texto)?),
        },
        Some("text" | "texto") => Escolha::Texto(precisa_texto(texto)?),
        Some(n) => {
            let k: u32 = n.parse().map_err(|_| {
                Falha::uso(trf!(
                    "Unknown choice `{n}`: use recommended, a number, allow, always, deny, approve, decline, accept, cancel, change or text", "Escolha `{n}` desconhecida: use recomendada, um número, permitir, sempre, negar, aprovar, recusar, aceitar, cancelar, mudar ou texto"
                ))
            })?;
            if p.tipo == TipoPendencia::Pergunta {
                Escolha::Opcao(k)
            } else {
                let o = p.opcoes.get((k as usize).wrapping_sub(1)).ok_or_else(|| {
                    Falha::nova(
                        codigo::RECUSADO,
                        trf!("There is no option {k}", "Não há opção {k}"),
                    )
                })?;
                match &o.escolha {
                    Escolha::PedirMudanca(_) => Escolha::PedirMudanca(precisa_texto(texto)?),
                    Escolha::Mudar(_) => Escolha::Mudar(precisa_texto(texto)?),
                    e => e.clone(),
                }
            }
        }
    };
    Ok(por_palavra)
}

pub fn responder(agente: &str, escolha: Option<&str>, texto: Option<&str>) -> Resultado {
    let texto = texto.map(texto_ou_stdin).transpose()?;
    let (mut c, s) = conectar_e_achar(agente, false)?;
    let Estado::EsperandoVoce { pendencia } = &s.estado.estado else {
        return Err(Falha::nova(
            codigo::RECUSADO,
            trf!(
                "{} is not waiting for you ({})",
                "{} não está esperando você ({})",
                s.nome,
                s.estado.estado.palavra()
            ),
        ));
    };
    let e = traduzir_escolha(pendencia, escolha, texto)?;
    c.pedir(CorpoPedido::Responder {
        sessao: s.sessao.clone(),
        pendencia: pendencia.id.clone(),
        escolha: e.clone(),
        quem: Some(tr("owner, from the CLI", "dono pela CLI").into()),
    })?;
    println!(
        "{}",
        trf!(
            "Answered: {} ({})",
            "Respondido: {} ({})",
            e.descricao(),
            s.nome
        )
    );
    Ok(())
}

pub fn dispensar(agente: &str) -> Resultado {
    let (mut c, s) = conectar_e_achar(agente, false)?;
    match c.pedir(CorpoPedido::Dispensar {
        sessao: s.sessao.clone(),
    })? {
        CorpoServidor::Dispensando { token, ate_ms, .. } => {
            let _ = std::fs::write(arquivo_ultimo_token(), &token);
            let (env, _) = super::caminhos();
            let falta = ate_ms - crate::agora(&env);
            println!(
                "{}",
                trf!(
                    "Dismissing {} in {}; to undo: argos undo {token}",
                    "Dispensando {} em {}; para desfazer: argos undo {token}",
                    s.nome,
                    ha(falta.max(0) + 999)
                )
            );
        }
        CorpoServidor::PropostaRegistrada { proposta } => proposta_registrada(&proposta),
        outro => return Err(inesperada(&outro)),
    }
    Ok(())
}

pub fn desfazer(token: Option<String>) -> Resultado {
    let token = match token {
        Some(t) => t,
        None => std::fs::read_to_string(arquivo_ultimo_token())
            .map(|t| t.trim().to_owned())
            .map_err(|_| {
                Falha::nova(
                    codigo::NAO_ACHOU,
                    tr(
                        "There is no recent dismissal to undo",
                        "Não há dispensa recente para desfazer",
                    ),
                )
            })?,
    };
    let mut c = conectar(false)?;
    match c.pedir(CorpoPedido::Desfazer { token })? {
        CorpoServidor::Desfeito { sessao } => {
            let _ = std::fs::remove_file(arquivo_ultimo_token());
            println!(
                "{}",
                trf!("Undone: {sessao} goes on.", "Desfeito: {sessao} continua.")
            );
        }
        outro => return Err(inesperada(&outro)),
    }
    Ok(())
}

pub fn listar(json: bool) -> Resultado {
    let mut c = match conectar(false) {
        Ok(c) => c,
        Err(f) if f.codigo == codigo::SUPERVISOR && !json => {
            println!(
                "{}",
                tr(
                    "No agents: the supervisor is not running.",
                    "Nenhum agente: o supervisor não está rodando."
                )
            );
            return Ok(());
        }
        Err(f) if f.codigo == codigo::SUPERVISOR => return imprimir_json(&Vec::<()>::new()),
        Err(f) => return Err(f),
    };
    let l = sessoes(&mut c)?;
    if json {
        return imprimir_json(&l);
    }
    if l.is_empty() {
        println!(
            "{}",
            tr(
                "No agents. Recruit one with `argos recruit <type>`.",
                "Nenhum agente. Recrute com `argos recruit <tipo>`."
            )
        );
        return Ok(());
    }
    let (env, _) = super::caminhos();
    let agora = crate::agora(&env);
    let linhas: Vec<Vec<String>> = l
        .iter()
        .map(|s| {
            let mut estado = palavra_do_estado(&s.estado);
            if s.dispensando_ate_ms.is_some() {
                estado.push_str(tr(" · dismissing", " · dispensando"));
            }
            vec![
                s.sessao.clone(),
                if s.coordenador {
                    trf!("{} (coordinator)", "{} (coordenador)", s.nome)
                } else {
                    s.nome.clone()
                },
                s.adaptador.clone(),
                estado,
                ha(agora - s.estado.desde_ms),
                s.dir.clone(),
            ]
        })
        .collect();
    println!(
        "{}",
        tabela(
            &[
                tr("SESSION", "SESSÃO"),
                tr("NAME", "NOME"),
                tr("TYPE", "TIPO"),
                tr("STATE", "ESTADO"),
                tr("FOR", "HÁ"),
                tr("DIRECTORY", "DIRETÓRIO")
            ],
            &linhas
        )
    );
    Ok(())
}

pub fn estado(agente: &str, json: bool) -> Resultado {
    let (_, s) = conectar_e_achar(agente, false)?;
    if json {
        return imprimir_json(&s);
    }
    let (env, _) = super::caminhos();
    let agora = crate::agora(&env);
    let e = &s.estado;
    println!("{} ({}) · {} · {}", s.nome, s.sessao, s.adaptador, s.dir);
    let fonte = match e.fonte {
        argos_core::estado::Fonte::Evento => tr("event", "evento"),
        argos_core::estado::Fonte::Sessao => tr("session file", "arquivo de sessão"),
        argos_core::estado::Fonte::Tela => tr("screen", "tela"),
        argos_core::estado::Fonte::Saida => tr("process exit", "saída do processo"),
        argos_core::estado::Fonte::Processo => tr("process", "processo"),
    };
    println!(
        "{}",
        trf!(
            "State: {} · for {} · source: {fonte}",
            "Estado: {} · há {} · fonte: {fonte}",
            palavra_do_estado(e),
            ha(agora - e.desde_ms)
        )
    );
    match &e.estado {
        Estado::EsperandoVoce { pendencia: p } => {
            println!(
                "{}",
                trf!("Request {}: {}", "Pendência {}: {}", p.id, p.resumo)
            );
            for (i, o) in p.opcoes.iter().enumerate() {
                let n = match o.escolha {
                    Escolha::Opcao(k) => k as usize,
                    _ => i + 1,
                };
                let rec = if p.recomendada == Some(i) {
                    tr(" (recommended)", " (recomendada)")
                } else {
                    ""
                };
                println!("  {n}. {}{rec}", o.rotulo);
            }
            if p.aceita_texto {
                println!(
                    "{}",
                    trf!(
                        "  Takes text: argos answer {} --text \"…\"",
                        "  Aceita texto: argos answer {} --text \"…\"",
                        s.sessao
                    )
                );
            }
        }
        Estado::Erro { motivo } | Estado::Encerrado { motivo } => {
            println!("{}", trf!("Reason: {motivo}", "Motivo: {motivo}"))
        }
        _ => {}
    }
    let mut extra = Vec::new();
    if let Some(m) = &e.modelo {
        extra.push(trf!("Model: {m}", "Modelo: {m}"));
    }
    if let Some(t) = &e.trocando {
        extra.push(trf!("switching to {}", "trocando para {}", t.modelo));
    }
    if let Some(v) = e.custo_usd {
        extra.push(trf!("Cost: {}", "Custo: {}", dolares(v)));
    }
    if let Some(f) = e.contexto.and_then(|c| c.fracao()) {
        let mut t = trf!("Context: {}%", "Contexto: {}%", (f * 100.0).round());
        if f >= 0.9 {
            t.push_str(tr(" (almost full)", " (quase cheio)"));
        }
        extra.push(t);
    }
    if !extra.is_empty() {
        println!("{}", extra.join(" · "));
    }
    for a in &e.avisos {
        println!("{}", trf!("Warning: {}", "Aviso: {}", a.mensagem));
    }
    if let Some(ate) = s.dispensando_ate_ms {
        println!(
            "{}",
            trf!(
                "Dismissing: ends in {}",
                "Dispensando: encerra em {}",
                ha((ate - agora).max(0) + 999)
            )
        );
    }
    Ok(())
}

pub fn tela(agente: &str, linhas: Option<usize>, rolagem: u32) -> Resultado {
    let (mut c, s) = conectar_e_achar(agente, false)?;
    match c.pedir(CorpoPedido::Trecho {
        sessao: s.sessao,
        rolagem,
        // More lines than the screen has come from the scrollback.
        historico: linhas.map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX)),
    })? {
        CorpoServidor::Trecho { trecho } => {
            let t = texto_do_trecho(&trecho);
            let todas: Vec<&str> = t.lines().collect();
            let corte = linhas.map_or(0, |n| todas.len().saturating_sub(n));
            println!("{}", todas[corte..].join("\n"));
            Ok(())
        }
        outro => Err(inesperada(&outro)),
    }
}

pub fn trocar_modelo(agente: &str, modelo: &str) -> Resultado {
    let (mut c, s) = conectar_e_achar(agente, false)?;
    c.pedir(CorpoPedido::TrocarModelo {
        sessao: s.sessao,
        modelo: modelo.to_owned(),
    })?;
    println!(
        "{}",
        trf!(
            "Asked to switch to {modelo}; {} stays \"switching\" until it confirms.",
            "Pedida a troca para {modelo}; {} fica \"trocando\" até confirmar.",
            s.nome
        )
    );
    Ok(())
}

#[derive(Clone, Copy, ValueEnum)]
pub enum TipoAlvo {
    #[value(name = "agent", alias = "agente")]
    Agente,
    #[value(name = "project", alias = "projeto")]
    Projeto,
    #[value(name = "summons", alias = "convocacao")]
    Convocacao,
}

/// The target to frame; `agente` takes a name or an id.
pub fn alvo(
    c: &mut argos_sessao::Conexao,
    tipo: TipoAlvo,
    id: &str,
) -> Result<AlvoEnquadrar, Falha> {
    Ok(match tipo {
        TipoAlvo::Agente => {
            let l = sessoes(c)?;
            AlvoEnquadrar::Agente(achar(&l, id)?.sessao.clone())
        }
        TipoAlvo::Projeto => AlvoEnquadrar::Projeto(id.to_owned()),
        TipoAlvo::Convocacao => AlvoEnquadrar::Convocacao(id.to_owned()),
    })
}

/// Runs (owner) or proposes (inside an agent) and prints the result.
pub fn executar(c: &mut argos_sessao::Conexao, proposta: Proposta) -> Resultado {
    match c.pedir(CorpoPedido::Executar { proposta })? {
        CorpoServidor::Executado { sessoes, mensagem } => {
            println!("{mensagem}");
            for s in sessoes {
                println!("  {s}");
            }
        }
        CorpoServidor::PropostaRegistrada { proposta } => proposta_registrada(&proposta),
        outro => return Err(inesperada(&outro)),
    }
    Ok(())
}

pub fn enquadrar(tipo: TipoAlvo, id: &str) -> Resultado {
    let mut c = conectar(false)?;
    let alvo = alvo(&mut c, tipo, id)?;
    executar(&mut c, Proposta::Enquadrar { alvo })
}

pub fn parar() -> Resultado {
    let (_, cam) = super::caminhos();
    if inside_an_agent() {
        return Err(Falha::nova(
            codigo::RECUSADO,
            tr(
                "An agent does not stop the supervisor; use a terminal outside Argos",
                "Um agente não para o supervisor; use um terminal fora do Argos",
            ),
        ));
    }
    if argos_sessao::vida(&cam) == argos_sessao::Vida::Morto {
        // With the lock in hand no supervisor starts, so nobody reads the file while it goes away.
        let lock = hades_core::lock::try_lock(&cam.pidfile());
        if !matches!(lock, Ok(None)) {
            match std::fs::remove_file(cam.waits()) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => waits_not_cancelled(&cam, &e),
                _ => {}
            }
            println!(
                "{}",
                tr(
                    "The supervisor is not running.",
                    "O supervisor não está rodando."
                )
            );
            return Ok(());
        }
    }
    let argos_sessao::Vida::Vivo { pid } = argos_sessao::vida(&cam) else {
        cancel_waits(&cam);
        println!(
            "{}",
            tr(
                "The supervisor is not running.",
                "O supervisor não está rodando."
            )
        );
        return Ok(());
    };
    let Some(pid) = pid else {
        return Err(Falha::nova(
            codigo::FALHA,
            tr(
                "The supervisor's pidfile has no pid",
                "O pidfile do supervisor não tem pid",
            ),
        ));
    };
    // Before the signal: an open app starts another supervisor as soon as this one is gone.
    cancel_waits(&cam);
    if let Some(p) = rustix::process::Pid::from_raw(pid as i32) {
        rustix::process::kill_process(p, rustix::process::Signal::TERM).map_err(|e| {
            let _ = std::fs::remove_file(cam.waits_cancelled());
            Falha::nova(
                codigo::FALHA,
                trf!(
                    "could not signal pid {pid}: {e}",
                    "não deu para sinalizar o pid {pid}: {e}"
                ),
            )
        })?;
    }
    let fim = Instant::now() + Duration::from_secs(10);
    while Instant::now() < fim {
        // Another pid is the supervisor that an open app started in the meantime: this one is gone too.
        let gone = match argos_sessao::vida(&cam) {
            argos_sessao::Vida::Morto => true,
            argos_sessao::Vida::Vivo { pid: now } => now.is_some_and(|now| now != pid),
        };
        if gone {
            println!(
                "{}",
                tr(
                    "Supervisor stopped; the agents were ended.",
                    "Supervisor parado; os agentes foram encerrados."
                )
            );
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = std::fs::remove_file(cam.waits_cancelled());
    Err(Falha::nova(
        codigo::SUPERVISOR,
        trf!(
            "The supervisor (pid {pid}) did not stop in 10 s",
            "O supervisor (pid {pid}) não parou em 10 s"
        ),
    ))
}

/// The owner stopped everything: whoever waited for a deliverable does not show up when a supervisor comes back.
/// The supervisor removes the file, on its way out or when the next one starts.
fn cancel_waits(c: &argos_core::caminhos::Caminhos) {
    if !c.waits().exists() {
        return;
    }
    if let Err(e) = std::fs::write(c.waits_cancelled(), "") {
        waits_not_cancelled(c, &e);
    }
}

fn waits_not_cancelled(c: &argos_core::caminhos::Caminhos, e: &std::io::Error) {
    eprintln!(
        "argos: {}",
        trf!(
            "the squad waits were not cancelled ({}: {e})",
            "as esperas de squad não foram canceladas ({}: {e})",
            c.waits().display()
        )
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escolha_por_palavra_numero_e_texto() {
        let perm = Pendencia::padrao("p1", TipoPendencia::Permissao, "Bash", 0, true);
        assert_eq!(
            traduzir_escolha(&perm, Some("2"), None).unwrap(),
            Escolha::Sempre
        );
        assert_eq!(
            traduzir_escolha(&perm, Some("recomendada"), None).unwrap(),
            Escolha::Permitir
        );
        assert_eq!(
            traduzir_escolha(&perm, Some("NEGAR"), None).unwrap(),
            Escolha::Negar
        );
        assert_eq!(
            traduzir_escolha(&perm, Some("9"), None).unwrap_err().codigo,
            codigo::RECUSADO
        );
        let perg = Pendencia::padrao("p2", TipoPendencia::Pergunta, "Qual?", 0, false);
        assert_eq!(
            traduzir_escolha(&perg, Some("2"), None).unwrap(),
            Escolha::Opcao(2)
        );
        assert_eq!(
            traduzir_escolha(&perg, None, Some("azul".into())).unwrap(),
            Escolha::Texto("azul".into())
        );
        let plano = Pendencia::padrao("p3", TipoPendencia::Plano, "Plano", 0, false);
        assert_eq!(
            traduzir_escolha(&plano, Some("2"), Some("menos".into())).unwrap(),
            Escolha::PedirMudanca("menos".into())
        );
        assert_eq!(
            traduzir_escolha(&plano, Some("mudar"), None)
                .unwrap_err()
                .codigo,
            codigo::USO
        );
        assert_eq!(
            traduzir_escolha(&plano, Some("talvez"), None)
                .unwrap_err()
                .codigo,
            codigo::USO
        );
    }
}
