//! Regras puras do terminal: tecla → bytes do xterm, colagem entre colchetes, cores do vt100, uma linha da grade em
//! trechos de mesmo estilo (o desenho é por trecho, não por célula), seleção com o mouse e o tamanho da grade.

/// Uma tecla como o gpui entrega: nome (`enter`, `a`, `f5`…), o caractere digitado e os modificadores.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tecla<'a> {
    pub nome: &'a str,
    pub caractere: Option<&'a str>,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_: bool,
}

/// O que a tecla faz.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gesto {
    /// Vai ao agente.
    Bytes(Vec<u8>),
    /// `Ctrl+Shift+V`.
    Colar,
    /// `Ctrl+Shift+C`.
    Copiar,
    /// `Ctrl+]`: devolve o teclado ao canvas. Nunca vai ao agente.
    Devolver,
}

fn modificador(t: &Tecla) -> u8 {
    1 + u8::from(t.shift) + 2 * u8::from(t.alt) + 4 * u8::from(t.ctrl)
}

/// Tecla → gesto. `cursor_app` é o DECCKM ligado (setas em `ESC O`). `Esc` vai ao agente.
pub fn gesto(t: &Tecla, cursor_app: bool) -> Option<Gesto> {
    if t.super_ {
        return None;
    }
    if t.ctrl && !t.alt && t.nome == "]" {
        return Some(Gesto::Devolver);
    }
    if t.ctrl && t.shift {
        match t.nome {
            "v" => return Some(Gesto::Colar),
            "c" => return Some(Gesto::Copiar),
            _ => {}
        }
    }
    let m = modificador(t);
    let seta = |c: char| -> Vec<u8> {
        if m > 1 {
            format!("\x1b[1;{m}{c}").into_bytes()
        } else if cursor_app {
            format!("\x1bO{c}").into_bytes()
        } else {
            format!("\x1b[{c}").into_bytes()
        }
    };
    let til = |n: u8| -> Vec<u8> {
        if m > 1 {
            format!("\x1b[{n};{m}~").into_bytes()
        } else {
            format!("\x1b[{n}~").into_bytes()
        }
    };
    let bytes: Vec<u8> = match t.nome {
        "enter" => {
            if t.alt {
                b"\x1b\r".to_vec()
            } else {
                b"\r".to_vec()
            }
        }
        "tab" => {
            if t.shift {
                b"\x1b[Z".to_vec()
            } else {
                b"\t".to_vec()
            }
        }
        "backspace" => {
            if t.ctrl {
                b"\x08".to_vec()
            } else if t.alt {
                b"\x1b\x7f".to_vec()
            } else {
                b"\x7f".to_vec()
            }
        }
        "escape" => b"\x1b".to_vec(),
        "up" => seta('A'),
        "down" => seta('B'),
        "right" => seta('C'),
        "left" => seta('D'),
        "home" => seta('H'),
        "end" => seta('F'),
        "insert" => til(2),
        "delete" => til(3),
        "pageup" => til(5),
        "pagedown" => til(6),
        "f1" => b"\x1bOP".to_vec(),
        "f2" => b"\x1bOQ".to_vec(),
        "f3" => b"\x1bOR".to_vec(),
        "f4" => b"\x1bOS".to_vec(),
        "f5" => til(15),
        "f6" => til(17),
        "f7" => til(18),
        "f8" => til(19),
        "f9" => til(20),
        "f10" => til(21),
        "f11" => til(23),
        "f12" => til(24),
        "space" if t.ctrl => vec![0],
        nome => {
            if t.ctrl {
                let c = nome.chars().next().filter(|_| nome.chars().count() == 1)?;
                let b = match c.to_ascii_lowercase() {
                    l @ 'a'..='z' => l as u8 - b'a' + 1,
                    '[' | '3' => 0x1b,
                    '\\' | '4' => 0x1c,
                    '^' | '6' => 0x1e,
                    '_' | '-' | '7' => 0x1f,
                    '@' | '2' => 0,
                    '5' => 0x1d,
                    _ => return None,
                };
                if t.alt { vec![0x1b, b] } else { vec![b] }
            } else {
                let texto = t
                    .caractere
                    .filter(|c| !c.is_empty())
                    .map(str::to_owned)
                    .or_else(|| (nome == "space").then(|| " ".to_owned()))?;
                let mut v = Vec::new();
                if t.alt {
                    v.push(0x1b);
                }
                v.extend(texto.into_bytes());
                v
            }
        }
    };
    Some(Gesto::Bytes(bytes))
}

/// Texto colado: com a colagem entre colchetes ligada, vai cercado; quebras de linha viram `\r`. Um `ESC[201~`
/// dentro do texto sairia da colagem antes da hora: é removido.
pub fn colagem(texto: &str, colchetes: bool) -> Vec<u8> {
    let t = texto
        .replace("\x1b[201~", "")
        .replace("\r\n", "\r")
        .replace('\n', "\r");
    if colchetes {
        format!("\x1b[200~{t}\x1b[201~").into_bytes()
    } else {
        t.into_bytes()
    }
}

/// Cor de uma célula: a padrão do terminal, uma das 16 do tema ou RGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cor {
    Padrao,
    Ansi(u8),
    Rgb(u8, u8, u8),
}

/// `vt100::Color` → [`Cor`]; os índices 16–255 do xterm viram RGB (cubo 6×6×6 e cinzas).
pub fn cor(c: vt100::Color) -> Cor {
    match c {
        vt100::Color::Default => Cor::Padrao,
        vt100::Color::Idx(i) if i < 16 => Cor::Ansi(i),
        vt100::Color::Idx(i) if i < 232 => {
            let n = i - 16;
            let nivel = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Cor::Rgb(nivel(n / 36), nivel((n / 6) % 6), nivel(n % 6))
        }
        vt100::Color::Idx(i) => {
            let g = 8 + (i - 232) * 10;
            Cor::Rgb(g, g, g)
        }
        vt100::Color::Rgb(r, g, b) => Cor::Rgb(r, g, b),
    }
}

/// Estilo de um trecho de linha.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Estilo {
    pub frente: Cor,
    pub fundo: Cor,
    pub negrito: bool,
    pub fraco: bool,
    pub italico: bool,
    pub sublinhado: bool,
    /// Vídeo inverso, ou o cursor nesta célula: frente e fundo trocam no desenho.
    pub inverso: bool,
    /// Dentro da seleção do mouse.
    pub selecionado: bool,
}

/// Seleção com o mouse, em células da área visível (linha, coluna). A ponta pode vir antes da âncora.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selecao {
    pub ancora: (u16, u16),
    pub ponta: (u16, u16),
}

impl Selecao {
    /// Início e fim em ordem de leitura.
    pub fn ordenada(&self) -> ((u16, u16), (u16, u16)) {
        if self.ancora <= self.ponta {
            (self.ancora, self.ponta)
        } else {
            (self.ponta, self.ancora)
        }
    }

    /// Só um clique, sem arrastar.
    pub fn vazia(&self) -> bool {
        self.ancora == self.ponta
    }

    /// A célula está selecionada (de início a fim, inclusivo, como os terminais).
    pub fn contem(&self, l: u16, c: u16) -> bool {
        if self.vazia() {
            return false;
        }
        let (i, f) = self.ordenada();
        (l, c) >= i && (l, c) <= f
    }

    /// O texto selecionado, com as linhas sem os espaços do fim.
    pub fn texto(&self, tela: &vt100::Screen) -> String {
        if self.vazia() {
            return String::new();
        }
        let (i, f) = self.ordenada();
        let (_, cols) = tela.size();
        let mut linhas = Vec::new();
        for l in i.0..=f.0 {
            let c0 = if l == i.0 { i.1 } else { 0 };
            let c1 = if l == f.0 { f.1 + 1 } else { cols.get() };
            let mut s = String::new();
            for c in c0..c1.min(cols.get()) {
                if let Some(cel) = tela.cell(l, c) {
                    if cel.is_wide_continuation() {
                        continue;
                    }
                    s.push_str(if cel.has_contents() {
                        cel.contents()
                    } else {
                        " "
                    });
                }
            }
            linhas.push(s.trim_end().to_owned());
        }
        linhas.join("\n")
    }
}

/// Uma linha da grade em trechos de mesmo estilo; célula vazia vira espaço, a continuação de caractere largo some.
/// `cursor` marca a célula do cursor como inversa.
pub fn linha(
    tela: &vt100::Screen,
    l: u16,
    cursor: Option<(u16, u16)>,
    selecao: Option<&Selecao>,
) -> Vec<(String, Estilo)> {
    let (_, cols) = tela.size();
    let mut out: Vec<(String, Estilo)> = Vec::new();
    for c in 0..cols.get() {
        let Some(cel) = tela.cell(l, c) else { continue };
        if cel.is_wide_continuation() {
            continue;
        }
        let e = Estilo {
            frente: cor(cel.fgcolor()),
            fundo: cor(cel.bgcolor()),
            inverso: cel.inverse() != (cursor == Some((l, c))),
            negrito: cel.bold(),
            fraco: cel.dim(),
            italico: cel.italic(),
            sublinhado: cel.underline(),
            selecionado: selecao.is_some_and(|s| s.contem(l, c)),
        };
        let t = if cel.has_contents() {
            cel.contents()
        } else {
            " "
        };
        match out.last_mut() {
            Some((s, u)) if *u == e => s.push_str(t),
            _ => out.push((t.to_owned(), e)),
        }
    }
    // Espaços do fim sem estilo não desenham nada: corta.
    if let Some((s, e)) = out.last_mut()
        && e.fundo == Cor::Padrao
        && !e.inverso
        && !e.selecionado
        && !e.sublinhado
    {
        let n = s.trim_end_matches(' ').len();
        s.truncate(n);
        if s.is_empty() {
            out.pop();
        }
    }
    out
}

/// Colunas e linhas que cabem na área, com os mínimos de um terminal usável.
pub fn grade(largura: f32, altura: f32, cel_l: f32, cel_a: f32) -> (u16, u16) {
    if cel_l <= 0.0 || cel_a <= 0.0 {
        return (80, 24);
    }
    let cols = (largura / cel_l).floor().clamp(20.0, 1000.0) as u16;
    let linhas = (altura / cel_a).floor().clamp(4.0, 500.0) as u16;
    (cols, linhas)
}

/// Célula (linha, coluna) sob um ponto, relativo ao canto da grade.
pub fn celula(x: f32, y: f32, cel_l: f32, cel_a: f32, tamanho: (u16, u16)) -> (u16, u16) {
    let (linhas, cols) = tamanho;
    let c = (x / cel_l.max(0.1))
        .floor()
        .clamp(0.0, f32::from(cols.saturating_sub(1)));
    let l = (y / cel_a.max(0.1))
        .floor()
        .clamp(0.0, f32::from(linhas.saturating_sub(1)));
    (l as u16, c as u16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZeroU16;

    fn t(nome: &str) -> Tecla<'_> {
        Tecla {
            nome,
            ..Tecla::default()
        }
    }

    fn bytes(g: Option<Gesto>) -> Vec<u8> {
        match g {
            Some(Gesto::Bytes(b)) => b,
            outro => panic!("esperava bytes, veio {outro:?}"),
        }
    }

    fn tela(texto: &str) -> vt100::Parser {
        let mut p = vt100::Parser::new(
            NonZeroU16::new(4).unwrap(),
            NonZeroU16::new(12).unwrap(),
            100,
        );
        p.process(texto.as_bytes());
        p
    }

    #[test]
    fn teclas_de_navegacao_e_edicao() {
        assert_eq!(bytes(gesto(&t("enter"), false)), b"\r");
        assert_eq!(bytes(gesto(&t("escape"), false)), b"\x1b");
        assert_eq!(bytes(gesto(&t("home"), false)), b"\x1b[H");
        assert_eq!(bytes(gesto(&t("end"), false)), b"\x1b[F");
        assert_eq!(bytes(gesto(&t("home"), true)), b"\x1bOH");
        assert_eq!(bytes(gesto(&t("pageup"), false)), b"\x1b[5~");
        assert_eq!(bytes(gesto(&t("pagedown"), false)), b"\x1b[6~");
        assert_eq!(bytes(gesto(&t("delete"), false)), b"\x1b[3~");
        assert_eq!(bytes(gesto(&t("up"), true)), b"\x1bOA");
        let ctrl_dir = Tecla {
            ctrl: true,
            ..t("right")
        };
        assert_eq!(bytes(gesto(&ctrl_dir, true)), b"\x1b[1;5C");
        let shift_del = Tecla {
            shift: true,
            ..t("delete")
        };
        assert_eq!(bytes(gesto(&shift_del, false)), b"\x1b[3;2~");
    }

    #[test]
    fn ctrl_alt_e_texto() {
        let ctrl_c = Tecla {
            ctrl: true,
            ..t("c")
        };
        assert_eq!(bytes(gesto(&ctrl_c, false)), [3]);
        let alt_b = Tecla {
            alt: true,
            caractere: Some("b"),
            ..t("b")
        };
        assert_eq!(bytes(gesto(&alt_b, false)), b"\x1bb");
        let a = Tecla {
            caractere: Some("ã"),
            ..t("a")
        };
        assert_eq!(bytes(gesto(&a, false)), "ã".as_bytes());
        assert_eq!(gesto(&t("shift"), false), None);
    }

    #[test]
    fn ctrl_colchete_devolve_e_nunca_vai_ao_agente() {
        let k = Tecla {
            ctrl: true,
            ..t("]")
        };
        assert_eq!(gesto(&k, false), Some(Gesto::Devolver));
        let c = Tecla {
            ctrl: true,
            shift: true,
            ..t("c")
        };
        assert_eq!(gesto(&c, false), Some(Gesto::Copiar));
    }

    #[test]
    fn colagem_entre_colchetes_e_sem_fuga() {
        assert_eq!(colagem("a\nb", false), b"a\rb");
        assert_eq!(colagem("a\r\nb", true), b"\x1b[200~a\rb\x1b[201~");
        assert_eq!(colagem("x\x1b[201~y", true), b"\x1b[200~xy\x1b[201~");
    }

    #[test]
    fn linha_junta_trechos_e_corta_o_fim() {
        let p = tela("ab\x1b[31mcd\x1b[0m");
        let l = linha(p.screen(), 0, None, None);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].0, "ab");
        assert_eq!(l[1].0, "cd");
        assert_eq!(l[1].1.frente, Cor::Ansi(1));
        // Cursor no fim: a célula vazia dele fica.
        let l = linha(p.screen(), 0, Some((0, 4)), None);
        assert!(l.last().unwrap().1.inverso);
    }

    #[test]
    fn selecao_marca_e_copia() {
        let p = tela("abc def\r\nghi");
        let s = Selecao {
            ancora: (1, 1),
            ponta: (0, 4),
        };
        assert_eq!(s.texto(p.screen()), "def\ngh");
        assert!(s.contem(0, 5));
        assert!(!s.contem(0, 3));
        let l = linha(p.screen(), 0, None, Some(&s));
        assert!(l.iter().any(|(t, e)| e.selecionado && t.starts_with("def")));
        let um = Selecao {
            ancora: (0, 1),
            ponta: (0, 1),
        };
        assert!(um.vazia());
        assert_eq!(um.texto(p.screen()), "");
    }

    #[test]
    fn celula_e_grade() {
        assert_eq!(grade(700.0, 300.0, 7.0, 15.0), (100, 20));
        assert_eq!(grade(10.0, 10.0, 7.0, 15.0), (20, 4));
        assert_eq!(celula(15.0, 31.0, 7.0, 15.0, (20, 80)), (2, 2));
        assert_eq!(celula(-5.0, 9999.0, 7.0, 15.0, (20, 80)), (19, 0));
    }
}
