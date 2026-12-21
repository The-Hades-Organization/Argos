//! Ponte das telas com a fonte de dados: todo comando que sai do Recrutar, do foco, dos Adaptadores, dos squads e
//! das faixas passa por aqui. Até a fonte entrar, os comandos mudam só o estado local (o que a demo mostra); com a
//! fonte, cada função chama o comando dela. Este é o ponto de troca.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::Context;

use crate::app::Argos;
use crate::modelo::{Estado, EstadoDoAgente};
use crate::telas::recrutar::PedidoDeRecrutar;

static DEMO: AtomicBool = AtomicBool::new(false);

/// Liga o modo demo: os comandos simulam a resposta do supervisor (para as capturas e a revisão de design). Fora da
/// demo e sem a `fonte`, os comandos que precisam do supervisor dizem que ele não está ligado: nada finge funcionar.
pub fn ligar_demo() {
    DEMO.store(true, Ordering::Relaxed);
}

pub fn demo() -> bool {
    DEMO.load(Ordering::Relaxed)
}

/// Motivo mostrado quando um comando precisa do supervisor e ele não está ligado.
pub const SEM_SUPERVISOR: &str = "o supervisor não está ligado; rode `argos serve` e tente de novo";

/// `Enter` no lançador.
pub fn recrutar(a: &mut Argos, p: PedidoDeRecrutar, cx: &mut Context<Argos>) {
    a.estado.recrutar.ultimo_pedido = Some(p);
    cx.notify();
}

/// "Recrutar de novo" (com a mesma sessão quando o adaptador sabe retomar).
pub fn recrutar_de_novo(a: &mut Argos, agente: &str, cx: &mut Context<Argos>) {
    if let Some(ag) = a.estado.foco.agentes.iter_mut().find(|x| x.id == agente) {
        ag.encerrado = None;
        ag.erro = None;
        ag.estado = EstadoDoAgente::new(Estado::Iniciando).com("0 s");
    }
    cx.notify();
}

/// Botão de resposta `i` da pendência do agente (na ordem de `DecisaoVm::respostas`).
pub fn responder(a: &mut Argos, decisao: &str, _i: usize, cx: &mut Context<Argos>) {
    tirar_pendencia(a, decisao);
    cx.notify();
}

/// Opção numerada `i` de uma pergunta ou proposta.
pub fn escolher(a: &mut Argos, decisao: &str, _i: usize, cx: &mut Context<Argos>) {
    tirar_pendencia(a, decisao);
    cx.notify();
}

fn tirar_pendencia(a: &mut Argos, decisao: &str) {
    for ag in &mut a.estado.foco.agentes {
        if ag.pendencia.as_ref().is_some_and(|p| p.id == decisao) {
            ag.pendencia = None;
            ag.estado = EstadoDoAgente::new(Estado::Trabalhando).com("agora");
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
        a.estado.decisao_respondida("agora");
    }
}

/// `Ctrl+Enter` no prompt do foco.
pub fn mandar_prompt(a: &mut Argos, agente: &str, texto: &str, cx: &mut Context<Argos>) {
    if let Some(ag) = a.estado.foco.agentes.iter_mut().find(|x| x.id == agente) {
        ag.linhas.push(crate::modelo::LinhaDeTerminal::new(format!(
            "> {}",
            texto.trim()
        )));
        ag.total_linhas += 1;
    }
    cx.notify();
}

/// Passados os 5 s do dispensar: a sessão fecha.
pub fn dispensar(a: &mut Argos, agente: &str, cx: &mut Context<Argos>) {
    let hora = hora_agora();
    if let Some(ag) = a.estado.foco.agentes.iter_mut().find(|x| x.id == agente) {
        ag.encerrado = Some(("dispensado por você".to_owned(), hora));
        ag.pendencia = None;
    }
    cx.notify();
}

/// Pede a troca de modelo. Na demo, confirma em 3 s, menos para modelos com "lento" no nome (para mostrar o aviso).
pub fn trocar_modelo(_a: &mut Argos, agente: &str, modelo: &str, cx: &mut Context<Argos>) {
    if !demo() || modelo.contains("lento") {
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

/// Um arquivo de adaptador recarregou: a `fonte` avisa o supervisor (as partes que valem na hora chegam aos vivos).
pub fn adaptador_recarregado(_id: &str) {}

/// Roda o teste de um adaptador. Até a `fonte`: na demo o teste é simulado com os cinco passos; fora dela, o
/// primeiro passo falha dizendo que o supervisor não está ligado.
pub fn testar_adaptador(
    _a: &mut Argos,
    id: &str,
    rodada: u64,
    _prazo_s: u64,
    cx: &mut Context<Argos>,
) {
    use crate::modelo::{EstadoDoPasso, LinhaDeTerminal, ResultadoDoTeste};
    let id = id.to_owned();
    if !demo() {
        if let Some(te) = _a
            .estado
            .adaptadores
            .teste
            .as_mut()
            .filter(|t| t.rodada == rodada)
        {
            te.rodando = false;
            te.passos.marcar_falha(0, SEM_SUPERVISOR, vec![]);
            te.passos.resultado = Some(ResultadoDoTeste::Falhou {
                titulo: "Não testou".into(),
                medida: "nada foi gravado".into(),
            });
        }
        _a.estado.adaptadores.atualizar();
        return;
    }
    cx.spawn(async move |this, cx| {
        let passos: [(&str, u64, &str); 5] = [
            ("Iniciou o processo", 400, "0,4 s"),
            ("Sinal de pronto", 1200, "1,2 s"),
            ("Mandou o prompt de prova", 500, "0,5 s"),
            ("Leu o estado", 900, "0,9 s"),
            ("Leu custo e contexto", 400, "0,4 s"),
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
                        1 => "pronto".to_owned(),
                        2 => "> responda só: ok".to_owned(),
                        3 => "ok".to_owned(),
                        _ => "custo lido: US$ 0,002".to_owned(),
                    }));
                    if i == 4 {
                        te.rodando = false;
                        te.passos.resultado = Some(ResultadoDoTeste::Passou {
                            titulo: "Passou".into(),
                            medida: "3,4 s · US$ 0,002".into(),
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

/// Aprova a proposta de squad. Até a `fonte`, só solta a planta esperando a tarefa (sem gravar).
pub fn aprovar_squad(a: &mut Argos, id: &str, cx: &mut Context<Argos>) {
    use crate::telas::squads::Fase;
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
pub fn recusar_squad(_a: &mut Argos, _id: &str, _cx: &mut Context<Argos>) {}

/// Convoca o squad para a tarefa. Até a `fonte`: na demo sobe em 1,5 s (a tarefa com "falha" mostra o erro); fora
/// dela, o balão diz que o supervisor não está ligado.
pub fn convocar_squad(a: &mut Argos, id: &str, tarefa: &str, cx: &mut Context<Argos>) {
    if !demo() {
        crate::telas::squads::falhou(a, SEM_SUPERVISOR, cx);
        return;
    }
    let falha = tarefa.contains("falha");
    let conv = argos_core::squad::novo_id_convocacao(id, chrono::Utc::now().timestamp_millis());
    cx.spawn(async move |this, cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(1500))
            .await;
        let _ = this.update(cx, |a, cx| {
            if falha {
                crate::telas::squads::falhou(
                    a,
                    "um dos agentes não subiu: gemini-cli não respondeu",
                    cx,
                );
            } else {
                crate::telas::squads::convocado(a, &conv, cx);
            }
        });
    })
    .detach();
}

/// Tenta falar com o supervisor de novo. Até a `fonte`: na demo, volta na segunda tentativa.
pub fn reconectar(a: &mut Argos, cx: &mut Context<Argos>) {
    if !demo() {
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

/// "Usar a cópia de 13h40": a `fonte` troca o canvas salvo pela última cópia boa.
pub fn usar_copia_do_canvas(_a: &mut Argos, _cx: &mut Context<Argos>) {}
