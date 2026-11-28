//! Máquina de estados do agente: função pura que combina as fontes por confiança.
//!
//! Prioridade: o processo ter saído ou sido dispensado vale sobre tudo; depois o adaptador não conseguir ler o estado;
//! depois a fonte mais confiável que tem sinal (evento, arquivo de sessão, tela); por fim o sinal universal de saída
//! do processo e o prazo de pronto.

use crate::estado::{Estado, EstadoAgente, MotivoErro, Origem};

/// Quanto tempo sem saída de tela vira "ocioso" (o N do sinal universal).
pub const JANELA_DE_SAIDA_PADRAO_MS: i64 = 5_000;
/// Quanto tempo o agente encerrado fica no canvas, apagado, antes de ir ao histórico.
pub const ENCERRADO_NO_CANVAS_MS: i64 = 10 * 60 * 1000;

/// O que uma fonte afirma e quando.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sinal {
    pub estado: Estado,
    pub em_ms: i64,
}

impl Sinal {
    pub fn new(estado: Estado, em_ms: i64) -> Self {
        Self { estado, em_ms }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaidaDoProcesso {
    pub em_ms: i64,
    /// `None` quando um sinal matou o processo.
    pub codigo: Option<i32>,
}

/// Tudo que se sabe de um agente num instante. Cada campo vem de uma borda (diário, arquivo de sessão, tela, PTY).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SinaisDoAgente {
    pub iniciado_em_ms: i64,
    pub evento: Option<Sinal>,
    pub arquivo_sessao: Option<Sinal>,
    pub tela: Option<Sinal>,
    pub ultima_saida_de_tela_ms: Option<i64>,
    pub saida_do_processo: Option<SaidaDoProcesso>,
    pub dispensado_em_ms: Option<i64>,
    pub leitura_falhou_em_ms: Option<i64>,
}

impl SinaisDoAgente {
    pub fn recem_iniciado(iniciado_em_ms: i64) -> Self {
        Self {
            iniciado_em_ms,
            evento: None,
            arquivo_sessao: None,
            tela: None,
            ultima_saida_de_tela_ms: None,
            saida_do_processo: None,
            dispensado_em_ms: None,
            leitura_falhou_em_ms: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConfigDaMaquina {
    pub janela_de_saida_ms: i64,
    /// Prazo do adaptador para o primeiro sinal de pronto; `None` não tem prazo.
    pub prazo_de_pronto_ms: Option<i64>,
    /// Saída de tela já prova que o agente está pronto. É o caso do adaptador genérico, que só tem esse sinal.
    pub saida_prova_pronto: bool,
}

impl Default for ConfigDaMaquina {
    fn default() -> Self {
        Self {
            janela_de_saida_ms: JANELA_DE_SAIDA_PADRAO_MS,
            prazo_de_pronto_ms: None,
            saida_prova_pronto: false,
        }
    }
}

/// O estado do agente em `agora_ms`. Pura: mesma entrada, mesma saída.
pub fn resolver(sinais: &SinaisDoAgente, config: &ConfigDaMaquina, agora_ms: i64) -> EstadoAgente {
    if let Some(em_ms) = sinais.dispensado_em_ms {
        return EstadoAgente::novo(Estado::Encerrado, Origem::Processo, em_ms);
    }
    if let Some(saida) = sinais.saida_do_processo {
        return match saida.codigo {
            Some(0) => EstadoAgente::novo(Estado::Encerrado, Origem::Processo, saida.em_ms),
            codigo => EstadoAgente::erro(
                MotivoErro::ProcessoSaiu { codigo },
                Origem::Processo,
                saida.em_ms,
            ),
        };
    }
    if let Some(em_ms) = sinais.leitura_falhou_em_ms {
        return EstadoAgente::erro(MotivoErro::LeituraFalhou, Origem::Processo, em_ms);
    }
    if let Some(estado) = da_fonte_mais_confiavel(sinais) {
        return estado;
    }
    if config.saida_prova_pronto
        && let Some(saida_ms) = sinais.ultima_saida_de_tela_ms
    {
        let recente = agora_ms - saida_ms < config.janela_de_saida_ms;
        let estado = if recente {
            Estado::Trabalhando
        } else {
            Estado::Ocioso
        };
        return EstadoAgente::novo(estado, Origem::Processo, saida_ms);
    }
    if let Some(prazo) = config.prazo_de_pronto_ms {
        let vence_em = sinais.iniciado_em_ms + prazo;
        if agora_ms >= vence_em {
            return EstadoAgente::erro(MotivoErro::PrazoDePronto, Origem::Processo, vence_em);
        }
    }
    EstadoAgente::novo(Estado::Iniciando, Origem::Processo, sinais.iniciado_em_ms)
}

/// Sinal "iniciando" de uma fonte não prova pronto e é ignorado.
fn da_fonte_mais_confiavel(sinais: &SinaisDoAgente) -> Option<EstadoAgente> {
    [
        (Origem::Evento, sinais.evento),
        (Origem::ArquivoSessao, sinais.arquivo_sessao),
        (Origem::Tela, sinais.tela),
    ]
    .into_iter()
    .find_map(|(origem, sinal)| {
        let sinal = sinal.filter(|s| s.estado != Estado::Iniciando)?;
        Some(match sinal.estado {
            Estado::Erro => EstadoAgente::erro(MotivoErro::InformadoPelaFonte, origem, sinal.em_ms),
            estado => EstadoAgente::novo(estado, origem, sinal.em_ms),
        })
    })
}

/// Onde o agente aparece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presenca {
    NoCanvas,
    NoHistorico,
}

/// O encerrado fica 10 min no canvas e vai ao histórico. Com o supervisor morto ele fica até o dono recrutar de novo ou
/// dispensar. Todo estado que não é encerrado fica no canvas.
pub fn presenca(estado: &EstadoAgente, agora_ms: i64, supervisor_morreu: bool) -> Presenca {
    let vencido = agora_ms - estado.desde_ms >= ENCERRADO_NO_CANVAS_MS;
    if estado.estado == Estado::Encerrado && vencido && !supervisor_morreu {
        Presenca::NoHistorico
    } else {
        Presenca::NoCanvas
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pendencia::TipoPendencia;

    const T0: i64 = 1_000_000;

    fn base() -> SinaisDoAgente {
        SinaisDoAgente::recem_iniciado(T0)
    }

    fn com_prazo() -> ConfigDaMaquina {
        ConfigDaMaquina {
            prazo_de_pronto_ms: Some(120_000),
            ..ConfigDaMaquina::default()
        }
    }

    #[test]
    fn sem_sinal_algum_o_agente_esta_iniciando() {
        let e = resolver(&base(), &com_prazo(), T0 + 1_000);
        assert_eq!(
            (e.estado, e.origem, e.desde_ms),
            (Estado::Iniciando, Origem::Processo, T0)
        );
    }

    #[test]
    fn prazo_de_pronto_estourado_vai_a_erro_no_instante_do_prazo() {
        let antes = resolver(&base(), &com_prazo(), T0 + 119_999);
        assert_eq!(antes.estado, Estado::Iniciando);
        let e = resolver(&base(), &com_prazo(), T0 + 120_000);
        assert_eq!(e.estado, Estado::Erro);
        assert_eq!(e.motivo_erro, Some(MotivoErro::PrazoDePronto));
        assert_eq!(e.desde_ms, T0 + 120_000);
    }

    #[test]
    fn sem_prazo_declarado_iniciando_nao_vira_erro() {
        let e = resolver(&base(), &ConfigDaMaquina::default(), T0 + 10_000_000);
        assert_eq!(e.estado, Estado::Iniciando);
    }

    #[test]
    fn evento_vence_arquivo_e_tela() {
        let mut s = base();
        s.evento = Some(Sinal::new(Estado::Trabalhando, T0 + 10));
        s.arquivo_sessao = Some(Sinal::new(Estado::Ocioso, T0 + 20));
        s.tela = Some(Sinal::new(
            Estado::EsperandoVoce(TipoPendencia::Pergunta),
            T0 + 30,
        ));
        let e = resolver(&s, &com_prazo(), T0 + 40);
        assert_eq!(
            (e.estado, e.origem, e.desde_ms),
            (Estado::Trabalhando, Origem::Evento, T0 + 10)
        );
        assert!(!e.inferido());
    }

    #[test]
    fn arquivo_de_sessao_vence_a_tela_quando_nao_ha_evento() {
        let mut s = base();
        s.arquivo_sessao = Some(Sinal::new(Estado::Ocioso, T0 + 20));
        s.tela = Some(Sinal::new(Estado::Trabalhando, T0 + 30));
        let e = resolver(&s, &com_prazo(), T0 + 40);
        assert_eq!(
            (e.estado, e.origem),
            (Estado::Ocioso, Origem::ArquivoSessao)
        );
    }

    #[test]
    fn so_a_tela_sustentando_marca_inferido() {
        let mut s = base();
        s.tela = Some(Sinal::new(
            Estado::EsperandoVoce(TipoPendencia::Permissao),
            T0 + 5,
        ));
        let e = resolver(&s, &com_prazo(), T0 + 40);
        assert_eq!(e.estado, Estado::EsperandoVoce(TipoPendencia::Permissao));
        assert!(e.inferido());
    }

    #[test]
    fn sinal_iniciando_de_fonte_e_ignorado() {
        let mut s = base();
        s.evento = Some(Sinal::new(Estado::Iniciando, T0 + 5));
        s.tela = Some(Sinal::new(Estado::Ocioso, T0 + 6));
        let e = resolver(&s, &com_prazo(), T0 + 40);
        assert_eq!((e.estado, e.origem), (Estado::Ocioso, Origem::Tela));
    }

    #[test]
    fn fonte_que_informa_erro_vira_erro_com_motivo() {
        let mut s = base();
        s.evento = Some(Sinal::new(Estado::Erro, T0 + 5));
        let e = resolver(&s, &com_prazo(), T0 + 40);
        assert_eq!(e.motivo_erro, Some(MotivoErro::InformadoPelaFonte));
        assert_eq!(e.origem, Origem::Evento);
    }

    #[test]
    fn saida_de_tela_recente_e_trabalhando_e_antiga_e_ocioso() {
        let config = ConfigDaMaquina {
            saida_prova_pronto: true,
            ..ConfigDaMaquina::default()
        };
        let mut s = base();
        s.ultima_saida_de_tela_ms = Some(T0 + 1_000);
        let recente = resolver(&s, &config, T0 + 5_999);
        assert_eq!(
            (recente.estado, recente.origem),
            (Estado::Trabalhando, Origem::Processo)
        );
        let antiga = resolver(&s, &config, T0 + 6_000);
        assert_eq!(antiga.estado, Estado::Ocioso);
        assert!(!antiga.inferido());
    }

    #[test]
    fn saida_de_tela_nao_prova_pronto_quando_o_adaptador_tem_prazo() {
        let mut s = base();
        s.ultima_saida_de_tela_ms = Some(T0 + 1_000);
        let e = resolver(&s, &com_prazo(), T0 + 120_000);
        assert_eq!(e.estado, Estado::Erro);
    }

    #[test]
    fn saida_com_codigo_zero_encerra() {
        let mut s = base();
        s.saida_do_processo = Some(SaidaDoProcesso {
            em_ms: T0 + 9,
            codigo: Some(0),
        });
        assert_eq!(
            resolver(&s, &com_prazo(), T0 + 50).estado,
            Estado::Encerrado
        );
    }

    #[test]
    fn saida_com_codigo_diferente_de_zero_ou_por_sinal_e_erro() {
        for codigo in [Some(2), None] {
            let mut s = base();
            s.saida_do_processo = Some(SaidaDoProcesso {
                em_ms: T0 + 9,
                codigo,
            });
            let e = resolver(&s, &com_prazo(), T0 + 50);
            assert_eq!(e.motivo_erro, Some(MotivoErro::ProcessoSaiu { codigo }));
        }
    }

    #[test]
    fn saida_do_processo_vence_qualquer_fonte() {
        let mut s = base();
        s.evento = Some(Sinal::new(Estado::Trabalhando, T0 + 5));
        s.saida_do_processo = Some(SaidaDoProcesso {
            em_ms: T0 + 9,
            codigo: Some(1),
        });
        assert_eq!(resolver(&s, &com_prazo(), T0 + 50).estado, Estado::Erro);
    }

    #[test]
    fn dispensado_vence_ate_a_saida_provocada_pela_dispensa() {
        let mut s = base();
        s.dispensado_em_ms = Some(T0 + 8);
        s.saida_do_processo = Some(SaidaDoProcesso {
            em_ms: T0 + 9,
            codigo: None,
        });
        let e = resolver(&s, &com_prazo(), T0 + 50);
        assert_eq!((e.estado, e.desde_ms), (Estado::Encerrado, T0 + 8));
    }

    #[test]
    fn leitura_que_falhou_e_erro_mesmo_com_fonte_de_baixa_confianca() {
        let mut s = base();
        s.tela = Some(Sinal::new(Estado::Ocioso, T0 + 5));
        s.leitura_falhou_em_ms = Some(T0 + 6);
        let e = resolver(&s, &com_prazo(), T0 + 50);
        assert_eq!(e.motivo_erro, Some(MotivoErro::LeituraFalhou));
        assert_eq!(e.desde_ms, T0 + 6);
    }

    #[test]
    fn encerrado_fica_dez_minutos_no_canvas_e_vai_ao_historico() {
        let e = EstadoAgente::novo(Estado::Encerrado, Origem::Processo, T0);
        assert_eq!(
            presenca(&e, T0 + ENCERRADO_NO_CANVAS_MS - 1, false),
            Presenca::NoCanvas
        );
        assert_eq!(
            presenca(&e, T0 + ENCERRADO_NO_CANVAS_MS, false),
            Presenca::NoHistorico
        );
    }

    #[test]
    fn supervisor_morto_mantem_o_encerrado_no_canvas() {
        let e = EstadoAgente::novo(Estado::Encerrado, Origem::Processo, T0);
        assert_eq!(
            presenca(&e, T0 + 10 * ENCERRADO_NO_CANVAS_MS, true),
            Presenca::NoCanvas
        );
    }

    #[test]
    fn estado_que_nao_e_encerrado_nunca_vai_ao_historico() {
        let e = EstadoAgente::novo(Estado::Ocioso, Origem::Evento, T0);
        assert_eq!(
            presenca(&e, T0 + 10 * ENCERRADO_NO_CANVAS_MS, false),
            Presenca::NoCanvas
        );
    }
}
