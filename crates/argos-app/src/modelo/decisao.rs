//! View-models da caixa de decisões e da coluna do coordenador.

use super::agente::EstadoDoAgente;
use argos_core::tr;
use argos_core::trf;

/// Pedaço de texto corrido: texto comum ou identificador (vira Chip).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trecho {
    Texto(String),
    Id(String),
}

impl Trecho {
    pub fn texto(s: impl Into<String>) -> Self {
        Trecho::Texto(s.into())
    }

    pub fn id(s: impl Into<String>) -> Self {
        Trecho::Id(s.into())
    }
}

/// Texto plano de uma sequência de trechos (para leitor de tela e resumo).
pub fn texto_plano(trechos: &[Trecho]) -> String {
    trechos
        .iter()
        .map(|t| match t {
            Trecho::Texto(s) | Trecho::Id(s) => s.as_str(),
        })
        .collect()
}

/// Opção numerada (pergunta e proposta).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opcao {
    pub titulo: String,
    pub descricao: Option<String>,
    pub recomendada: bool,
}

impl Opcao {
    pub fn new(titulo: impl Into<String>) -> Self {
        Self {
            titulo: titulo.into(),
            descricao: None,
            recomendada: false,
        }
    }

    pub fn descricao(mut self, d: impl Into<String>) -> Self {
        self.descricao = Some(d.into());
        self
    }

    pub fn recomendada(mut self) -> Self {
        self.recomendada = true;
        self
    }
}

/// Passo de um plano, com o desvio ("se falhar, segue para…").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PassoDoPlano {
    pub texto: Vec<Trecho>,
    pub desvio: Option<String>,
}

/// O que o agente pede.
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    /// Rodar um comando ou escrever um arquivo. `ferramenta` como "Bash".
    Permissao { ferramenta: String, comando: String },
    /// Opções do agente, a recomendada primeiro; texto livre embaixo.
    Pergunta {
        texto: Vec<Trecho>,
        opcoes: Vec<Opcao>,
        texto_livre: bool,
    },
    /// Passos numerados com desvio.
    Plano {
        resumo: String,
        passos: Vec<PassoDoPlano>,
    },
    /// O que o coordenador vai fazer. `aceitar` é o rótulo da primária ("Recrutar 3").
    Proposta {
        texto: String,
        itens: Vec<Opcao>,
        aceitar: String,
        resumo: String,
    },
    /// Agente com erro ("precisa de atenção"): motivo e últimas linhas.
    Atencao {
        motivo: String,
        ultimas_linhas: String,
    },
}

/// Papel de um botão de resposta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PapelDoBotao {
    Primario,
    Secundario,
    Fantasma,
}

/// Um botão de resposta de uma decisão.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resposta {
    pub rotulo: String,
    /// Tecla mostrada no botão ("1", "Enter").
    pub tecla: Option<String>,
    pub papel: PapelDoBotao,
}

impl Resposta {
    fn new(rotulo: &str, tecla: Option<&str>, papel: PapelDoBotao) -> Self {
        Self {
            rotulo: rotulo.to_owned(),
            tecla: tecla.map(str::to_owned),
            papel,
        }
    }
}

/// Uma pendência na caixa de decisões.
#[derive(Clone, Debug, PartialEq)]
pub struct DecisaoVm {
    pub id: String,
    pub agente: String,
    pub tipo_agente: String,
    pub projeto: Option<String>,
    /// "2 min", "40s", "agora".
    pub idade: String,
    /// Estado só da tela: diz "(inferido)" e oferece abrir o terminal antes de responder.
    pub inferido: bool,
    pub pedido: Pedido,
}

impl DecisaoVm {
    /// "opencode · Hades-Core".
    pub fn tipo_e_projeto(&self) -> String {
        match &self.projeto {
            Some(p) => format!("{} · {p}", self.tipo_agente),
            None => self.tipo_agente.clone(),
        }
    }

    /// Rótulo do tipo de pendência para a cabeça recolhida ("Permissão · Bash").
    pub fn tipo_do_pedido(&self) -> String {
        match &self.pedido {
            Pedido::Permissao { ferramenta, .. } => {
                trf!("Permission · {ferramenta}", "Permissão · {ferramenta}")
            }
            Pedido::Pergunta { .. } => tr("Question", "Pergunta").to_owned(),
            Pedido::Plano { passos, .. } => {
                trf!("Plan · {} steps", "Plano · {} passos", passos.len())
            }
            Pedido::Proposta { resumo, .. } => trf!("Proposal · {resumo}", "Proposta · {resumo}"),
            Pedido::Atencao { .. } => tr("Needs attention", "Precisa de atenção").to_owned(),
        }
    }

    /// Resumo de uma linha em `mono` (comando, começo da pergunta, número de passos).
    pub fn resumo(&self) -> String {
        match &self.pedido {
            Pedido::Permissao { comando, .. } => comando.clone(),
            Pedido::Pergunta { texto, .. } => texto_plano(texto),
            Pedido::Plano { resumo, .. } => resumo.clone(),
            Pedido::Proposta { texto, .. } => texto.clone(),
            Pedido::Atencao { motivo, .. } => motivo.clone(),
        }
    }

    /// Opções numeradas, na ordem de exibição: a recomendada primeiro.
    pub fn opcoes_em_ordem(&self) -> Vec<&Opcao> {
        let lista = match &self.pedido {
            Pedido::Pergunta { opcoes, .. } => opcoes.as_slice(),
            Pedido::Proposta { itens, .. } => itens.as_slice(),
            _ => &[],
        };
        let mut v: Vec<&Opcao> = lista.iter().filter(|o| o.recomendada).collect();
        v.extend(lista.iter().filter(|o| !o.recomendada));
        v
    }

    /// Botões de resposta, a primária primeiro. Pergunta responde pelas opções e não tem botões.
    pub fn respostas(&self) -> Vec<Resposta> {
        use PapelDoBotao::*;
        match &self.pedido {
            Pedido::Permissao { .. } => vec![
                Resposta::new(tr("Allow once", "Permitir uma vez"), Some("1"), Primario),
                Resposta::new(tr("Always", "Sempre"), Some("2"), Secundario),
                Resposta::new(tr("Deny", "Negar"), Some("3"), Secundario),
            ],
            Pedido::Pergunta { .. } => Vec::new(),
            Pedido::Plano { .. } => vec![
                Resposta::new(tr("Approve plan", "Aprovar plano"), Some("1"), Primario),
                Resposta::new(tr("Ask for changes", "Pedir mudança"), None, Secundario),
                Resposta::new(tr("Decline", "Recusar"), None, Fantasma),
            ],
            Pedido::Proposta { aceitar, .. } => vec![
                Resposta::new(aceitar, Some("Enter"), Primario),
                Resposta::new(tr("Change", "Mudar"), None, Secundario),
                Resposta::new(tr("Cancel", "Cancelar"), None, Fantasma),
            ],
            Pedido::Atencao { .. } => vec![
                Resposta::new(tr("Recruit again", "Recrutar de novo"), None, Primario),
                Resposta::new(
                    tr("See the last lines", "Ver as últimas linhas"),
                    None,
                    Secundario,
                ),
                Resposta::new(tr("Dismiss", "Dispensar"), None, Fantasma),
            ],
        }
    }

    /// Nome acessível do cartão.
    pub fn nome_acessivel(&self) -> String {
        let mut s = trf!(
            "{} asks: {}. {}, {} ago",
            "{} pede: {}. {}, há {}",
            self.agente,
            self.tipo_do_pedido(),
            self.tipo_e_projeto(),
            self.idade
        );
        if self.inferido {
            s.push_str(tr(" (inferred)", " (inferido)"));
        }
        s
    }
}

/// O cartão na caixa: na fila, em foco (`J`/`K`) ou recolhido no pé do foco.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CartaoDaDecisao {
    #[default]
    NaFila,
    EmFoco,
}

/// Estado da coluna do coordenador.
#[derive(Clone, Debug, PartialEq)]
pub struct ColunaVm {
    pub coordenador: EstadoDoAgente,
    pub decisoes: Vec<DecisaoVm>,
    /// Índice da decisão aberta (a de cima por padrão).
    pub aberta: usize,
    /// Agentes ativos, para o vazio "Ninguém espera você".
    pub agentes_ativos: u32,
    /// Hora da última resposta ("14h05"), para o vazio.
    pub ultima_resposta: Option<String>,
    /// Coordenador com erro: o campo desativa com o motivo.
    pub erro_do_coordenador: Option<String>,
    /// Conversa curta com o coordenador enquanto ele trabalha.
    pub conversa: Vec<String>,
}

impl ColunaVm {
    pub fn vazia(&self) -> bool {
        self.decisoes.is_empty()
    }

    /// Texto do vazio: "9 agentes trabalhando. A última decisão foi respondida às 14h05."
    pub fn texto_do_vazio(&self) -> String {
        let agentes = match self.agentes_ativos {
            0 => tr("No live agent.", "Nenhum agente vivo.").to_owned(),
            1 => tr("1 agent working.", "1 agente trabalhando.").to_owned(),
            n => trf!("{n} agents working.", "{n} agentes trabalhando."),
        };
        match &self.ultima_resposta {
            Some(h) => trf!(
                "{agentes} The last decision was answered at {h}.",
                "{agentes} A última decisão foi respondida às {h}."
            ),
            None => agentes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pergunta() -> DecisaoVm {
        DecisaoVm {
            id: "d1".into(),
            agente: "diario-v2".into(),
            tipo_agente: "opencode".into(),
            projeto: Some("Hades-Core".into()),
            idade: "2 min".into(),
            inferido: false,
            pedido: Pedido::Pergunta {
                texto: vec![
                    Trecho::texto("Manter o campo "),
                    Trecho::id("ts"),
                    Trecho::texto("?"),
                ],
                opcoes: vec![
                    Opcao::new("Manter segundos"),
                    Opcao::new("Milissegundos").recomendada(),
                ],
                texto_livre: true,
            },
        }
    }

    #[test]
    fn recomendada_vem_primeiro() {
        let d = pergunta();
        let o = d.opcoes_em_ordem();
        assert_eq!(o[0].titulo, "Milissegundos");
        assert!(o[0].recomendada);
        assert_eq!(o[1].titulo, "Manter segundos");
    }

    #[test]
    fn permissao_tem_tres_respostas_com_uma_primaria() {
        let mut d = pergunta();
        d.pedido = Pedido::Permissao {
            ferramenta: "Bash".into(),
            comando: "cargo test".into(),
        };
        let r = d.respostas();
        assert_eq!(r.len(), 3);
        assert_eq!(
            r.iter()
                .filter(|r| r.papel == PapelDoBotao::Primario)
                .count(),
            1
        );
        assert_eq!(r[0].papel, PapelDoBotao::Primario);
        assert_eq!(d.tipo_do_pedido(), "Permissão · Bash");
        assert_eq!(d.resumo(), "cargo test");
    }

    #[test]
    fn atencao_entra_como_decisao_com_recrutar_de_novo() {
        let mut d = pergunta();
        d.pedido = Pedido::Atencao {
            motivo: "Saiu com código 1 antes de ficar pronto.".into(),
            ultimas_linhas: "error".into(),
        };
        assert_eq!(d.tipo_do_pedido(), "Precisa de atenção");
        assert_eq!(d.respostas()[0].rotulo, "Recrutar de novo");
    }

    #[test]
    fn texto_plano_junta_trechos_e_inferido_aparece_no_nome() {
        let mut d = pergunta();
        assert_eq!(d.resumo(), "Manter o campo ts?");
        d.inferido = true;
        assert!(d.nome_acessivel().ends_with("(inferido)"));
        assert_eq!(d.tipo_e_projeto(), "opencode · Hades-Core");
    }

    #[test]
    fn vazio_diz_quantos_trabalham_e_a_ultima_resposta() {
        let c = ColunaVm {
            coordenador: EstadoDoAgente::new(super::super::agente::Estado::Ocioso),
            decisoes: vec![],
            aberta: 0,
            agentes_ativos: 9,
            ultima_resposta: Some("14h05".into()),
            erro_do_coordenador: None,
            conversa: vec![],
        };
        assert!(c.vazia());
        assert_eq!(
            c.texto_do_vazio(),
            "9 agentes trabalhando. A última decisão foi respondida às 14h05."
        );
    }
}
