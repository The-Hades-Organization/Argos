//! O modelo do app: o retrato do que a fonte sabe, nos tipos do `argos-core`. As telas leem daqui e montam os
//! view-models de [`crate::modelo`] pelas funções puras de [`super::mapear`].

use std::collections::BTreeMap;
use std::path::PathBuf;

use argos_core::adaptador::{Disponibilidade, Registro};
use argos_core::caminhos::WorkRoot;
use argos_core::canvas::{Canvas, EntradaHistorico};
use argos_core::estado::{Estado, EstadoAgente, Pendencia};
use argos_core::protocolo::{PropostaAberta, ResumoSessao};
use argos_core::squad::EntradaBiblioteca;

/// Situação da ligação com o supervisor (`argos serve`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EstadoSupervisor {
    /// Procurando ou subindo o supervisor (abertura do app).
    Conectando,
    Conectado,
    /// Não responde: os agentes seguem vivos nele, o app mostra o último estado e tenta de novo.
    NaoResponde {
        desde_ms: i64,
        proxima_tentativa_ms: i64,
    },
    /// Morreu: os agentes dele encerraram; o app já subiu outro (ou está subindo).
    Morreu {
        em_ms: i64,
        motivo: String,
    },
    /// Não subiu: a área inteira explica e oferece Tentar de novo.
    NaoSubiu {
        motivo: String,
        log: String,
    },
}

impl EstadoSupervisor {
    /// Com o supervisor ligado, os terminais aceitam digitação. `Morreu` já é o supervisor novo, ligado; a faixa
    /// fica até o dono decidir o que fazer com os encerrados.
    pub fn ligado(&self) -> bool {
        matches!(
            self,
            EstadoSupervisor::Conectado | EstadoSupervisor::Morreu { .. }
        )
    }
}

/// Um agente vivo (ou encerrado e ainda no canvas).
#[derive(Clone, Debug, PartialEq)]
pub struct Agente {
    /// O que o supervisor diz da sessão, com o estado.
    pub resumo: ResumoSessao,
    /// Esforço pedido no recrutamento ("alto", "médio"), quando houver.
    pub esforco: Option<String>,
    pub branch: Option<String>,
    /// O adaptador sabe retomar a sessão (oferece "Recrutar de novo com a mesma sessão").
    pub retomavel: bool,
    /// O adaptador declara a oitava parte do contrato (Trocar modelo).
    pub troca_modelo: bool,
    /// Modelos que a troca oferece, quando declarados.
    pub modelos: Vec<String>,
}

impl Agente {
    pub fn id(&self) -> &str {
        &self.resumo.sessao
    }

    pub fn estado(&self) -> &EstadoAgente {
        &self.resumo.estado
    }
}

/// Quem fala na conversa do coordenador.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quem {
    Voce,
    Coordenador,
}

/// Uma fala na conversa do pedido ao time.
#[derive(Clone, Debug, PartialEq)]
pub struct Fala {
    pub quem: Quem,
    pub em_ms: i64,
    pub texto: String,
}

/// O coordenador: um agente como os outros, com a conversa do pedido ao time.
#[derive(Clone, Debug, PartialEq)]
pub struct Coordenador {
    /// Sessão no supervisor, quando já recrutado.
    pub sessao: Option<String>,
    pub estado: EstadoAgente,
    pub conversa: Vec<Fala>,
    /// O que ele está lendo agora ("Lendo os manifestos de 3 squads").
    pub lendo: Option<String>,
    /// Por que o campo do pedido está desativado, quando está.
    pub indisponivel: Option<String>,
    /// Proposta que responde ao pedido em andamento: aparece na conversa, não na caixa de decisões.
    pub proposta_na_conversa: Option<String>,
}

/// Situação do arquivo do canvas.
#[derive(Clone, Debug, PartialEq)]
pub enum SituacaoCanvas {
    Ok,
    /// Ilegível em disco: nada é regravado até o dono escolher; os vivos aparecem lado a lado.
    Ilegivel {
        erro: String,
        ultima_boa: Option<Box<Canvas>>,
    },
    /// Outra gravação passou na frente: as duas versões, para o dono escolher. Nunca mescla.
    Conflito {
        minha: Box<Canvas>,
        em_disco: Box<Canvas>,
    },
    /// Saved by a newer Argos: not opened and never overwritten.
    VersaoMaior {
        versao: u32,
    },
    /// Não deu para gravar (disco cheio, permissão).
    ErroGravacao {
        mensagem: String,
    },
}

/// Membro de uma convocação no canvas.
#[derive(Clone, Debug, PartialEq)]
pub struct MembroConvocado {
    pub papel: String,
    /// Sessão, quando já recrutado.
    pub sessao: Option<String>,
    /// Ainda não recrutado: de quem depende ("Aguarda o patch").
    pub aguarda: Option<String>,
    /// Entregou o que devia.
    pub entregue: bool,
}

/// Uma convocação de squad viva, com o que a faixa mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct ConvocacaoViva {
    pub id: String,
    pub squad: String,
    /// Título do quadro ("Concorrência no hades-core").
    pub titulo: String,
    pub inicio_ms: i64,
    pub custo_usd: f64,
    /// Budget of the manifest: shown, not enforced.
    pub estimado_usd: Option<f64>,
    /// Nota livre do squad ("repro 0 de 1000").
    pub nota: Option<String>,
    pub membros: Vec<MembroConvocado>,
}

/// Custos do dia.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Custos {
    pub dia_usd: f64,
    pub coordenador_usd: Option<f64>,
    pub limite_usd: Option<f64>,
}

/// Uma dispensa em curso (5 s para desfazer).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dispensa {
    pub sessao: String,
    pub token: String,
    pub ate_ms: i64,
}

/// O que espera o dono, na ordem de chegada.
#[derive(Clone, Debug, PartialEq)]
pub enum Espera {
    /// Pendência de um agente.
    Pendencia {
        sessao: String,
        pendencia: Pendencia,
    },
    /// Agente em erro: "precisa de atenção".
    Atencao {
        sessao: String,
        motivo: String,
        desde_ms: i64,
    },
    /// Proposta do coordenador.
    Proposta(PropostaAberta),
}

impl Espera {
    /// Id estável na caixa de decisões.
    pub fn id(&self) -> String {
        match self {
            Espera::Pendencia { pendencia, .. } => pendencia.id.clone(),
            Espera::Atencao { sessao, .. } => format!("atencao-{sessao}"),
            Espera::Proposta(p) => p.id.clone(),
        }
    }

    pub fn desde_ms(&self) -> i64 {
        match self {
            Espera::Pendencia { pendencia, .. } => pendencia.desde_ms,
            Espera::Atencao { desde_ms, .. } => *desde_ms,
            Espera::Proposta(p) => p.pendencia.desde_ms,
        }
    }

    /// Sessão do agente que espera; a proposta é do coordenador.
    pub fn sessao(&self) -> Option<&str> {
        match self {
            Espera::Pendencia { sessao, .. } | Espera::Atencao { sessao, .. } => Some(sessao),
            Espera::Proposta(_) => None,
        }
    }
}

/// O retrato inteiro.
#[derive(Clone, Debug)]
pub struct ModeloDoApp {
    /// Sobe a cada mudança: a interface compara para saber se redesenha.
    pub versao: u64,
    pub agora_ms: i64,
    /// Fuso local em minutos (-180 em Brasília), para `14h05`.
    pub fuso_min: i32,
    pub supervisor: EstadoSupervisor,
    pub agentes: Vec<Agente>,
    pub coordenador: Coordenador,
    pub propostas: Vec<PropostaAberta>,
    pub canvas: Canvas,
    pub situacao_canvas: SituacaoCanvas,
    pub convocacoes: Vec<ConvocacaoViva>,
    pub registro: Registro,
    pub disponibilidade: BTreeMap<String, Disponibilidade>,
    pub squads: Vec<EntradaBiblioteca>,
    pub historico: Vec<EntradaHistorico>,
    pub work_root: WorkRoot,
    pub custos: Custos,
    pub dispensas: Vec<Dispensa>,
    /// Quando o dono respondeu a última decisão.
    pub ultima_resposta_ms: Option<i64>,
    /// Já houve agentes nesta instalação (muda o vazio do canvas).
    pub ja_usado: bool,
    pub dispensados_hoje: u32,
    /// Pasta do estado do Argos (onde ficam o canvas e o histórico), para as mensagens.
    pub pasta_estado: PathBuf,
    /// Raiz do projeto de onde o app abriu (squads do projeto, diretório da convocação).
    pub raiz_projeto: Option<PathBuf>,
}

impl ModeloDoApp {
    /// Modelo vazio, sem supervisor ainda.
    pub fn vazio(agora_ms: i64) -> ModeloDoApp {
        ModeloDoApp {
            versao: 0,
            agora_ms,
            fuso_min: -180,
            supervisor: EstadoSupervisor::Conectando,
            agentes: Vec::new(),
            coordenador: Coordenador {
                sessao: None,
                estado: estado_agente(Estado::Ocioso, agora_ms),
                conversa: Vec::new(),
                lendo: None,
                indisponivel: None,
                proposta_na_conversa: None,
            },
            propostas: Vec::new(),
            canvas: Canvas::novo(),
            situacao_canvas: SituacaoCanvas::Ok,
            convocacoes: Vec::new(),
            registro: Registro::de_fabrica(),
            disponibilidade: BTreeMap::new(),
            squads: Vec::new(),
            historico: Vec::new(),
            work_root: WorkRoot::Presente(PathBuf::from("~/.claude/hades/work")),
            custos: Custos::default(),
            dispensas: Vec::new(),
            ultima_resposta_ms: None,
            ja_usado: false,
            dispensados_hoje: 0,
            pasta_estado: PathBuf::from("~/.local/state/argos"),
            raiz_projeto: None,
        }
    }

    pub fn agente(&self, sessao: &str) -> Option<&Agente> {
        self.agentes.iter().find(|a| a.id() == sessao)
    }

    pub fn agente_mut(&mut self, sessao: &str) -> Option<&mut Agente> {
        self.agentes.iter_mut().find(|a| a.id() == sessao)
    }

    /// Quem espera o dono, na ordem de chegada (a mais antiga primeiro): pendências, erros e propostas.
    pub fn esperas(&self) -> Vec<Espera> {
        let mut v: Vec<Espera> = Vec::new();
        for a in &self.agentes {
            if self.dispensas.iter().any(|d| d.sessao == a.id()) {
                continue;
            }
            match &a.estado().estado {
                Estado::EsperandoVoce { pendencia } => v.push(Espera::Pendencia {
                    sessao: a.id().to_owned(),
                    pendencia: pendencia.clone(),
                }),
                Estado::Erro { motivo } => v.push(Espera::Atencao {
                    sessao: a.id().to_owned(),
                    motivo: motivo.clone(),
                    desde_ms: a.estado().desde_ms,
                }),
                _ => {}
            }
        }
        v.extend(
            self.propostas
                .iter()
                .filter(|p| self.coordenador.proposta_na_conversa.as_deref() != Some(p.id.as_str()))
                .cloned()
                .map(Espera::Proposta),
        );
        v.sort_by_key(|e| e.desde_ms());
        v
    }

    /// Agentes que não encerraram (o coordenador conta à parte).
    pub fn vivos(&self) -> impl Iterator<Item = &Agente> {
        self.agentes
            .iter()
            .filter(|a| !a.estado().estado.terminal() && !a.resumo.coordenador)
    }

    /// A proposta que responde ao pedido em andamento, quando há.
    pub fn proposta_na_conversa(&self) -> Option<&PropostaAberta> {
        let id = self.coordenador.proposta_na_conversa.as_deref()?;
        self.propostas.iter().find(|p| p.id == id)
    }

    /// Dispensa em curso da sessão.
    pub fn dispensa(&self, sessao: &str) -> Option<&Dispensa> {
        self.dispensas.iter().find(|d| d.sessao == sessao)
    }
}

/// Retrato de estado mínimo (sem modelo, custo nem contexto).
pub fn estado_agente(estado: Estado, desde_ms: i64) -> EstadoAgente {
    EstadoAgente {
        estado,
        reason: None,
        fonte: argos_core::estado::Fonte::Evento,
        inferido: false,
        desde_ms,
        ultimo_sinal_ms: desde_ms,
        modelo: None,
        custo_usd: None,
        contexto: None,
        trocando: None,
        avisos: Vec::new(),
        ultima_resposta: None,
    }
}
