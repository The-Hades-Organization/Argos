//! Pure math of the canvas gestures: resizing by an edge, the selection rectangle, the node under the mouse and the
//! text of the undo notice. No gpui: tested here.

use argos_core::canvas::{Cabo, No, Ponto, Retangulo, Tamanho, TipoNo};
use argos_core::{tr, trf};

use super::layout::Exibicao;

/// Smallest agent node: the terminal still shows about 40 columns and 8 rows, and the header fits with the state.
pub const MINIMO_AGENTE: Tamanho = Tamanho { w: 360.0, h: 220.0 };
/// Smallest note: two short lines of text.
pub const MINIMO_NOTA: Tamanho = Tamanho { w: 140.0, h: 72.0 };
/// Width of the sensitive edge strip, in screen px (it does not scale with zoom: the target stays grabbable).
pub const BORDA_SENSIVEL: f32 = 6.0;
/// How long the undo notice lasts (the same deadline as a dismissal).
pub const JANELA_DESFAZER_MS: i64 = 5_000;

/// Which edges a resize pulls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Borda {
    pub esquerda: bool,
    pub direita: bool,
    pub cima: bool,
    pub baixo: bool,
}

impl Borda {
    pub const E: Borda = Borda::de(true, false, false, false);
    pub const D: Borda = Borda::de(false, true, false, false);
    pub const C: Borda = Borda::de(false, false, true, false);
    pub const B: Borda = Borda::de(false, false, false, true);
    pub const CE: Borda = Borda::de(true, false, true, false);
    pub const CD: Borda = Borda::de(false, true, true, false);
    pub const BE: Borda = Borda::de(true, false, false, true);
    pub const BD: Borda = Borda::de(false, true, false, true);
    /// All eight, in drawing order (sides before corners, which stay on top).
    pub const TODAS: [Borda; 8] = [
        Borda::E,
        Borda::D,
        Borda::C,
        Borda::B,
        Borda::CE,
        Borda::CD,
        Borda::BE,
        Borda::BD,
    ];

    const fn de(esquerda: bool, direita: bool, cima: bool, baixo: bool) -> Borda {
        Borda {
            esquerda,
            direita,
            cima,
            baixo,
        }
    }

    pub fn canto(self) -> bool {
        (self.esquerda || self.direita) && (self.cima || self.baixo)
    }

    /// Short name for element ids ("bd", "e").
    pub fn nome(self) -> &'static str {
        match (self.cima, self.baixo, self.esquerda, self.direita) {
            (true, _, true, _) => "ce",
            (true, _, _, true) => "cd",
            (_, true, true, _) => "be",
            (_, true, _, true) => "bd",
            (true, ..) => "c",
            (_, true, ..) => "b",
            (_, _, true, _) => "e",
            _ => "d",
        }
    }
}

/// The new rectangle of a node pulled by `borda` by (`dx`, `dy`) on the canvas, not below `minimo`. Pulling the edge
/// on the left or top moves the corner; the opposite edge stays put.
pub fn redimensionar(
    inicio: Retangulo,
    borda: Borda,
    dx: f32,
    dy: f32,
    minimo: Tamanho,
) -> Retangulo {
    let mut r = inicio;
    if borda.direita {
        r.w = (inicio.w + dx).max(minimo.w);
    }
    if borda.baixo {
        r.h = (inicio.h + dy).max(minimo.h);
    }
    if borda.esquerda {
        r.w = (inicio.w - dx).max(minimo.w);
        r.x = inicio.direita() - r.w;
    }
    if borda.cima {
        r.h = (inicio.h - dy).max(minimo.h);
        r.y = inicio.baixo() - r.h;
    }
    Retangulo {
        x: r.x.round(),
        y: r.y.round(),
        w: r.w.round(),
        h: r.h.round(),
    }
}

/// Minimum size of a node by its type.
pub fn minimo_de(no: &No) -> Tamanho {
    match no.tipo {
        TipoNo::Agente(_) => MINIMO_AGENTE,
        TipoNo::Nota { .. } => MINIMO_NOTA,
    }
}

/// Rectangle between two points, in any order.
pub fn retangulo_entre(a: (f32, f32), b: (f32, f32)) -> Retangulo {
    Retangulo {
        x: a.0.min(b.0),
        y: a.1.min(b.1),
        w: (a.0 - b.0).abs(),
        h: (a.1 - b.1).abs(),
    }
}

fn cruza(a: &Retangulo, b: &Retangulo) -> bool {
    a.x <= b.direita() && b.x <= a.direita() && a.y <= b.baixo() && b.y <= a.baixo()
}

/// Nodes the selection rectangle touches (canvas coordinates), as in tldraw: touching is enough.
pub fn nos_no_retangulo(exib: &Exibicao, r: &Retangulo) -> Vec<String> {
    exib.nos
        .iter()
        .filter(|n| cruza(&n.caixa, r))
        .map(|n| n.id.clone())
        .collect()
}

/// The node under the canvas point (the last drawn wins, as on screen).
pub fn no_em(exib: &Exibicao, p: Ponto) -> Option<String> {
    exib.nos
        .iter()
        .rev()
        .find(|n| {
            p.x >= n.caixa.x
                && p.x <= n.caixa.direita()
                && p.y >= n.caixa.y
                && p.y <= n.caixa.baixo()
        })
        .map(|n| n.id.clone())
}

/// The cables touching any of the nodes (to undo removing a note with its cables).
pub fn cabos_de<'a>(cabos: &'a [Cabo], ids: &[String]) -> Vec<&'a Cabo> {
    cabos
        .iter()
        .filter(|c| ids.contains(&c.de) || ids.contains(&c.para))
        .collect()
}

/// Text of the undo notice: "diario-v2 dismissed · ends in 4 s", "2 agents dismissed and 1 note deleted · end in
/// 4 s", "Note deleted".
pub fn texto_do_aviso(agentes: &[String], notas: usize, falta_s: i64) -> String {
    let parte_agentes = match agentes {
        [] => None,
        [um] => Some(trf!("{um} dismissed", "{um} dispensado")),
        v => Some(trf!(
            "{} agents dismissed",
            "{} agentes dispensados",
            v.len()
        )),
    };
    let parte_notas = match notas {
        0 => None,
        1 if parte_agentes.is_some() => Some(tr("1 note deleted", "1 nota apagada").to_owned()),
        1 => Some(tr("Note deleted", "Nota apagada").to_owned()),
        n => Some(trf!("{n} notes deleted", "{n} notas apagadas")),
    };
    let corpo = match (parte_agentes, parte_notas) {
        (Some(a), Some(n)) => trf!("{a} and {n}", "{a} e {n}"),
        (Some(a), None) => a,
        (None, Some(n)) => n,
        (None, None) => String::new(),
    };
    match agentes.len() {
        0 => corpo,
        1 => trf!(
            "{corpo} · ends in {falta_s} s",
            "{corpo} · encerra em {falta_s} s"
        ),
        _ => trf!(
            "{corpo} · end in {falta_s} s",
            "{corpo} · encerram em {falta_s} s"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telas::canvas::layout::NoNaTela;

    fn r(x: f32, y: f32, w: f32, h: f32) -> Retangulo {
        Retangulo { x, y, w, h }
    }

    #[test]
    fn resize_by_the_right_edge_and_the_bottom_corner() {
        let i = r(100.0, 100.0, 520.0, 340.0);
        assert_eq!(
            redimensionar(i, Borda::D, 80.0, 999.0, MINIMO_AGENTE),
            r(100.0, 100.0, 600.0, 340.0)
        );
        assert_eq!(
            redimensionar(i, Borda::BD, -40.0, 60.0, MINIMO_AGENTE),
            r(100.0, 100.0, 480.0, 400.0)
        );
    }

    #[test]
    fn pulling_left_and_top_moves_the_corner_and_holds_the_opposite_edge() {
        let i = r(100.0, 100.0, 520.0, 340.0);
        let n = redimensionar(i, Borda::CE, 50.0, -30.0, MINIMO_AGENTE);
        assert_eq!(n, r(150.0, 70.0, 470.0, 370.0));
        assert_eq!(n.direita(), i.direita());
        assert_eq!(n.baixo(), i.baixo());
    }

    #[test]
    fn never_goes_below_the_readable_minimum() {
        let i = r(0.0, 0.0, 520.0, 340.0);
        let n = redimensionar(i, Borda::BE, 900.0, -900.0, MINIMO_AGENTE);
        assert_eq!((n.w, n.h), (MINIMO_AGENTE.w, MINIMO_AGENTE.h));
        assert_eq!(n.direita(), i.direita(), "the right edge stays put");
        let nota = redimensionar(
            r(0.0, 0.0, 240.0, 160.0),
            Borda::BD,
            -999.0,
            -999.0,
            MINIMO_NOTA,
        );
        assert_eq!((nota.w, nota.h), (MINIMO_NOTA.w, MINIMO_NOTA.h));
    }

    #[test]
    fn edge_names_are_unique() {
        let mut v: Vec<&str> = Borda::TODAS.iter().map(|b| b.nome()).collect();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), 8);
        assert!(Borda::BD.canto() && !Borda::D.canto());
    }

    fn exib() -> Exibicao {
        Exibicao {
            nos: vec![
                NoNaTela {
                    id: "a".into(),
                    caixa: r(0.0, 0.0, 100.0, 100.0),
                },
                NoNaTela {
                    id: "b".into(),
                    caixa: r(200.0, 0.0, 100.0, 100.0),
                },
                NoNaTela {
                    id: "c".into(),
                    caixa: r(50.0, 50.0, 100.0, 100.0),
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn the_rectangle_takes_what_it_touches_in_any_direction() {
        let e = exib();
        let sel = retangulo_entre((210.0, 120.0), (90.0, -10.0));
        assert_eq!(nos_no_retangulo(&e, &sel), vec!["a", "b", "c"]);
        let so_b = retangulo_entre((250.0, 10.0), (260.0, 20.0));
        assert_eq!(nos_no_retangulo(&e, &so_b), vec!["b"]);
        let nada = retangulo_entre((160.0, 110.0), (190.0, 190.0));
        assert!(nos_no_retangulo(&e, &nada).is_empty());
    }

    #[test]
    fn the_node_under_the_mouse_is_the_topmost() {
        let e = exib();
        assert_eq!(no_em(&e, Ponto { x: 60.0, y: 60.0 }).as_deref(), Some("c"));
        assert_eq!(no_em(&e, Ponto { x: 10.0, y: 10.0 }).as_deref(), Some("a"));
        assert_eq!(no_em(&e, Ponto { x: 180.0, y: 10.0 }), None);
    }

    #[test]
    fn the_undo_notice_says_how_many_and_the_deadline() {
        argos_core::lang::set_for_this_thread(Some(argos_core::lang::Lang::Portuguese));
        assert_eq!(
            texto_do_aviso(&["diario-v2".into()], 0, 4),
            "diario-v2 dispensado · encerra em 4 s"
        );
        assert_eq!(
            texto_do_aviso(&["a".into(), "b".into()], 1, 5),
            "2 agentes dispensados e 1 nota apagada · encerram em 5 s"
        );
        assert_eq!(texto_do_aviso(&[], 1, 5), "Nota apagada");
        assert_eq!(texto_do_aviso(&[], 3, 5), "3 notas apagadas");
        argos_core::lang::set_for_this_thread(Some(argos_core::lang::Lang::English));
        assert_eq!(
            texto_do_aviso(&["a".into(), "b".into()], 1, 5),
            "2 agents dismissed and 1 note deleted · end in 5 s"
        );
        argos_core::lang::set_for_this_thread(None);
    }
}
