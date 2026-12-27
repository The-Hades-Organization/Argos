//! Protocolo entre o app (e a CLI) e o supervisor (`argos serve`): socket Unix local em `<estado>/argos.sock`, uma
//! mensagem JSON por linha, com versão (`v`). Só os tipos, o codec e duas regras puras que o supervisor usa (a janela
//! de 5 s para desfazer a dispensa e as propostas do coordenador que só executam depois de aceitas).
//!
//! Compatibilidade: campo novo entra opcional; mensagem de `tipo` desconhecido vira `Desconhecido` (quem recebe
//! ignora ou responde erro), e `v` maior é aceito.
//!
//! Assinatura: `Assinar { sessao: "*" }` assina todas as sessões, inclusive as que nascerem depois. Os eventos gerais
//! (sessão nova ou encerrada, propostas, enquadrar, recarga de adaptador, dispensa) vão a quem assina `*` e a todo
//! cliente `app`, e também os do teste de adaptador (`TesteIniciado`, `PassoDoTeste`, `FimDoTeste`) e das convocações
//! (`ConvocacaoMudou`, `ConvocacaoTerminou`).

use crate::trf;
use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, BufRead, Write};

use base64::Engine;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::estado::{Escolha, EstadoAgente, Pendencia, TipoPendencia};
use crate::proposta::{AlvoEnquadrar, PedidoRecrutar, Proposta};

pub use crate::caminhos::Caminhos;

/// Versão do protocolo.
pub const VERSAO_PROTOCOLO: u32 = 1;
/// Janela para desfazer uma dispensa.
pub const JANELA_DESFAZER_MS: i64 = 5_000;
/// Maior linha aceita (16 MiB).
pub const LINHA_MAXIMA: usize = 16 << 20;

/// Bytes crus, em base64 no JSON.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bytes(pub Vec<u8>);

impl Serialize for Bytes {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&base64::engine::general_purpose::STANDARD.encode(&self.0))
    }
}

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        base64::engine::general_purpose::STANDARD
            .decode(s)
            .map(Bytes)
            .map_err(serde::de::Error::custom)
    }
}

/// Quem fala com o supervisor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoCliente {
    App,
    Cli,
}

/// Pedido do cliente.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pedido {
    pub v: u32,
    /// Id escolhido pelo cliente; a resposta traz o mesmo.
    pub id: u64,
    #[serde(flatten)]
    pub corpo: CorpoPedido,
}

impl Pedido {
    pub fn novo(id: u64, corpo: CorpoPedido) -> Pedido {
        Pedido {
            v: VERSAO_PROTOCOLO,
            id,
            corpo,
        }
    }
}

/// O que o cliente pede.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum CorpoPedido {
    /// Primeira mensagem da conexão.
    Ola {
        cliente: TipoCliente,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nome: Option<String>,
    },
    ListarSessoes,
    /// Passa a receber a saída (bytes) e/ou os eventos de estado da sessão.
    Assinar {
        sessao: String,
        #[serde(default)]
        saida: bool,
        #[serde(default = "sim")]
        estado: bool,
    },
    Desassinar {
        sessao: String,
    },
    /// Visible section of the screen, in this client's size: `rolagem` lines above the end. `historico` asks for up
    /// to that many scrollback lines above the section, in the same snapshot (a supervisor before 0.3.0 ignores it).
    Trecho {
        sessao: String,
        #[serde(default)]
        rolagem: u32,
        #[serde(default, skip_serializing_if = "is_zero")]
        historico: u32,
    },
    /// Tamanho deste cliente para a sessão (cada cliente tem o seu).
    Redimensionar {
        sessao: String,
        colunas: u16,
        linhas: u16,
    },
    Recrutar {
        pedido: PedidoRecrutar,
    },
    MandarPrompt {
        sessao: String,
        texto: String,
    },
    /// Teclas digitadas no terminal.
    Escrever {
        sessao: String,
        bytes: Bytes,
    },
    Responder {
        sessao: String,
        pendencia: String,
        escolha: Escolha,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        quem: Option<String>,
    },
    /// Começa a dispensa; a resposta traz o token para desfazer em [`JANELA_DESFAZER_MS`].
    Dispensar {
        sessao: String,
    },
    Desfazer {
        token: String,
    },
    TrocarModelo {
        sessao: String,
        modelo: String,
    },
    /// O coordenador propõe; vira pendência do tipo proposta.
    Propor {
        proposta: Proposta,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        autor: Option<String>,
    },
    /// O dono decide uma proposta (Aceitar, Mudar, Cancelar).
    DecidirProposta {
        proposta: String,
        escolha: Escolha,
    },
    /// Propostas abertas (para o app ao reconectar e para a CLI).
    ListarPropostas,
    /// Executa já o que a proposta descreve. Vindo do coordenador, o supervisor registra como proposta.
    Executar {
        proposta: Proposta,
    },
    /// Recruta o coordenador (um só vivo por vez: se já há um, devolve o dele).
    Coordenador {
        pedido: PedidoRecrutar,
    },
    /// Testa um adaptador: um agente de prova sobe à parte (fora do canvas) e cada passo do contrato é conferido. A
    /// resposta é [`CorpoServidor::TesteIniciado`]; os passos chegam como [`CorpoServidor::PassoDoTeste`] e o fim,
    /// com o custo, como [`CorpoServidor::FimDoTeste`].
    TestarAdaptador {
        adaptador: String,
        /// Diretório do agente de prova (padrão: uma pasta temporária do supervisor).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dir: Option<String>,
    },
    /// Para um teste em curso (o agente de prova encerra).
    PararTeste {
        teste: String,
    },
    /// Convocações em curso (membros recrutados, esperando entrega, entregues).
    ListarConvocacoes,
    /// Está vivo? Responde `ok`.
    Ping,
    Tchau,
    #[serde(other)]
    Desconhecido,
}

fn sim() -> bool {
    true
}

/// Mensagem do supervisor: resposta (com o `id` do pedido) ou evento (sem `id`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MensagemServidor {
    pub v: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    #[serde(flatten)]
    pub corpo: CorpoServidor,
}

impl MensagemServidor {
    /// Resposta ao pedido `id`.
    pub fn resposta(id: u64, corpo: CorpoServidor) -> MensagemServidor {
        MensagemServidor {
            v: VERSAO_PROTOCOLO,
            id: Some(id),
            corpo,
        }
    }

    /// Evento empurrado.
    pub fn evento(corpo: CorpoServidor) -> MensagemServidor {
        MensagemServidor {
            v: VERSAO_PROTOCOLO,
            id: None,
            corpo,
        }
    }
}

/// Código de erro do supervisor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodigoErro {
    PedidoInvalido,
    VersaoIncompativel,
    SessaoDesconhecida,
    PendenciaDesconhecida,
    PropostaDesconhecida,
    AdaptadorIndisponivel,
    NaoDeclarado,
    JanelaVencida,
    Interno,
    #[serde(other)]
    Outro,
}

/// Resumo de uma sessão.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResumoSessao {
    pub sessao: String,
    pub nome: String,
    pub adaptador: String,
    pub dir: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projeto: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub convocacao: Option<String>,
    /// Sessão do agente (para retomar).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sessao_agente: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    pub inicio_ms: i64,
    pub estado: EstadoAgente,
    /// Em dispensa: encerra neste instante, se não desfizerem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispensando_ate_ms: Option<i64>,
    /// É o coordenador (a coluna da esquerda; custo separado).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub coordenador: bool,
    /// Agente de prova de um teste de adaptador: fica fora do canvas.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub teste: bool,
}

/// Situação de um passo do teste de adaptador.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SituacaoPasso {
    Rodando,
    Feito,
    Falhou,
    /// O adaptador não declara a parte, ou um passo anterior falhou.
    NaoTestado,
}

/// Passos do teste, na ordem: iniciou o processo, sinal de pronto, mandou o prompt de prova, leu o estado, leu custo
/// e contexto.
pub const PASSOS_DO_TESTE: usize = 5;

/// Um passo do teste de adaptador.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PassoTeste {
    /// 0 a [`PASSOS_DO_TESTE`] - 1.
    pub indice: u8,
    pub situacao: SituacaoPasso,
    /// Quanto o passo levou (feito ou falhou).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tempo_ms: Option<u64>,
    /// O que foi lido, ou o motivo da falha.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detalhe: Option<String>,
    /// Últimas linhas do terminal de prova, na falha.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ultimas: Vec<String>,
}

/// Um membro de uma convocação em curso.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MembroDaConvocacao {
    pub papel: String,
    pub adaptador: String,
    /// Sessão, quando já recrutado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sessao: Option<String>,
    /// Papéis cuja entrega ele espera (os que ainda não entregaram).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aguarda: Vec<String>,
    /// O arquivo de entrega existe e não está vazio.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub entregue: bool,
    /// Caminho da entrega.
    pub entrega: String,
    /// Não vai nascer sozinho: um papel de que depende encerrou sem entregar, ou o recrutamento falhou.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bloqueio: Option<String>,
}

/// Uma convocação de squad em curso, com quem já nasceu e quem espera entrega (`depende_de`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResumoConvocacao {
    pub convocacao: String,
    pub squad: String,
    /// Nome do squad ("Concorrência no hades-core").
    pub nome: String,
    pub revisao: u64,
    pub tarefa: String,
    pub dir: String,
    pub inicio_ms: i64,
    /// Orçamento declarado no manifesto, em US$.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orcamento_usd: Option<f64>,
    pub membros: Vec<MembroDaConvocacao>,
}

/// Cor de uma célula.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cor", content = "valor", rename_all = "snake_case")]
pub enum Cor {
    #[default]
    Padrao,
    Indice(u8),
    Rgb(u8, u8, u8),
}

/// Estilo de um pedaço de linha.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Estilo {
    #[serde(default, skip_serializing_if = "is_padrao")]
    pub frente: Cor,
    #[serde(default, skip_serializing_if = "is_padrao")]
    pub fundo: Cor,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub negrito: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italico: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sublinhado: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inverso: bool,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_padrao(c: &Cor) -> bool {
    *c == Cor::Padrao
}

/// Pedaço de linha com um estilo só.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pedaco {
    pub texto: String,
    #[serde(default)]
    pub estilo: Estilo,
}

/// Visible section of the screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrechoTela {
    pub sessao: String,
    pub colunas: u16,
    pub linhas: Vec<Vec<Pedaco>>,
    /// Cursor (linha, coluna) dentro do trecho, quando visível.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<(u16, u16)>,
    /// How many scrollback lines there are above the end.
    pub rolagem_max: u32,
    /// Scrollback lines right above the section, oldest first, when asked for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub historico: Vec<Vec<Pedaco>>,
}

/// Uma proposta aberta.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PropostaAberta {
    pub id: String,
    pub proposta: Proposta,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autor: Option<String>,
    pub pendencia: Pendencia,
}

/// Corpo das mensagens do supervisor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum CorpoServidor {
    // respostas
    Ola {
        versao: u32,
        pid: u32,
        /// The client runs inside an agent: what it asks becomes a proposal. Absent in supervisors before 0.3.1.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        inside: Option<bool>,
    },
    Sessoes {
        sessoes: Vec<ResumoSessao>,
    },
    Ok,
    Recrutado {
        sessao: String,
    },
    Trecho {
        trecho: TrechoTela,
    },
    Dispensando {
        sessao: String,
        token: String,
        ate_ms: i64,
    },
    Desfeito {
        sessao: String,
    },
    PropostaRegistrada {
        proposta: String,
    },
    Propostas {
        propostas: Vec<PropostaAberta>,
    },
    /// Resultado de `Executar` (e da proposta aceita): as sessões que nasceram e uma linha para o dono.
    Executado {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sessoes: Vec<String>,
        mensagem: String,
    },
    Erro {
        codigo: CodigoErro,
        mensagem: String,
    },
    // eventos
    Saida {
        sessao: String,
        bytes: Bytes,
    },
    Estado {
        sessao: String,
        estado: EstadoAgente,
    },
    SessaoNova {
        sessao: ResumoSessao,
    },
    SessaoEncerrada {
        sessao: String,
        motivo: String,
    },
    PropostaNova {
        proposta: PropostaAberta,
    },
    PropostaDecidida {
        proposta: String,
        escolha: Escolha,
    },
    /// O app enquadra o alvo (proposta de enquadrar aceita ou `argos frame`).
    Enquadrar {
        alvo: AlvoEnquadrar,
    },
    /// O supervisor descartou mensagens para este cliente (fila cheia): relistar e pedir os trechos de novo.
    Ressincronizar {
        motivo: String,
    },
    /// Um arquivo de adaptador mudou: o que foi aplicado (na hora e para os próximos) ou o erro de carga.
    AdaptadorRecarregado {
        /// Id do adaptador (o campo não pode se chamar `id`: é o do envelope).
        adaptador: String,
        mensagem: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        erro: Option<String>,
    },
    /// Resposta a `TestarAdaptador`.
    TesteIniciado {
        teste: String,
        sessao: String,
    },
    /// Um passo do teste mudou.
    PassoDoTeste {
        teste: String,
        passo: PassoTeste,
    },
    /// O teste terminou (passou, falhou ou foi parado); o agente de prova encerra.
    FimDoTeste {
        teste: String,
        adaptador: String,
        ok: bool,
        duracao_ms: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        custo_usd: Option<f64>,
        mensagem: String,
    },
    /// Resposta a `ListarConvocacoes`.
    Convocacoes {
        convocacoes: Vec<ResumoConvocacao>,
    },
    /// Uma convocação mudou (membro nasceu, entregou ou ficou bloqueado).
    ConvocacaoMudou {
        convocacao: ResumoConvocacao,
    },
    /// A convocação saiu da lista: todos nasceram e encerraram.
    ConvocacaoTerminou {
        convocacao: String,
    },
    #[serde(other)]
    Desconhecido,
}

/// Erro do codec.
#[derive(Debug)]
pub enum ErroProtocolo {
    Io(io::Error),
    LinhaGrande,
    Json(serde_json::Error),
}

impl fmt::Display for ErroProtocolo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroProtocolo::Io(e) => write!(f, "socket: {e}"),
            ErroProtocolo::LinhaGrande => write!(
                f,
                "{}",
                trf!(
                    "message larger than {LINHA_MAXIMA} bytes",
                    "mensagem maior que {LINHA_MAXIMA} bytes"
                )
            ),
            ErroProtocolo::Json(e) => write!(
                f,
                "{}",
                trf!("invalid message: {e}", "mensagem inválida: {e}")
            ),
        }
    }
}

impl std::error::Error for ErroProtocolo {}

/// Uma linha JSON, com `\n`.
pub fn codificar<T: Serialize>(m: &T) -> String {
    let mut s = serde_json::to_string(m).expect("the protocol types serialize");
    s.push('\n');
    s
}

/// Escreve uma mensagem e dá flush.
pub fn escrever<W: Write, T: Serialize>(w: &mut W, m: &T) -> io::Result<()> {
    w.write_all(codificar(m).as_bytes())?;
    w.flush()
}

/// Decodifica uma linha.
pub fn decodificar<T: serde::de::DeserializeOwned>(linha: &str) -> Result<T, ErroProtocolo> {
    serde_json::from_str(linha.trim_end_matches(['\n', '\r'])).map_err(ErroProtocolo::Json)
}

/// Lê a próxima mensagem; `Ok(None)` no fim da conexão. Linha acima de [`LINHA_MAXIMA`] é erro.
pub fn ler<R: BufRead, T: serde::de::DeserializeOwned>(
    r: &mut R,
) -> Result<Option<T>, ErroProtocolo> {
    let mut buf = Vec::new();
    loop {
        let disp = r.fill_buf().map_err(ErroProtocolo::Io)?;
        if disp.is_empty() {
            if buf.is_empty() {
                return Ok(None);
            }
            break;
        }
        match disp.iter().position(|b| *b == b'\n') {
            Some(i) => {
                buf.extend_from_slice(&disp[..i]);
                r.consume(i + 1);
                break;
            }
            None => {
                let n = disp.len();
                buf.extend_from_slice(disp);
                r.consume(n);
            }
        }
        if buf.len() > LINHA_MAXIMA {
            return Err(ErroProtocolo::LinhaGrande);
        }
    }
    if buf.len() > LINHA_MAXIMA {
        return Err(ErroProtocolo::LinhaGrande);
    }
    serde_json::from_slice(&buf)
        .map(Some)
        .map_err(ErroProtocolo::Json)
}

/// Dispensas em curso: cada uma tem 5 s para desfazer.
#[derive(Clone, Debug, Default)]
pub struct Dispensas {
    pendentes: BTreeMap<String, (String, i64)>,
    seq: u64,
}

impl Dispensas {
    /// Começa a dispensa da sessão; devolve o token e o prazo. Pedir de novo a mesma sessão devolve o mesmo token.
    pub fn dispensar(&mut self, sessao: &str, agora_ms: i64) -> (String, i64) {
        if let Some((t, (_, ate))) = self.pendentes.iter().find(|(_, (s, _))| s == sessao) {
            return (t.clone(), *ate);
        }
        self.seq += 1;
        let token = format!("d{}-{}", self.seq, agora_ms);
        let ate = agora_ms + JANELA_DESFAZER_MS;
        self.pendentes
            .insert(token.clone(), (sessao.to_owned(), ate));
        (token, ate)
    }

    /// Desfaz, se ainda dá; devolve a sessão.
    pub fn desfazer(&mut self, token: &str, agora_ms: i64) -> Result<String, CodigoErro> {
        match self.pendentes.get(token) {
            Some((s, ate)) if agora_ms < *ate => {
                let s = s.clone();
                self.pendentes.remove(token);
                Ok(s)
            }
            Some(_) => Err(CodigoErro::JanelaVencida),
            None => Err(CodigoErro::PendenciaDesconhecida),
        }
    }

    /// Sessões cuja janela venceu: agora encerram de verdade.
    pub fn vencidas(&mut self, agora_ms: i64) -> Vec<String> {
        let (ir, ficar): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pendentes)
            .into_iter()
            .partition(|(_, (_, ate))| agora_ms >= *ate);
        self.pendentes = ficar.into_iter().collect();
        ir.into_iter().map(|(_, (s, _))| s).collect()
    }

    /// Prazo da dispensa da sessão, se está em curso.
    pub fn prazo(&self, sessao: &str) -> Option<i64> {
        self.pendentes
            .values()
            .find(|(s, _)| s == sessao)
            .map(|(_, a)| *a)
    }
}

/// O que fazer depois que o dono decide uma proposta.
#[derive(Clone, Debug, PartialEq)]
pub enum DecisaoProposta {
    /// Aceita: executar agora.
    Executar(Proposta),
    /// Mudar: o texto vai ao coordenador (autor), e a proposta sai da caixa.
    Mudar {
        autor: Option<String>,
        texto: String,
    },
    /// Cancelada: nada se executa.
    Cancelada,
}

/// Propostas do coordenador esperando o dono. Nada executa antes de "Aceitar".
#[derive(Clone, Debug, Default)]
pub struct Propostas {
    abertas: BTreeMap<String, PropostaAberta>,
    seq: u64,
}

impl Propostas {
    /// Registra a proposta e devolve a pendência (tipo proposta, Aceitar recomendado).
    pub fn propor(
        &mut self,
        proposta: Proposta,
        autor: Option<String>,
        agora_ms: i64,
    ) -> PropostaAberta {
        self.seq += 1;
        let id = format!("prop-{}", self.seq);
        let mut pendencia = Pendencia::padrao(
            id.clone(),
            TipoPendencia::Proposta,
            proposta.resumo(),
            agora_ms,
            false,
        );
        pendencia.proposta = Some(proposta.clone());
        let a = PropostaAberta {
            id: id.clone(),
            proposta,
            autor,
            pendencia,
        };
        self.abertas.insert(id, a.clone());
        a
    }

    /// Abertas, da mais antiga à mais nova.
    pub fn abertas(&self) -> Vec<&PropostaAberta> {
        let mut v: Vec<_> = self.abertas.values().collect();
        v.sort_by_key(|p| p.pendencia.desde_ms);
        v
    }

    /// Decide a proposta e a tira da caixa.
    pub fn decidir(&mut self, id: &str, escolha: &Escolha) -> Result<DecisaoProposta, CodigoErro> {
        if escolha.tipo() != TipoPendencia::Proposta {
            return Err(CodigoErro::PedidoInvalido);
        }
        if let Escolha::Mudar(t) = escolha
            && t.trim().is_empty()
        {
            return Err(CodigoErro::PedidoInvalido);
        }
        let p = self
            .abertas
            .remove(id)
            .ok_or(CodigoErro::PropostaDesconhecida)?;
        Ok(match escolha {
            Escolha::Aceitar => DecisaoProposta::Executar(p.proposta),
            Escolha::Mudar(t) => DecisaoProposta::Mudar {
                autor: p.autor,
                texto: t.clone(),
            },
            _ => DecisaoProposta::Cancelada,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::estado::{Estado, Fonte};

    fn ida_e_volta_pedido(c: CorpoPedido) {
        let p = Pedido::novo(7, c);
        let l = codificar(&p);
        assert!(l.ends_with('\n') && !l[..l.len() - 1].contains('\n'));
        assert_eq!(decodificar::<Pedido>(&l).unwrap(), p);
    }

    fn estado() -> EstadoAgente {
        EstadoAgente {
            estado: Estado::Trabalhando,
            reason: None,
            fonte: Fonte::Evento,
            inferido: false,
            desde_ms: 1,
            ultimo_sinal_ms: 2,
            modelo: Some("opus".into()),
            custo_usd: Some(0.25),
            contexto: None,
            trocando: None,
            avisos: vec![],
        }
    }

    #[test]
    fn todos_os_pedidos_vao_e_voltam() {
        for c in [
            CorpoPedido::Ola {
                cliente: TipoCliente::App,
                nome: None,
            },
            CorpoPedido::ListarSessoes,
            CorpoPedido::Assinar {
                sessao: "s".into(),
                saida: true,
                estado: true,
            },
            CorpoPedido::Desassinar { sessao: "s".into() },
            CorpoPedido::Trecho {
                sessao: "s".into(),
                rolagem: 10,
                historico: 0,
            },
            CorpoPedido::Trecho {
                sessao: "s".into(),
                rolagem: 0,
                historico: 5000,
            },
            CorpoPedido::Redimensionar {
                sessao: "s".into(),
                colunas: 120,
                linhas: 40,
            },
            CorpoPedido::Recrutar {
                pedido: PedidoRecrutar {
                    adaptador: "codex".into(),
                    dir: "/x".into(),
                    prompt_inicial: Some("a\nb".into()),
                    ..Default::default()
                },
            },
            CorpoPedido::MandarPrompt {
                sessao: "s".into(),
                texto: "linha 1\nlinha 2".into(),
            },
            CorpoPedido::Escrever {
                sessao: "s".into(),
                bytes: Bytes(vec![0x1b, b'[', b'A', 0, 255]),
            },
            CorpoPedido::Responder {
                sessao: "s".into(),
                pendencia: "p1".into(),
                escolha: Escolha::Opcao(2),
                quem: Some("dono".into()),
            },
            CorpoPedido::Dispensar { sessao: "s".into() },
            CorpoPedido::Desfazer { token: "t".into() },
            CorpoPedido::TrocarModelo {
                sessao: "s".into(),
                modelo: "sonnet".into(),
            },
            CorpoPedido::Propor {
                proposta: Proposta::Enquadrar {
                    alvo: AlvoEnquadrar::Convocacao("c".into()),
                },
                autor: Some("coord".into()),
            },
            CorpoPedido::DecidirProposta {
                proposta: "prop-1".into(),
                escolha: Escolha::Mudar("só dois".into()),
            },
            CorpoPedido::ListarPropostas,
            CorpoPedido::Executar {
                proposta: Proposta::Dispensar {
                    sessoes: vec!["s".into()],
                },
            },
            CorpoPedido::Coordenador {
                pedido: PedidoRecrutar {
                    adaptador: "claude-code".into(),
                    dir: "/x".into(),
                    ..Default::default()
                },
            },
            CorpoPedido::Ping,
            CorpoPedido::Tchau,
            CorpoPedido::TestarAdaptador {
                adaptador: "shell".into(),
                dir: None,
            },
            CorpoPedido::PararTeste { teste: "t1".into() },
            CorpoPedido::ListarConvocacoes,
        ] {
            ida_e_volta_pedido(c);
        }
    }

    #[test]
    fn mensagens_do_servidor_vao_e_voltam() {
        let resumo = ResumoSessao {
            sessao: "s".into(),
            nome: "rev".into(),
            adaptador: "claude-code".into(),
            dir: "/x".into(),
            projeto: Some("p".into()),
            convocacao: None,
            sessao_agente: Some("uuid".into()),
            pid: Some(42),
            inicio_ms: 0,
            estado: estado(),
            dispensando_ate_ms: None,
            coordenador: true,
            teste: false,
        };
        let mut props = Propostas::default();
        let aberta = props.propor(
            Proposta::Dispensar {
                sessoes: vec!["s".into()],
            },
            None,
            3,
        );
        for m in [
            MensagemServidor::resposta(
                1,
                CorpoServidor::Ola {
                    versao: 1,
                    pid: 9,
                    inside: Some(true),
                },
            ),
            MensagemServidor::resposta(
                2,
                CorpoServidor::Sessoes {
                    sessoes: vec![resumo.clone()],
                },
            ),
            MensagemServidor::resposta(3, CorpoServidor::Ok),
            MensagemServidor::resposta(
                4,
                CorpoServidor::Trecho {
                    trecho: TrechoTela {
                        sessao: "s".into(),
                        colunas: 80,
                        linhas: vec![vec![Pedaco {
                            texto: "olá".into(),
                            estilo: Estilo {
                                frente: Cor::Rgb(1, 2, 3),
                                negrito: true,
                                ..Default::default()
                            },
                        }]],
                        cursor: Some((0, 3)),
                        rolagem_max: 100,
                        historico: vec![vec![Pedaco {
                            texto: "antes".into(),
                            estilo: Estilo::default(),
                        }]],
                    },
                },
            ),
            MensagemServidor::resposta(
                5,
                CorpoServidor::Erro {
                    codigo: CodigoErro::SessaoDesconhecida,
                    mensagem: "x".into(),
                },
            ),
            MensagemServidor::evento(CorpoServidor::Saida {
                sessao: "s".into(),
                bytes: Bytes(b"\x1b[31mvermelho".to_vec()),
            }),
            MensagemServidor::evento(CorpoServidor::Estado {
                sessao: "s".into(),
                estado: estado(),
            }),
            MensagemServidor::evento(CorpoServidor::SessaoNova { sessao: resumo }),
            MensagemServidor::evento(CorpoServidor::PropostaNova {
                proposta: aberta.clone(),
            }),
            MensagemServidor::resposta(
                6,
                CorpoServidor::Propostas {
                    propostas: vec![aberta],
                },
            ),
            MensagemServidor::resposta(
                7,
                CorpoServidor::Executado {
                    sessoes: vec!["s".into()],
                    mensagem: "Recrutou 1 agente".into(),
                },
            ),
            MensagemServidor::evento(CorpoServidor::Enquadrar {
                alvo: AlvoEnquadrar::Projeto("p".into()),
            }),
            MensagemServidor::evento(CorpoServidor::Ressincronizar {
                motivo: "fila cheia".into(),
            }),
            MensagemServidor::evento(CorpoServidor::AdaptadorRecarregado {
                adaptador: "codex".into(),
                mensagem: "Ler estado vale agora".into(),
                erro: None,
            }),
            MensagemServidor::resposta(
                8,
                CorpoServidor::TesteIniciado {
                    teste: "t1".into(),
                    sessao: "s".into(),
                },
            ),
            MensagemServidor::evento(CorpoServidor::PassoDoTeste {
                teste: "t1".into(),
                passo: PassoTeste {
                    indice: 1,
                    situacao: SituacaoPasso::Falhou,
                    tempo_ms: Some(1200),
                    detalhe: Some("sem sinal de pronto".into()),
                    ultimas: vec!["$".into()],
                },
            }),
            MensagemServidor::evento(CorpoServidor::FimDoTeste {
                teste: "t1".into(),
                adaptador: "shell".into(),
                ok: true,
                duracao_ms: 3400,
                custo_usd: Some(0.002),
                mensagem: "Passou".into(),
            }),
            MensagemServidor::evento(CorpoServidor::ConvocacaoMudou {
                convocacao: ResumoConvocacao {
                    convocacao: "c1".into(),
                    squad: "sq".into(),
                    nome: "Squad".into(),
                    revisao: 2,
                    tarefa: "t".into(),
                    dir: "/p".into(),
                    inicio_ms: 5,
                    orcamento_usd: Some(1.5),
                    membros: vec![MembroDaConvocacao {
                        papel: "revisor".into(),
                        adaptador: "shell".into(),
                        sessao: None,
                        aguarda: vec!["autor".into()],
                        entregue: false,
                        entrega: "/p/.argos/convocacoes/c1/revisao.md".into(),
                        bloqueio: None,
                    }],
                },
            }),
            MensagemServidor::evento(CorpoServidor::ConvocacaoTerminou {
                convocacao: "c1".into(),
            }),
        ] {
            let l = codificar(&m);
            assert_eq!(decodificar::<MensagemServidor>(&l).unwrap(), m, "{l}");
        }
    }

    #[test]
    fn tolera_versao_maior_campo_novo_e_tipo_novo() {
        let p: Pedido =
            decodificar(r#"{"v":9,"id":1,"tipo":"listar_sessoes","novo":true}"#).unwrap();
        assert_eq!(p.corpo, CorpoPedido::ListarSessoes);
        let p: Pedido = decodificar(r#"{"v":2,"id":1,"tipo":"teletransportar"}"#).unwrap();
        assert_eq!(p.corpo, CorpoPedido::Desconhecido);
        let m: MensagemServidor = decodificar(r#"{"v":2,"tipo":"coisa_nova","x":1}"#).unwrap();
        assert_eq!(m.corpo, CorpoServidor::Desconhecido);
    }

    #[test]
    fn ler_linha_por_linha_e_fim() {
        let mut dados = Vec::new();
        escrever(&mut dados, &Pedido::novo(1, CorpoPedido::ListarSessoes)).unwrap();
        escrever(&mut dados, &Pedido::novo(2, CorpoPedido::Tchau)).unwrap();
        let mut r = io::BufReader::with_capacity(8, &dados[..]);
        assert_eq!(ler::<_, Pedido>(&mut r).unwrap().unwrap().id, 1);
        assert_eq!(
            ler::<_, Pedido>(&mut r).unwrap().unwrap().corpo,
            CorpoPedido::Tchau
        );
        assert!(ler::<_, Pedido>(&mut r).unwrap().is_none());
        let mut r = io::BufReader::new(&b"{lixo\n"[..]);
        assert!(matches!(
            ler::<_, Pedido>(&mut r),
            Err(ErroProtocolo::Json(_))
        ));
    }

    #[test]
    fn dispensa_com_janela_de_5_s() {
        let mut d = Dispensas::default();
        let (t, ate) = d.dispensar("s", 1_000);
        assert_eq!(ate, 6_000);
        assert_eq!(d.dispensar("s", 2_000), (t.clone(), ate));
        assert_eq!(d.prazo("s"), Some(6_000));
        assert_eq!(d.desfazer(&t, 5_999), Ok("s".into()));
        assert!(d.vencidas(10_000).is_empty());
        let (t2, _) = d.dispensar("s", 20_000);
        assert_eq!(d.desfazer(&t2, 25_000), Err(CodigoErro::JanelaVencida));
        assert_eq!(d.vencidas(25_000), vec!["s".to_string()]);
        assert_eq!(
            d.desfazer("nada", 0),
            Err(CodigoErro::PendenciaDesconhecida)
        );
    }

    #[test]
    fn proposta_so_executa_depois_de_aceitar() {
        let mut p = Propostas::default();
        let a = p.propor(
            Proposta::Recrutar {
                agentes: vec![PedidoRecrutar::default(); 3],
                custo_estimado_usd: Some(2.0),
            },
            Some("coord".into()),
            10,
        );
        assert_eq!(a.pendencia.tipo, TipoPendencia::Proposta);
        assert_eq!(a.pendencia.resumo, "Recrutar 3 agentes");
        assert_eq!(
            a.pendencia.opcao_recomendada().unwrap().escolha,
            Escolha::Aceitar
        );
        assert_eq!(p.abertas().len(), 1);
        assert_eq!(
            p.decidir(&a.id, &Escolha::Permitir),
            Err(CodigoErro::PedidoInvalido)
        );
        assert_eq!(
            p.decidir(&a.id, &Escolha::Mudar(" ".into())),
            Err(CodigoErro::PedidoInvalido)
        );
        let DecisaoProposta::Mudar { autor, texto } =
            p.decidir(&a.id, &Escolha::Mudar("dois".into())).unwrap()
        else {
            panic!()
        };
        assert_eq!((autor.as_deref(), texto.as_str()), (Some("coord"), "dois"));
        assert_eq!(
            p.decidir(&a.id, &Escolha::Aceitar),
            Err(CodigoErro::PropostaDesconhecida)
        );
        let b = p.propor(Proposta::Dispensar { sessoes: vec![] }, None, 11);
        assert!(matches!(
            p.decidir(&b.id, &Escolha::Aceitar),
            Ok(DecisaoProposta::Executar(_))
        ));
        let c = p.propor(Proposta::Dispensar { sessoes: vec![] }, None, 12);
        assert_eq!(
            p.decidir(&c.id, &Escolha::Cancelar),
            Ok(DecisaoProposta::Cancelada)
        );
    }
}
