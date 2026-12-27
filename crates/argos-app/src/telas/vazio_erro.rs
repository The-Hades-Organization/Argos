//! Vazio e erro: as telas que ocupam a área inteira (supervisor que não subiu) e as faixas do sistema no topo da
//! área: supervisor que não responde (tenta de novo a cada 5 s), supervisor que morreu (recrutar de novo com a mesma
//! sessão), reconectado (verde por 5 s), canvas salvo ilegível (os vivos lado a lado, sem gravar por cima, com a
//! última cópia boa) e sem work root ("Criar em <caminho>", que cria a pasta pela regra do Hades-Core).

use argos_core::tr;
use argos_core::trf;
use std::path::PathBuf;
use std::time::Duration;

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::app::Argos;
use crate::componentes::Vazio;
use crate::modelo::{FaixaVm, TomDaFaixa, VazioVm};

/// Centraliza um vazio (ou falha) na área.
pub fn centralizado(el: impl IntoElement) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.0))
        .child(el)
        .into_any_element()
}

/// O supervisor não subiu: a tela inteira explica e oferece Tentar de novo.
pub fn supervisor_nao_subiu(motivo: &str, log: &str) -> AnyElement {
    centralizado(Vazio::new(
        "falha-supervisor",
        &VazioVm::Falha {
            titulo: tr("The supervisor did not start", "O supervisor não subiu").into(),
            texto: tr("Without it, Argos does not start terminals or read the state of the agents. Nothing was lost: the saved canvas opens when it starts.", "Sem ele, o Argos não inicia terminais nem lê o estado dos agentes. Nada foi perdido: o canvas salvo abre quando ele subir.").into(),
            motivo: motivo.into(),
            log: log.into(),
        },
    ))
}

/// Intervalo entre tentativas de reconectar.
pub const RECONECTAR_S: u64 = 5;
/// Quanto a faixa verde de "Reconectado" fica.
pub const RECONECTADO_S: u64 = 5;

/// Um problema do sistema que pede faixa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problema {
    /// O supervisor parou de responder; os agentes seguem nele. `proxima_s` conta até a próxima tentativa.
    SupervisorNaoResponde { desde: String, proxima_s: u64 },
    /// O supervisor morreu e levou os agentes; já voltou.
    SupervisorMorreu {
        hora: String,
        encerrados: u32,
        /// Quantos retomam a sessão (o adaptador declara como).
        retomam: u32,
        /// Os que começam do zero, pelo nome do tipo ("o shell").
        do_zero: Vec<String>,
        causa: Option<String>,
    },
    /// Voltou depois de não responder.
    Reconectado { hora: String, agentes: u32 },
    /// O canvas salvo não abriu.
    CanvasIlegivel {
        caminho: String,
        motivo: String,
        vivos: u32,
        /// Hora da última cópia boa, se houver.
        copia: Option<String>,
    },
    /// Sem a pasta do Hades-Core.
    SemWorkRoot { sugerido: String },
    /// "Criar" falhou.
    WorkRootFalhou { caminho: String, erro: String },
    /// Pasta criada; some em 5 s.
    WorkRootCriado { caminho: String },
}

fn numero(n: u32) -> String {
    match n {
        1 => tr("one", "um").into(),
        2 => tr("two", "dois").into(),
        3 => tr("three", "três").into(),
        4 => tr("four", "quatro").into(),
        n => n.to_string(),
    }
}

fn maiuscula(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

impl Problema {
    /// A faixa, com o texto da tela 6 da proposta.
    pub fn faixa(&self) -> FaixaVm {
        match self {
            Problema::SupervisorNaoResponde { desde, proxima_s } => FaixaVm::new(
                TomDaFaixa::Erro,
                trf!("The supervisor has not responded since {desde}.", "O supervisor não responde desde {desde}."),
            )
            .texto(tr(" The agents keep running in it; what you see is the last state.", " Os agentes seguem rodando nele; o que você vê é o último estado."))
            .complemento(if *proxima_s == 0 {
                tr("trying now", "tentando agora").to_owned()
            } else {
                trf!("next try in {proxima_s} s", "próxima tentativa em {proxima_s} s")
            })
            .acao(tr("Try again", "Tentar de novo")),
            Problema::SupervisorMorreu {
                hora,
                encerrados,
                retomam,
                do_zero,
                causa,
            } => {
                let os = if *encerrados == 1 {
                    tr("the agent", "o agente").to_owned()
                } else {
                    trf!("the {encerrados} agents", "os {encerrados} agentes")
                };
                let mut texto = tr(" It is already back.", " Ele já voltou.").to_owned();
                match (*retomam, do_zero.as_slice()) {
                    (0, _) => texto.push_str(
                        tr(" None of them resumes its session: recruiting again starts from scratch.", " Nenhum deles retoma a sessão: recrutar de novo começa do zero."),
                    ),
                    (r, []) if r == *encerrados => {
                        texto.push_str(tr(" All of them resume their sessions where they stopped.", " Todos retomam a sessão onde pararam."))
                    }
                    (r, z) => {
                        texto.push_str(&trf!(
                            " {} {};",
                            " {} {};",
                            maiuscula(&numero(r)),
                            if r == 1 {
                                tr("resumes where it stopped", "retoma a sessão onde parou")
                            } else {
                                tr("resume where they stopped", "retomam a sessão onde pararam")
                            }
                        ));
                        let quem = z.join(", ");
                        texto.push_str(&trf!(
                            " {quem} {} from scratch.",
                            " {quem} {} do zero.",
                            if z.len() == 1 {
                                tr("starts", "começa")
                            } else {
                                tr("start", "começam")
                            }
                        ));
                    }
                }
                let mut f = FaixaVm::new(
                    TomDaFaixa::Aviso,
                    trf!("The supervisor stopped at {hora} and ended {os}.", "O supervisor parou às {hora} e encerrou {os}."),
                )
                .texto(texto);
                if let Some(c) = causa {
                    f = f.texto(trf!(" Cause in the log: {c}.", " Causa no log: {c}."));
                }
                f.acao(if *encerrados == 1 {
                    tr("Recruit again", "Recrutar de novo").to_owned()
                } else {
                    trf!("Recruit the {encerrados} again", "Recrutar os {encerrados} de novo")
                })
            }
            Problema::Reconectado { hora, agentes } => {
                FaixaVm::new(TomDaFaixa::Sucesso, trf!("Reconnected at {hora}.", "Reconectado às {hora}.")).texto(
                    match agentes {
                        0 => tr(" Nothing was lost.", " Nada se perdeu.").to_owned(),
                        1 => tr(" Nothing was lost: the agent kept running.", " Nada se perdeu: o agente seguiu rodando.").to_owned(),
                        n => trf!(" Nothing was lost: the {n} agents kept running.", " Nada se perdeu: os {n} agentes seguiram rodando."),
                    },
                )
            }
            Problema::CanvasIlegivel {
                caminho,
                motivo,
                vivos,
                copia,
            } => {
                let vivos_ = match vivos {
                    0 => tr(" No live agent now;", " Nenhum agente vivo agora;").to_owned(),
                    1 => tr(" The live agent appears on the canvas;", " O agente vivo aparece no canvas;").to_owned(),
                    n => trf!(" The {n} agents are alive and appear side by side;", " Os {n} agentes estão vivos e aparecem lado a lado;"),
                };
                let mut f = FaixaVm::new(TomDaFaixa::Erro, tr("The saved canvas did not open:", "O canvas salvo não abriu:"))
                    .texto(" ")
                    .caminho(caminho.clone())
                    .texto(trf!(
                        " {motivo}.{vivos_} rooms, notes and positions come back with the file. Until then, Argos does not write over it.", " {motivo}.{vivos_} salas, notas e posições voltam com o arquivo. Até lá, o Argos não grava por cima dele."
                    ));
                f = match copia {
                    Some(h) => f.acao(trf!("Use the copy from {h}", "Usar a cópia de {h}")),
                    None => f.acao(tr("Open the folder", "Abrir a pasta")),
                };
                f
            }
            Problema::SemWorkRoot { sugerido } => FaixaVm::new(
                TomDaFaixa::Aviso,
                tr("No Hades-Core:", "Sem o Hades-Core:"),
            )
            .texto(tr(" the loop and the panel do not see these agents, and the state comes without the journal.", " o loop e o painel não enxergam estes agentes, e o estado vem sem o diário."))
            .acao(trf!("Create in {sugerido}", "Criar em {sugerido}")),
            Problema::WorkRootFalhou { caminho, erro } => FaixaVm::new(
                TomDaFaixa::Erro,
                tr("Could not create the Hades-Core folder:", "Não deu para criar a pasta do Hades-Core:"),
            )
            .texto(" ")
            .caminho(caminho.clone())
            .texto(format!(" {erro}."))
            .acao(tr("Try again", "Tentar de novo")),
            Problema::WorkRootCriado { caminho } => {
                FaixaVm::new(TomDaFaixa::Sucesso, tr("Hades-Core ready in", "Hades-Core pronto em"))
                    .texto(" ")
                    .caminho(caminho.clone())
                    .texto(
                        tr(". The journal and the registry work from now on, without restarting the agents.", ". O diário e o registro passam a valer agora, sem reiniciar os agentes."),
                    )
            }
        }
    }

    fn chave(&self) -> u8 {
        match self {
            Problema::SupervisorNaoResponde { .. } | Problema::Reconectado { .. } => 0,
            Problema::SupervisorMorreu { .. } => 1,
            Problema::CanvasIlegivel { .. } => 2,
            Problema::SemWorkRoot { .. }
            | Problema::WorkRootFalhou { .. }
            | Problema::WorkRootCriado { .. } => 3,
        }
    }
}

/// O estado do sistema visto pelas faixas.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EstadoDoSistema {
    pub problemas: Vec<Problema>,
    /// Faixas postas por este módulo em `EstadoDoApp::faixas` (para tirar sem mexer nas dos outros).
    pub postas: Vec<FaixaVm>,
    /// Caminho do work root sugerido (para "Criar").
    pub work_root: Option<PathBuf>,
}

impl EstadoDoSistema {
    /// Põe ou troca o problema do mesmo tipo.
    pub fn por(&mut self, p: Problema) {
        let k = p.chave();
        self.problemas.retain(|x| x.chave() != k);
        self.problemas.push(p);
    }

    pub fn tirar(&mut self, f: impl Fn(&Problema) -> bool) {
        self.problemas.retain(|x| !f(x));
    }

    /// Um segundo passou na contagem da reconexão. Devolve `true` quando chegou a hora de tentar.
    pub fn tique(&mut self) -> bool {
        for p in &mut self.problemas {
            if let Problema::SupervisorNaoResponde { proxima_s, .. } = p {
                if *proxima_s <= 1 {
                    *proxima_s = RECONECTAR_S;
                    return true;
                }
                *proxima_s -= 1;
            }
        }
        false
    }

    /// O problema cuja faixa está à vista (a mais grave).
    pub fn visivel(&self) -> Option<&Problema> {
        self.problemas
            .iter()
            .rev()
            .max_by_key(|p| p.faixa().tom.gravidade())
    }
}

/// Troca as faixas deste módulo em `faixas` pelas atuais.
pub fn sincronizar(s: &mut EstadoDoSistema, faixas: &mut Vec<FaixaVm>) {
    for f in &s.postas {
        if let Some(i) = faixas.iter().position(|x| x == f) {
            faixas.remove(i);
        }
    }
    s.postas = s.problemas.iter().map(Problema::faixa).collect();
    faixas.extend(s.postas.iter().cloned());
}

fn aplicar(a: &mut Argos, cx: &mut Context<Argos>) {
    let e = &mut a.estado;
    sincronizar(&mut e.sistema, &mut e.faixas);
    cx.notify();
}

/// Põe um problema e atualiza as faixas.
pub fn por(a: &mut Argos, p: Problema, cx: &mut Context<Argos>) {
    let reconexao = matches!(p, Problema::SupervisorNaoResponde { .. })
        && !a
            .estado
            .sistema
            .problemas
            .iter()
            .any(|x| matches!(x, Problema::SupervisorNaoResponde { .. }));
    a.estado.sistema.por(p);
    aplicar(a, cx);
    if reconexao {
        reconectar_em_laco(cx);
    }
}

/// Confere o work root fora da thread de UI; sem ele, a faixa amarela.
pub fn conferir_work_root(cx: &mut Context<Argos>) {
    cx.spawn(async move |this, cx| {
        let w = cx
            .background_executor()
            .spawn(async move { argos_core::caminhos::work_root(&hades_core::Env::from_process()) })
            .await;
        if let argos_core::caminhos::WorkRoot::Ausente { sugerido } = w {
            let _ = this.update(cx, |a, cx| {
                a.estado.sistema.work_root = Some(sugerido.clone());
                por(
                    a,
                    Problema::SemWorkRoot {
                        sugerido: abreviar_casa(&sugerido),
                    },
                    cx,
                );
            });
        }
    })
    .detach();
}

fn abreviar_casa(p: &std::path::Path) -> String {
    let s = p.display().to_string();
    match std::env::var("HOME") {
        Ok(h) if !h.is_empty() && s.starts_with(&h) => format!("~{}", &s[h.len()..]),
        _ => s,
    }
}

fn criar_work_root(a: &mut Argos, cx: &mut Context<Argos>) {
    let sugerido = a.estado.sistema.work_root.clone();
    cx.spawn(async move |this, cx| {
        let r = cx
            .background_executor()
            .spawn(async move {
                argos_core::caminhos::criar_work_root(&hades_core::Env::from_process())
            })
            .await;
        let _ = this.update(cx, |a, cx| match r {
            Ok(p) => {
                por(
                    a,
                    Problema::WorkRootCriado {
                        caminho: abreviar_casa(&p),
                    },
                    cx,
                );
                sumir_depois(cx, |p| matches!(p, Problema::WorkRootCriado { .. }));
            }
            Err(e) => por(
                a,
                Problema::WorkRootFalhou {
                    caminho: sugerido.as_deref().map(abreviar_casa).unwrap_or_default(),
                    erro: e.to_string(),
                },
                cx,
            ),
        });
    })
    .detach();
}

fn sumir_depois(cx: &mut Context<Argos>, qual: fn(&Problema) -> bool) {
    cx.spawn(async move |this, cx| {
        cx.background_executor()
            .timer(Duration::from_secs(RECONECTADO_S))
            .await;
        let _ = this.update(cx, |a, cx| {
            a.estado.sistema.tirar(qual);
            aplicar(a, cx);
        });
    })
    .detach();
}

/// Conta os segundos da faixa "não responde" e tenta reconectar a cada 5 s, enquanto ela existir.
fn reconectar_em_laco(cx: &mut Context<Argos>) {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let seguir = this
                .update(cx, |a, cx| {
                    let ainda = a
                        .estado
                        .sistema
                        .problemas
                        .iter()
                        .any(|p| matches!(p, Problema::SupervisorNaoResponde { .. }));
                    if !ainda {
                        return false;
                    }
                    if a.estado.sistema.tique() {
                        crate::telas::ponte::reconectar(a, cx);
                    }
                    aplicar(a, cx);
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

/// O supervisor voltou: a faixa vermelha vira verde por 5 s.
pub fn reconectado(a: &mut Argos, agentes: u32, cx: &mut Context<Argos>) {
    a.estado
        .sistema
        .tirar(|p| matches!(p, Problema::SupervisorNaoResponde { .. }));
    a.estado.sistema.por(Problema::Reconectado {
        hora: crate::telas::ponte::hora_agora(),
        agentes,
    });
    aplicar(a, cx);
    sumir_depois(cx, |p| matches!(p, Problema::Reconectado { .. }));
}

/// A ação principal da faixa à vista. Devolve `true` quando a faixa era deste módulo.
pub fn agir_na_faixa(a: &mut Argos, _window: &mut Window, cx: &mut Context<Argos>) -> bool {
    let visivel_do_app = a.estado.faixa_visivel().cloned();
    let Some(p) = a.estado.sistema.visivel().cloned() else {
        return false;
    };
    if visivel_do_app.as_ref() != Some(&p.faixa()) {
        return false;
    }
    match p {
        Problema::SupervisorNaoResponde { .. } => {
            for x in &mut a.estado.sistema.problemas {
                if let Problema::SupervisorNaoResponde { proxima_s, .. } = x {
                    *proxima_s = 0;
                }
            }
            aplicar(a, cx);
            crate::telas::ponte::reconectar(a, cx);
            for x in &mut a.estado.sistema.problemas {
                if let Problema::SupervisorNaoResponde { proxima_s, .. } = x {
                    *proxima_s = RECONECTAR_S;
                }
            }
        }
        Problema::SupervisorMorreu { .. } => {
            crate::telas::ponte::recrutar_encerrados_de_novo(a, cx);
            a.estado
                .sistema
                .tirar(|p| matches!(p, Problema::SupervisorMorreu { .. }));
            aplicar(a, cx);
        }
        Problema::CanvasIlegivel { .. } => {
            crate::telas::ponte::usar_copia_do_canvas(a, cx);
        }
        Problema::SemWorkRoot { .. } | Problema::WorkRootFalhou { .. } => criar_work_root(a, cx),
        Problema::Reconectado { .. } | Problema::WorkRootCriado { .. } => return false,
    }
    true
}

/// `Enter` com a faixa do sistema à vista e o teclado no Argos.
pub fn enter_na_faixa(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) -> bool {
    if a.estado.teclado != crate::estado::Teclado::Argos {
        return false;
    }
    agir_na_faixa(a, window, cx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelo::decisao::texto_plano;

    #[test]
    fn nao_responde_conta_e_tenta_a_cada_5_s() {
        let mut s = EstadoDoSistema::default();
        s.por(Problema::SupervisorNaoResponde {
            desde: "14h31".into(),
            proxima_s: 3,
        });
        let f = s.visivel().unwrap().faixa();
        assert_eq!(f.titulo, "O supervisor não responde desde 14h31.");
        assert_eq!(f.complemento.as_deref(), Some("próxima tentativa em 3 s"));
        assert_eq!(f.acao.as_deref(), Some("Tentar de novo"));
        assert!(!s.tique());
        assert!(!s.tique());
        assert!(s.tique(), "no terceiro segundo tenta");
        assert_eq!(
            s.problemas[0],
            Problema::SupervisorNaoResponde {
                desde: "14h31".into(),
                proxima_s: RECONECTAR_S
            }
        );
    }

    #[test]
    fn morreu_diz_quem_retoma() {
        let f = Problema::SupervisorMorreu {
            hora: "14h31".into(),
            encerrados: 4,
            retomam: 3,
            do_zero: vec!["o shell".into()],
            causa: Some("sem memória (OOM)".into()),
        }
        .faixa();
        assert_eq!(
            f.titulo,
            "O supervisor parou às 14h31 e encerrou os 4 agentes."
        );
        assert_eq!(
            texto_plano(&f.texto),
            " Ele já voltou. Três retomam a sessão onde pararam; o shell começa do zero. Causa no log: sem memória (OOM)."
        );
        assert_eq!(f.acao.as_deref(), Some("Recrutar os 4 de novo"));
    }

    #[test]
    fn canvas_ilegivel_oferece_a_copia_e_nao_grava() {
        let f = Problema::CanvasIlegivel {
            caminho: "~/.config/argos/canvas.json".into(),
            motivo: "não é JSON válido na linha 3".into(),
            vivos: 4,
            copia: Some("13h40".into()),
        }
        .faixa();
        assert_eq!(f.tom, TomDaFaixa::Erro);
        assert!(texto_plano(&f.texto).contains("o Argos não grava por cima dele"));
        assert_eq!(f.acao.as_deref(), Some("Usar a cópia de 13h40"));
    }

    #[test]
    fn sincronizar_troca_so_as_faixas_deste_modulo() {
        let de_fora = FaixaVm::new(TomDaFaixa::Info, "Outra");
        let mut faixas = vec![de_fora.clone()];
        let mut s = EstadoDoSistema::default();
        s.por(Problema::SemWorkRoot {
            sugerido: "~/.hades".into(),
        });
        sincronizar(&mut s, &mut faixas);
        assert_eq!(faixas.len(), 2);
        assert_eq!(faixas[1].acao.as_deref(), Some("Criar em ~/.hades"));
        s.por(Problema::WorkRootCriado {
            caminho: "~/.hades".into(),
        });
        sincronizar(&mut s, &mut faixas);
        assert_eq!(faixas.len(), 2, "o criado troca o sem work root");
        assert_eq!(faixas[0], de_fora);
        assert_eq!(faixas[1].tom, TomDaFaixa::Sucesso);
        s.tirar(|_| true);
        sincronizar(&mut s, &mut faixas);
        assert_eq!(faixas, vec![de_fora]);
    }

    #[test]
    fn reconectado_e_verde() {
        let f = Problema::Reconectado {
            hora: "14h33".into(),
            agentes: 4,
        }
        .faixa();
        assert_eq!(f.tom, TomDaFaixa::Sucesso);
        assert_eq!(
            texto_plano(&f.texto),
            " Nada se perdeu: os 4 agentes seguiram rodando."
        );
    }
}
