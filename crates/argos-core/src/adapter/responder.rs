//! Responder: dada uma pendência e a resposta do dono, as teclas que o adaptador declara para ela.

use super::contrato::{Adaptador, MARCADOR_NUMERO, MARCADOR_TEXTO, Responder};
use crate::pendencia::{Opcao, Pendencia, Resposta, TipoPendencia};

/// Ids das opções que as pendências lidas pelo adaptador oferecem.
pub const OPCAO_SIM: &str = "sim";
pub const OPCAO_NAO: &str = "nao";
pub const OPCAO_SEMPRE: &str = "sempre";
pub const OPCAO_APROVAR: &str = "aprovar";
pub const OPCAO_RECUSAR: &str = "recusar";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroDeResposta {
    PendenciaJaRespondida,
    /// O adaptador não declara como responder esse tipo.
    TipoNaoDeclarado(TipoPendencia),
    /// Proposta é do coordenador, não de um agente com teclado.
    TipoSemTeclas(TipoPendencia),
    /// O adaptador não declara essa resposta (`sempre` sem tecla, escolha por número sem `opcao`).
    RespostaNaoDeclarada(String),
    OpcaoDesconhecida(String),
    TextoNaoAceito,
    TextoVazio,
    /// Texto com quebra de linha, ESC ou outro caractere de controle viraria tecla que o dono não digitou.
    TextoComControle,
}

impl ErroDeResposta {
    pub fn codigo(&self) -> &'static str {
        match self {
            ErroDeResposta::PendenciaJaRespondida => "resposta.pendencia_ja_respondida",
            ErroDeResposta::TipoNaoDeclarado(_) => "resposta.tipo_nao_declarado",
            ErroDeResposta::TipoSemTeclas(_) => "resposta.tipo_sem_teclas",
            ErroDeResposta::RespostaNaoDeclarada(_) => "resposta.nao_declarada",
            ErroDeResposta::OpcaoDesconhecida(_) => "resposta.opcao_desconhecida",
            ErroDeResposta::TextoNaoAceito => "resposta.texto_nao_aceito",
            ErroDeResposta::TextoVazio => "resposta.texto_vazio",
            ErroDeResposta::TextoComControle => "resposta.texto_com_controle",
        }
    }
}

impl std::fmt::Display for ErroDeResposta {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.codigo())
    }
}

impl std::error::Error for ErroDeResposta {}

/// As opções que uma pendência de `tipo` oferece, pelo que o adaptador sabe responder. A recomendada fica a cargo de
/// quem lê o sinal; aqui só se diz o que é possível.
pub fn opcoes_do_tipo(responder: &Responder, tipo: TipoPendencia) -> Vec<Opcao> {
    match tipo {
        TipoPendencia::Permissao => match &responder.permissao {
            Some(p) => {
                let mut opcoes = vec![
                    Opcao::nova(OPCAO_SIM, "Permitir uma vez"),
                    Opcao::nova(OPCAO_NAO, "Negar"),
                ];
                if p.sempre.is_some() {
                    opcoes.insert(1, Opcao::nova(OPCAO_SEMPRE, "Sempre neste projeto"));
                }
                opcoes
            }
            None => Vec::new(),
        },
        TipoPendencia::Plano => match &responder.plano {
            Some(_) => vec![
                Opcao::nova(OPCAO_APROVAR, "Aprovar plano"),
                Opcao::nova(OPCAO_RECUSAR, "Recusar"),
            ],
            None => Vec::new(),
        },
        TipoPendencia::Pergunta | TipoPendencia::Proposta => Vec::new(),
    }
}

fn texto_seguro(texto: &str) -> Result<&str, ErroDeResposta> {
    if texto.trim().is_empty() {
        return Err(ErroDeResposta::TextoVazio);
    }
    if texto.chars().any(char::is_control) {
        return Err(ErroDeResposta::TextoComControle);
    }
    Ok(texto)
}

fn aplicar(modelo: &str, marcador: &str, valor: &str) -> Vec<u8> {
    let alvo = format!("{{{marcador}}}");
    modelo
        .replace("{{", "\u{0}[")
        .replace("}}", "\u{0}]")
        .replace(&alvo, valor)
        .replace("\u{0}[", "{")
        .replace("\u{0}]", "}")
        .into_bytes()
}

fn literal(modelo: &str) -> Vec<u8> {
    modelo.replace("{{", "{").replace("}}", "}").into_bytes()
}

impl Adaptador {
    /// Os bytes a mandar ao terminal do agente para responder `pendencia` com `resposta`.
    pub fn teclas_da_resposta(
        &self,
        pendencia: &Pendencia,
        resposta: &Resposta,
    ) -> Result<Vec<u8>, ErroDeResposta> {
        if !pendencia.aberta() {
            return Err(ErroDeResposta::PendenciaJaRespondida);
        }
        let Some(responder) = &self.responder else {
            return Err(ErroDeResposta::TipoNaoDeclarado(pendencia.tipo));
        };
        match pendencia.tipo {
            TipoPendencia::Permissao => {
                let Some(p) = &responder.permissao else {
                    return Err(ErroDeResposta::TipoNaoDeclarado(pendencia.tipo));
                };
                let id = opcao_escolhida(resposta)?;
                match id {
                    OPCAO_SIM => Ok(literal(&p.sim)),
                    OPCAO_NAO => Ok(literal(&p.nao)),
                    OPCAO_SEMPRE => p
                        .sempre
                        .as_deref()
                        .map(literal)
                        .ok_or_else(|| ErroDeResposta::RespostaNaoDeclarada(id.to_owned())),
                    outro => Err(ErroDeResposta::OpcaoDesconhecida(outro.to_owned())),
                }
            }
            TipoPendencia::Pergunta => {
                let Some(p) = &responder.pergunta else {
                    return Err(ErroDeResposta::TipoNaoDeclarado(pendencia.tipo));
                };
                match resposta {
                    Resposta::Texto(texto) => Ok(aplicar(&p.texto, MARCADOR_TEXTO, texto_seguro(texto)?)),
                    Resposta::Opcao(id) => {
                        let posicao = pendencia
                            .opcoes
                            .iter()
                            .position(|o| &o.id == id)
                            .ok_or_else(|| ErroDeResposta::OpcaoDesconhecida(id.clone()))?;
                        let modelo = p
                            .opcao
                            .as_deref()
                            .ok_or_else(|| ErroDeResposta::RespostaNaoDeclarada(id.clone()))?;
                        Ok(aplicar(modelo, MARCADOR_NUMERO, &(posicao + 1).to_string()))
                    }
                }
            }
            TipoPendencia::Plano => {
                let Some(p) = &responder.plano else {
                    return Err(ErroDeResposta::TipoNaoDeclarado(pendencia.tipo));
                };
                match resposta {
                    Resposta::Texto(texto) => Ok(aplicar(&p.mudar, MARCADOR_TEXTO, texto_seguro(texto)?)),
                    Resposta::Opcao(id) => match id.as_str() {
                        OPCAO_APROVAR => Ok(literal(&p.aprovar)),
                        OPCAO_RECUSAR => Ok(literal(&p.recusar)),
                        outro => Err(ErroDeResposta::OpcaoDesconhecida(outro.to_owned())),
                    },
                }
            }
            TipoPendencia::Proposta => Err(ErroDeResposta::TipoSemTeclas(pendencia.tipo)),
        }
    }
}

fn opcao_escolhida(resposta: &Resposta) -> Result<&str, ErroDeResposta> {
    match resposta {
        Resposta::Opcao(id) => Ok(id),
        Resposta::Texto(_) => Err(ErroDeResposta::TextoNaoAceito),
    }
}
