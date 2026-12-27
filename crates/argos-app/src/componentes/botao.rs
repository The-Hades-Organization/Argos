//! Botão: primária (uma por tela), secundária, fantasma e ícone, nos seis estados das regras de interação.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::tooltip::Tooltip;
use hades_ui::{Icon, IconName};

use super::comum::{ComEstilo, KeyboardTarget, Tecla, giro};
use crate::modelo::PapelDoBotao;
use crate::tema::{Tema, medida, tema};

type AoClicar = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Variante do botão.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Variante {
    /// A ação que o dono mais faz naquela decisão. Uma por tela. Neutra: o rosa é só de quem espera.
    Primaria,
    /// Alternativas da mesma decisão.
    #[default]
    Secundaria,
    /// Sair sem decidir.
    Fantasma,
    /// Ação de barra, só ícone; sempre com nome acessível.
    Icone,
}

impl From<PapelDoBotao> for Variante {
    fn from(p: PapelDoBotao) -> Self {
        match p {
            PapelDoBotao::Primario => Variante::Primaria,
            PapelDoBotao::Secundario => Variante::Secundaria,
            PapelDoBotao::Fantasma => Variante::Fantasma,
        }
    }
}

/// Altura do botão.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tamanho {
    /// 22 px (`btn xs`): linha da sessão, faixa, cabeça da decisão.
    Xs,
    /// 28 px: coluna e nó.
    #[default]
    Sm,
    /// 32 px: diálogo.
    Md,
}

/// Estado forçado, para a galeria mostrar a matriz sem o ponteiro.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Forcado {
    #[default]
    Nenhum,
    Hover,
    Pressionado,
    Foco,
}

#[derive(IntoElement)]
pub struct Botao {
    id: ElementId,
    rotulo: Option<SharedString>,
    nome_acessivel: Option<SharedString>,
    variante: Variante,
    tamanho: Tamanho,
    icone: Option<IconName>,
    icone_depois: Option<IconName>,
    tecla: Option<SharedString>,
    carregando: bool,
    desativado: Option<SharedString>,
    selecionado: bool,
    forcado: Forcado,
    vao_do_foco: Option<Hsla>,
    largura_minima: Option<f32>,
    largura_maxima: Option<f32>,
    ao_clicar: Option<AoClicar>,
}

impl Botao {
    pub fn new(id: impl Into<ElementId>, rotulo: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            rotulo: Some(rotulo.into()),
            nome_acessivel: None,
            variante: Variante::default(),
            tamanho: Tamanho::default(),
            icone: None,
            icone_depois: None,
            tecla: None,
            carregando: false,
            desativado: None,
            selecionado: false,
            forcado: Forcado::Nenhum,
            vao_do_foco: None,
            largura_minima: None,
            largura_maxima: None,
            ao_clicar: None,
        }
    }

    /// Botão só de ícone; `nome` é o nome acessível e a dica.
    pub fn icone(id: impl Into<ElementId>, icone: IconName, nome: impl Into<SharedString>) -> Self {
        let mut b = Self::new(id, "");
        b.rotulo = None;
        b.icone = Some(icone);
        b.nome_acessivel = Some(nome.into());
        b.variante = Variante::Icone;
        b
    }

    pub fn primaria(self) -> Self {
        self.variante(Variante::Primaria)
    }

    pub fn fantasma(self) -> Self {
        self.variante(Variante::Fantasma)
    }

    pub fn variante(mut self, v: Variante) -> Self {
        self.variante = v;
        self
    }

    pub fn tamanho(mut self, t: Tamanho) -> Self {
        self.tamanho = t;
        self
    }

    /// Ícone antes do rótulo.
    pub fn com_icone(mut self, i: IconName) -> Self {
        self.icone = Some(i);
        self
    }

    /// Ícone depois do rótulo (seta de recolher, chevron de "Ver todos").
    pub fn icone_depois(mut self, i: IconName) -> Self {
        self.icone_depois = Some(i);
        self
    }

    /// Tecla de atalho à direita, em `kbd`.
    pub fn tecla(mut self, t: impl Into<SharedString>) -> Self {
        self.tecla = Some(t.into());
        self
    }

    /// Mesma largura, giro no lugar do rótulo, sem clique.
    pub fn carregando(mut self, c: bool) -> Self {
        self.carregando = c;
        self
    }

    /// Desativa com o motivo (na dica e no leitor de tela).
    pub fn desativado(mut self, motivo: impl Into<SharedString>) -> Self {
        self.desativado = Some(motivo.into());
        self
    }

    /// Botão de ícone que liga e desliga, ou botão "Detalhes" aberto: `tint-selected`.
    pub fn selecionado(mut self, s: bool) -> Self {
        self.selecionado = s;
        self
    }

    pub fn forcado(mut self, f: Forcado) -> Self {
        self.forcado = f;
        self
    }

    /// Cor do vão do anel de foco (o chão em volta); por padrão `canvas`.
    pub fn vao_do_foco(mut self, c: Hsla) -> Self {
        self.vao_do_foco = Some(c);
        self
    }

    /// Largura mínima fixa ("Copiar" que vira "Copiado" sem empurrar nada).
    pub fn largura_minima(mut self, l: f32) -> Self {
        self.largura_minima = Some(l);
        self
    }

    /// Largura máxima: o rótulo corta com reticências (squad na linha da sessão).
    pub fn largura_maxima(mut self, l: f32) -> Self {
        self.largura_maxima = Some(l);
        self
    }

    pub fn nome_acessivel(mut self, n: impl Into<SharedString>) -> Self {
        self.nome_acessivel = Some(n.into());
        self
    }

    pub fn ao_clicar(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_clicar = Some(Rc::new(f));
        self
    }
}

/// Cores de um botão: (fundo, fio, texto).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cores {
    fundo: Option<Hsla>,
    fio: Option<Hsla>,
    texto: Hsla,
}

fn cores(v: Variante, t: &Tema) -> Cores {
    match v {
        Variante::Primaria => Cores {
            fundo: Some(t.primary),
            fio: None,
            texto: t.on_primary,
        },
        Variante::Secundaria => Cores {
            fundo: Some(t.fill_1),
            fio: Some(t.border),
            texto: t.text,
        },
        Variante::Fantasma | Variante::Icone => Cores {
            fundo: None,
            fio: None,
            texto: t.text_muted,
        },
    }
}

fn cores_hover(v: Variante, t: &Tema) -> Cores {
    let c = cores(v, t);
    match v {
        Variante::Primaria => Cores {
            fundo: Some(t.primary_hover),
            ..c
        },
        Variante::Secundaria => Cores {
            fio: Some(t.border_hover),
            ..c
        },
        Variante::Fantasma => Cores {
            fundo: Some(t.tint_hover),
            ..c
        },
        Variante::Icone => Cores {
            fundo: Some(t.tint_hover),
            texto: t.text,
            ..c
        },
    }
}

fn cores_pressionado(v: Variante, t: &Tema) -> Cores {
    let c = cores(v, t);
    match v {
        Variante::Primaria => Cores {
            fundo: Some(t.primary_pressed),
            ..c
        },
        Variante::Secundaria => Cores {
            fundo: Some(t.tint_pressed),
            ..c
        },
        Variante::Fantasma => Cores {
            fundo: Some(t.tint_pressed),
            ..c
        },
        Variante::Icone => Cores {
            fundo: Some(t.tint_pressed),
            texto: t.text,
            ..c
        },
    }
}

fn cores_desativado(v: Variante, t: &Tema) -> Cores {
    match v {
        Variante::Primaria => Cores {
            fundo: Some(t.fill_1),
            fio: None,
            texto: t.text_disabled,
        },
        Variante::Secundaria | Variante::Fantasma => Cores {
            fundo: None,
            fio: Some(t.divider),
            texto: t.text_disabled,
        },
        Variante::Icone => Cores {
            fundo: None,
            fio: None,
            texto: t.text_disabled,
        },
    }
}

impl RenderOnce for Botao {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let v = self.variante;
        let desativado = self.desativado.is_some() && !self.carregando;
        let mut c = if desativado {
            cores_desativado(v, &t)
        } else {
            match self.forcado {
                Forcado::Hover => cores_hover(v, &t),
                Forcado::Pressionado => cores_pressionado(v, &t),
                _ => cores(v, &t),
            }
        };
        if self.selecionado && !desativado {
            c.fundo = Some(t.tint_selected);
            if v == Variante::Icone {
                c.texto = t.text;
            }
        }
        let (altura, pad, tam_texto, tam_icone, vao) = match self.tamanho {
            Tamanho::Xs => (medida::CONTROLE_XS, 6.0, 11.0, 12.0, 4.0),
            Tamanho::Sm => (medida::CONTROLE_SM, 10.0, 12.0, 16.0, 6.0),
            Tamanho::Md => (medida::CONTROLE_MD, 12.0, 13.0, 16.0, 6.0),
        };
        let so_icone = self.rotulo.is_none();
        let mut b = div()
            .id(self.id.clone())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(vao))
            .h(px(altura))
            .border_1()
            .border_color(c.fio.unwrap_or(gpui::transparent_black()))
            .text_color(c.texto)
            .text_size(px(tam_texto))
            .line_height(px(16.0))
            .peso(600.0)
            .whitespace_nowrap();
        b = if so_icone {
            b.w(px(altura))
        } else {
            b.px(px(pad - 1.0))
        };
        if let Some(l) = self.largura_minima {
            b = b.min_w(px(l));
        }
        if let Some(l) = self.largura_maxima {
            b = b.max_w(px(l)).flex_shrink_1().min_w_0().overflow_hidden();
        }
        if let Some(f) = c.fundo {
            b = b.bg(f);
        }
        let vao_do_foco = self.vao_do_foco.unwrap_or(t.canvas);
        if self.forcado == Forcado::Foco {
            b = b.shadow(t.anel_de_foco_sobre(vao_do_foco));
        }
        // Conteúdo: no carregando fica invisível, para a largura não mudar, e o giro vai por cima.
        let opac = if self.carregando { 0.0 } else { 1.0 };
        let mut conteudo = div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(vao))
            .opacity(opac);
        if let Some(i) = self.icone {
            conteudo = conteudo.child(Icon::new(i).size(px(tam_icone)).color(c.texto));
        }
        if let Some(r) = self.rotulo.clone() {
            conteudo = conteudo.child(div().min_w_0().truncate().child(r));
        }
        if let Some(i) = self.icone_depois {
            conteudo = conteudo.child(Icon::new(i).size(px(12.0)).color(c.texto));
        }
        if let Some(k) = self.tecla.clone() {
            conteudo = conteudo.child(Tecla::new(k).cor(c.texto));
        }
        b = b.child(conteudo);
        if self.carregando {
            b = b.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(giro((self.id.clone(), "giro"), 12.0, c.texto)),
            );
        }
        let nome = self
            .nome_acessivel
            .clone()
            .or_else(|| self.rotulo.clone())
            .unwrap_or_default();
        let mut b = b.role(Role::Button).aria_label(nome.clone());
        if let Some(k) = &self.tecla {
            b = b.aria_keyshortcuts(k.clone());
        }
        if so_icone && self.desativado.is_none() {
            b = b.tooltip(move |w, cx| Tooltip::new(nome.clone()).build(w, cx));
        }
        if let Some(motivo) = self.desativado
            && !self.carregando
        {
            return b
                .cursor_not_allowed()
                .aria_description(motivo.clone())
                .tooltip(move |w, cx| Tooltip::new(motivo.clone()).build(w, cx))
                .into_any_element();
        }
        if self.carregando {
            return b.into_any_element();
        }
        let h = cores_hover(v, &t);
        let p = cores_pressionado(v, &t);
        let selecionado = self.selecionado;
        let anel = t.anel_de_foco_sobre(vao_do_foco);
        let mut b = b
            .cursor_pointer()
            .keyboard_target()
            .hover(move |s| {
                let mut s = s.text_color(h.texto);
                if let Some(f) = h.fio {
                    s = s.border_color(f);
                }
                match h.fundo {
                    Some(f) if !selecionado => s.bg(f),
                    _ => s,
                }
            })
            .active(move |s| {
                let s = s.text_color(p.texto);
                match p.fundo {
                    Some(f) => s.bg(f),
                    None => s,
                }
            })
            .focus_visible(move |s| s.shadow(anel.clone()));
        if let Some(f) = self.ao_clicar {
            b = b.on_click(move |e, w, cx| f(e, w, cx));
        }
        b.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primaria_e_neutra_e_nunca_rosa() {
        for t in [Tema::escuro(), Tema::claro()] {
            let c = cores(Variante::Primaria, &t);
            assert_eq!(c.fundo, Some(t.primary));
            assert_ne!(c.fundo, Some(t.agent_waiting));
            assert_eq!(c.texto, t.on_primary);
        }
    }

    #[test]
    fn hover_da_peca_com_borda_so_escurece_o_fio() {
        let t = Tema::escuro();
        let n = cores(Variante::Secundaria, &t);
        let h = cores_hover(Variante::Secundaria, &t);
        assert_eq!(h.fundo, n.fundo);
        assert_eq!(h.fio, Some(t.border_hover));
    }

    #[test]
    fn desativado_usa_texto_desativado() {
        let t = Tema::claro();
        for v in [
            Variante::Primaria,
            Variante::Secundaria,
            Variante::Fantasma,
            Variante::Icone,
        ] {
            assert_eq!(cores_desativado(v, &t).texto, t.text_disabled);
        }
        assert_eq!(
            cores_desativado(Variante::Primaria, &t).fundo,
            Some(t.fill_1)
        );
    }
}
