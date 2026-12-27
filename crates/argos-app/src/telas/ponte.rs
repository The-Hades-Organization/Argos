//! Ponte das telas com a fonte de dados: todo comando que sai do Recrutar, do foco, dos Adaptadores, dos squads e
//! das faixas passa por aqui, e o retrato da fonte chega às telas por [`sincronizar`] e [`evento`]. Cada função
//! manda o [`Comando`] da fonte.
//!
//! Tamanho do PTY, regra única: quem está mostrando o terminal maior manda. Com o foco aberto, o terminal do foco
//! pede o tamanho dele; ao voltar ao canvas, o nó pede o seu de novo.
//!
//! A demo das telas (`ARGOS_DEMO_TELAS`, para capturas e revisão de design) não passa pela fonte: os comandos
//! simulam a resposta sobre o estado local.

mod mapa;

use argos_core::tr;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{AppContext, Context};

pub use mapa::*;

use crate::app::Argos;
use crate::fonte::{Comando, Espera};
use crate::modelo::{Estado, EstadoDoAgente};
use crate::telas::recrutar::PedidoDeRecrutar;

static DEMO: AtomicBool = AtomicBool::new(false);
fn mapear_casa(c: &str) -> String {
    crate::fonte::mapear::encurtar_casa(c)
}

/// Cria (ou solta) o terminal do agente em foco sobre a tela vt100 da fonte. O teclado vai ao agente pela fonte;
/// com o foco aberto, o tamanho do PTY é o do foco; ao fechar, o nó pede o dele de novo.
fn garantir_terminal_do_foco(a: &mut Argos, cx: &mut Context<Argos>) {
    use crate::terminal::{EventoDoTerminal, Terminal};
    let alvo = a
        .estado
        .foco
        .agente
        .clone()
        .filter(|_| a.estado.area == crate::estado::Area::Foco);
    let Some(id) = alvo else {
        if let Some((s, _)) = a.estado.foco.vivo.take() {
            devolver_tamanho_ao_no(a, &s, cx);
        }
        return;
    };
    let so_leitura = !a.fonte.modelo().supervisor.ligado()
        || a.fonte
            .modelo()
            .agente(&id)
            .is_none_or(|x| x.estado().estado.terminal());
    if let Some((s, _)) = a.estado.foco.vivo.clone()
        && s != id
    {
        devolver_tamanho_ao_no(a, &s, cx);
    }
    if let Some((s, t)) = &a.estado.foco.vivo
        && *s == id
    {
        let t = t.clone();
        t.update(cx, |t, cx| {
            if t.definir_so_leitura(so_leitura) {
                cx.notify();
            }
        });
        return;
    }
    let Some(tela) = a.fonte.tela(&id) else {
        a.estado.foco.vivo = None;
        return;
    };
    let term = cx.new(|cx| {
        let mut t = Terminal::new(tela, cx);
        t.definir_base(13.0, 17.0);
        t.definir_so_leitura(so_leitura);
        t
    });
    let sessao = id.clone();
    cx.subscribe(&term, move |a: &mut Argos, _, ev: &EventoDoTerminal, cx| {
        match ev {
            EventoDoTerminal::Bytes(b) => a.fonte.enviar(Comando::Escrever {
                sessao: sessao.clone(),
                bytes: b.clone(),
            }),
            EventoDoTerminal::PegouTeclado => {
                a.estado.teclado = crate::estado::Teclado::Terminal {
                    agente: sessao.clone(),
                };
            }
            EventoDoTerminal::Devolver => {
                a.estado.devolver_teclado();
            }
            // O foco mostra o terminal maior: ele manda no tamanho do PTY enquanto está aberto.
            EventoDoTerminal::Redimensionar { colunas, linhas } => {
                a.fonte.enviar(Comando::Redimensionar {
                    sessao: sessao.clone(),
                    colunas: *colunas,
                    linhas: *linhas,
                })
            }
        }
        cx.notify();
    })
    .detach();
    a.estado.foco.vivo = Some((id, term));
    cx.notify();
}

/// O foco fechou (ou trocou de agente): o nó volta a mandar no tamanho do PTY.
fn devolver_tamanho_ao_no(a: &mut Argos, sessao: &str, cx: &mut Context<Argos>) {
    let pedido = a.terminais.get(sessao).and_then(|t| t.read(cx).pedido());
    if let Some((colunas, linhas)) = pedido {
        a.fonte.enviar(Comando::Redimensionar {
            sessao: sessao.to_owned(),
            colunas,
            linhas,
        });
    }
}

/// Linhas da tela do agente em foco levadas ao foco (até o terminal desenhado entrar no lugar).
const LINHAS_DO_FOCO: usize = 400;
/// Linhas dos outros (a pendência mostra as últimas).
const LINHAS_DA_PENDENCIA: usize = 12;

/// Leva o retrato da fonte às telas quando ele muda: agentes do foco e a fila, tipos do Recrutar, registro dos
/// Adaptadores, biblioteca dos squads e Histórico. Barato quando nada mudou (compara a versão).
pub fn sincronizar(a: &mut Argos, cx: &mut Context<Argos>) {
    if demo() {
        return;
    }
    garantir_terminal_do_foco(a, cx);
    let m = a.fonte.modelo();
    if a.versao_das_telas == m.versao {
        return;
    }
    a.versao_das_telas = m.versao;
    let em_foco = a.estado.foco.agente.clone();
    let agentes = m
        .agentes
        .iter()
        .map(|ag| {
            let n = if em_foco.as_deref() == Some(ag.id()) {
                LINHAS_DO_FOCO
            } else {
                LINHAS_DA_PENDENCIA
            };
            let ultimas = a
                .fonte
                .tela(ag.id())
                .map(|t| t.ultimas_linhas(n))
                .unwrap_or_default();
            agente_em_foco(ag, m, &ultimas)
        })
        .collect();
    let e = &mut a.estado;
    e.foco.agentes = agentes;
    e.foco.fila = fila(m);
    let sem = sem_programa(m);
    e.recrutar.dados.tipos = crate::telas::recrutar::modelo::tipos_do_registro(&m.registro, &sem);
    e.recrutar.dados.supervisor_ligado = m.supervisor.ligado();
    e.recrutar.dados.anteriores = anteriores(m);
    e.recrutar.dados.nomes_vivos = nomes_vivos(m);
    if e.recrutar.dados.pasta_do_projeto.is_empty() {
        // Sem agente para copiar, a pasta sugerida é a de onde o app abriu.
        e.recrutar.dados.pasta_do_projeto = std::env::current_dir()
            .map(|d| mapear_casa(&d.to_string_lossy()))
            .unwrap_or_default();
    }
    let ad = &mut e.adaptadores;
    let erros_antes: Vec<String> = ad
        .registro
        .iter()
        .flat_map(|r| {
            r.entradas()
                .filter(|x| x.erro.is_some())
                .map(|x| x.id.clone())
        })
        .collect();
    ad.registro = Some(m.registro.clone());
    ad.contexto.sem_programa = sem;
    ad.contexto.vivos = vivos_por_tipo(m);
    ad.contexto.coordenador = tipo_do_coordenador(m);
    ad.pasta_estado = Some(m.pasta_estado.clone());
    ad.lido_as.get_or_insert_with(|| hora_do_retrato(m));
    ad.atualizar();
    let erros: Vec<String> = m
        .registro
        .entradas()
        .filter(|x| x.erro.is_some())
        .map(|x| x.id.clone())
        .collect();
    if erros != erros_antes && !erros.is_empty() {
        // O que der para ler dos arquivos que não carregam: leitura de disco, fora da thread de UI.
        let r = m.registro.clone();
        cx.spawn(async move |this, cx| {
            let p = cx
                .background_executor()
                .spawn(async move { crate::telas::adaptadores::ler_parciais(&r) })
                .await;
            let _ = this.update(cx, |a, cx| {
                a.estado.adaptadores.parciais = p;
                cx.notify();
            });
        })
        .detach();
    }
    e.historico.entradas = m.historico.clone();
    e.historico.carregado = true;
    if m.raiz_projeto.is_some() {
        e.squads.raiz = m.raiz_projeto.clone();
    }
    e.squads.biblioteca = m.squads.clone();
    e.squads.passadas = crate::telas::squads::modelo::convocacoes(&m.historico);
    e.squads.carregado = true;
    e.squads.atualizar();
}

/// Liga o modo demo: os comandos simulam a resposta do supervisor (para as capturas e a revisão de design). Fora da
/// demo e sem a `fonte`, os comandos que precisam do supervisor dizem que ele não está ligado: nada finge funcionar.
pub fn ligar_demo() {
    DEMO.store(true, Ordering::Relaxed);
}

pub fn demo() -> bool {
    DEMO.load(Ordering::Relaxed)
}

/// `Enter` no lançador.
pub fn recrutar(a: &mut Argos, p: PedidoDeRecrutar, cx: &mut Context<Argos>) {
    if !demo() {
        a.fonte.enviar(Comando::Recrutar(pedido(&p)));
    }
    a.estado.recrutar.ultimo_pedido = Some(p);
    cx.notify();
}

/// "Recrutar de novo" (com a mesma sessão quando o adaptador sabe retomar).
pub fn recrutar_de_novo(a: &mut Argos, agente: &str, cx: &mut Context<Argos>) {
    if !demo() {
        if let Some(ag) = a.fonte.modelo().agente(agente) {
            let p = pedido_de_novo(ag);
            a.fonte.enviar(Comando::Recrutar(p));
        }
        cx.notify();
        return;
    }
    if let Some(ag) = a.estado.foco.agentes.iter_mut().find(|x| x.id == agente) {
        ag.encerrado = None;
        ag.erro = None;
        ag.estado = EstadoDoAgente::new(Estado::Iniciando).com("0 s");
    }
    cx.notify();
}

/// Botão de resposta `i` da pendência do agente (na ordem de `DecisaoVm::respostas`).
pub fn responder(a: &mut Argos, decisao: &str, i: usize, cx: &mut Context<Argos>) {
    if !demo() {
        mandar_escolha(a, decisao, i);
    }
    tirar_pendencia(a, decisao);
    cx.notify();
}

/// Opção numerada `i` de uma pergunta ou proposta.
pub fn escolher(a: &mut Argos, decisao: &str, i: usize, cx: &mut Context<Argos>) {
    if !demo() {
        mandar_escolha(a, decisao, i);
    }
    tirar_pendencia(a, decisao);
    cx.notify();
}

fn mandar_escolha(a: &mut Argos, decisao: &str, i: usize) {
    let Some((e, escolha)) = escolha(a.fonte.modelo(), decisao, i) else {
        return;
    };
    let c = match e {
        Espera::Proposta(p) => Comando::DecidirProposta {
            proposta: p.id,
            escolha,
        },
        Espera::Pendencia { sessao, pendencia } => Comando::Responder {
            sessao,
            pendencia: pendencia.id,
            escolha,
        },
        Espera::Atencao { .. } => return,
    };
    a.fonte.enviar(c);
}

fn tirar_pendencia(a: &mut Argos, decisao: &str) {
    for ag in &mut a.estado.foco.agentes {
        if ag.pendencia.as_ref().is_some_and(|p| p.id == decisao) {
            ag.pendencia = None;
            ag.estado = EstadoDoAgente::new(Estado::Trabalhando).com(tr("now", "agora"));
        }
    }
    a.estado.foco.fila.retain(|x| x != decisao);
    if let Some(i) = a
        .estado
        .coluna
        .decisoes
        .iter()
        .position(|d| d.id == decisao)
    {
        a.estado.coluna.aberta = i;
        a.estado.decisao_respondida(tr("now", "agora"));
    }
}

/// `Ctrl+Enter` no prompt do foco.
pub fn mandar_prompt(a: &mut Argos, agente: &str, texto: &str, cx: &mut Context<Argos>) {
    if !demo() {
        a.fonte.enviar(Comando::MandarPrompt {
            sessao: agente.to_owned(),
            texto: texto.to_owned(),
        });
        cx.notify();
        return;
    }
    if let Some(ag) = a.estado.foco.agentes.iter_mut().find(|x| x.id == agente) {
        ag.linhas.push(crate::modelo::LinhaDeTerminal::new(format!(
            "> {}",
            texto.trim()
        )));
        ag.total_linhas += 1;
    }
    cx.notify();
}

/// `D` no foco: começa a dispensa. A fonte conta os 5 s para desfazer e encerra sozinha.
pub fn comecar_dispensa(a: &mut Argos, agente: &str) {
    if !demo() {
        a.fonte.enviar(Comando::Dispensar {
            sessao: agente.to_owned(),
        });
    }
}

/// "Desfazer" no aviso da dispensa.
pub fn desfazer_dispensa(a: &mut Argos, agente: &str) {
    if demo() {
        return;
    }
    if let Some(d) = a.fonte.modelo().dispensa(agente) {
        let token = d.token.clone();
        a.fonte.enviar(Comando::Desfazer { token });
    }
}

/// Passados os 5 s do dispensar: a sessão fecha (na fonte, ela mesma encerra; o retrato traz o encerrado).
pub fn dispensar(a: &mut Argos, agente: &str, cx: &mut Context<Argos>) {
    if !demo() {
        cx.notify();
        return;
    }
    let hora = hora_agora();
    if let Some(ag) = a.estado.foco.agentes.iter_mut().find(|x| x.id == agente) {
        ag.encerrado = Some((
            tr("dismissed by you", "dispensado por você").to_owned(),
            hora,
        ));
        ag.pendencia = None;
    }
    cx.notify();
}

/// Pede a troca de modelo. Na demo, confirma em 3 s, menos para modelos com "lento" no nome (para mostrar o aviso).
pub fn trocar_modelo(a: &mut Argos, agente: &str, modelo: &str, cx: &mut Context<Argos>) {
    if !demo() {
        // A confirmação chega pelo retrato: o modelo do agente muda e o foco vê.
        a.fonte.enviar(Comando::TrocarModelo {
            sessao: agente.to_owned(),
            modelo: modelo.to_owned(),
        });
        return;
    }
    if modelo.contains("lento") || modelo.contains("slow") {
        return;
    }
    let (agente, modelo) = (agente.to_owned(), modelo.to_owned());
    cx.spawn(async move |this, cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_secs(3))
            .await;
        let _ = this.update(cx, |a, cx| {
            if let Some(ag) = a.estado.foco.agentes.iter_mut().find(|x| x.id == agente) {
                ag.troca.atual = Some(modelo.clone());
                ag.sessao.modelo = Some(modelo.clone());
                ag.detalhes.modelo = Some(modelo.clone());
            }
            cx.notify();
        });
    })
    .detach();
}

/// Hora local "14h05".
pub fn hora_agora() -> String {
    use chrono::Timelike;
    let t = chrono::Local::now();
    crate::modelo::formato::hora(t.hour() as u8, t.minute() as u8)
}

/// Roda o teste de um adaptador pelo supervisor: um agente de prova sobe à parte e os passos chegam por
/// [`evento`]. Na demo das telas, os passos são simulados.
pub fn testar_adaptador(
    a: &mut Argos,
    id: &str,
    rodada: u64,
    _prazo_s: u64,
    cx: &mut Context<Argos>,
) {
    use crate::modelo::{EstadoDoPasso, LinhaDeTerminal, ResultadoDoTeste};
    let id = id.to_owned();
    if !demo() {
        let _ = rodada;
        a.fonte.enviar(Comando::TestarAdaptador { adaptador: id });
        return;
    }
    cx.spawn(async move |this, cx| {
        let passos: [(&str, u64, &str); 5] = [
            (
                tr("Started the process", "Iniciou o processo"),
                400,
                tr("0.4 s", "0,4 s"),
            ),
            (
                tr("Ready signal", "Sinal de pronto"),
                1200,
                tr("1.2 s", "1,2 s"),
            ),
            (
                tr("Sent the trial prompt", "Mandou o prompt de prova"),
                500,
                tr("0.5 s", "0,5 s"),
            ),
            (
                tr("Read the state", "Leu o estado"),
                900,
                tr("0.9 s", "0,9 s"),
            ),
            (
                tr("Read cost and context", "Leu custo e contexto"),
                400,
                tr("0.4 s", "0,4 s"),
            ),
        ];
        for (i, (_, ms, tempo)) in passos.iter().enumerate() {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(*ms))
                .await;
            let seguir = this
                .update(cx, |a, cx| {
                    let Some(te) = a
                        .estado
                        .adaptadores
                        .teste
                        .as_mut()
                        .filter(|t| t.rodando && t.rodada == rodada && t.id == id)
                    else {
                        return false;
                    };
                    te.passos.passos[i].estado = EstadoDoPasso::Feito {
                        tempo: Some((*tempo).into()),
                    };
                    if let Some(p) = te.passos.passos.get_mut(i + 1) {
                        p.estado = EstadoDoPasso::Rodando {
                            tempo: "0 s".into(),
                        };
                    }
                    te.linhas.push(LinhaDeTerminal::new(match i {
                        0 => format!("$ {id}"),
                        1 => tr("ready", "pronto").to_owned(),
                        2 => tr("> reply only: ok", "> responda só: ok").to_owned(),
                        3 => "ok".to_owned(),
                        _ => tr("cost read: US$ 0.002", "custo lido: US$ 0,002").to_owned(),
                    }));
                    if i == 4 {
                        te.rodando = false;
                        te.passos.resultado = Some(ResultadoDoTeste::Passou {
                            titulo: tr("Passed", "Passou").into(),
                            medida: tr("3.4 s · US$ 0.002", "3,4 s · US$ 0,002").into(),
                        });
                        a.estado.adaptadores.atualizar();
                    }
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !seguir {
                return;
            }
        }
    })
    .detach();
}

/// Leva um pedido ao campo do coordenador ("Monte um squad para ", "Edite o squad X: ") com o cursor no fim; o dono
/// completa e manda.
pub fn pedir_ao_coordenador(
    a: &mut Argos,
    texto: &str,
    window: &mut gpui::Window,
    cx: &mut Context<Argos>,
) {
    let campo = a.campo_do_coordenador.clone();
    campo.update(cx, |c, cx| {
        c.definir_texto(texto, window, cx);
        c.focar(window, cx);
    });
    a.estado.teclado = crate::estado::Teclado::CampoDoCoordenador;
    cx.notify();
}

/// A proposta aberta do coordenador que salva o squad `id`, se houver.
fn proposta_do_squad(a: &Argos, id: &str) -> Option<String> {
    a.fonte
        .modelo()
        .propostas
        .iter()
        .find(|p| matches!(&p.proposta, argos_core::proposta::Proposta::SalvarSquad { id: x, .. } if x == id))
        .map(|p| p.id.clone())
}

/// Aprova a proposta de squad: a fonte grava; a planta fica solta esperando a tarefa.
pub fn aprovar_squad(a: &mut Argos, id: &str, cx: &mut Context<Argos>) {
    use crate::telas::squads::Fase;
    if !demo()
        && let Some(p) = proposta_do_squad(a, id)
    {
        a.fonte.enviar(Comando::DecidirProposta {
            proposta: p,
            escolha: argos_core::estado::Escolha::Aceitar,
        });
    }
    let s = &mut a.estado.squads;
    if let Some(Fase::Proposta { manifesto, .. }) = s.fase.clone() {
        if s.manifesto(id).is_none() {
            // A proposta ainda não está na biblioteca: entra como item de leitura até a gravação.
            s.biblioteca.push(argos_core::squad::EntradaBiblioteca {
                id: id.to_owned(),
                escopo: argos_core::proposta::Escopo::Projeto,
                pasta: std::path::PathBuf::new(),
                squad: Ok(argos_core::squad::Squad {
                    manifesto,
                    briefs: Default::default(),
                    pasta: std::path::PathBuf::new(),
                    escopo: argos_core::proposta::Escopo::Projeto,
                }),
                vence_global: false,
            });
        }
        s.fase = Some(Fase::Solto {
            id: id.to_owned(),
            tarefa: String::new(),
        });
        s.atualizar();
    }
    cx.notify();
}

/// Recusa a proposta de squad.
pub fn recusar_squad(a: &mut Argos, id: &str, cx: &mut Context<Argos>) {
    if !demo()
        && let Some(p) = proposta_do_squad(a, id)
    {
        a.fonte.enviar(Comando::DecidirProposta {
            proposta: p,
            escolha: argos_core::estado::Escolha::Cancelar,
        });
        cx.notify();
    }
}

/// Convoca o squad para a tarefa, no diretório do projeto (o balão já mostrou a tarefa, o diretório e o custo
/// estimado). O resultado volta por [`evento`]. Na demo sobe em 1,5 s (a tarefa com "falha" mostra o erro).
pub fn convocar_squad(a: &mut Argos, id: &str, tarefa: &str, cx: &mut Context<Argos>) {
    if !demo() {
        let dir = a
            .estado
            .squads
            .raiz
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        a.fonte.enviar(Comando::Convocar {
            squad: id.to_owned(),
            tarefa: tarefa.to_owned(),
            dir,
        });
        cx.notify();
        return;
    }
    let falha = tarefa.contains("falha") || tarefa.contains("fail");
    let conv = argos_core::squad::novo_id_convocacao(id, chrono::Utc::now().timestamp_millis());
    cx.spawn(async move |this, cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(1500))
            .await;
        let _ = this.update(cx, |a, cx| {
            if falha {
                crate::telas::squads::falhou(
                    a,
                    tr(
                        "one of the agents did not start: gemini-cli did not respond",
                        "um dos agentes não subiu: gemini-cli não respondeu",
                    ),
                    cx,
                );
            } else {
                crate::telas::squads::convocado(a, &conv, cx);
            }
        });
    })
    .detach();
}

/// Tenta falar com o supervisor de novo. Na demo das telas, volta na segunda tentativa.
pub fn reconectar(a: &mut Argos, cx: &mut Context<Argos>) {
    if !demo() {
        a.fonte.enviar(Comando::TentarSupervisor);
        return;
    }
    let agentes = a.estado.barra.agentes;
    cx.spawn(async move |this, cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(600))
            .await;
        let _ = this.update(cx, |a, cx| {
            crate::telas::vazio_erro::reconectado(a, agentes, cx);
        });
    })
    .detach();
}

/// "Recrutar os N de novo" depois que o supervisor morreu: cada um com a mesma sessão quando o adaptador retoma.
pub fn recrutar_encerrados_de_novo(a: &mut Argos, cx: &mut Context<Argos>) {
    if !demo() {
        let pedidos: Vec<_> = a
            .fonte
            .modelo()
            .agentes
            .iter()
            .filter(|x| x.estado().estado.terminal())
            .map(pedido_de_novo)
            .collect();
        for p in pedidos {
            a.fonte.enviar(Comando::Recrutar(p));
        }
        cx.notify();
        return;
    }
    let ids: Vec<String> = a
        .estado
        .foco
        .agentes
        .iter()
        .filter(|x| x.encerrado.is_some())
        .map(|x| x.id.clone())
        .collect();
    for id in ids {
        recrutar_de_novo(a, &id, cx);
    }
}

/// "Usar a cópia de 13h40": a fonte troca o canvas salvo pela última cópia boa.
pub fn usar_copia_do_canvas(a: &mut Argos, cx: &mut Context<Argos>) {
    if !demo() {
        a.fonte.enviar(Comando::RestaurarUltimaBoa);
        cx.notify();
    }
}

/// Eventos da fonte que são das telas: teste de adaptador, recarga, convocação.
pub fn evento(a: &mut Argos, ev: crate::fonte::Evento, cx: &mut Context<Argos>) {
    use crate::fonte::Evento;
    use crate::modelo::{EstadoDoPasso, ResultadoDoTeste};
    use argos_core::protocolo::SituacaoPasso;
    let segundos = |ms: u64| format!("{} s", argos_core::decimal(ms as f64 / 1000.0, 1));
    // O terminal de prova, à parte: as últimas linhas dele vão com cada passo.
    if matches!(ev, Evento::PassoDoTeste { .. } | Evento::FimDoTeste { .. })
        && let Some(te) = a.estado.adaptadores.teste.as_mut()
        && let Some((_, sessao)) = &te.no_supervisor
        && let Some(t) = a.fonte.tela(sessao)
    {
        te.linhas = t
            .ultimas_linhas(12)
            .into_iter()
            .map(crate::modelo::LinhaDeTerminal::new)
            .collect();
    }
    match ev {
        Evento::TesteIniciado {
            adaptador,
            teste,
            sessao,
        } => {
            let pasta = a.fonte.modelo().pasta_estado.join("testes").join(&teste);
            let Some(te) = a
                .estado
                .adaptadores
                .teste
                .as_mut()
                .filter(|t| t.id == adaptador && t.no_supervisor.is_none())
            else {
                return;
            };
            te.no_supervisor = Some((teste.clone(), sessao));
            te.pasta = mapear_casa(&pasta.to_string_lossy());
            // Parado (Esc) antes de o supervisor responder: para lá também, para não gastar à toa.
            if !te.rodando {
                a.fonte.enviar(Comando::PararTeste { teste });
            }
        }
        Evento::PassoDoTeste { teste, passo } => {
            let Some(te) = a
                .estado
                .adaptadores
                .teste
                .as_mut()
                .filter(|t| t.no_supervisor.as_ref().is_some_and(|(x, _)| *x == teste))
            else {
                return;
            };
            let i = passo.indice as usize;
            let Some(p) = te.passos.passos.get_mut(i) else {
                return;
            };
            let base = p.texto.split(':').next().unwrap_or_default().to_owned();
            let tempo = passo.tempo_ms.map(segundos);
            match passo.situacao {
                SituacaoPasso::Rodando => {
                    p.estado = EstadoDoPasso::Rodando {
                        tempo: "0 s".into(),
                    }
                }
                SituacaoPasso::Feito => {
                    p.texto = match &passo.detalhe {
                        Some(d) => format!("{base}: {d}"),
                        None => base,
                    };
                    p.estado = EstadoDoPasso::Feito { tempo };
                }
                SituacaoPasso::NaoTestado => {
                    p.texto = match &passo.detalhe {
                        Some(d) => format!("{base}: {d}"),
                        None => base,
                    };
                    p.estado = EstadoDoPasso::NaoTestado;
                }
                SituacaoPasso::Falhou => {
                    p.estado = EstadoDoPasso::Falhou {
                        tempo,
                        motivo: passo
                            .detalhe
                            .unwrap_or_else(|| tr("failed", "falhou").into()),
                        ultimas_linhas: passo.ultimas,
                    }
                }
            }
            a.estado.adaptadores.atualizar();
        }
        Evento::FimDoTeste {
            teste,
            ok,
            duracao_ms,
            custo_usd,
            mensagem,
        } => {
            let Some(te) = a
                .estado
                .adaptadores
                .teste
                .as_mut()
                .filter(|t| t.no_supervisor.as_ref().is_some_and(|(x, _)| *x == teste))
            else {
                return;
            };
            te.rodando = false;
            let custo = custo_usd.map_or_else(
                || tr("cost not reported", "custo não informado").to_owned(),
                crate::telas::squads::modelo::dinheiro,
            );
            let medida = format!("{} · {custo}", segundos(duracao_ms));
            te.passos.resultado = Some(if ok {
                ResultadoDoTeste::Passou {
                    titulo: format!("{mensagem} · {}", hora_agora()),
                    medida,
                }
            } else {
                ResultadoDoTeste::Falhou {
                    titulo: mensagem,
                    medida,
                }
            });
            a.estado.adaptadores.atualizar();
        }
        Evento::TesteRecusado {
            adaptador,
            mensagem,
        } => {
            if let Some(te) = a
                .estado
                .adaptadores
                .teste
                .as_mut()
                .filter(|t| t.rodando && t.id == adaptador)
            {
                te.rodando = false;
                te.passos.marcar_falha(0, &mensagem, vec![]);
                te.passos.resultado = Some(ResultadoDoTeste::Falhou {
                    titulo: tr("Did not test", "Não testou").into(),
                    medida: tr("nothing ran", "nada rodou").into(),
                });
            }
            a.estado.adaptadores.atualizar();
        }
        Evento::AdaptadorRecarregado { recarga, mensagem } => {
            use argos_core::adaptador::Recarga;
            let s = &mut a.estado.adaptadores;
            let hora = hora_agora();
            match &recarga {
                Recarga::Aplicada { id, .. } => {
                    let vivos = s.contexto.vivos.get(id).copied().unwrap_or(0);
                    s.recarga = crate::telas::adaptadores::recarga_vista(&recarga, vivos, &hora);
                }
                Recarga::Novo { id } | Recarga::Invalida { id, .. } => {
                    s.selecionado = Some(id.clone());
                    s.recarga = None;
                }
                _ => {}
            }
            let _ = mensagem;
        }
        Evento::Convocado { convocacao, .. } => {
            let c = convocacao.unwrap_or_default();
            crate::telas::squads::convocado(a, &c, cx);
        }
        Evento::ConvocacaoFalhou { mensagem, .. } => {
            crate::telas::squads::falhou(a, &mensagem, cx);
        }
        _ => {}
    }
    cx.notify();
}
