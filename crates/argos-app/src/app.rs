//! A janela do Argos: trilho | coluna do coordenador | área trocável (com a camada de faixas no topo e a camada
//! flutuante), e a barra de estado no pé.

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyContext, ParentElement, Render, Styled, Subscription, Window, div, px,
};

use crate::acoes::{self, *};
use crate::componentes::{
    BarraDeEstado, Campo, CampoDePrompt, ColunaDoCoordenador, Destino, Entrada, EventoDoPrompt,
    Faixa, Trilho,
};
use crate::estado::{Area, EstadoDoApp, Teclado};
use crate::telas;
use crate::tema::{self, fonte, tema, tipo};

pub struct Argos {
    pub estado: EstadoDoApp,
    /// De onde vêm os dados (supervisor ou demo).
    pub fonte: Box<dyn crate::fonte::Fonte>,
    pub(crate) campo_do_coordenador: Entity<CampoDePrompt>,
    foco: FocusHandle,
    _assinaturas: Vec<Subscription>,
}

impl Argos {
    pub fn new(
        estado: EstadoDoApp,
        fonte: Box<dyn crate::fonte::Fonte>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let campo = cx.new(|cx| {
            CampoDePrompt::new(
                "Peça ao time: recrutar, enquadrar, dispensar",
                6,
                window,
                cx,
            )
        });
        let assinatura = cx.subscribe_in(
            &campo,
            window,
            |this, _, ev: &EventoDoPrompt, window, cx| {
                match ev {
                    EventoDoPrompt::Fechar => {
                        this.estado.teclado = Teclado::Argos;
                        window.focus(&this.foco, cx);
                    }
                    // O envio ao coordenador entra com o núcleo; por ora o campo só esvazia.
                    EventoDoPrompt::Enviar(_) => {}
                    _ => {}
                }
                cx.notify();
            },
        );
        let foco = cx.focus_handle();
        window.focus(&foco, cx);
        telas::iniciar(cx);
        let mut estado = estado;
        {
            let m = fonte.modelo();
            estado.canvas.agentes = m
                .agentes
                .iter()
                .map(|a| crate::fonte::mapear::no_de_agente(a, m))
                .collect();
        }
        Self {
            estado,
            fonte,
            campo_do_coordenador: campo,
            foco,
            _assinaturas: vec![assinatura],
        }
    }

    fn ir(&mut self, d: Destino, window: &mut Window, cx: &mut Context<Self>) {
        if self.estado.ir_para(d) {
            window.focus(&self.foco, cx);
            cx.notify();
        }
    }

    fn escolher_opcao(&mut self, n: usize, cx: &mut Context<Self>) {
        // A resposta ao agente entra com o núcleo; aqui só a seleção da opção existe.
        let _ = n;
        cx.notify();
    }

    fn contexto_de_teclas(&self) -> KeyContext {
        let mut k = KeyContext::default();
        k.add(acoes::CONTEXTO);
        k.add(self.estado.area.contexto());
        k
    }
}

impl Focusable for Argos {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.foco.clone()
    }
}

impl Render for Argos {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tema(cx);
        let estado = &self.estado;
        let eu = cx.entity().downgrade();
        let trilho =
            Trilho::new(estado.area.destino(), estado.esperando()).ao_ir(move |d, _, w, cx| {
                if let Some(e) = eu.upgrade() {
                    e.update(cx, |a, cx| a.ir(d, w, cx));
                }
            });

        let campo = Campo::new(
            Entrada::Prompt(self.campo_do_coordenador.clone()),
            "Peça ao time",
        )
        .icone(hades_ui::IconName::MessagesSquare);
        let campo = match &estado.coluna.erro_do_coordenador {
            Some(e) => campo.desativado(e.clone()),
            None => campo,
        };
        let coluna = ColunaDoCoordenador::new(&estado.coluna)
            .campo(campo)
            .em_foco(estado.decisao_em_foco)
            .ao_abrir({
                let eu = cx.entity().downgrade();
                move |i, _, _, cx| {
                    if let Some(e) = eu.upgrade() {
                        e.update(cx, |a, cx| {
                            a.estado.coluna.aberta = i;
                            cx.notify();
                        });
                    }
                }
            });

        let conteudo = match estado.area {
            Area::Canvas => telas::canvas::render(estado, window, cx),
            Area::Foco => telas::foco::render(estado, window, cx),
            Area::Adaptadores => telas::adaptadores::render(estado, window, cx),
            Area::Historico => telas::historico::render(estado, window, cx),
            Area::Squads => telas::squads::render(estado, window, cx),
        };
        let mut area = div()
            .id("area")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(t.canvas)
            .child(conteudo);
        if let Some(f) = estado.faixa_visivel() {
            area = area.child(div().absolute().top_0().left_0().right_0().child(
                Faixa::new("faixa-da-area", f).ao_agir(cx.listener(
                    |a: &mut Argos, _, window, cx| {
                        telas::vazio_erro::agir_na_faixa(a, window, cx);
                    },
                )),
            ));
        }
        if let Some(flutuante) = telas::recrutar::render(estado, window, cx) {
            area = area.child(div().absolute().inset_0().child(flutuante));
        }

        telas::ligar_acoes(div().id("argos"), cx)
            .key_context(self.contexto_de_teclas())
            .track_focus(&self.foco)
            .size_full()
            .flex()
            .bg(t.canvas)
            .text_color(t.text)
            .font_family(fonte::SANS)
            .text_size(px(tipo::BODY.tamanho))
            .line_height(px(tipo::BODY.linha))
            .on_action(cx.listener(|a, _: &FocarCoordenador, window, cx| {
                a.estado.teclado = Teclado::CampoDoCoordenador;
                let entrada = a.campo_do_coordenador.read(cx).estado().clone();
                entrada.update(cx, |e, cx| e.focus(window, cx));
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &ProximaDecisao, _, cx| {
                a.estado.proxima_decisao();
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &DecisaoAnterior, _, cx| {
                a.estado.decisao_anterior();
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &AceitarRecomendada, _, cx| a.escolher_opcao(1, cx)))
            .on_action(cx.listener(|a, _: &Opcao1, _, cx| a.escolher_opcao(1, cx)))
            .on_action(cx.listener(|a, _: &Opcao2, _, cx| a.escolher_opcao(2, cx)))
            .on_action(cx.listener(|a, _: &Opcao3, _, cx| a.escolher_opcao(3, cx)))
            .on_action(cx.listener(|a, _: &Opcao4, _, cx| a.escolher_opcao(4, cx)))
            .on_action(cx.listener(|a, _: &Opcao5, _, cx| a.escolher_opcao(5, cx)))
            .on_action(cx.listener(|a, _: &Opcao6, _, cx| a.escolher_opcao(6, cx)))
            .on_action(cx.listener(|a, _: &Opcao7, _, cx| a.escolher_opcao(7, cx)))
            .on_action(cx.listener(|a, _: &Opcao8, _, cx| a.escolher_opcao(8, cx)))
            .on_action(cx.listener(|a, _: &Opcao9, _, cx| a.escolher_opcao(9, cx)))
            .on_action(cx.listener(|a, _: &AbrirFoco, _, cx| {
                if a.estado.abrir_foco() {
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|a, _: &Voltar, window, cx| {
                if a.estado.voltar() {
                    window.focus(&a.foco, cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|a, _: &Recrutar, _, cx| {
                a.estado.recrutar.aberto = true;
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &DevolverTeclado, window, cx| {
                if a.estado.devolver_teclado() {
                    window.focus(&a.foco, cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|a, _: &RecolherSessao, _, cx| {
                a.estado.foco.sessao_recolhida = !a.estado.foco.sessao_recolhida;
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &RecolherPendencia, _, cx| {
                a.estado.foco.pendencia_recolhida = !a.estado.foco.pendencia_recolhida;
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &Detalhes, _, cx| {
                a.estado.foco.detalhes_abertos = !a.estado.foco.detalhes_abertos;
                cx.notify();
            }))
            .on_action(cx.listener(|_, _: &AlternarTema, window, cx| {
                tema::alternar(cx, window);
                cx.notify();
            }))
            .child(trilho)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(div().flex_1().min_h_0().flex().child(coluna).child(area))
                    .child(BarraDeEstado::new(&estado.barra)),
            )
    }
}

/// Abre a janela principal.
pub fn abrir_janela(
    cx: &mut App,
    estado: EstadoDoApp,
    fonte: Box<dyn crate::fonte::Fonte>,
    tamanho: Option<(f32, f32)>,
) {
    let mut opcoes = janela(cx);
    if let Some((l, a)) = tamanho {
        opcoes.window_bounds = Some(gpui::WindowBounds::Windowed(gpui::Bounds::centered(
            None,
            gpui::size(px(l), px(a)),
            cx,
        )));
    }
    let aberta = cx.open_window(opcoes, |window, cx| {
        window.set_window_title(crate::NOME);
        tema::seguir_sistema(window, cx);
        let argos = cx.new(|cx| Argos::new(estado, fonte, window, cx));
        cx.new(|cx| gpui_component::Root::new(argos, window, cx))
    });
    if aberta.is_err() {
        cx.quit();
    }
}

/// Opções da janela: 1440 × 900, centralizada.
pub fn janela(cx: &mut App) -> gpui::WindowOptions {
    gpui::WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::centered(
            None,
            gpui::size(px(1440.0), px(900.0)),
            cx,
        ))),
        app_id: Some("argos".into()),
        ..Default::default()
    }
}
