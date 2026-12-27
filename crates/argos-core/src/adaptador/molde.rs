//! Moldes de texto (`{marcador}`) e de teclas (`<tecla>`) usados no arquivo do adaptador.
//!
//! Um molde é validado na carga: marcador ou tecla desconhecida é erro, com a posição no arquivo.

use crate::lang::tr;
use crate::trf;
use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Deserializer};

/// Marcadores aceitos em qualquer molde do adaptador.
pub const MARCADORES: &[&str] = &[
    "prompt_inicial",
    "dir",
    "dir_slug",
    "sessao",
    "modelo",
    "esforco",
    "arquivo",
    "texto",
    "n",
    "casa",
];

/// Nomes de tecla aceitos em `<...>` e os bytes que mandam ao PTY.
pub const TECLAS: &[(&str, &[u8])] = &[
    ("enter", b"\r"),
    ("esc", b"\x1b"),
    ("tab", b"\t"),
    ("shift-tab", b"\x1b[Z"),
    ("backspace", b"\x7f"),
    ("espaco", b" "),
    ("cima", b"\x1b[A"),
    ("baixo", b"\x1b[B"),
    ("direita", b"\x1b[C"),
    ("esquerda", b"\x1b[D"),
    ("lt", b"<"),
];

/// Valores dos marcadores na hora de expandir.
pub type Valores<'a> = BTreeMap<&'a str, String>;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Peca {
    Texto(String),
    Marcador(String),
    Tecla(Vec<u8>),
}

fn analisar(texto: &str, com_teclas: bool) -> Result<Vec<Peca>, String> {
    let mut pecas = Vec::new();
    let mut atual = String::new();
    let mut resto = texto;
    while let Some(c) = resto.chars().next() {
        if c == '{' {
            let fim = resto.find('}').ok_or_else(|| {
                trf!(
                    "`{{` without `}}` in `{texto}`",
                    "`{{` sem `}}` em `{texto}`"
                )
            })?;
            let nome = &resto[1..fim];
            if !MARCADORES.contains(&nome) {
                return Err(trf!(
                    "unknown placeholder `{{{nome}}}`; accepted: {}",
                    "marcador desconhecido `{{{nome}}}`; aceitos: {}",
                    MARCADORES
                        .iter()
                        .map(|m| format!("{{{m}}}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            if !atual.is_empty() {
                pecas.push(Peca::Texto(std::mem::take(&mut atual)));
            }
            pecas.push(Peca::Marcador(nome.to_owned()));
            resto = &resto[fim + 1..];
            continue;
        }
        if com_teclas && c == '<' {
            let fim = resto.find('>').ok_or_else(|| {
                trf!(
                    "`<` without `>` in `{texto}` (use `<lt>` for `<` itself)",
                    "`<` sem `>` em `{texto}` (use `<lt>` para o próprio `<`)"
                )
            })?;
            let nome = &resto[1..fim];
            let bytes = tecla(nome).ok_or_else(|| {
                trf!(
                    "unknown key `<{nome}>`; accepted: {}, ctrl-a to ctrl-z",
                    "tecla desconhecida `<{nome}>`; aceitas: {}, ctrl-a a ctrl-z",
                    TECLAS
                        .iter()
                        .map(|(n, _)| format!("<{n}>"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })?;
            if !atual.is_empty() {
                pecas.push(Peca::Texto(std::mem::take(&mut atual)));
            }
            pecas.push(Peca::Tecla(bytes));
            resto = &resto[fim + 1..];
            continue;
        }
        atual.push(c);
        resto = &resto[c.len_utf8()..];
    }
    if !atual.is_empty() {
        pecas.push(Peca::Texto(atual));
    }
    Ok(pecas)
}

fn tecla(nome: &str) -> Option<Vec<u8>> {
    if let Some((_, b)) = TECLAS.iter().find(|(n, _)| *n == nome) {
        return Some(b.to_vec());
    }
    let letra = nome.strip_prefix("ctrl-")?;
    let mut cs = letra.chars();
    match (cs.next(), cs.next()) {
        (Some(c @ 'a'..='z'), None) => Some(vec![c as u8 - b'a' + 1]),
        (Some(']'), None) => Some(vec![0x1d]),
        _ => None,
    }
}

fn expandir(pecas: &[Peca], valores: &Valores<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    for p in pecas {
        match p {
            Peca::Texto(t) => out.extend_from_slice(t.as_bytes()),
            Peca::Marcador(m) => {
                if let Some(v) = valores.get(m.as_str()) {
                    out.extend_from_slice(v.as_bytes());
                }
            }
            Peca::Tecla(b) => out.extend_from_slice(b),
        }
    }
    out
}

/// Texto com marcadores `{...}` (argumentos, caminhos, comandos).
#[derive(Clone, PartialEq, Eq)]
pub struct Molde {
    fonte: String,
    pecas: Vec<Peca>,
}

impl Molde {
    /// Valida e guarda o molde.
    pub fn novo(texto: &str) -> Result<Molde, String> {
        Ok(Molde {
            fonte: texto.to_owned(),
            pecas: analisar(texto, false)?,
        })
    }

    /// Texto como está no arquivo.
    pub fn fonte(&self) -> &str {
        &self.fonte
    }

    /// Marcadores que o molde usa.
    pub fn marcadores(&self) -> impl Iterator<Item = &str> {
        self.pecas.iter().filter_map(|p| match p {
            Peca::Marcador(m) => Some(m.as_str()),
            _ => None,
        })
    }

    /// Expande os marcadores; marcador sem valor vira vazio.
    pub fn expandir(&self, valores: &Valores<'_>) -> String {
        String::from_utf8_lossy(&expandir(&self.pecas, valores)).into_owned()
    }
}

impl fmt::Debug for Molde {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Molde({:?})", self.fonte)
    }
}

impl<'de> Deserialize<'de> for Molde {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Molde::novo(&s).map_err(serde::de::Error::custom)
    }
}

/// Teclas para o PTY: texto, marcadores `{...}` e teclas nomeadas `<enter>`, `<esc>`, `<ctrl-c>`.
#[derive(Clone, PartialEq, Eq)]
pub struct Teclas {
    fonte: String,
    pecas: Vec<Peca>,
}

impl Teclas {
    /// Valida e guarda.
    pub fn novas(texto: &str) -> Result<Teclas, String> {
        let pecas = analisar(texto, true)?;
        if pecas.is_empty() {
            return Err(tr("empty key sequence", "sequência de teclas vazia").into());
        }
        Ok(Teclas {
            fonte: texto.to_owned(),
            pecas,
        })
    }

    /// Texto como está no arquivo.
    pub fn fonte(&self) -> &str {
        &self.fonte
    }

    /// Bytes a mandar ao PTY.
    pub fn bytes(&self, valores: &Valores<'_>) -> Vec<u8> {
        expandir(&self.pecas, valores)
    }
}

impl fmt::Debug for Teclas {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Teclas({:?})", self.fonte)
    }
}

impl<'de> Deserialize<'de> for Teclas {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Teclas::novas(&s).map_err(serde::de::Error::custom)
    }
}

/// Expressão regular validada na carga.
#[derive(Clone)]
pub struct Padrao(pub regex::Regex);

impl PartialEq for Padrao {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_str() == other.0.as_str()
    }
}

impl fmt::Debug for Padrao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Padrao({:?})", self.0.as_str())
    }
}

impl<'de> Deserialize<'de> for Padrao {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        regex::RegexBuilder::new(&s)
            .multi_line(true)
            .size_limit(1 << 20)
            .build()
            .map(Padrao)
            .map_err(|e| {
                serde::de::Error::custom(trf!(
                    "invalid regular expression: {e}",
                    "expressão regular inválida: {e}"
                ))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn molde_expande_e_recusa_marcador_desconhecido() {
        let m = Molde::novo("--resume {sessao}").unwrap();
        let mut v = Valores::new();
        v.insert("sessao", "abc".into());
        assert_eq!(m.expandir(&v), "--resume abc");
        assert!(Molde::novo("{nada}").unwrap_err().contains("{nada}"));
        assert!(Molde::novo("{aberto").is_err());
    }

    #[test]
    fn molde_nao_le_teclas() {
        let m = Molde::novo("<arquivo>").unwrap();
        assert_eq!(m.expandir(&Valores::new()), "<arquivo>");
    }

    #[test]
    fn teclas_nomeadas_viram_bytes() {
        let t = Teclas::novas("{n}<enter>").unwrap();
        let mut v = Valores::new();
        v.insert("n", "2".into());
        assert_eq!(t.bytes(&v), b"2\r");
        assert_eq!(Teclas::novas("<esc>").unwrap().bytes(&v), b"\x1b");
        assert_eq!(Teclas::novas("<ctrl-c>").unwrap().bytes(&v), b"\x03");
        assert_eq!(Teclas::novas("<lt>x").unwrap().bytes(&v), b"<x");
        assert!(Teclas::novas("<f13>").unwrap_err().contains("<f13>"));
        assert!(Teclas::novas("").is_err());
    }
}
