//! As telas da área principal. Cada arquivo guarda o seu estado (dentro de [`crate::estado::EstadoDoApp`]) e
//! desenha a sua área. Divisão de trabalho: `canvas` (com nó, coluna e decisões) fica com um agente; `recrutar`,
//! `foco`, `adaptadores`, `vazio_erro`, `squads` e `historico` com outro.

pub mod adaptadores;
pub mod canvas;
pub mod demo;
pub mod foco;
pub mod historico;
pub mod ponte;
pub mod recrutar;
pub mod settings;
pub mod squads;
pub mod vazio_erro;

use gpui::{Context, Div, InteractiveElement, Stateful};

use crate::acoes::*;
use crate::app::Argos;
use crate::estado::Area;

/// O que as telas leem ao abrir a janela (tudo fora da thread de UI): o que o foco lembra, os adaptadores e o
/// work root. Com `ARGOS_DEMO_TELAS=<cenário>`, carrega a demo das telas no próximo quadro.
pub fn iniciar(cx: &mut Context<Argos>) {
    foco::carregar_lembrado(cx);
    let pedido = std::env::var("ARGOS_DEMO_TELAS").ok();
    // `fonte-<área>` abre a área sobre a fonte de verdade (a do `--demo`), sem a demo das telas: para conferir a ponte.
    let area_da_fonte = pedido
        .as_deref()
        .and_then(|c| c.strip_prefix("fonte-"))
        .map(str::to_owned);
    let cenario = pedido.filter(|_| area_da_fonte.is_none());
    if cenario.is_none() {
        // O retrato da fonte chega às telas a cada mudança; as faixas do sistema são da moldura.
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |a, cx| {
                cx.observe_self(ponte::sincronizar).detach();
                ponte::sincronizar(a, cx);
                cx.notify();
            });
            let Some(area) = area_da_fonte else {
                return;
            };
            cx.background_executor()
                .timer(std::time::Duration::from_millis(400))
                .await;
            cx.update(|cx| {
                if let Some(w) = cx.active_window().or_else(|| cx.windows().first().cloned()) {
                    let _ = w.update(cx, |_, window, cx| {
                        if let Some(e) = this.upgrade() {
                            e.update(cx, |a, cx| demo::abrir_sobre_a_fonte(a, &area, window, cx));
                        }
                    });
                }
            });
        })
        .detach();
    }
    if let Some(c) = cenario {
        ponte::ligar_demo();
        adaptadores::carregar(cx);
        vazio_erro::conferir_work_root(cx);
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |_, cx| cx.notify());
            cx.background_executor()
                .timer(std::time::Duration::from_millis(400))
                .await;
            cx.update(|cx| {
                if let Some(w) = cx.active_window().or_else(|| cx.windows().first().cloned()) {
                    let _ = w.update(cx, |_, window, cx| {
                        if let Some(e) = this.upgrade() {
                            e.update(cx, |a, cx| demo::aplicar(a, &c, window, cx));
                        }
                    });
                }
            });
        })
        .detach();
    }
}

/// Liga as teclas das telas (Recrutar, foco, Adaptadores, Squads) na raiz da janela. Vem antes dos ouvintes da
/// moldura: o que a tela não usa segue adiante com `cx.propagate()`.
pub fn ligar_acoes(raiz: Stateful<Div>, cx: &mut Context<Argos>) -> Stateful<Div> {
    raiz.on_key_down(
        cx.listener(|a: &mut Argos, ev: &gpui::KeyDownEvent, window, cx| {
            // Arrows: the list of adapters, the rows and choices of Settings.
            if a.estado.teclado != crate::estado::Teclado::Argos || a.estado.recrutar.aberto {
                return;
            }
            let k = &ev.keystroke;
            if k.modifiers.control || k.modifiers.alt || k.modifiers.platform {
                return;
            }
            match (a.estado.area, k.key.as_str()) {
                (Area::Adaptadores, "up") => adaptadores::mover(a, -1, cx),
                (Area::Adaptadores, "down") => adaptadores::mover(a, 1, cx),
                (Area::Settings, "up") => settings::move_row(a, -1, cx),
                (Area::Settings, "down") => settings::move_row(a, 1, cx),
                (Area::Settings, "left") => settings::move_choice(a, -1, window, cx),
                (Area::Settings, "right") => settings::move_choice(a, 1, window, cx),
                _ => return,
            }
            cx.stop_propagation();
        }),
    )
    .on_action(cx.listener(|a: &mut Argos, _: &Recrutar, window, cx| {
        recrutar::abrir(a, window, cx);
    }))
    .on_action(cx.listener(|a: &mut Argos, _: &Voltar, window, cx| {
        let tratou = match a.estado.area {
            Area::Foco => foco::esc(a, window, cx),
            Area::Adaptadores => adaptadores::esc(a, cx),
            Area::Squads => squads::esc(a, cx),
            Area::Historico => historico::esc(a, window, cx),
            _ => false,
        };
        if !tratou {
            cx.propagate();
        }
    }))
    .on_action(cx.listener(|a: &mut Argos, _: &RecolherSessao, _, cx| {
        foco::alternar_sessao(a, cx);
    }))
    .on_action(cx.listener(|a: &mut Argos, _: &RecolherPendencia, _, cx| {
        foco::alternar_pendencia(a, cx);
    }))
    .on_action(cx.listener(|a: &mut Argos, _: &Dispensar, _, cx| {
        foco::dispensar(a, cx);
    }))
    .on_action(cx.listener(|a: &mut Argos, _: &BuscarNaSaida, window, cx| {
        foco::abrir_busca(a, window, cx);
    }))
    .on_action(cx.listener(|a: &mut Argos, _: &PromptNoNo, window, cx| {
        if a.estado.area == Area::Foco {
            foco::abrir_prompt(a, window, cx);
        } else {
            cx.propagate();
        }
    }))
    .on_action(cx.listener(|a: &mut Argos, _: &ProximaDecisao, _, cx| {
        if a.estado.area == Area::Adaptadores {
            adaptadores::mover(a, 1, cx);
            return;
        }
        if squads::mover(a, 1, cx) {
            return;
        }
        if a.estado.area == Area::Foco && a.estado.foco.troca.is_some() {
            foco::mover_no_menu(a, 1, cx);
            return;
        }
        if a.estado.area == Area::Foco {
            a.estado.proxima_decisao();
            foco::seguir_a_decisao(a, cx);
        } else {
            cx.propagate();
        }
    }))
    .on_action(cx.listener(|a: &mut Argos, _: &DecisaoAnterior, _, cx| {
        if a.estado.area == Area::Adaptadores {
            adaptadores::mover(a, -1, cx);
            return;
        }
        if squads::mover(a, -1, cx) {
            return;
        }
        if a.estado.area == Area::Foco && a.estado.foco.troca.is_some() {
            foco::mover_no_menu(a, -1, cx);
            return;
        }
        if a.estado.area == Area::Foco {
            a.estado.decisao_anterior();
            foco::seguir_a_decisao(a, cx);
        } else {
            cx.propagate();
        }
    }))
    .on_action(
        cx.listener(|a: &mut Argos, _: &AceitarRecomendada, window, cx| {
            // Enter on a button that Tab reached is of that button. Fields of text send it on their own.
            if !gpui::Focusable::focus_handle(a, cx).is_focused(window) {
                cx.propagate();
                return;
            }
            let tratou = match a.estado.area {
                Area::Foco => foco::escolher_no_menu(a, window, cx),
                Area::Squads => squads::enter(a, window, cx),
                _ => false,
            };
            if !tratou && !vazio_erro::enter_na_faixa(a, window, cx) {
                cx.propagate();
            }
        }),
    )
    .on_action(cx.listener(|a: &mut Argos, _: &AbrirArquivo, _, cx| {
        adaptadores::abrir_arquivo(a, cx);
    }))
    .on_action(cx.listener(|a: &mut Argos, _: &TestarAdaptador, _, cx| {
        adaptadores::testar(a, cx);
    }))
    .on_action(
        cx.listener(|a: &mut Argos, _: &PaletaDeSquads, window, cx| {
            squads::alternar_paleta(a, window, cx);
        }),
    )
    .on_action(cx.listener(|a: &mut Argos, _: &DobrarSquad, _, cx| {
        squads::dobrar(a, cx);
    }))
}

/// Waiting mark of the screens. See [`crate::componentes::comum::giro`].
pub fn giro(id: impl Into<gpui::ElementId>, tamanho: f32, cor: gpui::Hsla) -> gpui::AnyElement {
    crate::componentes::comum::giro(id, tamanho, cor)
}
