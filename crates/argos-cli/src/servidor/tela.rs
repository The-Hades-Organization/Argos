//! A session's screen (`vt100`) and the visible section in a client's size.
//!
//! Size rule: the PTY has one size, that of the connected client that asked for `redimensionar` last (the app does it
//! when a terminal gets the focus or changes size). When that client leaves, the previous one still connected decides;
//! with none, the PTY stays as it is. Each client asks for the section in its own size: lines beyond the PTY's come
//! from the scrollback; fewer columns cut on the right.

use argos_core::protocolo::{Cor, Estilo, Pedaco, TrechoTela};

/// Scrollback lines kept per session.
pub const HISTORICO: usize = 10_000;
/// Budget of a history reply, in bytes of JSON: a protocol line holds 16 MiB, and a history that does not fit loses its
/// oldest lines instead of the connection.
const HISTORY_BYTES: usize = 4 << 20;
/// Tamanho do PTY antes de algum cliente pedir outro (colunas, linhas).
pub const TAMANHO_INICIAL: (u16, u16) = (120, 36);

fn cor(c: vt100::Color) -> Cor {
    match c {
        vt100::Color::Default => Cor::Padrao,
        vt100::Color::Idx(i) => Cor::Indice(i),
        vt100::Color::Rgb(r, g, b) => Cor::Rgb(r, g, b),
    }
}

fn estilo(c: &vt100::Cell) -> Estilo {
    Estilo {
        frente: cor(c.fgcolor()),
        fundo: cor(c.bgcolor()),
        negrito: c.bold(),
        italico: c.italic(),
        sublinhado: c.underline(),
        inverso: c.inverse(),
    }
}

/// Uma linha da tela visível (na rolagem atual), em pedaços de estilo igual, até `colunas`. Espaços sem estilo no
/// fim saem.
fn linha(tela: &vt100::Screen, l: u16, colunas: u16) -> Vec<Pedaco> {
    let (_, cols) = tela.size();
    let mut out: Vec<Pedaco> = Vec::new();
    for c in 0..colunas.min(cols.get()) {
        let Some(cel) = tela.cell(l, c) else { break };
        if cel.is_wide_continuation() {
            continue;
        }
        let t = if cel.has_contents() {
            cel.contents()
        } else {
            " "
        };
        let e = estilo(cel);
        match out.last_mut() {
            Some(p) if p.estilo == e => p.texto.push_str(t),
            _ => out.push(Pedaco {
                texto: t.to_owned(),
                estilo: e,
            }),
        }
    }
    while let Some(p) = out.last_mut() {
        if p.estilo != Estilo::default() {
            break;
        }
        let aparado = p.texto.trim_end_matches(' ').len();
        p.texto.truncate(aparado);
        if !p.texto.is_empty() {
            break;
        }
        out.pop();
    }
    out
}

/// Upper estimate of a line's size in JSON.
fn json_size(line: &[Pedaco]) -> usize {
    let piece = |p: &Pedaco| {
        let style = if p.estilo == Estilo::default() {
            0
        } else {
            150
        };
        40 + style + 2 * p.texto.len()
    };
    4 + line.iter().map(piece).sum::<usize>()
}

/// Up to `limit` lines that end `skip` lines above the end, oldest first, within `budget` bytes. Leaves the screen
/// scrolled.
fn lines_above(
    screen: &mut vt100::Screen,
    mut skip: usize,
    limit: usize,
    columns: u16,
    mut budget: usize,
) -> Vec<Vec<Pedaco>> {
    let rows = usize::from(screen.size().0.get());
    screen.set_scrollback(usize::MAX);
    let max = screen.scrollback();
    let mut out: Vec<Vec<Pedaco>> = Vec::new();
    'pages: while skip < max + rows {
        let offset = skip.min(max);
        screen.set_scrollback(offset);
        // On the last page, the lines already taken are at its bottom.
        for row in (0..rows - (skip - offset)).rev() {
            if out.len() == limit {
                break 'pages;
            }
            let line = linha(screen, row as u16, columns);
            let size = json_size(&line);
            if size > budget {
                break 'pages;
            }
            budget -= size;
            out.push(line);
            skip += 1;
        }
    }
    out.reverse();
    out
}

/// The section of `linhas` × `colunas` that ends `rolagem` lines above the end, with up to `history` lines above it.
/// Leaves the screen back at the end.
pub fn trecho(
    p: &mut vt100::Parser,
    sessao: &str,
    colunas: u16,
    linhas: u16,
    rolagem: u32,
    history: u32,
) -> TrechoTela {
    let tela = p.screen_mut();
    let (rows, _) = tela.size();
    let rows = rows.get();
    tela.set_scrollback(usize::MAX);
    let max = tela.scrollback();
    let rolagem = (rolagem as usize).min(max);
    let mut acumulado: Vec<Vec<Pedaco>> = Vec::new();
    let mut falta = linhas as usize;
    let mut desloc = rolagem;
    while falta > 0 && desloc <= max {
        tela.set_scrollback(desloc);
        let n = falta.min(rows as usize);
        let mut bloco: Vec<Vec<Pedaco>> = ((rows as usize - n)..rows as usize)
            .map(|l| linha(tela, l as u16, colunas))
            .collect();
        bloco.append(&mut acumulado);
        acumulado = bloco;
        falta -= n;
        desloc += n;
    }
    let total = acumulado.len();
    let limit = (history as usize).min(HISTORICO);
    let historico = lines_above(tela, rolagem + total, limit, colunas, HISTORY_BYTES);
    tela.set_scrollback(0);
    let cursor = if rolagem == 0 && !tela.hide_cursor() {
        let (cl, cc) = tela.cursor_position();
        let topo = total as i64 - (rows as usize).min(total) as i64;
        let l = topo + cl as i64 - (rows as i64 - (rows as usize).min(total) as i64);
        (l >= 0 && (l as usize) < total && cc < colunas).then_some((l as u16, cc))
    } else {
        None
    };
    TrechoTela {
        sessao: sessao.to_owned(),
        colunas,
        linhas: acumulado,
        cursor,
        rolagem_max: max as u32,
        historico,
    }
}

/// O texto da tela visível (para os padrões de tela do adaptador).
pub fn texto(p: &vt100::Parser) -> String {
    p.screen().contents()
}

/// The history and the section as plain text, without the blank lines at the end (for `argos screen`).
pub fn texto_do_trecho(t: &TrechoTela) -> String {
    let linhas: Vec<String> = t
        .historico
        .iter()
        .chain(&t.linhas)
        .map(|l| l.iter().map(|p| p.texto.as_str()).collect::<String>())
        .collect();
    let fim = linhas
        .iter()
        .rposition(|l| !l.trim().is_empty())
        .map_or(0, |i| i + 1);
    linhas[..fim].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parser(rows: u16, cols: u16) -> vt100::Parser {
        vt100::Parser::new(
            std::num::NonZeroU16::new(rows).unwrap(),
            std::num::NonZeroU16::new(cols).unwrap(),
            HISTORICO,
        )
    }

    fn textos(t: &TrechoTela) -> Vec<String> {
        t.linhas
            .iter()
            .map(|l| l.iter().map(|p| p.texto.as_str()).collect())
            .collect()
    }

    #[test]
    fn trecho_no_tamanho_do_pty_com_estilo_e_cursor() {
        let mut p = parser(3, 10);
        p.process(b"a\r\n\x1b[1;31mvermelho\x1b[0m\r\nfim");
        let t = trecho(&mut p, "s", 10, 3, 0, 0);
        assert_eq!(textos(&t), vec!["a", "vermelho", "fim"]);
        assert_eq!(t.linhas[1][0].estilo.frente, Cor::Indice(1));
        assert!(t.linhas[1][0].estilo.negrito);
        assert_eq!(t.cursor, Some((2, 3)));
        assert_eq!(t.rolagem_max, 0);
    }

    #[test]
    fn cliente_maior_le_o_historico_e_menor_corta() {
        let mut p = parser(2, 10);
        for i in 0..6 {
            p.process(format!("linha {i}\r\n").as_bytes());
        }
        p.process(b"$ ");
        // PTY de 2 linhas: "linha 5" e "$"; histórico com 0..=4
        let t = trecho(&mut p, "s", 10, 4, 0, 0);
        assert_eq!(textos(&t), vec!["linha 3", "linha 4", "linha 5", "$"]);
        assert_eq!(t.cursor, Some((3, 2)));
        assert_eq!(t.rolagem_max, 5);
        let t = trecho(&mut p, "s", 4, 2, 2, 0);
        assert_eq!(textos(&t), vec!["linh", "linh"]);
        assert_eq!(t.cursor, None, "com rolagem o cursor não aparece");
        let t = trecho(&mut p, "s", 10, 3, 99, 0);
        assert_eq!(textos(&t), vec!["linha 0", "linha 1"]);
        assert_eq!(p.screen().scrollback(), 0, "a tela volta para o fim");
        assert_eq!(
            texto_do_trecho(&trecho(&mut p, "s", 10, 2, 0, 0)),
            "linha 5\n$"
        );
    }

    #[test]
    fn history_comes_right_above_the_section() {
        let mut p = parser(3, 10);
        for i in 0..8 {
            p.process(format!("l{i}\r\n").as_bytes());
        }
        p.process(b"$ ");
        // Screen: l6, l7, $. Scrollback: l0 to l5.
        let text = |v: &[Vec<Pedaco>]| -> Vec<String> {
            v.iter()
                .map(|l| l.iter().map(|p| p.texto.as_str()).collect())
                .collect()
        };
        let t = trecho(&mut p, "s", 10, 3, 0, 100);
        assert_eq!(textos(&t), ["l6", "l7", "$"]);
        assert_eq!(text(&t.historico), ["l0", "l1", "l2", "l3", "l4", "l5"]);
        assert_eq!(texto_do_trecho(&t).lines().count(), 9);
        let t = trecho(&mut p, "s", 10, 3, 0, 2);
        assert_eq!(text(&t.historico), ["l4", "l5"]);
        // A client taller than the PTY already has part of the scrollback in its section.
        let t = trecho(&mut p, "s", 10, 5, 0, 100);
        assert_eq!(textos(&t), ["l4", "l5", "l6", "l7", "$"]);
        assert_eq!(text(&t.historico), ["l0", "l1", "l2", "l3"]);
        let t = trecho(&mut p, "s", 10, 3, 2, 100);
        assert_eq!(textos(&t), ["l4", "l5", "l6"]);
        assert_eq!(text(&t.historico), ["l0", "l1", "l2", "l3"]);
        assert_eq!(p.screen().scrollback(), 0);
    }

    #[test]
    fn a_history_over_the_budget_loses_the_oldest_lines() {
        let mut p = parser(2, 10);
        for i in 0..9 {
            p.process(format!("l{i}\r\n").as_bytes());
        }
        let v = lines_above(p.screen_mut(), 2, 100, 10, 100);
        assert_eq!(v.len(), 2, "each line counts 48 bytes");
        assert_eq!(v[1][0].texto, "l7");
    }

    /// The most expensive history there is: every cell in a style of its own.
    #[test]
    fn the_largest_history_fits_in_a_protocol_line() {
        let mut p = parser(50, 200);
        for l in 0..1_000u32 {
            for c in 0..200u32 {
                let (r, g) = (l % 256, c);
                p.process(format!("\x1b[1;3;4;7;38;2;{r};{g};200;48;2;{g};{r};201m\"").as_bytes());
            }
            p.process(b"\r\n");
        }
        let t = trecho(&mut p, "s", 200, 50, 0, HISTORICO as u32);
        assert!(!t.historico.is_empty());
        assert!(t.historico.len() < 950);
        let json = serde_json::to_string(&t.historico).unwrap();
        assert!(json.len() <= HISTORY_BYTES, "{}", json.len());
    }
}
