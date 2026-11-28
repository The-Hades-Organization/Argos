//! Estado do agente: os seis estados, de onde vem cada um e o que o sustenta.

use serde::{Deserialize, Serialize};

use crate::pendencia::TipoPendencia;

/// Um dos seis estados de `conceitos.md`. "Esperando você" carrega o tipo da pendência.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Estado {
    Iniciando,
    Trabalhando,
    Ocioso,
    EsperandoVoce(TipoPendencia),
    Erro,
    Encerrado,
}

/// De onde vem o estado, da fonte mais confiável para a menos. `Processo` é o sinal universal de saída do processo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origem {
    Evento,
    ArquivoSessao,
    Tela,
    Processo,
}

/// Por que um agente está em erro.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotivoErro {
    /// O processo saiu com código diferente de zero; `None` quando um sinal o matou.
    ProcessoSaiu { codigo: Option<i32> },
    /// O adaptador não consegue ler o estado.
    LeituraFalhou,
    /// Nenhum sinal de pronto dentro do prazo que o adaptador declara.
    PrazoDePronto,
    /// A própria fonte (evento, arquivo de sessão ou tela) informou erro.
    InformadoPelaFonte,
}

/// O estado de um agente num instante, com a origem e o instante do sinal que o sustenta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstadoAgente {
    pub estado: Estado,
    pub origem: Origem,
    /// Instante do último sinal que sustenta o estado (UTC, ms). Dele sai "Trabalhando · 12s".
    pub desde_ms: i64,
    /// Só presente quando `estado` é `Erro`.
    pub motivo_erro: Option<MotivoErro>,
}

impl EstadoAgente {
    pub fn novo(estado: Estado, origem: Origem, desde_ms: i64) -> Self {
        Self {
            estado,
            origem,
            desde_ms,
            motivo_erro: None,
        }
    }

    pub fn erro(motivo: MotivoErro, origem: Origem, desde_ms: i64) -> Self {
        Self {
            estado: Estado::Erro,
            origem,
            desde_ms,
            motivo_erro: Some(motivo),
        }
    }

    /// Só a tela sustenta o estado: a interface mostra o sufixo "(inferido)".
    pub fn inferido(&self) -> bool {
        self.origem == Origem::Tela
    }

    /// Segundos inteiros desde o último sinal; nunca negativo.
    pub fn segundos_desde(&self, agora_ms: i64) -> i64 {
        (agora_ms - self.desde_ms).max(0) / 1000
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_a_tela_marca_inferido() {
        for (origem, esperado) in [
            (Origem::Evento, false),
            (Origem::ArquivoSessao, false),
            (Origem::Processo, false),
            (Origem::Tela, true),
        ] {
            assert_eq!(
                EstadoAgente::novo(Estado::Ocioso, origem, 0).inferido(),
                esperado
            );
        }
    }

    #[test]
    fn segundos_desde_trunca_e_nao_fica_negativo() {
        let e = EstadoAgente::novo(Estado::Trabalhando, Origem::Evento, 10_000);
        assert_eq!(e.segundos_desde(22_999), 12);
        assert_eq!(e.segundos_desde(5_000), 0);
    }

    #[test]
    fn erro_carrega_o_motivo_e_os_outros_nao() {
        let e = EstadoAgente::erro(MotivoErro::PrazoDePronto, Origem::Processo, 1);
        assert_eq!(e.estado, Estado::Erro);
        assert_eq!(e.motivo_erro, Some(MotivoErro::PrazoDePronto));
        assert_eq!(
            EstadoAgente::novo(Estado::Ocioso, Origem::Evento, 1).motivo_erro,
            None
        );
    }

    #[test]
    fn esperando_voce_serializa_com_o_tipo() {
        let json =
            serde_json::to_string(&Estado::EsperandoVoce(TipoPendencia::Permissao)).unwrap();
        assert_eq!(json, r#"{"esperando_voce":"permissao"}"#);
        let volta: Estado = serde_json::from_str(&json).unwrap();
        assert_eq!(volta, Estado::EsperandoVoce(TipoPendencia::Permissao));
    }
}
