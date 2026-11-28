//! Pendência: o que um agente espera do dono, e a caixa de decisões que as ordena.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::estado::{Estado, EstadoAgente, MotivoErro};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoPendencia {
    /// Rodar um comando, escrever um arquivo.
    Permissao,
    /// Texto livre ou opções.
    Pergunta,
    /// Passos para aprovar, recusar ou mudar.
    Plano,
    /// O que o coordenador quer fazer.
    Proposta,
}

impl TipoPendencia {
    /// Tipos cuja resposta pode ser texto mesmo havendo opções (responder a pergunta, pedir mudança no plano).
    fn aceita_texto_com_opcoes(self) -> bool {
        match self {
            TipoPendencia::Pergunta | TipoPendencia::Plano => true,
            TipoPendencia::Permissao | TipoPendencia::Proposta => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opcao {
    pub id: String,
    pub rotulo: String,
    /// A resposta que o agente (ou o coordenador) indica como a melhor. Nunca é aplicada sem o dono.
    pub recomendada: bool,
}

impl Opcao {
    pub fn nova(id: &str, rotulo: &str) -> Self {
        Self {
            id: id.to_owned(),
            rotulo: rotulo.to_owned(),
            recomendada: false,
        }
    }

    pub fn recomendada(mut self) -> Self {
        self.recomendada = true;
        self
    }
}

/// O que o dono respondeu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Resposta {
    /// Id de uma das opções da pendência.
    Opcao(String),
    Texto(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolucao {
    pub resposta: Resposta,
    pub em_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pendencia {
    pub id: String,
    pub agente: String,
    pub tipo: TipoPendencia,
    /// O que o agente pede, como ele escreveu (comando, pergunta, resumo do plano).
    pub descricao: String,
    pub opcoes: Vec<Opcao>,
    pub aberta_em_ms: i64,
    pub resolucao: Option<Resolucao>,
}

/// Erro de pendência com código estável: o código só ganha valores, a mensagem não é contrato.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroPendencia {
    IdVazio,
    AgenteVazio,
    OpcaoRepetida(String),
    MaisDeUmaRecomendada,
    JaRespondida,
    OpcaoDesconhecida(String),
    TextoNaoAceito,
    TextoVazio,
}

impl ErroPendencia {
    pub fn codigo(&self) -> &'static str {
        match self {
            ErroPendencia::IdVazio => "pendencia.id_vazio",
            ErroPendencia::AgenteVazio => "pendencia.agente_vazio",
            ErroPendencia::OpcaoRepetida(_) => "pendencia.opcao_repetida",
            ErroPendencia::MaisDeUmaRecomendada => "pendencia.mais_de_uma_recomendada",
            ErroPendencia::JaRespondida => "pendencia.ja_respondida",
            ErroPendencia::OpcaoDesconhecida(_) => "pendencia.opcao_desconhecida",
            ErroPendencia::TextoNaoAceito => "pendencia.texto_nao_aceito",
            ErroPendencia::TextoVazio => "pendencia.texto_vazio",
        }
    }
}

impl std::fmt::Display for ErroPendencia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.codigo())
    }
}

impl std::error::Error for ErroPendencia {}

impl Pendencia {
    pub fn nova(
        id: &str,
        agente: &str,
        tipo: TipoPendencia,
        descricao: &str,
        opcoes: Vec<Opcao>,
        aberta_em_ms: i64,
    ) -> Result<Self, ErroPendencia> {
        if id.is_empty() {
            return Err(ErroPendencia::IdVazio);
        }
        if agente.is_empty() {
            return Err(ErroPendencia::AgenteVazio);
        }
        let mut vistas = HashSet::new();
        for opcao in &opcoes {
            if !vistas.insert(opcao.id.as_str()) {
                return Err(ErroPendencia::OpcaoRepetida(opcao.id.clone()));
            }
        }
        if opcoes.iter().filter(|o| o.recomendada).count() > 1 {
            return Err(ErroPendencia::MaisDeUmaRecomendada);
        }
        Ok(Self {
            id: id.to_owned(),
            agente: agente.to_owned(),
            tipo,
            descricao: descricao.to_owned(),
            opcoes,
            aberta_em_ms,
            resolucao: None,
        })
    }

    pub fn aberta(&self) -> bool {
        self.resolucao.is_none()
    }

    /// As opções com a recomendada primeiro; as demais seguem na ordem em que o agente as deu.
    pub fn opcoes_para_mostrar(&self) -> Vec<&Opcao> {
        let (recomendadas, outras): (Vec<_>, Vec<_>) =
            self.opcoes.iter().partition(|o| o.recomendada);
        recomendadas.into_iter().chain(outras).collect()
    }

    /// Resolve a pendência. Opção precisa ser uma das dadas; texto só vale quando o tipo o aceita ou quando o agente
    /// não deu opções (nem todo agente as entrega).
    pub fn responder(&mut self, resposta: Resposta, agora_ms: i64) -> Result<(), ErroPendencia> {
        if !self.aberta() {
            return Err(ErroPendencia::JaRespondida);
        }
        match &resposta {
            Resposta::Opcao(id) => {
                if !self.opcoes.iter().any(|o| &o.id == id) {
                    return Err(ErroPendencia::OpcaoDesconhecida(id.clone()));
                }
            }
            Resposta::Texto(texto) => {
                if texto.trim().is_empty() {
                    return Err(ErroPendencia::TextoVazio);
                }
                if !self.opcoes.is_empty() && !self.tipo.aceita_texto_com_opcoes() {
                    return Err(ErroPendencia::TextoNaoAceito);
                }
            }
        }
        self.resolucao = Some(Resolucao {
            resposta,
            em_ms: agora_ms,
        });
        Ok(())
    }
}

/// O agente e o estado dele, como a caixa de decisões o enxerga.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SituacaoDoAgente {
    pub nome: String,
    pub estado: EstadoAgente,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConteudoDoItem {
    Decisao(Pendencia),
    /// Agente em erro: "precisa de atenção".
    PrecisaDeAtencao {
        motivo: Option<MotivoErro>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemDaCaixa {
    pub agente: String,
    pub desde_ms: i64,
    pub conteudo: ConteudoDoItem,
}

/// A caixa de decisões: pendências abertas e agentes em erro, da mais antiga para a mais nova. Empate de instante
/// mantém a ordem de entrada (pendências antes dos agentes), então o resultado é determinístico.
pub fn montar_caixa(pendencias: &[Pendencia], agentes: &[SituacaoDoAgente]) -> Vec<ItemDaCaixa> {
    let decisoes = pendencias
        .iter()
        .filter(|p| p.aberta())
        .map(|p| ItemDaCaixa {
            agente: p.agente.clone(),
            desde_ms: p.aberta_em_ms,
            conteudo: ConteudoDoItem::Decisao(p.clone()),
        });
    let atencao = agentes
        .iter()
        .filter(|a| a.estado.estado == Estado::Erro)
        .map(|a| ItemDaCaixa {
            agente: a.nome.clone(),
            desde_ms: a.estado.desde_ms,
            conteudo: ConteudoDoItem::PrecisaDeAtencao {
                motivo: a.estado.motivo_erro,
            },
        });
    let mut itens: Vec<ItemDaCaixa> = decisoes.chain(atencao).collect();
    itens.sort_by_key(|i| i.desde_ms);
    itens
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::estado::Origem;

    fn permissao(id: &str, aberta_em_ms: i64) -> Pendencia {
        Pendencia::nova(
            id,
            "a1",
            TipoPendencia::Permissao,
            "rodar o build",
            vec![
                Opcao::nova("nao", "Não"),
                Opcao::nova("sim", "Sim").recomendada(),
            ],
            aberta_em_ms,
        )
        .unwrap()
    }

    #[test]
    fn recomendada_vem_primeiro_e_o_resto_mantem_a_ordem() {
        let p = Pendencia::nova(
            "p",
            "a1",
            TipoPendencia::Plano,
            "plano",
            vec![
                Opcao::nova("recusar", "Recusar"),
                Opcao::nova("aprovar", "Aprovar").recomendada(),
                Opcao::nova("mudar", "Mudar"),
            ],
            0,
        )
        .unwrap();
        let ids: Vec<_> = p.opcoes_para_mostrar().iter().map(|o| &o.id[..]).collect();
        assert_eq!(ids, ["aprovar", "recusar", "mudar"]);
    }

    #[test]
    fn sem_recomendada_a_ordem_original_vale() {
        let mut p = permissao("p", 0);
        p.opcoes.iter_mut().for_each(|o| o.recomendada = false);
        let ids: Vec<_> = p.opcoes_para_mostrar().iter().map(|o| &o.id[..]).collect();
        assert_eq!(ids, ["nao", "sim"]);
    }

    #[test]
    fn nova_recusa_dados_invalidos_com_codigo_estavel() {
        let duas = vec![
            Opcao::nova("a", "A").recomendada(),
            Opcao::nova("b", "B").recomendada(),
        ];
        let repetidas = vec![Opcao::nova("a", "A"), Opcao::nova("a", "Outra")];
        let pergunta = TipoPendencia::Pergunta;
        let plano = TipoPendencia::Plano;
        let casos = [
            (
                Pendencia::nova("", "a1", pergunta, "", vec![], 0),
                "pendencia.id_vazio",
            ),
            (
                Pendencia::nova("p", "", pergunta, "", vec![], 0),
                "pendencia.agente_vazio",
            ),
            (
                Pendencia::nova("p", "a1", plano, "", duas, 0),
                "pendencia.mais_de_uma_recomendada",
            ),
            (
                Pendencia::nova("p", "a1", plano, "", repetidas, 0),
                "pendencia.opcao_repetida",
            ),
        ];
        for (resultado, codigo) in casos {
            assert_eq!(resultado.unwrap_err().codigo(), codigo);
        }
    }

    #[test]
    fn responder_com_opcao_resolve_e_guarda_a_escolha() {
        let mut p = permissao("p", 10);
        p.responder(Resposta::Opcao("sim".into()), 99).unwrap();
        assert!(!p.aberta());
        assert_eq!(
            p.resolucao,
            Some(Resolucao {
                resposta: Resposta::Opcao("sim".into()),
                em_ms: 99
            })
        );
    }

    #[test]
    fn responder_duas_vezes_e_erro_e_mantem_a_primeira() {
        let mut p = permissao("p", 10);
        p.responder(Resposta::Opcao("sim".into()), 1).unwrap();
        assert_eq!(
            p.responder(Resposta::Opcao("nao".into()), 2),
            Err(ErroPendencia::JaRespondida)
        );
        assert_eq!(p.resolucao.unwrap().resposta, Resposta::Opcao("sim".into()));
    }

    #[test]
    fn opcao_desconhecida_nao_resolve() {
        let mut p = permissao("p", 10);
        assert_eq!(
            p.responder(Resposta::Opcao("talvez".into()), 1),
            Err(ErroPendencia::OpcaoDesconhecida("talvez".into()))
        );
        assert!(p.aberta());
    }

    #[test]
    fn texto_para_permissao_com_opcoes_e_recusado() {
        let mut p = permissao("p", 0);
        assert_eq!(
            p.responder(Resposta::Texto("ok".into()), 1),
            Err(ErroPendencia::TextoNaoAceito)
        );
    }

    #[test]
    fn texto_vale_para_pergunta_e_para_pendencia_sem_opcoes() {
        let mut pergunta = Pendencia::nova(
            "q",
            "a1",
            TipoPendencia::Pergunta,
            "qual banco?",
            vec![Opcao::nova("pg", "Postgres")],
            0,
        )
        .unwrap();
        pergunta
            .responder(Resposta::Texto("sqlite".into()), 1)
            .unwrap();
        let mut sem_opcoes =
            Pendencia::nova("s", "a1", TipoPendencia::Permissao, "x", vec![], 0).unwrap();
        sem_opcoes
            .responder(Resposta::Texto("sim".into()), 1)
            .unwrap();
    }

    #[test]
    fn texto_vazio_nao_resolve() {
        let mut p = Pendencia::nova("q", "a1", TipoPendencia::Pergunta, "?", vec![], 0).unwrap();
        assert_eq!(
            p.responder(Resposta::Texto("  ".into()), 1),
            Err(ErroPendencia::TextoVazio)
        );
    }

    fn em_erro(nome: &str, desde_ms: i64) -> SituacaoDoAgente {
        SituacaoDoAgente {
            nome: nome.into(),
            estado: EstadoAgente::erro(MotivoErro::LeituraFalhou, Origem::Processo, desde_ms),
        }
    }

    #[test]
    fn caixa_ordena_da_mais_antiga_para_a_mais_nova_incluindo_erros() {
        let pendencias = [permissao("nova", 300), permissao("antiga", 100)];
        let agentes = [em_erro("a2", 200)];
        let caixa = montar_caixa(&pendencias, &agentes);
        let desde: Vec<_> = caixa.iter().map(|i| i.desde_ms).collect();
        assert_eq!(desde, [100, 200, 300]);
        assert!(matches!(
            caixa[1].conteudo,
            ConteudoDoItem::PrecisaDeAtencao {
                motivo: Some(MotivoErro::LeituraFalhou)
            }
        ));
    }

    #[test]
    fn caixa_deixa_de_fora_pendencia_respondida_e_agente_sem_erro() {
        let mut respondida = permissao("r", 1);
        respondida
            .responder(Resposta::Opcao("sim".into()), 2)
            .unwrap();
        let ocioso = SituacaoDoAgente {
            nome: "a3".into(),
            estado: EstadoAgente::novo(Estado::Ocioso, Origem::Evento, 0),
        };
        assert!(montar_caixa(&[respondida], &[ocioso]).is_empty());
    }

    #[test]
    fn caixa_vazia_sem_entradas() {
        assert!(montar_caixa(&[], &[]).is_empty());
    }

    #[test]
    fn empate_de_instante_mantem_a_ordem_de_entrada() {
        let pendencias = [permissao("primeira", 50), permissao("segunda", 50)];
        let caixa = montar_caixa(&pendencias, &[em_erro("a9", 50)]);
        let ids: Vec<String> = caixa
            .iter()
            .map(|i| match &i.conteudo {
                ConteudoDoItem::Decisao(p) => p.id.clone(),
                ConteudoDoItem::PrecisaDeAtencao { .. } => "erro".into(),
            })
            .collect();
        assert_eq!(ids, ["primeira", "segunda", "erro"]);
    }
}
