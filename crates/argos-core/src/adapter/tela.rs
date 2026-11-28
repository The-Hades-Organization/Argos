//! Padrões de tela: regex declarada no adaptador, aplicada às últimas linhas do terminal.
//!
//! É o último recurso da máquina de estados; o estado que sai daqui chega marcado como inferido (`Origem::Tela`).
//! A entrada tem teto antes do casamento (linhas, tamanho da linha, total) e o motor de regex do Rust casa em tempo
//! linear no tamanho do texto, de modo que um padrão ruim não trava o supervisor.

use super::contrato::{Adaptador, LINHAS_DE_TELA_MAXIMO, ResultadoDeTela};
use super::responder::opcoes_do_tipo;
use crate::estado::Estado;
use crate::maquina::Sinal;
use crate::pendencia::{ErroPendencia, Pendencia, TipoPendencia};

/// Linhas mais longas que isto são cortadas antes do casamento.
pub const TAMANHO_MAXIMO_DA_LINHA: usize = 2_000;
/// Texto de tela mais longo que isto é lido só pelo fim.
pub const TAMANHO_MAXIMO_DA_TELA: usize = 64 * 1024;

/// O que a tela mostra, segundo o primeiro padrão que casou.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeituraDeTela {
    pub estado: Estado,
    /// Quando o estado é "esperando você": o texto que o agente mostra (a linha que casou, ou o grupo `descricao`).
    pub descricao: Option<String>,
}

impl LeituraDeTela {
    /// O sinal para a máquina de estados. A origem `Tela` é o lugar do sinal em `SinaisDoAgente`, não um campo.
    pub fn sinal(&self, em_ms: i64) -> Sinal {
        Sinal::new(self.estado, em_ms)
    }
}

/// Remove sequências de escape de terminal (cores, cursor) e controles, deixando o texto que se lê.
pub fn limpar_terminal(bruto: &str) -> String {
    let mut saida = String::with_capacity(bruto.len());
    let mut chars = bruto.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.peek() {
                Some('[') => {
                    chars.next();
                    for f in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&f) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(f) = chars.next() {
                        if f == '\u{7}' {
                            break;
                        }
                        if f == '\u{1b}' {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            },
            '\r' => {}
            '\n' | '\t' => saida.push(c),
            c if c.is_control() => {}
            c => saida.push(c),
        }
    }
    saida
}

fn cortar_no_limite(texto: &str, maximo: usize) -> &str {
    if texto.len() <= maximo {
        return texto;
    }
    let mut fim = maximo;
    while !texto.is_char_boundary(fim) {
        fim -= 1;
    }
    &texto[..fim]
}

/// As últimas `linhas` linhas não vazias... na ordem em que aparecem, já limitadas em tamanho.
fn ultimas_linhas(tela: &str, linhas: usize) -> Vec<&str> {
    let linhas = linhas.min(LINHAS_DE_TELA_MAXIMO);
    let mut inicio = tela.len().saturating_sub(TAMANHO_MAXIMO_DA_TELA);
    while !tela.is_char_boundary(inicio) {
        inicio += 1;
    }
    let mut recentes: Vec<&str> = tela[inicio..]
        .lines()
        .rev()
        .map(|l| cortar_no_limite(l, TAMANHO_MAXIMO_DA_LINHA))
        .filter(|l| !l.trim().is_empty())
        .take(linhas)
        .collect();
    recentes.reverse();
    recentes
}

impl Adaptador {
    /// Lê o que a tela diz do estado do agente. `tela` é o texto do terminal já sem escapes (`limpar_terminal`).
    /// `None` quando o adaptador não declara padrões ou nenhum casa: sem sinal, não ocioso.
    pub fn ler_tela(&self, tela: &str) -> Option<LeituraDeTela> {
        let estado = self.estado.as_ref()?;
        if estado.tela.is_empty() {
            return None;
        }
        let linhas = ultimas_linhas(tela, estado.linhas_de_tela);
        for padrao in &estado.tela {
            // Da linha mais recente para a mais antiga: o que a tela mostra agora vale mais que o resto.
            for linha in linhas.iter().rev() {
                let Some(captura) = padrao.regex.captures(linha) else {
                    continue;
                };
                return Some(match padrao.resultado {
                    ResultadoDeTela::Trabalhando => leitura(Estado::Trabalhando),
                    ResultadoDeTela::Ocioso => leitura(Estado::Ocioso),
                    ResultadoDeTela::Erro => leitura(Estado::Erro),
                    ResultadoDeTela::EsperandoVoce(tipo) => {
                        let descricao = captura
                            .name("descricao")
                            .map_or(*linha, |m| m.as_str())
                            .trim()
                            .to_owned();
                        LeituraDeTela {
                            estado: Estado::EsperandoVoce(tipo),
                            descricao: Some(descricao),
                        }
                    }
                });
            }
        }
        None
    }

    /// Monta a pendência de uma leitura "esperando você", com as opções que o adaptador sabe responder.
    /// `None` quando a leitura não é de espera.
    pub fn pendencia_da_leitura(
        &self,
        leitura: &LeituraDeTela,
        id: &str,
        agente: &str,
        agora_ms: i64,
    ) -> Option<Result<Pendencia, ErroPendencia>> {
        let Estado::EsperandoVoce(tipo) = leitura.estado else {
            return None;
        };
        let opcoes = self
            .responder
            .as_ref()
            .map(|r| opcoes_do_tipo(r, tipo))
            .unwrap_or_default();
        let descricao = leitura.descricao.as_deref().unwrap_or_default();
        Some(Pendencia::nova(id, agente, tipo, descricao, opcoes, agora_ms))
    }
}

fn leitura(estado: Estado) -> LeituraDeTela {
    LeituraDeTela {
        estado,
        descricao: None,
    }
}

/// O tipo de pendência de um estado, quando ele é de espera.
pub fn tipo_de_espera(estado: Estado) -> Option<TipoPendencia> {
    match estado {
        Estado::EsperandoVoce(tipo) => Some(tipo),
        Estado::Iniciando | Estado::Trabalhando | Estado::Ocioso | Estado::Erro | Estado::Encerrado => None,
    }
}
