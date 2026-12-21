//! Tela de uma sessão (`vt100`) e o trecho visível no tamanho de um cliente.
//!
//! Regra do tamanho: o PTY tem um tamanho só, o do cliente que pediu `redimensionar` por último entre os conectados
//! (o app manda quando um terminal ganha o foco ou muda de tamanho). Quando esse cliente sai, vale o do anterior que
//! ainda está conectado; sem nenhum, o PTY fica como está. Cada cliente pede o trecho no próprio tamanho: mais linhas
//! que o PTY vêm do histórico de rolagem; menos colunas cortam à direita.

use argos_core::protocolo::{Cor, Estilo, Pedaco, TrechoTela};

/// Linhas de histórico de rolagem por sessão.
pub const HISTORICO: usize = 10_000;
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

/// O trecho de `linhas` × `colunas` que termina `rolagem` linhas acima do fim. Deixa a tela de volta no fim.
pub fn trecho(
    p: &mut vt100::Parser,
    sessao: &str,
    colunas: u16,
    linhas: u16,
    rolagem: u32,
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
    tela.set_scrollback(0);
    let total = acumulado.len();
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
    }
}

/// O texto da tela visível (para os padrões de tela do adaptador).
pub fn texto(p: &vt100::Parser) -> String {
    p.screen().contents()
}

/// As últimas `n` linhas com texto, em texto puro (para `argos tela`).
pub fn texto_do_trecho(t: &TrechoTela) -> String {
    let linhas: Vec<String> = t
        .linhas
        .iter()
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
        let t = trecho(&mut p, "s", 10, 3, 0);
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
        let t = trecho(&mut p, "s", 10, 4, 0);
        assert_eq!(textos(&t), vec!["linha 3", "linha 4", "linha 5", "$"]);
        assert_eq!(t.cursor, Some((3, 2)));
        assert_eq!(t.rolagem_max, 5);
        let t = trecho(&mut p, "s", 4, 2, 2);
        assert_eq!(textos(&t), vec!["linh", "linh"]);
        assert_eq!(t.cursor, None, "com rolagem o cursor não aparece");
        let t = trecho(&mut p, "s", 10, 3, 99);
        assert_eq!(textos(&t), vec!["linha 0", "linha 1"]);
        assert_eq!(p.screen().scrollback(), 0, "a tela volta para o fim");
        assert_eq!(
            texto_do_trecho(&trecho(&mut p, "s", 10, 2, 0)),
            "linha 5\n$"
        );
    }
}
