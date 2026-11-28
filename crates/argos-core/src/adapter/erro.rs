//! Erro de carga de adaptador: diz o arquivo, a linha e o motivo, com um código estável para quem ramifica.

use std::fmt;

/// Por que o arquivo não carregou. O código só ganha valores; a mensagem (`detalhe`) não é contrato.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CodigoDeCarga {
    /// O arquivo não pôde ser lido do disco.
    Leitura,
    /// O texto não é TOML válido.
    Sintaxe,
    CampoAusente,
    CampoDesconhecido,
    TipoInvalido,
    ValorInvalido,
    /// `{marcador}` que o comando não conhece.
    MarcadorDesconhecido,
    /// Regex de tela que não compila ou passa dos limites.
    PadraoInvalido,
    /// `contrato` ausente, zero ou fora do formato.
    VersaoInvalida,
    /// O `id` não é o nome do arquivo.
    IdDiferenteDoArquivo,
}

impl CodigoDeCarga {
    pub fn codigo(self) -> &'static str {
        match self {
            CodigoDeCarga::Leitura => "adaptador.leitura",
            CodigoDeCarga::Sintaxe => "adaptador.sintaxe",
            CodigoDeCarga::CampoAusente => "adaptador.campo_ausente",
            CodigoDeCarga::CampoDesconhecido => "adaptador.campo_desconhecido",
            CodigoDeCarga::TipoInvalido => "adaptador.tipo_invalido",
            CodigoDeCarga::ValorInvalido => "adaptador.valor_invalido",
            CodigoDeCarga::MarcadorDesconhecido => "adaptador.marcador_desconhecido",
            CodigoDeCarga::PadraoInvalido => "adaptador.padrao_invalido",
            CodigoDeCarga::VersaoInvalida => "adaptador.versao_invalida",
            CodigoDeCarga::IdDiferenteDoArquivo => "adaptador.id_diferente_do_arquivo",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErroDeCarga {
    /// Nome do arquivo (`codex.toml`) ou o rótulo do embutido (`fábrica:codex.toml`).
    pub arquivo: String,
    /// Linha do campo com problema (1 é a primeira); `None` quando o erro é do arquivo todo.
    pub linha: Option<usize>,
    pub codigo: CodigoDeCarga,
    pub detalhe: String,
}

impl fmt::Display for ErroDeCarga {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.linha {
            Some(linha) => write!(f, "{}:{}: {}", self.arquivo, linha, self.detalhe),
            None => write!(f, "{}: {}", self.arquivo, self.detalhe),
        }
    }
}

impl std::error::Error for ErroDeCarga {}
