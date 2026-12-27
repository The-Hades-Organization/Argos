//! View-models da tela Adaptadores: lista, seção do contrato e passos do teste.

use argos_core::tr;
use argos_core::trf;

/// Estado de um adaptador na lista. Forma e palavra, nunca só cor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstadoDoAdaptador {
    Pronto,
    NaoCarrega,
    ProgramaNaoEncontrado,
    ArquivoApagado,
    /// Contrato de versão mais nova que a do app ("contrato 2 · campos ignorados").
    ContratoMaisNovo,
    NaoLido,
    Testando,
}

/// Tom do estado: neutro, aviso ou erro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TomDoEstado {
    Ok,
    Aviso,
    Erro,
    Neutro,
}

impl EstadoDoAdaptador {
    pub fn palavra(self) -> &'static str {
        match self {
            EstadoDoAdaptador::Pronto => tr("ready", "pronto"),
            EstadoDoAdaptador::NaoCarrega => tr("does not load", "não carrega"),
            EstadoDoAdaptador::ProgramaNaoEncontrado => {
                tr("program not found", "programa não encontrado")
            }
            EstadoDoAdaptador::ArquivoApagado => tr("file deleted", "arquivo apagado"),
            EstadoDoAdaptador::ContratoMaisNovo => tr(
                "newer contract · fields ignored",
                "contrato mais novo · campos ignorados",
            ),
            EstadoDoAdaptador::NaoLido => tr("not read", "não lido"),
            EstadoDoAdaptador::Testando => tr("testing", "testando"),
        }
    }

    pub fn tom(self) -> TomDoEstado {
        match self {
            EstadoDoAdaptador::Pronto => TomDoEstado::Ok,
            EstadoDoAdaptador::NaoCarrega => TomDoEstado::Erro,
            EstadoDoAdaptador::ProgramaNaoEncontrado
            | EstadoDoAdaptador::ArquivoApagado
            | EstadoDoAdaptador::ContratoMaisNovo => TomDoEstado::Aviso,
            EstadoDoAdaptador::NaoLido | EstadoDoAdaptador::Testando => TomDoEstado::Neutro,
        }
    }
}

/// Um tipo de agente na lista.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemDeAdaptador {
    pub nome: String,
    pub id: String,
    /// Agentes vivos que usam este adaptador.
    pub vivos: u32,
    pub estado: EstadoDoAdaptador,
    /// Palavra do estado quando a padrão não basta ("contrato 2 · campos ignorados").
    pub estado_texto: Option<String>,
    /// Terceira linha: "seu · substitui o de fábrica", "o coordenador usa".
    pub nota: Option<String>,
    /// Trecho do nome que casa com o filtro (início, fim em bytes), sublinhado.
    pub trecho: Option<(usize, usize)>,
}

impl ItemDeAdaptador {
    pub fn new(nome: &str, id: &str, estado: EstadoDoAdaptador) -> Self {
        Self {
            nome: nome.to_owned(),
            id: id.to_owned(),
            vivos: 0,
            estado,
            estado_texto: None,
            nota: None,
            trecho: None,
        }
    }

    /// "1 vivo", "3 vivos"; nada quando zero.
    pub fn texto_vivos(&self) -> Option<String> {
        match self.vivos {
            0 => None,
            1 => Some(tr("1 alive", "1 vivo").to_owned()),
            n => Some(trf!("{n} alive", "{n} vivos")),
        }
    }

    pub fn texto_estado(&self) -> String {
        self.estado_texto
            .clone()
            .unwrap_or_else(|| self.estado.palavra().to_owned())
    }
}

/// Filtra pelo nome e pelo id, sem maiúsculas; marca o trecho do nome que casou.
pub fn filtrar_adaptadores(itens: &[ItemDeAdaptador], consulta: &str) -> Vec<ItemDeAdaptador> {
    let q = consulta.trim().to_lowercase();
    itens
        .iter()
        .filter_map(|i| {
            if q.is_empty() {
                return Some(i.clone());
            }
            let nome = i.nome.to_lowercase();
            let mut item = i.clone();
            if let Some(p) = nome.find(&q) {
                item.trecho = Some((p, p + q.len()));
                Some(item)
            } else if i.id.to_lowercase().contains(&q) {
                item.trecho = None;
                Some(item)
            } else {
                None
            }
        })
        .collect()
}

/// Um grupo da lista ("De fábrica", "Seus").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrupoDeAdaptadores {
    pub titulo: String,
    pub itens: Vec<ItemDeAdaptador>,
}

/// Quando uma mudança no arquivo vale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuandoVale {
    NaHoraParaOsVivos,
    ParaOsProximosRecrutas,
}

impl QuandoVale {
    pub fn texto(self) -> &'static str {
        match self {
            QuandoVale::NaHoraParaOsVivos => tr(
                "applies at once to live agents",
                "vale na hora para os vivos",
            ),
            QuandoVale::ParaOsProximosRecrutas => tr(
                "applies to the next recruits",
                "vale para os próximos recrutas",
            ),
        }
    }
}

/// As oito partes do contrato: as sete da proposta e a troca de modelo (opcional, decisão do dono em 21/12).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParteDoContrato {
    Identidade,
    Iniciar,
    MandarPrompt,
    Comandos,
    LerEstado,
    Responder,
    CustoEContexto,
    TrocarModelo,
}

impl ParteDoContrato {
    pub const TODAS: [ParteDoContrato; 8] = [
        ParteDoContrato::Identidade,
        ParteDoContrato::Iniciar,
        ParteDoContrato::MandarPrompt,
        ParteDoContrato::Comandos,
        ParteDoContrato::LerEstado,
        ParteDoContrato::Responder,
        ParteDoContrato::CustoEContexto,
        ParteDoContrato::TrocarModelo,
    ];

    pub fn titulo(self) -> &'static str {
        match self {
            ParteDoContrato::Identidade => tr("Identity", "Identidade"),
            ParteDoContrato::Iniciar => tr("Start", "Iniciar"),
            ParteDoContrato::MandarPrompt => tr("Send prompt", "Mandar prompt"),
            ParteDoContrato::Comandos => tr("Commands", "Comandos"),
            ParteDoContrato::LerEstado => tr("Read state", "Ler estado"),
            ParteDoContrato::Responder => tr("Answer", "Responder"),
            ParteDoContrato::CustoEContexto => tr("Cost and context", "Custo e contexto"),
            ParteDoContrato::TrocarModelo => tr("Switch model", "Trocar modelo"),
        }
    }

    /// Identidade, Iniciar e Mandar prompt são obrigatórias.
    pub fn opcional(self) -> bool {
        !matches!(
            self,
            ParteDoContrato::Identidade | ParteDoContrato::Iniciar | ParteDoContrato::MandarPrompt
        )
    }

    pub fn quando_vale(self) -> QuandoVale {
        match self {
            ParteDoContrato::Identidade
            | ParteDoContrato::Iniciar
            | ParteDoContrato::MandarPrompt => QuandoVale::ParaOsProximosRecrutas,
            _ => QuandoVale::NaHoraParaOsVivos,
        }
    }

    /// O que falta quando a parte não é declarada.
    pub fn consequencia_se_ausente(self) -> &'static str {
        match self {
            ParteDoContrato::Comandos => tr(
                "The prompt does not list commands for this type.",
                "O prompt não lista comandos deste tipo.",
            ),
            ParteDoContrato::LerEstado => tr(
                "The state comes from the screen only and shows as inferred.",
                "O estado vem só da tela e aparece como inferido.",
            ),
            ParteDoContrato::Responder => tr(
                "The decisions of this type ask you to open the terminal.",
                "As decisões deste tipo pedem abrir o terminal.",
            ),
            ParteDoContrato::CustoEContexto => tr(
                "The node and the focus do not show cost or context for this type.",
                "O nó e o foco não mostram custo nem contexto deste tipo.",
            ),
            ParteDoContrato::TrocarModelo => tr(
                "The focus shows Switch model disabled, with this reason.",
                "O foco mostra Trocar modelo desabilitado, com este motivo.",
            ),
            _ => tr(
                "Required part: the adapter does not load without it.",
                "Parte obrigatória: o adaptador não carrega sem ela.",
            ),
        }
    }
}

/// Uma linha da seção: rótulo e valor, com a fonte do sinal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDoContrato {
    pub rotulo: String,
    pub valor: String,
    /// Comando, tecla, caminho ou padrão: em `mono`.
    pub mono: bool,
    /// "padrão de tela · inferido", "eventos".
    pub fonte: Option<String>,
    /// Valor com problema, em `danger`.
    pub invalido: bool,
}

impl LinhaDoContrato {
    pub fn new(rotulo: &str, valor: &str, mono: bool) -> Self {
        Self {
            rotulo: rotulo.to_owned(),
            valor: valor.to_owned(),
            mono,
            fonte: None,
            invalido: false,
        }
    }
}

/// Uma parte do contrato em leitura.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecaoDoContratoVm {
    pub parte: ParteDoContrato,
    pub linhas: Vec<LinhaDoContrato>,
    /// Depois da recarga: "aplicado aos 3 vivos · 14h05" (só nas partes que valem na hora).
    pub aplicado: Option<String>,
    /// Mudou na última recarga: ponto `info` no título.
    pub mudou: bool,
    /// "linha 14 · responder.permissao: falta a tecla de 'sempre'".
    pub erro: Option<String>,
    /// Parte não declarada.
    pub ausente: bool,
}

impl SecaoDoContratoVm {
    pub fn new(parte: ParteDoContrato, linhas: Vec<LinhaDoContrato>) -> Self {
        Self {
            parte,
            linhas,
            aplicado: None,
            mudou: false,
            erro: None,
            ausente: false,
        }
    }
}

/// Estado de um passo do teste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EstadoDoPasso {
    Feito {
        tempo: Option<String>,
    },
    /// "14 s de 120".
    Rodando {
        tempo: String,
    },
    Falhou {
        tempo: Option<String>,
        motivo: String,
        ultimas_linhas: Vec<String>,
    },
    AEspera,
    NaoTestado,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PassoDoTeste {
    pub texto: String,
    pub estado: EstadoDoPasso,
}

/// Resultado no topo, depois do fim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResultadoDoTeste {
    /// "Passou · 14h05", "38 s · US$ 0,02".
    Passou {
        titulo: String,
        medida: String,
    },
    Falhou {
        titulo: String,
        medida: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PassosDoTesteVm {
    pub resultado: Option<ResultadoDoTeste>,
    pub passos: Vec<PassoDoTeste>,
}

impl PassosDoTesteVm {
    /// Falhou num passo: os seguintes viram "não testado", nunca "ok".
    pub fn marcar_falha(&mut self, indice: usize, motivo: &str, ultimas: Vec<String>) {
        for (i, p) in self.passos.iter_mut().enumerate() {
            if i == indice {
                p.estado = EstadoDoPasso::Falhou {
                    tempo: None,
                    motivo: motivo.to_owned(),
                    ultimas_linhas: ultimas.clone(),
                };
            } else if i > indice {
                p.estado = EstadoDoPasso::NaoTestado;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partes_obrigatorias_e_quando_valem() {
        assert_eq!(ParteDoContrato::TODAS.len(), 8);
        assert!(!ParteDoContrato::Iniciar.opcional());
        assert!(ParteDoContrato::TrocarModelo.opcional());
        assert_eq!(
            ParteDoContrato::Responder.quando_vale(),
            QuandoVale::NaHoraParaOsVivos
        );
        assert_eq!(
            ParteDoContrato::Identidade.quando_vale(),
            QuandoVale::ParaOsProximosRecrutas
        );
    }

    #[test]
    fn filtro_casa_nome_e_id_e_marca_o_trecho() {
        let itens = vec![
            ItemDeAdaptador::new("Codex", "codex", EstadoDoAdaptador::Pronto),
            ItemDeAdaptador::new("Claude Code", "claude-code", EstadoDoAdaptador::Pronto),
            ItemDeAdaptador::new("Gemini CLI", "gemini-cli", EstadoDoAdaptador::Pronto),
        ];
        let f = filtrar_adaptadores(&itens, "co");
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].trecho, Some((0, 2)));
        assert_eq!(f[1].trecho, Some((7, 9)));
        assert_eq!(filtrar_adaptadores(&itens, "cli").len(), 1);
    }

    #[test]
    fn falha_marca_os_seguintes_como_nao_testados() {
        let mut t = PassosDoTesteVm {
            resultado: None,
            passos: ["a", "b", "c"]
                .iter()
                .map(|s| PassoDoTeste {
                    texto: (*s).to_owned(),
                    estado: EstadoDoPasso::AEspera,
                })
                .collect(),
        };
        t.marcar_falha(1, "sem sinal", vec![]);
        assert_eq!(t.passos[0].estado, EstadoDoPasso::AEspera);
        assert!(matches!(t.passos[1].estado, EstadoDoPasso::Falhou { .. }));
        assert_eq!(t.passos[2].estado, EstadoDoPasso::NaoTestado);
    }

    #[test]
    fn vivos_no_plural() {
        let mut i = ItemDeAdaptador::new("Codex", "codex", EstadoDoAdaptador::Pronto);
        assert_eq!(i.texto_vivos(), None);
        i.vivos = 1;
        assert_eq!(i.texto_vivos().as_deref(), Some("1 vivo"));
        i.vivos = 3;
        assert_eq!(i.texto_vivos().as_deref(), Some("3 vivos"));
    }
}
