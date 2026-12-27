//! Comandos sobre agentes: recrutar, coordenador, prompt, responder, dispensar, desfazer, listar, estado, tela,
//! trocar modelo, enquadrar e parar o supervisor.

use std::time::{Duration, Instant};

use argos_core::estado::{Escolha, Estado, Pendencia, TipoPendencia};
use argos_core::proposta::{AlvoEnquadrar, PedidoRecrutar, Proposta};
use argos_core::protocolo::{CorpoPedido, CorpoServidor};
use clap::{Args, ValueEnum};

use super::{
    Falha, Resultado, achar, codigo, conectar, conectar_e_achar, dolares, ha, imprimir_json,
    inesperada, no_coordenador, palavra_do_estado, sessoes, tabela, texto_ou_stdin,
};
use crate::servidor::tela::texto_do_trecho;

/// Onde fica o último token de dispensa (para `argos desfazer` sem argumento).
fn arquivo_ultimo_token() -> std::path::PathBuf {
    super::caminhos().1.estado.join("ultima-dispensa")
}

fn dir_ou_atual(dir: Option<String>) -> Result<String, Falha> {
    match dir {
        Some(d) => Ok(d),
        None => std::env::current_dir()
            .map(|d| d.to_string_lossy().into_owned())
            .map_err(|e| Falha::nova(codigo::FALHA, format!("diretório atual: {e}"))),
    }
}

/// Explica a proposta registrada no lugar da ação (quando o pedido veio do coordenador).
fn proposta_registrada(id: &str) {
    println!("Proposta {id} enviada ao dono; nada acontece até ele aceitar.");
}

#[derive(Args)]
pub struct OpcoesRecrutar {
    /// Tipo de agente (id do adaptador: claude-code, codex, shell…).
    pub tipo: String,
    /// Diretório de trabalho (padrão: o atual).
    #[arg(long)]
    pub dir: Option<String>,
    #[arg(long)]
    pub modelo: Option<String>,
    #[arg(long)]
    pub esforco: Option<String>,
    /// Prompt inicial; `-` lê da entrada padrão.
    #[arg(long)]
    pub prompt: Option<String>,
    /// Nome do nó (padrão: tipo e número).
    #[arg(long)]
    pub nome: Option<String>,
    /// Retoma esta sessão do agente (quando o adaptador sabe retomar).
    #[arg(long)]
    pub retomar: Option<String>,
    /// Projeto (agrupa no canvas).
    #[arg(long)]
    pub projeto: Option<String>,
    /// Só imprime o id da sessão.
    #[arg(long)]
    pub quieto: bool,
}

impl OpcoesRecrutar {
    pub fn pedido(&self) -> Result<PedidoRecrutar, Falha> {
        Ok(PedidoRecrutar {
            adaptador: self.tipo.clone(),
            dir: dir_ou_atual(self.dir.clone())?,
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
        CorpoServidor::Recrutado { sessao } => println!("Recrutado: {sessao}"),
        CorpoServidor::PropostaRegistrada { proposta } => proposta_registrada(&proposta),
        outro => return Err(inesperada(&outro)),
    }
    Ok(())
}

#[derive(Args)]
pub struct Coordenador {
    /// Tipo de agente do coordenador.
    #[arg(long, default_value = "claude-code")]
    pub adaptador: String,
    /// Diretório (padrão: o atual).
    #[arg(long)]
    pub dir: Option<String>,
    #[arg(long)]
    pub modelo: Option<String>,
    #[arg(long)]
    pub esforco: Option<String>,
    /// Primeiro pedido do dono, junto do brief.
    #[arg(long)]
    pub pedido: Option<String>,
    /// Não manda o brief de sistema (para testar com o shell).
    #[arg(long)]
    pub sem_brief: bool,
    /// Imprime o brief de sistema e sai.
    #[arg(long)]
    pub mostrar_brief: bool,
}

pub fn coordenador(a: Coordenador) -> Resultado {
    if a.mostrar_brief {
        println!("{}", argos_sessao::BRIEF_COORDENADOR);
        return Ok(());
    }
    let prompt = if a.sem_brief {
        a.pedido.clone()
    } else {
        Some(argos_sessao::prompt_coordenador(a.pedido.as_deref()))
    };
    let pedido = PedidoRecrutar {
        adaptador: a.adaptador,
        dir: dir_ou_atual(a.dir)?,
        prompt_inicial: prompt,
        modelo: a.modelo,
        esforco: a.esforco,
        nome: Some("Coordenador".into()),
        ..Default::default()
    };
    let mut c = conectar(true)?;
    match c.pedir(CorpoPedido::Coordenador { pedido })? {
        CorpoServidor::Recrutado { sessao } => println!("Coordenador: {sessao}"),
        outro => return Err(inesperada(&outro)),
    }
    Ok(())
}

pub fn prompt(agente: &str, texto: &str) -> Resultado {
    let texto = texto_ou_stdin(texto)?;
    let (mut c, s) = conectar_e_achar(agente, false)?;
    c.pedir(CorpoPedido::MandarPrompt {
        sessao: s.sessao,
        texto,
    })?;
    Ok(())
}

/// Traduz a escolha escrita na linha de comando para a pendência atual.
pub fn traduzir_escolha(
    p: &Pendencia,
    escolha: Option<&str>,
    texto: Option<String>,
) -> Result<Escolha, Falha> {
    let e = escolha.map(|e| e.trim().to_lowercase());
    let precisa_texto = |t: Option<String>| {
        t.filter(|t| !t.trim().is_empty())
            .ok_or_else(|| Falha::uso("Essa escolha precisa de `--texto`"))
    };
    let por_palavra = match e.as_deref() {
        None => {
            return match (p.tipo, texto) {
                (TipoPendencia::Pergunta, Some(t)) => Ok(Escolha::Texto(t)),
                (TipoPendencia::Plano, Some(t)) => Ok(Escolha::PedirMudanca(t)),
                (TipoPendencia::Proposta, Some(t)) => Ok(Escolha::Mudar(t)),
                _ => Err(Falha::uso(
                    "Diga a escolha: recomendada, um número, permitir, sempre, negar, aprovar, recusar…",
                )),
            };
        }
        Some("recomendada" | "enter") => {
            return p
                .opcao_recomendada()
                .map(|o| o.escolha.clone())
                .ok_or_else(|| {
                    Falha::nova(codigo::RECUSADO, "Esta pendência não tem opção recomendada")
                });
        }
        Some("permitir") => Escolha::Permitir,
        Some("sempre") => Escolha::Sempre,
        Some("negar") => Escolha::Negar,
        Some("aprovar") => Escolha::AprovarPlano,
        Some("recusar") => Escolha::RecusarPlano,
        Some("aceitar") => Escolha::Aceitar,
        Some("cancelar") => Escolha::Cancelar,
        Some("mudar" | "mudanca" | "mudança") => match p.tipo {
            TipoPendencia::Proposta => Escolha::Mudar(precisa_texto(texto)?),
            _ => Escolha::PedirMudanca(precisa_texto(texto)?),
        },
        Some("texto") => Escolha::Texto(precisa_texto(texto)?),
        Some(n) => {
            let k: u32 = n.parse().map_err(|_| {
                Falha::uso(format!(
                    "Escolha `{n}` desconhecida: use recomendada, um número, permitir, sempre, negar, aprovar, recusar, aceitar, cancelar, mudar ou texto"
                ))
            })?;
            if p.tipo == TipoPendencia::Pergunta {
                Escolha::Opcao(k)
            } else {
                let o = p
                    .opcoes
                    .get((k as usize).wrapping_sub(1))
                    .ok_or_else(|| Falha::nova(codigo::RECUSADO, format!("Não há opção {k}")))?;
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
            format!(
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
        quem: Some("dono pela CLI".into()),
    })?;
    println!("Respondido: {} ({})", e.descricao(), s.nome);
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
                "Dispensando {} em {}; para desfazer: argos desfazer {token}",
                s.nome,
                ha(falta.max(0) + 999)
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
            .map_err(|_| Falha::nova(codigo::NAO_ACHOU, "Não há dispensa recente para desfazer"))?,
    };
    let mut c = conectar(false)?;
    match c.pedir(CorpoPedido::Desfazer { token })? {
        CorpoServidor::Desfeito { sessao } => {
            let _ = std::fs::remove_file(arquivo_ultimo_token());
            println!("Desfeito: {sessao} continua.");
        }
        outro => return Err(inesperada(&outro)),
    }
    Ok(())
}

pub fn listar(json: bool) -> Resultado {
    let mut c = match conectar(false) {
        Ok(c) => c,
        Err(f) if f.codigo == codigo::SUPERVISOR && !json => {
            println!("Nenhum agente: o supervisor não está rodando.");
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
        println!("Nenhum agente. Recrute com `argos recrutar <tipo>`.");
        return Ok(());
    }
    let (env, _) = super::caminhos();
    let agora = crate::agora(&env);
    let linhas: Vec<Vec<String>> = l
        .iter()
        .map(|s| {
            let mut estado = palavra_do_estado(&s.estado);
            if s.dispensando_ate_ms.is_some() {
                estado.push_str(" · dispensando");
            }
            vec![
                s.sessao.clone(),
                if s.coordenador {
                    format!("{} (coordenador)", s.nome)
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
            &["SESSÃO", "NOME", "TIPO", "ESTADO", "HÁ", "DIRETÓRIO"],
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
        argos_core::estado::Fonte::Evento => "evento",
        argos_core::estado::Fonte::Sessao => "arquivo de sessão",
        argos_core::estado::Fonte::Tela => "tela",
        argos_core::estado::Fonte::Saida => "saída do processo",
        argos_core::estado::Fonte::Processo => "processo",
    };
    println!(
        "Estado: {} · há {} · fonte: {fonte}",
        palavra_do_estado(e),
        ha(agora - e.desde_ms)
    );
    match &e.estado {
        Estado::EsperandoVoce { pendencia: p } => {
            println!("Pendência {}: {}", p.id, p.resumo);
            for (i, o) in p.opcoes.iter().enumerate() {
                let n = match o.escolha {
                    Escolha::Opcao(k) => k as usize,
                    _ => i + 1,
                };
                let rec = if p.recomendada == Some(i) {
                    " (recomendada)"
                } else {
                    ""
                };
                println!("  {n}. {}{rec}", o.rotulo);
            }
            if p.aceita_texto {
                println!("  Aceita texto: argos responder {} --texto \"…\"", s.sessao);
            }
        }
        Estado::Erro { motivo } | Estado::Encerrado { motivo } => println!("Motivo: {motivo}"),
        _ => {}
    }
    let mut extra = Vec::new();
    if let Some(m) = &e.modelo {
        extra.push(format!("Modelo: {m}"));
    }
    if let Some(t) = &e.trocando {
        extra.push(format!("trocando para {}", t.modelo));
    }
    if let Some(v) = e.custo_usd {
        extra.push(format!("Custo: {}", dolares(v)));
    }
    if let Some(f) = e.contexto.and_then(|c| c.fracao()) {
        let mut t = format!("Contexto: {}%", (f * 100.0).round());
        if f >= 0.9 {
            t.push_str(" (quase cheio)");
        }
        extra.push(t);
    }
    if !extra.is_empty() {
        println!("{}", extra.join(" · "));
    }
    for a in &e.avisos {
        println!("Aviso: {}", a.mensagem);
    }
    if let Some(ate) = s.dispensando_ate_ms {
        println!("Dispensando: encerra em {}", ha((ate - agora).max(0) + 999));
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
        "Pedida a troca para {modelo}; {} fica \"trocando\" até confirmar.",
        s.nome
    );
    Ok(())
}

#[derive(Clone, Copy, ValueEnum)]
pub enum TipoAlvo {
    Agente,
    Projeto,
    Convocacao,
}

/// O alvo de enquadrar; `agente` aceita nome ou id.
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

/// Executa (dono) ou propõe (coordenador) e imprime o resultado.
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
    if no_coordenador() {
        return Err(Falha::nova(
            codigo::RECUSADO,
            "O coordenador não para o supervisor",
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
            println!("O supervisor não está rodando.");
            return Ok(());
        }
    }
    let argos_sessao::Vida::Vivo { pid } = argos_sessao::vida(&cam) else {
        cancel_waits(&cam);
        println!("O supervisor não está rodando.");
        return Ok(());
    };
    let Some(pid) = pid else {
        return Err(Falha::nova(
            codigo::FALHA,
            "O pidfile do supervisor não tem pid",
        ));
    };
    // Before the signal: an open app starts another supervisor as soon as this one is gone.
    cancel_waits(&cam);
    if let Some(p) = rustix::process::Pid::from_raw(pid as i32) {
        rustix::process::kill_process(p, rustix::process::Signal::TERM).map_err(|e| {
            let _ = std::fs::remove_file(cam.waits_cancelled());
            Falha::nova(
                codigo::FALHA,
                format!("não deu para sinalizar o pid {pid}: {e}"),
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
            println!("Supervisor parado; os agentes foram encerrados.");
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = std::fs::remove_file(cam.waits_cancelled());
    Err(Falha::nova(
        codigo::SUPERVISOR,
        format!("O supervisor (pid {pid}) não parou em 10 s"),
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
        "argos: as esperas de squad não foram canceladas ({}: {e})",
        c.waits().display()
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
