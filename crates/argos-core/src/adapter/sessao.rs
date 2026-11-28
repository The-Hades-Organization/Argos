//! Leitor do arquivo de sessão do Claude Code (JSONL): modelo, tokens, uso de contexto e custo.
//!
//! O arquivo traz uma linha `assistant` por bloco da resposta, e cada linha repete o `usage` da mesma chamada à API
//! (`message.id`). Por isso o total é feito pela última linha de cada `message.id`; somar linha a linha contaria a
//! mesma chamada várias vezes.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::contrato::{Custo, LeitorDeSessao};

/// Linha de sessão maior que isto é pulada sem ser lida (e contada em `linhas_ilegiveis`).
pub const TAMANHO_MAXIMO_DA_LINHA_DE_SESSAO: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tokens {
    pub entrada: u64,
    pub saida: u64,
    pub cache_leitura: u64,
    pub cache_escrita: u64,
}

impl Tokens {
    fn somar(&mut self, outro: Tokens) {
        self.entrada += outro.entrada;
        self.saida += outro.saida;
        self.cache_leitura += outro.cache_leitura;
        self.cache_escrita += outro.cache_escrita;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LeituraDaSessao {
    /// O modelo da resposta mais recente.
    pub modelo: Option<String>,
    pub tokens: Tokens,
    /// Tokens que a última chamada mandou como contexto (entrada, cache lido e cache escrito).
    pub contexto_usado: Option<u64>,
    /// Porcentagem da janela em uso; só quando o adaptador declara a janela.
    pub contexto_percentual: Option<f64>,
    /// US$; só quando o adaptador declara o preço do modelo (e do modelo de cada chamada).
    pub custo_usd: Option<f64>,
    /// Instante da última resposta (UTC, ms).
    pub ultima_acao_em_ms: Option<i64>,
    /// Linhas que não são JSON ou passam do teto. A última, cortada pela escrita em andamento, é normal.
    pub linhas_ilegiveis: usize,
}

#[derive(Debug)]
pub enum ErroDeSessao {
    Leitura(io::Error),
    /// O id de sessão tem caractere que sairia da pasta de sessões.
    SessaoInvalida,
}

impl std::fmt::Display for ErroDeSessao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroDeSessao::Leitura(e) => write!(f, "sessao.leitura: {e}"),
            ErroDeSessao::SessaoInvalida => write!(f, "sessao.id_invalido"),
        }
    }
}

impl std::error::Error for ErroDeSessao {}

#[derive(Deserialize)]
struct Linha {
    #[serde(rename = "type")]
    tipo: Option<String>,
    timestamp: Option<String>,
    #[serde(rename = "isSidechain", default)]
    lateral: bool,
    message: Option<Mensagem>,
}

#[derive(Deserialize)]
struct Mensagem {
    id: Option<String>,
    model: Option<String>,
    usage: Option<Uso>,
}

#[derive(Deserialize, Default)]
struct Uso {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
}

impl From<Uso> for Tokens {
    fn from(u: Uso) -> Self {
        Tokens {
            entrada: u.input_tokens,
            saida: u.output_tokens,
            cache_leitura: u.cache_read_input_tokens,
            cache_escrita: u.cache_creation_input_tokens,
        }
    }
}

struct Chamada {
    modelo: Option<String>,
    tokens: Tokens,
    em_ms: Option<i64>,
    ordem: usize,
}

/// O Claude Code grava a sessão em `<home>/.claude/projects/<diretório com cada caractere fora de [A-Za-z0-9] vira
/// '-'>/<id da sessão>.jsonl`.
pub fn caminho_da_sessao_claude_code(home: &Path, diretorio: &Path, sessao: &str) -> Result<PathBuf, ErroDeSessao> {
    let id_ok = !sessao.is_empty()
        && sessao.len() <= 128
        && sessao.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !id_ok {
        return Err(ErroDeSessao::SessaoInvalida);
    }
    let pasta: String = diretorio
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    Ok(home
        .join(".claude")
        .join("projects")
        .join(pasta)
        .join(format!("{sessao}.jsonl")))
}

impl LeitorDeSessao {
    pub fn caminho(self, home: &Path, diretorio: &Path, sessao: &str) -> Result<PathBuf, ErroDeSessao> {
        match self {
            LeitorDeSessao::ClaudeCode => caminho_da_sessao_claude_code(home, diretorio, sessao),
        }
    }

    /// Lê o arquivo de sessão em fluxo, sem carregá-lo inteiro na memória.
    pub fn ler_arquivo(self, caminho: &Path, custo: Option<&Custo>) -> Result<LeituraDaSessao, ErroDeSessao> {
        let arquivo = File::open(caminho).map_err(ErroDeSessao::Leitura)?;
        self.ler(BufReader::new(arquivo), custo)
    }

    pub fn ler(self, entrada: impl BufRead, custo: Option<&Custo>) -> Result<LeituraDaSessao, ErroDeSessao> {
        match self {
            LeitorDeSessao::ClaudeCode => ler_claude_code(entrada, custo),
        }
    }
}

fn ler_linha_limitada(entrada: &mut impl BufRead, buffer: &mut Vec<u8>) -> io::Result<Option<bool>> {
    buffer.clear();
    let mut estourou = false;
    let mut leu_algo = false;
    loop {
        let disponivel = entrada.fill_buf()?;
        if disponivel.is_empty() {
            return Ok(leu_algo.then_some(estourou));
        }
        leu_algo = true;
        let (consumir, fim) = match disponivel.iter().position(|b| *b == b'\n') {
            Some(p) => (p + 1, true),
            None => (disponivel.len(), false),
        };
        if !estourou {
            if buffer.len() + consumir > TAMANHO_MAXIMO_DA_LINHA_DE_SESSAO {
                estourou = true;
                buffer.clear();
            } else {
                buffer.extend_from_slice(&disponivel[..consumir]);
            }
        }
        entrada.consume(consumir);
        if fim {
            return Ok(Some(estourou));
        }
    }
}

fn ler_claude_code(mut entrada: impl BufRead, custo: Option<&Custo>) -> Result<LeituraDaSessao, ErroDeSessao> {
    let mut chamadas: HashMap<String, Chamada> = HashMap::new();
    let mut ilegiveis = 0usize;
    let mut buffer = Vec::new();
    let mut ordem = 0usize;
    while let Some(estourou) = ler_linha_limitada(&mut entrada, &mut buffer).map_err(ErroDeSessao::Leitura)? {
        if estourou {
            ilegiveis += 1;
            continue;
        }
        if buffer.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let Ok(linha) = serde_json::from_slice::<Linha>(&buffer) else {
            ilegiveis += 1;
            continue;
        };
        if linha.tipo.as_deref() != Some("assistant") || linha.lateral {
            continue;
        }
        let Some(mensagem) = linha.message else {
            continue;
        };
        let (Some(id), Some(uso)) = (mensagem.id, mensagem.usage) else {
            continue;
        };
        ordem += 1;
        let em_ms = linha.timestamp.as_deref().and_then(instante_iso_em_ms);
        chamadas.insert(
            id,
            Chamada {
                modelo: mensagem.model,
                tokens: uso.into(),
                em_ms,
                ordem,
            },
        );
    }

    let mut tokens = Tokens::default();
    let mut custo_total = 0.0;
    let mut custo_completo = custo.is_some_and(|c| !c.precos.is_empty());
    for chamada in chamadas.values() {
        tokens.somar(chamada.tokens);
        if custo_completo {
            match custo.and_then(|c| preco_da_chamada(c, chamada)) {
                Some(valor) => custo_total += valor,
                None => custo_completo = false,
            }
        }
    }
    let ultima = chamadas.values().max_by_key(|c| c.ordem);
    let contexto_usado = ultima.map(|c| c.tokens.entrada + c.tokens.cache_leitura + c.tokens.cache_escrita);
    let contexto_percentual = match (contexto_usado, custo.and_then(|c| c.janela_de_contexto)) {
        (Some(usado), Some(janela)) => Some(usado as f64 * 100.0 / janela as f64),
        _ => None,
    };
    Ok(LeituraDaSessao {
        modelo: ultima.and_then(|c| c.modelo.clone()),
        tokens,
        contexto_usado,
        contexto_percentual,
        custo_usd: (custo_completo && !chamadas.is_empty()).then_some(custo_total),
        ultima_acao_em_ms: chamadas.values().filter_map(|c| c.em_ms).max(),
        linhas_ilegiveis: ilegiveis,
    })
}

fn preco_da_chamada(custo: &Custo, chamada: &Chamada) -> Option<f64> {
    let modelo = chamada.modelo.as_deref()?;
    // O prefixo mais longo que casa vence, para `claude-opus-5` poder ter preço diferente de `claude-opus`.
    let preco = custo
        .precos
        .iter()
        .filter(|p| modelo.starts_with(&p.modelo_prefixo))
        .max_by_key(|p| p.modelo_prefixo.len())?;
    let t = chamada.tokens;
    let por_milhao = |tokens: u64, usd: f64| tokens as f64 * usd / 1_000_000.0;
    Some(
        por_milhao(t.entrada, preco.entrada)
            + por_milhao(t.saida, preco.saida)
            + por_milhao(t.cache_leitura, preco.cache_leitura)
            + por_milhao(t.cache_escrita, preco.cache_escrita),
    )
}

/// `2026-11-28T17:27:53.615Z` em milissegundos desde a época. Só UTC (`Z`): data sem fuso não se lê como hora local.
pub fn instante_iso_em_ms(texto: &str) -> Option<i64> {
    let sem_z = texto.strip_suffix('Z')?;
    let (data, hora) = sem_z.split_once('T')?;
    let mut d = data.split('-');
    let ano: i64 = d.next()?.parse().ok()?;
    let mes: i64 = d.next()?.parse().ok()?;
    let dia: i64 = d.next()?.parse().ok()?;
    if d.next().is_some() || !(1..=12).contains(&mes) || !(1..=31).contains(&dia) {
        return None;
    }
    let (hms, fracao) = hora.split_once('.').unwrap_or((hora, "0"));
    let mut h = hms.split(':');
    let horas: i64 = h.next()?.parse().ok()?;
    let minutos: i64 = h.next()?.parse().ok()?;
    let segundos: i64 = h.next()?.parse().ok()?;
    if h.next().is_some() || horas > 23 || minutos > 59 || segundos > 60 {
        return None;
    }
    let milissegundos: i64 = format!("{:0<3}", fracao.get(..fracao.len().min(3))?).parse().ok()?;
    let dias = dias_desde_a_epoca(ano, mes, dia);
    Some(((dias * 24 + horas) * 60 + minutos) * 60_000 + segundos * 1000 + milissegundos)
}

/// Algoritmo de datas civis de Howard Hinnant (domínio público): dias entre 1970-01-01 e a data.
fn dias_desde_a_epoca(ano: i64, mes: i64, dia: i64) -> i64 {
    let ano = if mes <= 2 { ano - 1 } else { ano };
    let era = ano.div_euclid(400);
    let ano_da_era = ano.rem_euclid(400);
    let mes_marco = (mes + 9) % 12;
    let dia_do_ano = (153 * mes_marco + 2) / 5 + dia - 1;
    let dia_da_era = ano_da_era * 365 + ano_da_era / 4 - ano_da_era / 100 + dia_do_ano;
    era * 146_097 + dia_da_era - 719_468
}
