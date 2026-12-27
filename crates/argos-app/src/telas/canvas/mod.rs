//! Canvas: os agentes vivos num quadro infinito. Pan (arrastar o fundo, roda, espaço + arrastar), zoom (Ctrl + roda,
//! pinça, controle no canto) com zoom semântico e histerese, quadros por projeto e por convocação (o squad
//! convocado dobra numa faixa), cabos, notas, seleção em colchetes, mover arrastando o cabeçalho (gravado pela
//! fonte), enquadrar com transição curta, nós tracejados de proposta, toast de dispensa com Desfazer.
//!
//! O desenho lê o [`EstadoDoCanvas`] (câmera, seleção, cópia local do canvas) e o retrato da fonte; os gestos mudam
//! o estado aqui e pedem à fonte o que é do disco ou do supervisor.

pub mod camera;
pub mod layout;
pub mod no;

use argos_core::tr;
use argos_core::trf;
use std::collections::BTreeSet;

use argos_core::canvas::{
    Camera, Canvas, Detalhe, IdGrupo, Ponto, Retangulo, Tamanho, TipoNo, detalhe_com_histerese,
};
use gpui::{
    AnyElement, Context, CursorStyle, ElementId, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, PinchEvent, Role,
    ScrollEvent, SharedString, StatefulInteractiveElement, Styled, Window, canvas as pintar, div,
    fill, point, px, size,
};
use hades_ui::{Icon, IconName};

use crate::app::Argos;
use crate::componentes::{Botao, ComEstilo, Tamanho as TamanhoBotao, Vazio};
use crate::estado::{EstadoDoApp, Teclado};
use crate::fonte::mapear;
use crate::modelo::{Estado, NoDeAgenteVm, VazioVm};
use crate::telas::vazio_erro::centralizado;
use crate::tema::{Tema, fonte, medida, tema, tipo};

use camera::Transicao;
use layout::{Exibicao, ItemDaGrade};
use no::{AcoesDoRodape, NaEscala, PartesDoNo, Rodape, linha_z};

/// Duração da transição de câmera ao enquadrar.
pub const TRANSICAO_MS: i64 = 250;

/// Um gesto de arrastar em curso.
#[derive(Clone, Debug, PartialEq)]
pub enum Arrasto {
    /// Pan: última posição do mouse na janela.
    Fundo { x: f32, y: f32 },
    /// Mover um nó pelo cabeçalho: id do nó e a distância do mouse ao canto, no canvas.
    No {
        id: String,
        dx: f32,
        dy: f32,
        moveu: bool,
    },
}

/// Aviso de dispensa com Desfazer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub sessao: String,
    pub nome: String,
    pub token: String,
    pub ate_ms: i64,
}

#[derive(Clone, Debug)]
pub struct EstadoDoCanvas {
    /// Os nós de agente como o design system os recebe (também para quem precisar fora do canvas).
    pub agentes: Vec<NoDeAgenteVm>,
    /// Sessão do agente selecionado (colchetes); `conv:<id>` para a faixa de um squad.
    pub selecionado: Option<String>,
    /// Já houve agentes nesta instalação (muda o vazio).
    pub ja_usado: bool,
    /// Dispensados hoje, para o vazio "Os N dispensados hoje estão no Histórico".
    pub dispensados_hoje: u32,
    /// Cópia local do canvas (posições), sincronizada com a fonte fora de um arrasto.
    pub canvas: Canvas,
    pub camera: Camera,
    pub transicao: Option<Transicao>,
    pub detalhe: Detalhe,
    /// Tamanho da área do canvas (medido no desenho).
    pub area: Tamanho,
    /// Canto da área na janela.
    pub origem: (f32, f32),
    /// Convocações dobradas em faixa.
    pub dobradas: BTreeSet<String>,
    /// Convocações já vistas (as novas nascem dobradas).
    pub conhecidas: BTreeSet<String>,
    pub arrasto: Option<Arrasto>,
    /// Espaço apertado: arrastar em qualquer lugar faz pan.
    pub espaco: bool,
    /// Sessão com o campo de prompt aberto (`P`).
    pub prompt: Option<String>,
    /// O que a câmera enquadrou por último ("diario-v2 · Hades-Core"); some com pan ou zoom à mão.
    /// Height covered by the banner over the top of the area: framing keeps out of it.
    pub coberto_no_topo: f32,
    pub enquadrado: Option<String>,
    pub toast: Option<Toast>,
    /// Movimento ligado (transição de câmera e pulso). `ARGOS_MOVIMENTO=0` desliga.
    pub movimento: bool,
    /// Nós tracejados das propostas de recrutar abertas.
    pub propostos: Vec<Proposto>,
}

/// Um agente que uma proposta quer recrutar: aparece tracejado, "A recrutar", até o dono aceitar.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposto {
    pub nome: String,
    /// "claude-code · sonnet · alto".
    pub tipo: String,
    pub pasta: String,
    pub projeto: Option<String>,
    pub caixa: Retangulo,
}

impl Default for EstadoDoCanvas {
    fn default() -> Self {
        Self {
            agentes: Vec::new(),
            selecionado: None,
            ja_usado: false,
            dispensados_hoje: 0,
            canvas: Canvas::novo(),
            camera: Camera::default(),
            transicao: None,
            detalhe: Detalhe::Terminal,
            area: Tamanho {
                w: 1440.0 - medida::TRILHO - medida::COLUNA,
                h: 900.0 - medida::BARRA_DE_ESTADO,
            },
            origem: (medida::TRILHO + medida::COLUNA, 0.0),
            dobradas: BTreeSet::new(),
            conhecidas: BTreeSet::new(),
            arrasto: None,
            espaco: false,
            prompt: None,
            coberto_no_topo: 0.0,
            enquadrado: None,
            toast: None,
            movimento: crate::tema::movimento::on(),
            propostos: Vec::new(),
        }
    }
}

impl EstadoDoCanvas {
    /// A câmera vai para `para`: com movimento, em transição curta; sem, na hora.
    pub fn ir_para(&mut self, para: Camera, agora_ms: i64) {
        self.detalhe = detalhe_com_histerese(self.detalhe, para.zoom);
        if self.movimento {
            self.transicao = Some(Transicao {
                de: self.camera,
                para,
                inicio_ms: agora_ms,
                duracao_ms: TRANSICAO_MS,
            });
        } else {
            self.camera = para;
            self.transicao = None;
        }
    }

    /// The camera that frames `caixa` in what the banner leaves free.
    pub fn camera_para(&self, caixa: Retangulo) -> Camera {
        let topo = self.coberto_no_topo;
        let livre = Tamanho {
            w: self.area.w,
            h: (self.area.h - topo).max(1.0),
        };
        let mut c = camera::enquadrar(caixa, livre);
        c.centro.y -= topo / (2.0 * c.zoom);
        c
    }

    /// Avança a transição; `true` enquanto anda.
    pub fn animar(&mut self, agora_ms: i64) -> bool {
        let Some(tr) = self.transicao else {
            return false;
        };
        let (c, fim) = tr.em(agora_ms);
        self.camera = c;
        if fim {
            self.transicao = None;
            self.detalhe = detalhe_com_histerese(self.detalhe, c.zoom);
        }
        !fim
    }

    /// Mudança à mão (pan, zoom): para a transição e esquece o enquadrado.
    pub fn mexer(&mut self, c: Camera) {
        self.transicao = None;
        self.camera = c;
        self.detalhe = detalhe_com_histerese(self.detalhe, c.zoom);
        self.enquadrado = None;
    }

    /// O que aparece: nós, faixas e quadros; o quadro do projeto cobre também os propostos dele.
    pub fn exibicao(&self) -> Exibicao {
        let mut e = layout::exibir(&self.canvas, &self.dobradas);
        for p in &self.propostos {
            let Some(projeto) = &p.projeto else { continue };
            let caixa = layout::com_respiro(p.caixa);
            match e
                .quadros
                .iter_mut()
                .find(|q| q.grupo == IdGrupo::Projeto(projeto.clone()))
            {
                // O quadro do projeto abraça os propostos, se isso não o joga por cima de outro grupo.
                Some(q) => {
                    let maior = q.caixa.uniao(&caixa);
                    let grupo = q.grupo.clone();
                    let bate = layout::exibir(&self.canvas, &self.dobradas)
                        .quadros
                        .iter()
                        .filter(|o| o.grupo != grupo)
                        .any(|o| layout::sobrepoe(&maior, &o.caixa));
                    if !bate && let Some(q) = e.quadros.iter_mut().find(|q| q.grupo == grupo) {
                        q.caixa = maior;
                    }
                }
                None => e.quadros.push(layout::QuadroNaTela {
                    grupo: IdGrupo::Projeto(projeto.clone()),
                    caixa,
                    nos: Vec::new(),
                }),
            }
        }
        e
    }

    /// Enquadra os propostos com o quadro do projeto deles.
    pub fn enquadrar_propostos(&mut self, rotulo: String, agora_ms: i64) {
        let e = self.exibicao();
        let caixa = self
            .propostos
            .iter()
            .map(|p| {
                p.projeto
                    .as_ref()
                    .and_then(|pr| {
                        e.quadros
                            .iter()
                            .find(|q| q.grupo == IdGrupo::Projeto(pr.clone()))
                    })
                    .map_or(p.caixa, |q| q.caixa)
            })
            .reduce(|a, b| a.uniao(&b));
        if let Some(c) = caixa {
            let para = self.camera_para(c);
            self.ir_para(para, agora_ms);
            self.enquadrado = Some(rotulo);
        }
    }

    /// Caixa do agente na exibição.
    pub fn caixa_do_agente(&self, sessao: &str) -> Option<Retangulo> {
        let id = self.canvas.no_da_sessao(sessao)?.id.clone();
        self.exibicao().no(&id).map(|n| n.caixa)
    }

    /// Enquadra a sessão; devolve `false` se ela não está no canvas (ou está dobrada).
    pub fn enquadrar_agente(&mut self, sessao: &str, rotulo: String, agora_ms: i64) -> bool {
        let Some(c) = self.caixa_do_agente(sessao) else {
            // Dobrada num squad: enquadra a faixa.
            let conv = self
                .canvas
                .no_da_sessao(sessao)
                .and_then(|n| n.agente())
                .and_then(|a| a.convocacao.clone());
            if let Some(conv) = conv {
                let e = self.exibicao();
                if let Some(f) = e.faixas.iter().find(|f| f.convocacao == conv) {
                    let para = self.camera_para(layout::quadro_da_faixa(f));
                    self.ir_para(para, agora_ms);
                    self.enquadrado = Some(rotulo);
                    return true;
                }
            }
            return false;
        };
        // Com o grupo junto quando ele cabe com o terminal legível; senão só o nó.
        let para = self
            .camera_do_grupo(sessao)
            .unwrap_or_else(|| self.camera_para(c));
        self.ir_para(para, agora_ms);
        self.enquadrado = Some(rotulo);
        true
    }

    /// Câmera que mostra o grupo inteiro do agente, se ele cabe com o terminal legível.
    fn camera_do_grupo(&self, sessao: &str) -> Option<Camera> {
        let id = self.canvas.no_da_sessao(sessao)?.id.clone();
        let q = self
            .exibicao()
            .quadros
            .into_iter()
            .find(|q| q.nos.contains(&id))?;
        Some(self.camera_para(q.caixa)).filter(|cam| cam.zoom >= ZOOM_DO_GRUPO)
    }

    /// Na abertura: enquadra o grupo do agente se ele cabe legível; senão o próprio agente; com muitos agentes
    /// vivos, mostra todos os grupos (o agente segue selecionado).
    pub fn enquadrar_na_abertura(&mut self, sessao: Option<&str>, rotulo: String, agora_ms: i64) {
        let muitos = self.agentes.len() > MUITOS_NA_ABERTURA;
        match sessao {
            Some(s) if !muitos => {
                if !self.enquadrar_agente(s, rotulo, agora_ms) {
                    self.enquadrar_tudo(agora_ms);
                }
            }
            _ => self.enquadrar_tudo(agora_ms),
        }
    }

    /// Mostra tudo (no zoom que cabe, até 100%).
    pub fn enquadrar_tudo(&mut self, agora_ms: i64) {
        if let Some(c) = self.exibicao().caixa() {
            let para = self.camera_para(c);
            self.ir_para(para, agora_ms);
        }
        self.enquadrado = None;
    }
}

// ── Desenho ────────────────────────────────────────────────────────────────────────────────────────────────────

fn ponto_na_tela(c: &Camera, area: Tamanho, p: Ponto) -> (f32, f32) {
    camera::para_tela(c, area, p)
}

/// Grade de pontos do fundo; some quando o passo fica pequeno demais.
fn grade_de_fundo(c: Camera, area: Tamanho, t: &Tema) -> AnyElement {
    let cor = t.canvas_grid;
    pintar(
        |_, _, _| (),
        move |b, _, window, _| {
            let mut passo = medida::PASSO_DA_GRADE * c.zoom;
            while passo < 10.0 {
                passo *= 2.0;
            }
            let (x0, y0) = camera::para_tela(&c, area, Ponto { x: 0.0, y: 0.0 });
            let ox = x0.rem_euclid(passo);
            let oy = y0.rem_euclid(passo);
            let mut y = oy;
            while y < area.h {
                let mut x = ox;
                while x < area.w {
                    window.paint_quad(fill(
                        gpui::Bounds::new(
                            point(b.origin.x + px(x), b.origin.y + px(y)),
                            size(px(1.5), px(1.5)),
                        ),
                        cor,
                    ));
                    x += passo;
                }
                y += passo;
            }
        },
    )
    .absolute()
    .size_full()
    .into_any_element()
}

/// Cabos (retos ou em ângulo), na tela; os do selecionado acendem.
/// Pontos do cabo na tela, aceso (do selecionado) e rótulo com a posição.
type LinhaDoCabo = (Vec<(f32, f32)>, bool, Option<(String, (f32, f32))>);

fn cabos(estado: &EstadoDoCanvas, exib: &Exibicao, t: &Tema) -> AnyElement {
    let c = estado.camera;
    let area = estado.area;
    let sel_no = estado
        .selecionado
        .as_deref()
        .and_then(|s| estado.canvas.no_da_sessao(s))
        .map(|n| n.id.clone());
    let mut linhas: Vec<LinhaDoCabo> = Vec::new();
    for cb in &estado.canvas.cabos {
        let (Some(a), Some(b)) = (exib.no(&cb.de), exib.no(&cb.para)) else {
            continue;
        };
        let pts = layout::cabo(&a.caixa, &b.caixa, cb.forma);
        let tela: Vec<(f32, f32)> = pts.iter().map(|p| ponto_na_tela(&c, area, *p)).collect();
        let ativo = sel_no
            .as_deref()
            .is_some_and(|s| s == cb.de || s == cb.para);
        let meio = cb.rotulo.clone().map(|r| {
            let i = tela.len() / 2;
            let (ax, ay) = tela[i - 1];
            let (bx, by) = tela[i];
            (r, ((ax + bx) / 2.0, (ay + by) / 2.0))
        });
        linhas.push((tela, ativo, meio));
    }
    let (normal, aceso) = (t.cable, t.cable_active);
    let z = c.zoom;
    let rotulos: Vec<AnyElement> = linhas
        .iter()
        .filter_map(|(_, _, m)| m.clone())
        .map(|(r, (x, y))| {
            div()
                .absolute()
                .left(px(x - 30.0 * z))
                .top(px(y - 18.0 * z))
                .px(px(4.0 * z))
                .bg(t.canvas)
                .estilo_z(tipo::MONO_SMALL, z)
                .text_color(t.text_muted)
                .child(SharedString::from(r))
                .into_any_element()
        })
        .collect();
    div()
        .absolute()
        .inset_0()
        .child(
            pintar(
                |_, _, _| (),
                move |b, _, window, _| {
                    for (pts, ativo, _) in &linhas {
                        let mut p = PathBuilder::stroke(px(if *ativo { 1.5 } else { 1.0 }));
                        let o = b.origin;
                        p.move_to(point(o.x + px(pts[0].0), o.y + px(pts[0].1)));
                        for (x, y) in &pts[1..] {
                            p.line_to(point(o.x + px(*x), o.y + px(*y)));
                        }
                        if let Ok(path) = p.build() {
                            window.paint_path(path, if *ativo { aceso } else { normal });
                        }
                    }
                },
            )
            .absolute()
            .size_full(),
        )
        .children(rotulos)
        .into_any_element()
}

/// Título de um quadro sobre o fio: nome em display e o resumo em mono.
fn titulo_do_quadro(titulo: &str, resumo: &str, z: f32, t: &Tema) -> gpui::Div {
    linha_z(8.0, z)
        .absolute()
        .top(px(-11.0 * z))
        .left(px(12.0 * z))
        .px(px(6.0 * z))
        .bg(t.canvas)
        .whitespace_nowrap()
        .child(
            div()
                .font_family(fonte::DISPLAY)
                .text_size(px(15.0 * z))
                .line_height(px(22.0 * z))
                .text_color(t.text)
                .child(SharedString::from(titulo.to_owned())),
        )
        .child(
            div()
                .font_family(fonte::MONO)
                .text_size(px(11.0 * z))
                .line_height(px(22.0 * z))
                .text_color(t.text_muted)
                .child(SharedString::from(resumo.to_owned())),
        )
}

/// Fio tracejado do quadro, como filho: o gpui pinta a borda do pai por cima dos filhos, e o título precisa
/// cobrir o fio.
fn fio_tracejado(t: &Tema) -> gpui::Div {
    div()
        .absolute()
        .inset_0()
        .border_1()
        .border_dashed()
        .border_color(t.border_hover)
}

fn caixa_tela(estado: &EstadoDoCanvas, r: &Retangulo) -> Retangulo {
    camera::retangulo_na_tela(&estado.camera, estado.area, r)
}

fn posto(el: impl IntoElement, r: &Retangulo) -> gpui::Div {
    div()
        .absolute()
        .left(px(r.x))
        .top(px(r.y))
        .w(px(r.w))
        .h(px(r.h))
        .child(el)
}

/// Desenha o canvas.
pub fn render(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) -> AnyElement {
    let t = tema(cx);
    if a.estado.canvas.canvas.nos.is_empty() && a.estado.canvas.propostos.is_empty() {
        return vazio(&a.estado, cx);
    }
    let z = a.estado.canvas.camera.zoom;
    let exib = a.estado.canvas.exibicao();
    let mut camada = div().absolute().inset_0();

    if a.estado.canvas.detalhe == Detalhe::Resumo {
        camada = camada.child(grade_resumo(a, &exib, &t, cx));
    } else {
        camada = camada.child(quadros(a, &exib, z, &t, cx));
        camada = camada.child(cabos(&a.estado.canvas, &exib, &t));
        // Faixas dos squads dobrados.
        for f in &exib.faixas {
            let modelo = a.fonte.modelo();
            if let Some(conv) = modelo.convocacoes.iter().find(|v| v.id == f.convocacao) {
                let mut r = caixa_tela(&a.estado.canvas, &layout::quadro_da_faixa(f));
                r.w = largura_da_faixa(conv, modelo) * z;
                let el = faixa_do_squad(conv, modelo, z, &a.estado.canvas, &t, cx);
                camada = camada.child(posto(el, &r));
            }
        }
        // Nós visíveis (o que está fora do quadro nem é montado).
        let visiveis: Vec<(String, Retangulo)> = exib
            .nos
            .iter()
            .filter(|n| {
                camera::visivel(
                    &a.estado.canvas.camera,
                    a.estado.canvas.area,
                    &n.caixa,
                    60.0,
                )
            })
            .map(|n| (n.id.clone(), caixa_tela(&a.estado.canvas, &n.caixa)))
            .collect();
        for (id, r) in visiveis {
            let Some(tipo) = a.estado.canvas.canvas.no(&id).map(|n| n.tipo.clone()) else {
                continue;
            };
            let el = match tipo {
                TipoNo::Agente(ag) => {
                    if a.fonte.modelo().agente(&ag.sessao).is_none() {
                        continue;
                    }
                    let sessao = ag.sessao.clone();
                    let s = sessao.clone();
                    div()
                        .id(ElementId::Name(SharedString::from(format!("no-{sessao}"))))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |a: &mut Argos, _: &MouseDownEvent, w, cx| {
                                cx.stop_propagation();
                                a.no_clicado(&s, w, cx);
                            }),
                        )
                        .child(no_do_agente(a, &id, &sessao, &r, z, &t, window, cx))
                        .into_any_element()
                }
                TipoNo::Nota { texto } => div()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(nota(&id, &texto, &r, z, &t))
                    .into_any_element(),
            };
            camada = camada.child(div().absolute().left(px(r.x)).top(px(r.y)).child(el));
        }
        // Propostos (tracejados).
        for p in &a.estado.canvas.propostos {
            let r = caixa_tela(&a.estado.canvas, &p.caixa);
            camada = camada.child(
                div()
                    .absolute()
                    .left(px(r.x))
                    .top(px(r.y))
                    .child(no::no_proposto(&p.nome, &p.tipo, &p.pasta, r.w, r.h, z, &t)),
            );
        }
    }

    let c = &a.estado.canvas;
    let mut area = div()
        .id("canvas")
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(t.canvas)
        .role(Role::Application)
        .aria_label(tr("Canvas of the agents", "Canvas dos agentes"))
        .child(grade_de_fundo(c.camera, c.area, &t))
        .child(camada)
        .child(controles(a, &t, cx))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|a, ev: &MouseDownEvent, w, cx| a.canvas_mouse_desce(ev, w, cx)),
        )
        .on_mouse_down(
            MouseButton::Middle,
            cx.listener(|a, ev: &MouseDownEvent, w, cx| a.canvas_mouse_desce(ev, w, cx)),
        )
        .on_mouse_move(cx.listener(|a, ev: &MouseMoveEvent, w, cx| a.canvas_mouse_move(ev, w, cx)))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|a, ev: &MouseUpEvent, _, cx| a.canvas_mouse_sobe(ev, cx)),
        )
        .on_mouse_up(
            MouseButton::Middle,
            cx.listener(|a, ev: &MouseUpEvent, _, cx| a.canvas_mouse_sobe(ev, cx)),
        )
        .on_scroll(cx.listener(|a, ev: &ScrollEvent, _, cx| a.canvas_roda(ev, cx)))
        .on_pinch(cx.listener(|a, ev: &PinchEvent, _, cx| a.canvas_pinca(ev, cx)));
    let c = &a.estado.canvas;
    if c.espaco || matches!(c.arrasto, Some(Arrasto::Fundo { .. })) {
        area = area.cursor(CursorStyle::ClosedHand);
    }
    let medida = a.medida_area.clone();
    div()
        .relative()
        .size_full()
        .child(
            pintar(move |b, _, _| medida.set(Some(b)), |_, _, _, _| {})
                .absolute()
                .size_full(),
        )
        .child(area)
        .into_any_element()
}

/// Quadros dos grupos (projeto e convocação aberta), com título e resumo; o da convocação tem Dobrar.
fn quadros(a: &Argos, exib: &Exibicao, z: f32, t: &Tema, cx: &mut Context<Argos>) -> AnyElement {
    let c = &a.estado.canvas;
    let modelo = a.fonte.modelo();
    let mut camada = div().absolute().inset_0();
    for q in &exib.quadros {
        if !camera::visivel(&c.camera, c.area, &q.caixa, 40.0) {
            continue;
        }
        let r = caixa_tela(c, &q.caixa);
        let (titulo, mut resumo) = titulo_e_resumo(Some(&q.grupo), modelo);
        if let IdGrupo::Projeto(p) = &q.grupo {
            let n = c
                .propostos
                .iter()
                .filter(|x| x.projeto.as_ref() == Some(p))
                .count();
            if n > 0 {
                resumo = trf!("{resumo} · {n} to recruit", "{resumo} · {n} a recrutar");
            }
        }
        let mut quadro = div()
            .id(ElementId::Name(SharedString::from(format!(
                "quadro-{titulo}"
            ))))
            .relative()
            .size_full()
            .role(Role::Group)
            .aria_label(format!("{titulo}, {resumo}"))
            .child(fio_tracejado(t))
            .child(titulo_do_quadro(&titulo, &resumo, z, t));
        if let IdGrupo::Convocacao(id) = &q.grupo {
            let id = id.clone();
            quadro = quadro.child(
                div().absolute().top(px(4.0 * z)).right(px(8.0 * z)).child(
                    Botao::new(
                        ElementId::Name(SharedString::from(format!("dobrar-{id}"))),
                        tr("Fold", "Dobrar"),
                    )
                    .fantasma()
                    .tamanho(TamanhoBotao::Xs)
                    .com_icone(IconName::Minimize2)
                    .nome_acessivel(trf!("Fold the squad {titulo}", "Dobrar o squad {titulo}"))
                    .ao_clicar(cx.listener(move |a: &mut Argos, _, _, cx| {
                        a.estado.canvas.dobradas.insert(id.clone());
                        cx.notify();
                    })),
                ),
            );
        }
        camada = camada.child(posto(quadro, &r));
    }
    camada.into_any_element()
}

/// Título e resumo de um grupo ("Hades-Core", "3 agentes · US$ 0,62").
fn titulo_e_resumo(g: Option<&IdGrupo>, modelo: &crate::fonte::ModeloDoApp) -> (String, String) {
    match g {
        Some(IdGrupo::Projeto(p)) => {
            let ags: Vec<_> = modelo
                .agentes
                .iter()
                .filter(|ag| {
                    ag.resumo.projeto.as_ref() == Some(p) && ag.resumo.convocacao.is_none()
                })
                .collect();
            (p.clone(), mapear::resumo_do_grupo(&ags))
        }
        Some(IdGrupo::Convocacao(id)) => match modelo.convocacoes.iter().find(|v| &v.id == id) {
            Some(conv) => (
                conv.titulo.clone(),
                mapear::faixa_do_squad(conv, modelo).resumo,
            ),
            None => (id.clone(), String::new()),
        },
        None => (tr("No project", "Sem projeto").into(), String::new()),
    }
}

fn vazio(estado: &EstadoDoApp, cx: &mut Context<Argos>) -> AnyElement {
    let c = &estado.canvas;
    let vm = if c.ja_usado {
        VazioVm::Enxuto {
            titulo: tr("No agents on the canvas", "Nenhum agente no canvas").into(),
            texto: trf!(
                "The {} dismissed today are in",
                "Os {} dispensados hoje estão no",
                c.dispensados_hoje
            ),
            link: Some(tr("History", "Histórico").into()),
        }
    } else {
        VazioVm::PrimeiraVez {
            exemplo: tr(
                "recruit a claude-code to review PR 12",
                "recrute um claude-code para revisar a PR 12",
            )
            .into(),
        }
    };
    let recrutar = cx.listener(|a: &mut Argos, _, _, cx| {
        a.estado.recrutar.aberto = true;
        cx.notify();
    });
    let historico = cx.listener(|a: &mut Argos, _, _, cx| {
        a.estado.ir_para(crate::componentes::Destino::Historico);
        cx.notify();
    });
    centralizado(
        Vazio::new("vazio-canvas", &vm)
            .ao_agir(recrutar)
            .ao_secundario(historico),
    )
}

/// Faixa do squad dobrado, na escala, com Desdobrar.
/// Acima disso, a abertura mostra todos os grupos em vez de enquadrar a decisão aberta.
const MUITOS_NA_ABERTURA: usize = 12;

/// Zoom mínimo para enquadrar o grupo inteiro junto com o agente (o terminal ainda aparece).
const ZOOM_DO_GRUPO: f32 = 0.7;

/// Largura da faixa a 100%: as células ou o título, o que for maior (não a caixa dos nós desdobrados).
fn largura_da_faixa(
    conv: &crate::fonte::ConvocacaoViva,
    modelo: &crate::fonte::ModeloDoApp,
) -> f32 {
    let vm = mapear::faixa_do_squad(conv, modelo);
    let n = vm.celulas.len().max(1) as f32;
    let celulas = n * layout::CELULA_DA_FAIXA + (n - 1.0) * layout::VAO_DA_FAIXA;
    // Estimativa do título (serifada 15 px e mono 11 px) mais o botão Desdobrar.
    let titulo =
        vm.nome.chars().count() as f32 * 8.0 + vm.resumo.chars().count() as f32 * 6.7 + 140.0;
    celulas.max(titulo) + 24.0
}

fn faixa_do_squad(
    conv: &crate::fonte::ConvocacaoViva,
    modelo: &crate::fonte::ModeloDoApp,
    z: f32,
    c: &EstadoDoCanvas,
    t: &Tema,
    cx: &mut Context<Argos>,
) -> AnyElement {
    let vm = mapear::faixa_do_squad(conv, modelo);
    let id = conv.id.clone();
    let sel = c.selecionado.as_deref() == Some(format!("conv:{id}").as_str());
    let mut celulas = linha_z(12.0, z);
    for (i, cel) in vm.celulas.iter().enumerate() {
        let sessao = conv.membros.get(i).and_then(|m| m.sessao.clone());
        let largura = layout::CELULA_DA_FAIXA * z;
        let mut el = div()
            .id(ElementId::Name(SharedString::from(format!(
                "faixa-{id}-{i}"
            ))))
            .relative()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(2.0 * z))
            .w(px(largura))
            .h(px(36.0 * z))
            .px(px(8.0 * z))
            .bg(t.surface)
            .border_1()
            .border_color(match cel.estado.estado {
                Estado::EsperandoVoce => t.agent_waiting,
                Estado::Erro => t.agent_error,
                _ => t.border,
            })
            .child(
                div()
                    .truncate()
                    .estilo_z(tipo::LABEL, z)
                    .text_color(t.text)
                    .child(SharedString::from(cel.nome.clone())),
            )
            .child(no::indicador_curto(
                ElementId::Name(SharedString::from(format!("faixa-{id}-{i}-e"))),
                &cel.estado,
                c.movimento,
                z,
                t,
            ));
        if cel.estado.estado == Estado::EsperandoVoce {
            el = el.bg(t.agent_waiting_bg);
        }
        if let Some(s) = sessao {
            el = el
                .cursor_pointer()
                .on_click(cx.listener(move |a: &mut Argos, _, _, cx| {
                    a.estado.canvas.selecionado = Some(s.clone());
                    cx.notify();
                }));
        }
        celulas = celulas.child(el);
    }
    let id_dob = id.clone();
    let id_sel = id.clone();
    let mut q = div()
        .id(ElementId::Name(SharedString::from(format!("squad-{id}"))))
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .justify_end()
        .px(px(12.0 * z))
        .pb(px(14.0 * z))
        .role(Role::Group)
        .aria_label(format!("{}, {}", vm.nome, vm.resumo))
        .on_click(cx.listener(move |a: &mut Argos, _, _, cx| {
            a.estado.canvas.selecionado = Some(format!("conv:{id_sel}"));
            cx.notify();
        }))
        .child(fio_tracejado(t))
        .child(titulo_do_quadro(&vm.nome, &vm.resumo, z, t))
        .child(
            div().absolute().top(px(6.0 * z)).right(px(8.0 * z)).child(
                Botao::new(
                    ElementId::Name(SharedString::from(format!("desdobrar-{id}"))),
                    tr("Unfold", "Desdobrar"),
                )
                .fantasma()
                .tamanho(TamanhoBotao::Xs)
                .com_icone(IconName::Maximize)
                .tecla("F")
                .nome_acessivel(trf!("Unfold the squad {}", "Desdobrar o squad {}", vm.nome))
                .ao_clicar(cx.listener(move |a: &mut Argos, _, _, cx| {
                    a.estado.canvas.dobradas.remove(&id_dob);
                    cx.notify();
                })),
            ),
        )
        .child(celulas);
    if sel {
        q = q.child(no::colchetes(t));
    }
    q.into_any_element()
}

/// Nota: texto livre num quadrado de fio.
fn nota(id: &str, texto: &str, r: &Retangulo, z: f32, t: &Tema) -> AnyElement {
    div()
        .id(ElementId::Name(SharedString::from(format!("nota-{id}"))))
        .w(px(r.w))
        .h(px(r.h))
        .p(px(10.0 * z))
        .bg(t.surface)
        .border_1()
        .border_color(t.border)
        .estilo_z(tipo::SMALL, z)
        .text_color(t.text)
        .role(Role::Note)
        .aria_label(trf!("Note: {texto}", "Nota: {texto}"))
        .child(SharedString::from(texto.to_owned()))
        .into_any_element()
}

/// Um nó de agente com o terminal vivo e os ouvintes.
#[allow(clippy::too_many_arguments)]
fn no_do_agente(
    a: &mut Argos,
    id_no: &str,
    sessao: &str,
    r: &Retangulo,
    z: f32,
    t: &Tema,
    window: &mut Window,
    cx: &mut Context<Argos>,
) -> AnyElement {
    let (vm, retomavel, dispensando, supervisor_ligado) = {
        let modelo = a.fonte.modelo();
        let Some(agente) = modelo.agente(sessao) else {
            return div().into_any_element();
        };
        (
            mapear::no_de_agente(agente, modelo),
            agente.retomavel,
            modelo.dispensa(sessao).is_some(),
            modelo.supervisor.ligado(),
        )
    };
    let selecionado = a.estado.canvas.selecionado.as_deref() == Some(sessao);
    let teclado = a.estado.teclado
        == Teclado::Terminal {
            agente: sessao.to_owned(),
        };
    let encerrado = vm.estado.estado == Estado::Encerrado;
    let erro = vm.estado.estado == Estado::Erro;
    let movimento = a.estado.canvas.movimento;
    let parado = fica_ate_decidir(&a.estado.canvas, sessao);
    let com_prompt = a.estado.canvas.prompt.as_deref() == Some(sessao);

    // Terminal.
    let (corpo, novas): (AnyElement, u32) = match a.terminais.get(sessao).cloned() {
        Some(term) => {
            let so_leitura = encerrado || !supervisor_ligado;
            term.update(cx, |tm, cx| {
                if tm.definir_escala(z) | tm.definir_so_leitura(so_leitura) {
                    cx.notify();
                }
            });
            let novas = term.read(cx).tela().linhas_novas();
            (
                gpui::AnyView::from(term)
                    .cached(gpui::StyleRefinement::default().size_full())
                    .into_any_element(),
                novas,
            )
        }
        None => (div().into_any_element(), 0),
    };

    // Aviso de linhas novas (a saída continuou enquanto o dono lia o histórico).
    let aviso = (novas > 0).then(|| {
        let s = sessao.to_owned();
        div()
            .id(ElementId::Name(SharedString::from(format!(
                "{sessao}-novas"
            ))))
            .absolute()
            .right(px(10.0 * z))
            .bottom(px(8.0 * z))
            .px(px(8.0 * z))
            .py(px(2.0 * z))
            .bg(t.surface)
            .text_color(t.text)
            .border_1()
            .border_color(t.border)
            .estilo_z(tipo::CAPTION, z)
            .font_weight(gpui::FontWeight(600.0))
            .cursor_pointer()
            .role(Role::Button)
            .aria_label(trf!(
                "{novas} new lines: go to the end",
                "{novas} linhas novas: ir ao fim"
            ))
            .child(trf!(
                "↓ {} new lines",
                "↓ {} linhas novas",
                formato_numero(novas)
            ))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |a: &mut Argos, _, _, cx| {
                if let Some(tm) = a.terminais.get(&s) {
                    tm.read(cx).tela().ir_ao_fim();
                    tm.update(cx, |_, cx| cx.notify());
                }
                cx.notify();
            }))
            .into_any_element()
    });

    // Rodapé.
    let rodape = if com_prompt {
        Rodape::Prompt(a.campo_do_no_elemento(sessao, z, window, cx))
    } else if teclado {
        Rodape::TecladoNoTerminal
    } else {
        Rodape::Normal
    };
    let acoes = if erro || (encerrado && parado) {
        let s1 = sessao.to_owned();
        let s2 = sessao.to_owned();
        let rotulo: SharedString = if retomavel && encerrado {
            tr(
                "Recruit again with the same session",
                "Recrutar de novo com a mesma sessão",
            )
            .into()
        } else {
            tr("Recruit again", "Recrutar de novo").into()
        };
        AcoesDoRodape {
            recrutar_de_novo: Some((
                rotulo.clone(),
                link(
                    &format!("{sessao}-recrutar"),
                    rotulo,
                    false,
                    z,
                    t,
                    cx.listener(move |a: &mut Argos, _, _, cx| a.recrutar_de_novo(&s1, cx)),
                ),
            )),
            ver_ultimas: erro.then(|| {
                link(
                    &format!("{sessao}-ultimas"),
                    tr("See the last lines", "Ver as últimas linhas").into(),
                    true,
                    z,
                    t,
                    cx.listener(move |a: &mut Argos, _, _, cx| {
                        a.estado.canvas.selecionado = Some(s2.clone());
                        a.estado.abrir_foco();
                        cx.notify();
                    }),
                )
            }),
        }
    } else {
        AcoesDoRodape {
            recrutar_de_novo: None,
            ver_ultimas: None,
        }
    };

    // Dispensar, no cabeçalho do selecionado.
    let extra = (selecionado && !encerrado && !dispensando).then(|| {
        let s = sessao.to_owned();
        div()
            .id(ElementId::Name(SharedString::from(format!(
                "{sessao}-dispensar"
            ))))
            .flex_none()
            .p(px(2.0 * z))
            .cursor_pointer()
            .role(Role::Button)
            .aria_label(trf!("Dismiss {}", "Dispensar {}", vm.nome))
            .child(
                Icon::new(IconName::X)
                    .size(px(14.0 * z))
                    .color(t.text_muted),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |a: &mut Argos, _, _, cx| a.dispensar(&s, cx)))
            .into_any_element()
    });

    let s_cab = sessao.to_owned();
    let s_click = sessao.to_owned();
    let id_no = id_no.to_owned();
    let ouvinte = cx.listener(move |a: &mut Argos, ev: &MouseDownEvent, w, cx| {
        a.cabecalho_desce(&id_no, &s_click, ev, w, cx);
    });
    no::no_de_agente(
        &vm,
        r.w,
        r.h,
        z,
        selecionado,
        encerrado || dispensando,
        movimento,
        move |cab| {
            cab.id(ElementId::Name(SharedString::from(format!("{s_cab}-cab"))))
                .cursor(CursorStyle::OpenHand)
                .on_mouse_down(MouseButton::Left, ouvinte)
        },
        PartesDoNo {
            cabecalho_extra: extra,
            corpo,
            rodape,
            acoes,
            aviso_linhas_novas: aviso,
        },
        t,
    )
}

fn fica_ate_decidir(c: &EstadoDoCanvas, sessao: &str) -> bool {
    c.canvas
        .no_da_sessao(sessao)
        .and_then(|n| n.agente())
        .is_some_and(|a| a.fica_ate_decidir)
}

fn formato_numero(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

/// Link de ação no rodapé (texto 600, com seta quando leva a outra tela).
fn link(
    id: &str,
    rotulo: SharedString,
    seta: bool,
    z: f32,
    t: &Tema,
    f: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let mut l = linha_z(4.0, z)
        .id(ElementId::Name(SharedString::from(id.to_owned())))
        .font_family(fonte::SANS)
        .font_weight(gpui::FontWeight(600.0))
        .text_color(t.text)
        .cursor_pointer()
        .role(Role::Link)
        .aria_label(rotulo.clone())
        .child(rotulo);
    if seta {
        l = l.child(Icon::new(IconName::ChevronRight).size(px(12.0 * z)));
    }
    l.on_click(f).into_any_element()
}

/// Zoom distante: células em grade, agrupadas, a partir do canto do conteúdo.
fn grade_resumo(a: &Argos, exib: &Exibicao, t: &Tema, cx: &mut Context<Argos>) -> AnyElement {
    let c = &a.estado.canvas;
    let modelo = a.fonte.modelo();
    let colunas = layout::colunas_para(c.area.w - 48.0);
    let grupos = layout::grade(exib, &c.canvas, colunas, 76.0);
    // A grade fica no canto de cima à esquerda quando a câmera está no centro do conteúdo; o pan a desloca junto.
    let (ox, oy) = match exib.caixa() {
        Some(cx0) => {
            let (x, y) = camera::para_tela(&c.camera, c.area, cx0.centro());
            (24.0 + x - c.area.w / 2.0, 64.0 + y - c.area.h / 2.0)
        }
        None => (24.0, 64.0),
    };
    let mut camada = div().absolute().inset_0();
    for g in grupos {
        let caixa = Retangulo {
            x: g.caixa.x + ox,
            y: g.caixa.y + oy,
            ..g.caixa
        };
        let (titulo, resumo) = titulo_e_resumo(g.grupo.as_ref(), modelo);
        let eh_faixa = g
            .itens
            .iter()
            .any(|(i, _)| matches!(i, ItemDaGrade::Faixa(_)));
        if !eh_faixa {
            camada = camada.child(posto(
                div()
                    .relative()
                    .size_full()
                    .child(fio_tracejado(t))
                    .child(titulo_do_quadro(&titulo, &resumo, 1.0, t)),
                &Retangulo {
                    y: caixa.y + layout::TITULO_GRADE - 12.0,
                    h: caixa.h - layout::TITULO_GRADE + 12.0,
                    ..caixa
                },
            ));
        }
        for (item, r) in g.itens {
            let r = Retangulo {
                x: r.x + ox,
                y: r.y + oy,
                ..r
            };
            match item {
                ItemDaGrade::No(id) => {
                    let Some(no) = c.canvas.no(&id) else { continue };
                    let Some(ag) = no.agente().and_then(|n| modelo.agente(&n.sessao)) else {
                        continue;
                    };
                    let vm = mapear::no_de_agente(ag, modelo);
                    let sessao = ag.id().to_owned();
                    let sel = c.selecionado.as_deref() == Some(sessao.as_str());
                    let s = sessao.clone();
                    let el = no::celula(&sessao, &vm.nome, &vm.estado, sel, c.movimento, t)
                        .cursor_pointer()
                        .on_click(cx.listener(
                            move |a: &mut Argos, ev: &gpui::ClickEvent, _, cx| {
                                a.estado.canvas.selecionado = Some(s.clone());
                                if ev.click_count() >= 2 {
                                    let agora = a.fonte.modelo().agora_ms;
                                    let rot = s.clone();
                                    a.estado.canvas.enquadrar_agente(&s, rot, agora);
                                }
                                cx.notify();
                            },
                        ));
                    camada = camada.child(div().absolute().left(px(r.x)).top(px(r.y)).child(el));
                }
                ItemDaGrade::Faixa(conv_id) => {
                    if let Some(conv) = modelo.convocacoes.iter().find(|v| v.id == conv_id) {
                        let r = Retangulo {
                            w: largura_da_faixa(conv, modelo),
                            ..r
                        };
                        camada =
                            camada.child(posto(faixa_do_squad(conv, modelo, 1.0, c, t, cx), &r));
                    }
                }
            }
        }
    }
    camada.into_any_element()
}

/// Controles flutuantes: enquadrado (topo à esquerda), fora do quadro (topo à direita), ferramentas (pé à
/// esquerda), zoom (pé à direita) e o aviso de dispensa.
fn controles(a: &Argos, t: &Tema, cx: &mut Context<Argos>) -> AnyElement {
    let c = &a.estado.canvas;
    let modelo = a.fonte.modelo();
    // Controles flutuantes não deixam o clique cair no fundo (que faria pan e tiraria a seleção).
    let caixa_flutuante = |el: gpui::Div| {
        el.bg(t.surface)
            .border_1()
            .border_color(t.border)
            .shadow(t.elev_float())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    };
    let mut camada = div().absolute().inset_0();
    // Abaixo da faixa do topo, que pode quebrar em várias linhas (a altura vem do desenho anterior).
    let topo = if a.estado.faixa_visivel().is_some() {
        a.altura_da_faixa.get().max(40.0) + 12.0
    } else {
        12.0
    };

    // Enquadrado / todos.
    let vivos = modelo.vivos().count();
    let texto = match &c.enquadrado {
        Some(r) => trf!("Framed: {r}", "Enquadrado: {r}"),
        None => trf!(
            "All groups · {}",
            "Todos os grupos · {}",
            match vivos {
                1 => tr("1 agent", "1 agente").to_owned(),
                n => trf!("{n} agents", "{n} agentes"),
            }
        ),
    };
    let mut chip = caixa_flutuante(linha_z(10.0, 1.0))
        .h(px(32.0))
        .px(px(12.0))
        .estilo(tipo::CAPTION)
        .peso(600.0)
        .text_color(t.text)
        .child(
            Icon::new(IconName::LayoutDashboard)
                .size(px(14.0))
                .color(t.text_muted),
        )
        .child(SharedString::from(texto));
    if c.enquadrado.is_some() {
        chip = chip.child(
            div()
                .id("ver-todos")
                .px(px(6.0))
                .text_color(t.text_muted)
                .cursor_pointer()
                .role(Role::Button)
                .aria_label(tr("See all groups", "Ver todos os grupos"))
                .hover({
                    let h = t.text;
                    move |s| s.text_color(h)
                })
                .child(tr("See all", "Ver todos"))
                .on_click(cx.listener(|a: &mut Argos, _, _, cx| {
                    let agora = a.fonte.modelo().agora_ms;
                    a.estado.canvas.enquadrar_tudo(agora);
                    cx.notify();
                })),
        );
    }
    camada = camada.child(div().absolute().top(px(topo)).left(px(12.0)).child(chip));

    // Fora do quadro: quantos agentes não aparecem, por estado.
    if c.detalhe == Detalhe::Terminal && c.enquadrado.is_some() {
        let exib = c.exibicao();
        let mut por_estado: Vec<(Estado, u32)> = Vec::new();
        for ag in modelo.vivos() {
            let vm_e = mapear::estado(ag.estado(), modelo.agora_ms).estado;
            let fora = match c.canvas.no_da_sessao(ag.id()).and_then(|n| exib.no(&n.id)) {
                Some(n) => !camera::visivel(&c.camera, c.area, &n.caixa, 0.0),
                None => false,
            };
            if fora {
                match por_estado.iter_mut().find(|(e, _)| *e == vm_e) {
                    Some((_, n)) => *n += 1,
                    None => por_estado.push((vm_e, 1)),
                }
            }
        }
        if !por_estado.is_empty() {
            // Quem espera você primeiro, depois erro, depois a ordem dos estados.
            por_estado.sort_by_key(|(e, _)| match e {
                Estado::EsperandoVoce => 0,
                Estado::Erro => 1,
                outro => 2 + Estado::TODOS.iter().position(|x| x == outro).unwrap_or(9),
            });
            let mut f = caixa_flutuante(linha_z(10.0, 1.0))
                .h(px(32.0))
                .px(px(10.0))
                .estilo(tipo::CAPTION)
                .peso(400.0)
                .text_color(t.text_muted)
                .child(tr("Out of the frame", "Fora do quadro"));
            let mut nome = Vec::new();
            for (e, n) in &por_estado {
                nome.push(format!("{n} {}", e.palavra().to_lowercase()));
                f = f.child(
                    linha_z(4.0, 1.0)
                        .font_family(fonte::MONO)
                        .text_color(t.text)
                        .child(no::marca(*e, t))
                        .child(n.to_string()),
                );
            }
            camada = camada.child(div().absolute().top(px(topo)).right(px(12.0)).child(
                f.id("fora-do-quadro").role(Role::Status).aria_label(trf!(
                    "Out of the frame: {}",
                    "Fora do quadro: {}",
                    nome.join(", ")
                )),
            ));
        }
    }

    // Ferramentas.
    let ferramentas = caixa_flutuante(linha_z(2.0, 1.0))
        .h(px(36.0))
        .px(px(3.0))
        .child(
            Botao::icone(
                "ferramenta-selecionar",
                IconName::MousePointerClick,
                tr("Select and move", "Selecionar e mover"),
            )
            .selecionado(true)
            .tamanho(TamanhoBotao::Sm),
        )
        .child(
            Botao::icone(
                "ferramenta-nota",
                IconName::StickyNote,
                tr("New note", "Nova nota"),
            )
            .tamanho(TamanhoBotao::Sm)
            .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| a.nova_nota(cx))),
        )
        .child(div().w(px(1.0)).h(px(20.0)).mx(px(4.0)).bg(t.divider))
        .child(
            Botao::new("ferramenta-recrutar", tr("Recruit", "Recrutar"))
                .fantasma()
                .tamanho(TamanhoBotao::Sm)
                .com_icone(IconName::Plus)
                .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| {
                    a.estado.recrutar.aberto = true;
                    cx.notify();
                })),
        );
    camada = camada.child(
        div()
            .absolute()
            .bottom(px(12.0))
            .left(px(12.0))
            .child(ferramentas),
    );

    // Zoom.
    let pct = format!("{}%", (c.camera.zoom * 100.0).round() as i32);
    let zoom = caixa_flutuante(linha_z(2.0, 1.0))
        .h(px(36.0))
        .px(px(3.0))
        .child(
            Botao::icone("zoom-menos", IconName::Minus, tr("Zoom out", "Afastar"))
                .tamanho(TamanhoBotao::Sm)
                .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| a.zoom_passo(false, cx))),
        )
        .child(
            div()
                .id("zoom-atual")
                .w(px(44.0))
                .flex()
                .justify_center()
                .mono(11.0, 14.0)
                .text_color(t.text)
                .role(Role::Status)
                .aria_label(format!("Zoom {pct}"))
                .child(SharedString::from(pct)),
        )
        .child(
            Botao::icone("zoom-mais", IconName::Plus, tr("Zoom in", "Aproximar"))
                .tamanho(TamanhoBotao::Sm)
                .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| a.zoom_passo(true, cx))),
        )
        .child(
            Botao::icone(
                "zoom-tudo",
                IconName::Maximize,
                tr("Show everything", "Mostrar tudo"),
            )
            .tamanho(TamanhoBotao::Sm)
            .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| {
                let agora = a.fonte.modelo().agora_ms;
                a.estado.canvas.enquadrar_tudo(agora);
                cx.notify();
            })),
        );
    camada = camada.child(
        div()
            .absolute()
            .bottom(px(12.0))
            .right(px(12.0))
            .child(zoom),
    );

    // Dispensa com Desfazer.
    if let Some(toast) = &c.toast {
        let falta = ((toast.ate_ms - modelo.agora_ms).max(0) + 999) / 1000;
        let token = toast.token.clone();
        let el = caixa_flutuante(linha_z(12.0, 1.0))
            .h(px(40.0))
            .pl(px(12.0))
            .pr(px(4.0))
            .estilo(tipo::SMALL)
            .text_color(t.text)
            .id("aviso-de-dispensa")
            .role(Role::Status)
            .aria_label(trf!(
                "{} dismissed, ends in {falta} s",
                "{} dispensado, encerra em {falta} s",
                toast.nome
            ))
            .child(SharedString::from(trf!(
                "{} dismissed · ends in {falta} s",
                "{} dispensado · encerra em {falta} s",
                toast.nome
            )))
            .child(
                Botao::new("desfazer-dispensa", tr("Undo", "Desfazer"))
                    .tamanho(TamanhoBotao::Sm)
                    .ao_clicar(cx.listener(move |a: &mut Argos, _, _, cx| {
                        a.fonte.enviar(crate::fonte::Comando::Desfazer {
                            token: token.clone(),
                        });
                        a.estado.canvas.toast = None;
                        cx.notify();
                    })),
            );
        // Logo abaixo do nó que vai encerrar; fora do quadro, no pé da área.
        let sob_o_no = c
            .caixa_do_agente(&toast.sessao)
            .filter(|r| camera::visivel(&c.camera, c.area, r, 0.0))
            .map(|r| caixa_tela(c, &r));
        camada = match sob_o_no {
            Some(r) if r.baixo() + 52.0 < c.area.h => camada.child(
                div()
                    .absolute()
                    .left(px(r.x.max(12.0)))
                    .top(px(r.baixo() + 8.0))
                    .child(el),
            ),
            _ => camada.child(
                div()
                    .absolute()
                    .bottom(px(60.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(el),
            ),
        };
    }
    camada.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transicao_desligavel_e_enquadrado_some_com_pan() {
        let mut e = EstadoDoCanvas {
            movimento: false,
            ..Default::default()
        };
        let para = Camera {
            centro: Ponto { x: 10.0, y: 0.0 },
            zoom: 0.4,
        };
        e.ir_para(para, 0);
        assert_eq!(e.camera, para);
        assert!(e.transicao.is_none());
        assert_eq!(e.detalhe, Detalhe::Resumo);
        e.enquadrado = Some("x".into());
        e.mexer(Camera { zoom: 0.52, ..para });
        assert!(e.enquadrado.is_none());
        // Histerese: 0,52 ainda é resumo; 0,6 volta ao terminal.
        assert_eq!(e.detalhe, Detalhe::Resumo);
        e.mexer(Camera { zoom: 0.6, ..para });
        assert_eq!(e.detalhe, Detalhe::Terminal);
    }

    #[test]
    fn com_movimento_a_camera_anda_e_assenta() {
        let mut e = EstadoDoCanvas {
            movimento: true,
            ..Default::default()
        };
        let para = Camera {
            centro: Ponto { x: 100.0, y: 0.0 },
            zoom: 1.0,
        };
        e.ir_para(para, 1000);
        assert!(e.animar(1100));
        assert!(e.camera.centro.x > 0.0 && e.camera.centro.x < 100.0);
        assert!(!e.animar(1300));
        assert_eq!(e.camera, para);
    }

    fn estado_da_demo(c: crate::fonte::Cenario, area: Tamanho) -> EstadoDoCanvas {
        use crate::fonte::{Fonte, FonteDemo, mapear};
        let f = FonteDemo::nova(c, 0);
        let m = f.modelo();
        EstadoDoCanvas {
            movimento: false,
            canvas: m.canvas.clone(),
            agentes: m
                .agentes
                .iter()
                .map(|a| mapear::no_de_agente(a, m))
                .collect(),
            dobradas: m.convocacoes.iter().map(|v| v.id.clone()).collect(),
            area,
            ..Default::default()
        }
    }

    #[test]
    fn abertura_enquadra_o_grupo_o_agente_ou_todos() {
        use crate::fonte::Cenario;
        let larga = Tamanho { w: 990.0, h: 875.0 };
        // Cabe o grupo com o terminal legível: enquadra o grupo.
        let mut e = estado_da_demo(Cenario::Padrao, larga);
        e.enquadrar_na_abertura(Some("s-diario-v2"), "diario-v2".into(), 0);
        assert_eq!(e.enquadrado.as_deref(), Some("diario-v2"));
        assert!(e.camera.zoom >= ZOOM_DO_GRUPO);
        assert_eq!(e.detalhe, Detalhe::Terminal);
        let grupo = e.camera;

        // Janela estreita: o grupo não cabe legível, enquadra só o agente.
        let mut e = estado_da_demo(Cenario::Padrao, Tamanho { w: 560.0, h: 700.0 });
        e.enquadrar_na_abertura(Some("s-diario-v2"), "diario-v2".into(), 0);
        assert_eq!(e.enquadrado.as_deref(), Some("diario-v2"));
        assert_ne!(e.camera.centro, grupo.centro);

        // Muitos agentes: todos os grupos.
        let mut e = estado_da_demo(Cenario::Muitos, larga);
        e.enquadrar_na_abertura(Some("s-diario-v2"), "diario-v2".into(), 0);
        assert!(e.enquadrado.is_none());

        // Sem decisão: todos os grupos.
        let mut e = estado_da_demo(Cenario::NinguemEsperando, larga);
        e.enquadrar_na_abertura(None, String::new(), 0);
        assert!(e.enquadrado.is_none());
    }

    #[test]
    fn framing_keeps_out_of_the_banner() {
        use crate::fonte::Cenario;
        let mut e = estado_da_demo(Cenario::Muitos, Tamanho { w: 990.0, h: 875.0 });
        let caixa = e.exibicao().caixa().unwrap();
        for topo in [0.0, 54.0] {
            e.coberto_no_topo = topo;
            e.enquadrar_tudo(0);
            let na_tela = camera::retangulo_na_tela(&e.camera, e.area, &caixa);
            assert!(na_tela.y >= topo + camera::MARGEM - 0.5, "{na_tela:?}");
            assert!(
                na_tela.baixo() <= e.area.h - camera::MARGEM + 0.5,
                "{na_tela:?}"
            );
        }
    }

    #[test]
    fn faixa_dobrada_tem_a_largura_das_celulas() {
        use crate::fonte::Cenario;
        let e = estado_da_demo(Cenario::Padrao, Tamanho { w: 990.0, h: 875.0 });
        let exib = e.exibicao();
        assert_eq!(exib.faixas.len(), 1);
        assert!(exib.faixas[0].caixa.w <= layout::LARGURA_MINIMA_DA_FAIXA + 0.5);
    }

    #[test]
    fn numero_com_ponto_de_milhar() {
        assert_eq!(formato_numero(240), "240");
        assert_eq!(formato_numero(1240), "1.240");
        assert_eq!(formato_numero(1234567), "1.234.567");
    }
}
