//! A câmera do canvas, pura: canvas ↔ tela, pan, zoom em torno de um ponto, passos do controle e a transição curta
//! ao enquadrar.

use argos_core::canvas::{Camera, Ponto, Retangulo, Tamanho, enquadrar_caixa};

pub const ZOOM_MIN: f32 = 0.1;
pub const ZOOM_MAX: f32 = 2.0;
/// Passos do controle de zoom (− e +).
pub const PASSOS: [f32; 12] = [
    0.1, 0.25, 0.35, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.25, 1.5, 2.0,
];
/// Margem ao enquadrar, em pixels de tela.
pub const MARGEM: f32 = 64.0;

/// Ponto do canvas → pixel da área (origem no canto de cima à esquerda da área).
pub fn para_tela(c: &Camera, area: Tamanho, p: Ponto) -> (f32, f32) {
    (
        (p.x - c.centro.x) * c.zoom + area.w / 2.0,
        (p.y - c.centro.y) * c.zoom + area.h / 2.0,
    )
}

/// Pixel da área → ponto do canvas.
pub fn para_canvas(c: &Camera, area: Tamanho, x: f32, y: f32) -> Ponto {
    Ponto {
        x: (x - area.w / 2.0) / c.zoom + c.centro.x,
        y: (y - area.h / 2.0) / c.zoom + c.centro.y,
    }
}

/// Retângulo do canvas na tela.
pub fn retangulo_na_tela(c: &Camera, area: Tamanho, r: &Retangulo) -> Retangulo {
    let (x, y) = para_tela(c, area, Ponto { x: r.x, y: r.y });
    Retangulo {
        x,
        y,
        w: r.w * c.zoom,
        h: r.h * c.zoom,
    }
}

/// Arrastar o fundo `dx, dy` pixels.
pub fn arrastar(c: Camera, dx: f32, dy: f32) -> Camera {
    Camera {
        centro: Ponto {
            x: c.centro.x - dx / c.zoom,
            y: c.centro.y - dy / c.zoom,
        },
        zoom: c.zoom,
    }
}

/// Zoom para `zoom`, mantendo parado o ponto do canvas sob o pixel `(x, y)`.
pub fn zoom_em(c: Camera, area: Tamanho, x: f32, y: f32, zoom: f32) -> Camera {
    let zoom = zoom.clamp(ZOOM_MIN, ZOOM_MAX);
    let sob = para_canvas(&c, area, x, y);
    Camera {
        centro: Ponto {
            x: sob.x - (x - area.w / 2.0) / zoom,
            y: sob.y - (y - area.h / 2.0) / zoom,
        },
        zoom,
    }
}

/// Fator de zoom de uma rolagem com Ctrl (ou de uma pinça): suave e simétrico.
pub fn fator_da_roda(dy_px: f32) -> f32 {
    (-dy_px / 400.0).exp().clamp(0.5, 2.0)
}

/// Próximo passo do controle (`mais` aproxima).
pub fn passo(zoom: f32, mais: bool) -> f32 {
    if mais {
        PASSOS
            .iter()
            .copied()
            .find(|p| *p > zoom + 0.005)
            .unwrap_or(ZOOM_MAX)
    } else {
        PASSOS
            .iter()
            .rev()
            .copied()
            .find(|p| *p < zoom - 0.005)
            .unwrap_or(ZOOM_MIN)
    }
}

/// O retângulo aparece (mesmo que em parte) na área.
pub fn visivel(c: &Camera, area: Tamanho, r: &Retangulo, folga: f32) -> bool {
    let t = retangulo_na_tela(c, area, r);
    t.x < area.w + folga && t.direita() > -folga && t.y < area.h + folga && t.baixo() > -folga
}

/// O retângulo está inteiro na área.
pub fn inteiro(c: &Camera, area: Tamanho, r: &Retangulo) -> bool {
    let t = retangulo_na_tela(c, area, r);
    t.x >= 0.0 && t.y >= 0.0 && t.direita() <= area.w && t.baixo() <= area.h
}

/// Câmera que mostra a caixa, sem passar de 100%.
pub fn enquadrar(caixa: Retangulo, area: Tamanho) -> Camera {
    enquadrar_caixa(caixa, area, MARGEM)
}

/// Transição curta entre duas câmeras.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transicao {
    pub de: Camera,
    pub para: Camera,
    pub inicio_ms: i64,
    pub duracao_ms: i64,
}

impl Transicao {
    /// A câmera no instante; `true` quando acabou.
    pub fn em(&self, agora_ms: i64) -> (Camera, bool) {
        if self.duracao_ms <= 0 {
            return (self.para, true);
        }
        let t = ((agora_ms - self.inicio_ms) as f32 / self.duracao_ms as f32).clamp(0.0, 1.0);
        // Saída exponencial: começa rápido e assenta.
        let e = 1.0 - (1.0 - t).powi(3);
        // O zoom anda em escala logarítmica, para não parecer acelerar.
        let z = (self.de.zoom.ln() + (self.para.zoom.ln() - self.de.zoom.ln()) * e).exp();
        let c = Camera {
            centro: Ponto {
                x: self.de.centro.x + (self.para.centro.x - self.de.centro.x) * e,
                y: self.de.centro.y + (self.para.centro.y - self.de.centro.y) * e,
            },
            zoom: z,
        };
        (c, t >= 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Tamanho = Tamanho {
        w: 1000.0,
        h: 800.0,
    };

    fn cam(x: f32, y: f32, z: f32) -> Camera {
        Camera {
            centro: Ponto { x, y },
            zoom: z,
        }
    }

    #[test]
    fn ida_e_volta_entre_tela_e_canvas() {
        let c = cam(100.0, 50.0, 0.5);
        let p = Ponto { x: 300.0, y: -20.0 };
        let (x, y) = para_tela(&c, AREA, p);
        let q = para_canvas(&c, AREA, x, y);
        assert!((q.x - p.x).abs() < 1e-3 && (q.y - p.y).abs() < 1e-3);
        assert_eq!(para_tela(&c, AREA, c.centro), (500.0, 400.0));
    }

    #[test]
    fn zoom_mantem_o_ponto_sob_o_cursor() {
        let c = cam(0.0, 0.0, 1.0);
        let antes = para_canvas(&c, AREA, 800.0, 100.0);
        let z = zoom_em(c, AREA, 800.0, 100.0, 0.5);
        let depois = para_canvas(&z, AREA, 800.0, 100.0);
        assert!((antes.x - depois.x).abs() < 1e-3 && (antes.y - depois.y).abs() < 1e-3);
        assert_eq!(zoom_em(c, AREA, 0.0, 0.0, 99.0).zoom, ZOOM_MAX);
    }

    #[test]
    fn arrastar_move_o_conteudo_junto_com_o_mouse() {
        let c = cam(0.0, 0.0, 2.0);
        let a = arrastar(c, 100.0, 0.0);
        assert_eq!(a.centro.x, -50.0);
    }

    #[test]
    fn passos_do_controle() {
        assert_eq!(passo(0.9, true), 1.0);
        assert_eq!(passo(0.9, false), 0.8);
        assert_eq!(passo(0.93, false), 0.9);
        assert_eq!(passo(2.0, true), ZOOM_MAX);
        assert_eq!(passo(0.1, false), ZOOM_MIN);
        assert!(fator_da_roda(-100.0) > 1.0 && fator_da_roda(100.0) < 1.0);
    }

    #[test]
    fn visivel_e_inteiro() {
        let c = cam(0.0, 0.0, 1.0);
        let dentro = Retangulo {
            x: -10.0,
            y: -10.0,
            w: 20.0,
            h: 20.0,
        };
        assert!(visivel(&c, AREA, &dentro, 0.0) && inteiro(&c, AREA, &dentro));
        let fora = Retangulo {
            x: 600.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        };
        assert!(!visivel(&c, AREA, &fora, 0.0));
        assert!(visivel(&c, AREA, &fora, 200.0));
    }

    #[test]
    fn transicao_comeca_na_origem_e_termina_no_alvo() {
        let tr = Transicao {
            de: cam(0.0, 0.0, 1.0),
            para: cam(100.0, 0.0, 0.5),
            inicio_ms: 1000,
            duracao_ms: 250,
        };
        assert_eq!(tr.em(1000).0, tr.de);
        let (meio, fim) = tr.em(1125);
        assert!(!fim && meio.centro.x > 50.0 && meio.zoom < 1.0 && meio.zoom > 0.5);
        assert_eq!(tr.em(2000), (tr.para, true));
        let sem = Transicao {
            duracao_ms: 0,
            ..tr
        };
        assert_eq!(sem.em(1000), (tr.para, true));
    }
}
