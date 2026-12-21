//! Contraste WCAG 2.x entre duas cores, com o fundo translúcido composto sobre o chão.

use gpui::{Hsla, Rgba};

fn canal_linear(c: f32) -> f32 {
    if c <= 0.039_28 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Luminância relativa de uma cor opaca.
pub fn luminancia(c: Rgba) -> f32 {
    0.2126 * canal_linear(c.r) + 0.7152 * canal_linear(c.g) + 0.0722 * canal_linear(c.b)
}

/// `frente` composta sobre `fundo` opaco (alfa da frente).
pub fn compor(frente: Hsla, fundo: Hsla) -> Rgba {
    let (f, b) = (Rgba::from(frente), Rgba::from(fundo));
    let a = f.a;
    Rgba {
        r: f.r * a + b.r * (1.0 - a),
        g: f.g * a + b.g * (1.0 - a),
        b: f.b * a + b.b * (1.0 - a),
        a: 1.0,
    }
}

/// Razão de contraste de `texto` sobre `fundo`; o fundo translúcido é composto sobre `chao`.
pub fn razao(texto: Hsla, fundo: Hsla, chao: Hsla) -> f32 {
    let fundo = compor(fundo, chao);
    let texto = compor(texto, fundo.into());
    let (a, b) = (luminancia(texto), luminancia(fundo));
    let (claro, escuro) = if a > b { (a, b) } else { (b, a) };
    (claro + 0.05) / (escuro + 0.05)
}

/// Mínimo AA para texto normal.
pub const AA_TEXTO: f32 = 4.5;
/// Mínimo AA para texto grande (18 px, ou 14 px em negrito) e peças gráficas (anel, forma de estado).
pub const AA_GRANDE: f32 = 3.0;

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::rgb;

    #[test]
    fn preto_no_branco_da_21() {
        let r = razao(
            rgb(0x000000).into(),
            rgb(0xffffff).into(),
            rgb(0xffffff).into(),
        );
        assert!((r - 21.0).abs() < 0.01);
    }

    #[test]
    fn mesma_cor_da_1() {
        let c: Hsla = rgb(0x876678).into();
        assert!((razao(c, c, c) - 1.0).abs() < 1e-4);
    }
}
