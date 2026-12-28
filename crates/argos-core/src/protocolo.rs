//! Protocol between the app (and the CLI) and the supervisor (`argos serve`): local Unix socket in
//! `<state>/argos.sock`, one JSON message by line, with a version (`v`). Only the types, the codec and two pure rules
//! that the supervisor uses (the 5 s to undo a dismissal, and the proposals that only run after they are accepted).
//!
//! Compatibility: a new field comes in as optional; a message of unknown `tipo` becomes `Desconhecido` (whoever gets
//! it ignores it or answers with an error), and a larger `v` is accepted.
//!
//! Subscription: `Assinar { sessao: "*" }` subscribes to every session, also those born later. The general events
//! (new or ended session, proposals, framing, adapter reload, dismissal) go to who subscribes to `*` and to every
//! `app` client, and so do those of the adapter test (`TesteIniciado`, `PassoDoTeste`, `FimDoTeste`) and of the
//! summons (`ConvocacaoMudou`, `ConvocacaoTerminou`).

use crate::trf;
use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, BufRead, Write};

use base64::Engine;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::estado::{Escolha, EstadoAgente, Pendencia, QuemFala, TipoPendencia};
use crate::proposta::{AlvoEnquadrar, PedidoRecrutar, Proposta};

pub use crate::caminhos::Caminhos;

/// Version of the protocol.
pub const VERSAO_PROTOCOLO: u32 = 1;
/// Time to undo a dismissal.
pub const JANELA_DESFAZER_MS: i64 = 5_000;
/// Longest line accepted (16 MiB).
pub const LINHA_MAXIMA: usize = 16 << 20;

/// Raw bytes, in base64 in the JSON.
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

/// Who talks to the supervisor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoCliente {
    App,
    Cli,
}

/// Request of the client.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pedido {
    pub v: u32,
    /// Id chosen by the client; the answer brings the same.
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

/// What the client asks for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum CorpoPedido {
    /// First message of the connection.
    Ola {
        cliente: TipoCliente,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nome: Option<String>,
    },
    ListarSessoes,
    /// Starts to receive the output (bytes) and/or the state events of the session.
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
    /// Size of this client for the session (each client has its own).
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
    /// Keys typed in the terminal.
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
    /// Starts the dismissal; the answer brings the token to undo it within [`JANELA_DESFAZER_MS`].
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
    /// An agent proposes; becomes a request of the proposal kind.
    Propor {
        proposta: Proposta,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        autor: Option<String>,
    },
    /// The owner decides a proposal (Accept, Change, Cancel).
    DecidirProposta {
        proposta: String,
        escolha: Escolha,
    },
    /// Open proposals (for the app when it reconnects, and for the CLI).
    ListarPropostas,
    /// Runs at once what the proposal describes. From inside an agent, the supervisor registers it as a proposal.
    Executar {
        proposta: Proposta,
    },
    /// Recruits the coordinator (only one alive at a time: if there is one, returns its own).
    Coordenador {
        pedido: PedidoRecrutar,
    },
    /// Tests an adapter: a trial agent starts apart (outside the canvas) and each step of the contract is checked.
    /// The answer is [`CorpoServidor::TesteIniciado`]; the steps come as [`CorpoServidor::PassoDoTeste`] and the end,
    /// with the cost, as [`CorpoServidor::FimDoTeste`].
    TestarAdaptador {
        adaptador: String,
        /// Directory of the trial agent (default: a temporary folder of the supervisor).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dir: Option<String>,
    },
    /// Stops a test in course (the trial agent ends).
    PararTeste {
        teste: String,
    },
    /// Summons in course (members recruited, waiting for a deliverable, delivered).
    ListarConvocacoes,
    /// The agent's conversation read from its session file (what reached it as a prompt and what it answered). Answer:
    /// [`CorpoServidor::Conversa`] with everything the supervisor keeps; new lines come later as the same event to who
    /// subscribes to the state of the session.
    Conversa {
        sessao: String,
    },
    /// Is it alive? Answers `ok`.
    Ping,
    Tchau,
    #[serde(other)]
    Desconhecido,
}

fn sim() -> bool {
    true
}

/// Message of the supervisor: answer (with the `id` of the request) or event (without `id`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MensagemServidor {
    pub v: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    #[serde(flatten)]
    pub corpo: CorpoServidor,
}

impl MensagemServidor {
    /// Answer to the request `id`.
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

/// Error code of the supervisor.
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

/// Summary of a session.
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
    /// Session of the agent (to resume it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sessao_agente: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    pub inicio_ms: i64,
    pub estado: EstadoAgente,
    /// Being dismissed: ends at this instant, unless undone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispensando_ate_ms: Option<i64>,
    /// It is the coordinator (the left column; separate cost).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub coordenador: bool,
    /// Trial agent of an adapter test: stays outside the canvas.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub teste: bool,
}

/// Situation of a step of the adapter test.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SituacaoPasso {
    Rodando,
    Feito,
    Falhou,
    /// The adapter does not declare the part, or an earlier step failed.
    NaoTestado,
}

/// Steps of the test, in order: started the process, sign of being ready, sent the trial prompt, read the state, read
/// cost and context.
pub const PASSOS_DO_TESTE: usize = 5;

/// A step of the adapter test.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PassoTeste {
    /// 0 to [`PASSOS_DO_TESTE`] - 1.
    pub indice: u8,
    pub situacao: SituacaoPasso,
    /// How long the step took (done or failed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tempo_ms: Option<u64>,
    /// What was read, or the reason of the failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detalhe: Option<String>,
    /// Last lines of the trial terminal, on failure.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ultimas: Vec<String>,
}

/// A member of a summons in course.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MembroDaConvocacao {
    pub papel: String,
    pub adaptador: String,
    /// Session, once recruited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sessao: Option<String>,
    /// Roles whose deliverable it waits for (those that have not delivered yet).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aguarda: Vec<String>,
    /// The deliverable file exists and is not empty.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub entregue: bool,
    /// Path of the deliverable.
    pub entrega: String,
    /// Will not be born by itself: a role it depends on ended without delivering, or the recruitment failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bloqueio: Option<String>,
}

/// A squad summons in course, with who was born and who waits for a deliverable (`depende_de`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResumoConvocacao {
    pub convocacao: String,
    pub squad: String,
    /// Name of the squad ("Concurrency in hades-core").
    pub nome: String,
    pub revisao: u64,
    pub tarefa: String,
    pub dir: String,
    pub inicio_ms: i64,
    /// Budget declared in the manifest, in US$. Clients show it; nothing enforces it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orcamento_usd: Option<f64>,
    pub membros: Vec<MembroDaConvocacao>,
}

/// Color of a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cor", content = "valor", rename_all = "snake_case")]
pub enum Cor {
    #[default]
    Padrao,
    Indice(u8),
    Rgb(u8, u8, u8),
}

/// Style of a piece of a line.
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

/// Piece of a line with a single style.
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
    /// Cursor (line, column) inside the section, when visible.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<(u16, u16)>,
    /// How many scrollback lines there are above the end.
    pub rolagem_max: u32,
    /// Scrollback lines right above the section, oldest first, when asked for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub historico: Vec<Vec<Pedaco>>,
}

/// An open proposal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PropostaAberta {
    pub id: String,
    pub proposta: Proposta,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autor: Option<String>,
    pub pendencia: Pendencia,
}

/// Body of the messages of the supervisor.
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
    /// Answer to `MandarPrompt` when the agent cannot take it yet (starting, in a dialog, waiting for you): the prompt
    /// waits in the session's queue and goes when the agent is ready, in order.
    NaFila {
        sessao: String,
        /// Position in the queue (1 is the next).
        posicao: usize,
        /// Why it waited ("Waiting for you: Trust this folder?").
        motivo: String,
    },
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
    /// Result of `Executar` (and of an accepted proposal): the sessions that were born and one line for the owner.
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
    /// The app frames the target (accepted framing proposal, or `argos frame`).
    Enquadrar {
        alvo: AlvoEnquadrar,
    },
    /// The supervisor dropped messages for this client (full queue): list again and ask for the sections again.
    Ressincronizar {
        motivo: String,
    },
    /// An adapter file changed: what was applied (at once and to the next ones) or the load error.
    AdaptadorRecarregado {
        /// Id of the adapter (the field cannot be called `id`: that one is of the envelope).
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
    /// A step of the test changed.
    PassoDoTeste {
        teste: String,
        passo: PassoTeste,
    },
    /// The test finished (passed, failed or was stopped); the trial agent ends.
    FimDoTeste {
        teste: String,
        adaptador: String,
        ok: bool,
        duracao_ms: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        custo_usd: Option<f64>,
        mensagem: String,
    },
    /// Answer to `ListarConvocacoes`.
    Convocacoes {
        convocacoes: Vec<ResumoConvocacao>,
    },
    /// A summons changed (a member was born, delivered or got blocked).
    ConvocacaoMudou {
        convocacao: ResumoConvocacao,
    },
    /// The summons left the list: nobody else waits to be born, and everyone who was born has ended.
    ConvocacaoTerminou {
        convocacao: String,
    },
    /// Lines of an agent's conversation: answer to `Conversa` (all) or event (only the new ones).
    Conversa {
        sessao: String,
        falas: Vec<FalaConversa>,
    },
    #[serde(other)]
    Desconhecido,
}

/// A line of an agent's conversation, with the instant the supervisor read it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FalaConversa {
    pub quem: QuemFala,
    pub texto: String,
    pub em_ms: i64,
}

/// Error of the codec.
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

/// A JSON line, with `\n`.
pub fn codificar<T: Serialize>(m: &T) -> String {
    let mut s = serde_json::to_string(m).expect("the protocol types serialize");
    s.push('\n');
    s
}

/// Writes a message and flushes.
pub fn escrever<W: Write, T: Serialize>(w: &mut W, m: &T) -> io::Result<()> {
    w.write_all(codificar(m).as_bytes())?;
    w.flush()
}

/// Decodes a line.
pub fn decodificar<T: serde::de::DeserializeOwned>(linha: &str) -> Result<T, ErroProtocolo> {
    serde_json::from_str(linha.trim_end_matches(['\n', '\r'])).map_err(ErroProtocolo::Json)
}

/// Reads the next message; `Ok(None)` at the end of the connection. A line over [`LINHA_MAXIMA`] is an error.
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

/// Dismissals in course: each one has 5 s to be undone.
#[derive(Clone, Debug, Default)]
pub struct Dispensas {
    pendentes: BTreeMap<String, (String, i64)>,
    seq: u64,
}

impl Dispensas {
    /// Starts the dismissal of the session; returns the token and the deadline. Asking again for the same session
    /// returns the same token.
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

    /// Undoes it, if there is still time; returns the session.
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

    /// Sessions whose time ran out: now they really end.
    pub fn vencidas(&mut self, agora_ms: i64) -> Vec<String> {
        let (ir, ficar): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pendentes)
            .into_iter()
            .partition(|(_, (_, ate))| agora_ms >= *ate);
        self.pendentes = ficar.into_iter().collect();
        ir.into_iter().map(|(_, (s, _))| s).collect()
    }

    /// Deadline of the dismissal of the session, if one is in course.
    pub fn prazo(&self, sessao: &str) -> Option<i64> {
        self.pendentes
            .values()
            .find(|(s, _)| s == sessao)
            .map(|(_, a)| *a)
    }
}

/// What to do after the owner decides a proposal.
#[derive(Clone, Debug, PartialEq)]
pub enum DecisaoProposta {
    /// Accepted: run it now.
    Executar(Proposta),
    /// Change: the text goes to the author, and the proposal leaves the box.
    Mudar {
        autor: Option<String>,
        texto: String,
    },
    /// Cancelled: nothing runs.
    Cancelada,
}

/// Proposals waiting for the owner. Nothing runs before "Accept".
#[derive(Clone, Debug, Default)]
pub struct Propostas {
    abertas: BTreeMap<String, PropostaAberta>,
    seq: u64,
}

impl Propostas {
    /// Registers the proposal and returns the request (proposal kind, Accept recommended).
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

    /// The open ones, from the oldest to the newest.
    pub fn abertas(&self) -> Vec<&PropostaAberta> {
        let mut v: Vec<_> = self.abertas.values().collect();
        v.sort_by_key(|p| p.pendencia.desde_ms);
        v
    }

    /// Decides the proposal and takes it out of the box.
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
            ultima_resposta: None,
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
