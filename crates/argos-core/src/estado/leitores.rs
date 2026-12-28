//! Leitores das três fontes: diário do Hades-Core, arquivo de sessão e padrões de tela.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::maquina::SinalEvento;
use super::{Contexto, FalaSessao, QuemFala, TipoPendencia};
use crate::adaptador::molde::Valores;
use crate::adaptador::{
    CustoContexto, EstadoTela, EventosDiario, Leitor, Molde, PadraoTela, Preco,
};

/// As últimas `n` linhas do texto (sem as linhas vazias do fim).
pub fn ultimas_linhas(texto: &str, n: usize) -> &str {
    let t = texto.trim_end_matches(['\n', '\r', ' ']);
    if n == 0 {
        return "";
    }
    let mut corte = 0;
    let mut vistas = 0;
    for (i, b) in t.bytes().enumerate().rev() {
        if b == b'\n' {
            vistas += 1;
            if vistas == n {
                corte = i + 1;
                break;
            }
        }
    }
    &t[corte..]
}

/// Uma opção extraída da tela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpcaoTela {
    pub n: u32,
    pub rotulo: String,
    pub marcada: bool,
}

/// O que um padrão de tela achou.
#[derive(Clone, Debug, PartialEq)]
pub struct CasamentoTela {
    pub estado: EstadoTela,
    pub pendencia: Option<TipoPendencia>,
    /// The line where the pattern matched, trimmed, or what its group `resumo` caught, in one line.
    pub trecho: String,
    pub opcoes: Vec<OpcaoTela>,
    /// Index in `opcoes` of the recommended one: the one of `recomendada` in the pattern or, without it, the marked one.
    pub recomendada: Option<usize>,
    /// Cursor menu: one chooses with the arrows from the marked option.
    pub menu: bool,
}

/// Aplica os padrões, na ordem do arquivo, às últimas linhas da tela; o primeiro que casa vale.
pub fn casar_tela(padroes: &[PadraoTela], tela: &str) -> Option<CasamentoTela> {
    for p in padroes {
        let janela = ultimas_linhas(tela, p.linhas);
        let Some(c) = p.regex.0.captures(janela) else {
            continue;
        };
        let m = c.get(0).expect("the whole match");
        let (trecho, options_from) = match c.name("resumo") {
            Some(r) => (one_line(r.as_str()), r.end()),
            None => {
                let ini = janela[..m.start()].rfind('\n').map_or(0, |i| i + 1);
                let fim = janela[m.end()..]
                    .find('\n')
                    .map_or(janela.len(), |i| m.end() + i);
                // the options come after the line that matched (the question), never above it
                (janela[ini..fim].trim().to_owned(), ini)
            }
        };
        let opcoes = p
            .opcoes
            .as_ref()
            .map(|o| {
                o.0.captures_iter(&janela[options_from..])
                    .enumerate()
                    .filter_map(|(i, c)| {
                        // without the group `n`, the options are numbered in screen order, from 1
                        let n = match c.name("n") {
                            Some(n) => n.as_str().parse().ok()?,
                            None => i as u32 + 1,
                        };
                        Some(OpcaoTela {
                            n,
                            rotulo: c.name("rotulo")?.as_str().trim().to_owned(),
                            marcada: c
                                .name("marca")
                                .is_some_and(|m| !m.as_str().trim().is_empty()),
                        })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        // The options come after the text. Numbers out of order mean that a list of the text was read with them, and the
        // answer could be another one. No other pattern may take the screen either.
        if c.name("resumo").is_some()
            && p.opcoes.is_some()
            && (opcoes.is_empty() || opcoes.windows(2).any(|w| w[0].n >= w[1].n))
        {
            return None;
        }
        let recomendada = match &p.recomendada {
            Some(r) => opcoes.iter().position(|o| r.0.is_match(&o.rotulo)),
            None => opcoes.iter().position(|o| o.marcada),
        };
        return Some(CasamentoTela {
            estado: p.estado,
            pendencia: p.pendencia,
            trecho,
            opcoes,
            recomendada,
            menu: p.menu,
        });
    }
    None
}

/// Lines of a box on the screen as one line, without its borders.
fn one_line(text: &str) -> String {
    text.lines()
        .map(|l| l.trim_matches(|c: char| c.is_whitespace() || c == '│'))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Diretório em forma de pasta do Claude Code: `/` e `.` viram `-`.
pub fn dir_slug(dir: &Path) -> String {
    dir.to_string_lossy()
        .trim_end_matches('/')
        .replace(['/', '.'], "-")
}

/// Arquivo do diário de um agente: o do agente registrado (`<raiz>/<projeto>/journal/<agente>.jsonl`) ou o da
/// sessão (`<raiz>/_maquina/journal/_sessions/<sessao>.jsonl`), como o hook do Hades grava.
pub fn arquivo_diario(work_root: &Path, agente: Option<&str>, sessao: &str) -> PathBuf {
    if let Some(home) = agente.and_then(|a| hades_core::journal::agent_home_by_name(a, work_root)) {
        return home.dir.join(format!("{}.jsonl", home.agent));
    }
    let ev = hades_core::journal::event_of_source(
        hades_core::journal::Source::Orch,
        "x",
        "",
        hades_core::journal::SourceFields {
            session: Some(sessao.to_owned()),
            ..Default::default()
        },
        0,
    );
    hades_core::journal::journal_target(&ev, None, work_root)
}

/// Lê o que é novo num arquivo de linhas, a partir do último deslocamento. Arquivo que encolheu (rotação) volta
/// ao começo; linha sem `\n` no fim fica para a próxima leitura.
#[derive(Clone, Debug)]
struct Cauda {
    arquivo: PathBuf,
    offset: u64,
}

impl Cauda {
    fn linhas_novas(&mut self) -> Vec<String> {
        let Ok(mut f) = File::open(&self.arquivo) else {
            return Vec::new();
        };
        let tam = f.metadata().map(|m| m.len()).unwrap_or(0);
        if tam < self.offset {
            self.offset = 0;
        }
        if f.seek(SeekFrom::Start(self.offset)).is_err() {
            return Vec::new();
        }
        let mut buf = Vec::new();
        if f.take(64 << 20).read_to_end(&mut buf).is_err() {
            return Vec::new();
        }
        let Some(ultimo) = buf.iter().rposition(|b| *b == b'\n') else {
            return Vec::new();
        };
        self.offset += ultimo as u64 + 1;
        String::from_utf8_lossy(&buf[..ultimo])
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(str::to_owned)
            .collect()
    }
}

/// Leitor incremental do diário: traduz os `kind`s pelo `ler_estado.eventos` do adaptador.
#[derive(Clone, Debug)]
pub struct LeitorDiario {
    cauda: Cauda,
    sessao: Option<String>,
    eventos: EventosDiario,
    ferramenta_aberta: Option<String>,
}

impl LeitorDiario {
    /// Leitor do arquivo, só com os eventos da `sessao` quando dada (o arquivo de sessão já é só dela).
    pub fn novo(arquivo: PathBuf, sessao: Option<String>, eventos: EventosDiario) -> LeitorDiario {
        LeitorDiario {
            cauda: Cauda { arquivo, offset: 0 },
            sessao,
            eventos,
            ferramenta_aberta: None,
        }
    }

    /// Recarga do adaptador (ler estado vale na hora).
    pub fn usar_eventos(&mut self, eventos: EventosDiario) {
        self.eventos = eventos;
    }

    /// Sinais dos eventos novos, na ordem.
    pub fn ler(&mut self) -> Vec<SinalEvento> {
        let mut out = Vec::new();
        for linha in self.cauda.linhas_novas() {
            let Some(ev) = hades_core::journal::parse(&linha) else {
                continue;
            };
            if let Some(s) = &self.sessao
                && !ev.session.is_empty()
                && &ev.session != s
            {
                continue;
            }
            if let Some(s) = self.traduzir(&ev) {
                out.push(s);
            }
        }
        out
    }

    fn traduzir(&mut self, ev: &hades_core::journal::JournalEvent) -> Option<SinalEvento> {
        let k = ev.kind.as_str();
        if k == hades_core::journal::AGENT_END_KIND {
            self.ferramenta_aberta = None;
            return Some(SinalEvento::Encerrou);
        }
        match k {
            "tool_pre" => self.ferramenta_aberta = ev.tool.clone(),
            "tool_post" | "tool_blocked" | "stop" | "prompt" => self.ferramenta_aberta = None,
            _ => {}
        }
        let e = &self.eventos;
        let tem = |l: &[String]| l.iter().any(|x| x == k);
        if tem(&e.permissao) {
            let ferramenta = ev.tool.clone().or_else(|| self.ferramenta_aberta.clone());
            let resumo = match ferramenta {
                Some(f) => format!("{f}: {}", ev.summary),
                None => ev.summary.clone(),
            };
            return Some(SinalEvento::Pendencia {
                tipo: TipoPendencia::Permissao,
                resumo,
            });
        }
        if tem(&e.pergunta) {
            return Some(SinalEvento::Pendencia {
                tipo: TipoPendencia::Pergunta,
                resumo: ev.summary.clone(),
            });
        }
        if tem(&e.plano) {
            return Some(SinalEvento::Pendencia {
                tipo: TipoPendencia::Plano,
                resumo: ev.summary.clone(),
            });
        }
        if tem(&e.erro) {
            return Some(SinalEvento::Erro {
                motivo: ev.summary.clone(),
            });
        }
        if tem(&e.ocioso) {
            return Some(SinalEvento::Ocioso);
        }
        if tem(&e.trabalhando) {
            return Some(SinalEvento::Trabalhando);
        }
        None
    }
}

/// Opinião de estado que um arquivo de sessão sustenta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpiniaoSessao {
    Trabalhando,
    Ocioso,
}

/// O que o leitor de sessão achou de novo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LeituraSessao {
    pub estado: Option<OpiniaoSessao>,
    pub modelo: Option<String>,
    pub custo_usd: Option<f64>,
    pub contexto: Option<Contexto>,
    /// The last text the agent wrote, in one line.
    pub last_answer: Option<String>,
    /// New lines of the conversation (what reached the agent as a prompt and what it answered in text), in file order.
    pub falas: Vec<FalaSessao>,
}

/// Adds a line of the conversation, without what looks like a secret.
fn fala(l: &mut LeituraSessao, quem: QuemFala, texto: &str) {
    let t = texto.trim();
    if !t.is_empty() {
        l.falas.push(FalaSessao {
            quem,
            texto: hades_core::journal::mask_secrets(t),
        });
    }
}

/// Texts of a Claude `content`: the whole string or the `text` blocks (no tool results).
fn textos_claude(c: &Value) -> Vec<&str> {
    match c {
        Value::String(s) => vec![s.as_str()],
        Value::Array(v) => v
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect(),
        _ => Vec::new(),
    }
}

/// A user message that Claude Code itself writes (local command, notice), not something the owner said.
fn interna_claude(texto: &str) -> bool {
    let t = texto.trim_start();
    [
        "<command-",
        "<local-command-",
        "<system-reminder>",
        "<bash-",
        "Caveat:",
    ]
    .iter()
    .any(|p| t.starts_with(p))
}

/// Longest answer kept.
const ANSWER_MAX: usize = 300;

/// The answer in one line, cut, and without what looks like a secret.
fn answer(text: &str) -> Option<String> {
    let t = hades_core::journal::clip(&hades_core::journal::mask_secrets(text), ANSWER_MAX);
    (!t.is_empty()).then_some(t)
}

/// The session files of an agent, the newest first. A `*` in a part of the path matches any name, and only files changed
/// since `desde` (the start of the agent) count; without `*`, the expanded path, if it exists.
pub fn session_files(
    molde: &Molde,
    valores: &Valores<'_>,
    desde: std::time::SystemTime,
) -> Vec<PathBuf> {
    let texto = molde.expandir(valores);
    if !texto.contains('*') {
        let p = PathBuf::from(texto);
        return if p.is_file() { vec![p] } else { Vec::new() };
    }
    let mut candidatos = vec![PathBuf::from("/")];
    for parte in Path::new(&texto).components().skip(1) {
        let parte = parte.as_os_str().to_string_lossy();
        let mut proximos = Vec::new();
        for base in &candidatos {
            if !parte.contains('*') {
                proximos.push(base.join(parte.as_ref()));
                continue;
            }
            let Ok(rd) = std::fs::read_dir(base) else {
                continue;
            };
            for ent in rd.flatten() {
                if curinga(&parte, &ent.file_name().to_string_lossy()) {
                    proximos.push(ent.path());
                }
            }
        }
        candidatos = proximos;
    }
    let mut found: Vec<_> = candidatos
        .into_iter()
        .filter_map(|p| {
            let m = std::fs::metadata(&p).ok()?.modified().ok()?;
            (p.is_file() && m >= desde).then_some((m, p))
        })
        .collect();
    found.sort_by_key(|(m, _)| std::cmp::Reverse(*m));
    found.into_iter().map(|(_, p)| p).collect()
}

/// What the first line of a Codex rollout (`session_meta`) says about its conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
struct RolloutHead {
    id: String,
    cwd: PathBuf,
    started_ms: i64,
    /// Opened by a person: not a subagent, `codex exec` or the MCP server.
    interactive: bool,
}

enum FirstLine {
    Head(RolloutHead),
    /// A whole line that is something else.
    Other,
    /// Missing, or still being written.
    Unfinished,
}

fn first_line(rollout: &Path) -> FirstLine {
    // The line carries the instructions of the session, so it can be long.
    let mut line = Vec::new();
    let read = File::open(rollout)
        .and_then(|f| BufReader::new(f.take(16 << 20)).read_until(b'\n', &mut line));
    if read.is_err() || line.last() != Some(&b'\n') {
        return FirstLine::Unfinished;
    }
    serde_json::from_slice::<Value>(&line)
        .ok()
        .and_then(|v| rollout_head(&v))
        .map_or(FirstLine::Other, FirstLine::Head)
}

fn rollout_head(v: &Value) -> Option<RolloutHead> {
    if v.get("type")?.as_str()? != "session_meta" {
        return None;
    }
    let p = v.get("payload")?;
    let text = |k: &str| p.get(k).and_then(Value::as_str);
    let source = p.get("source").unwrap_or(&Value::Null);
    Some(RolloutHead {
        // It goes to the command line of the next Codex.
        id: uuid::Uuid::parse_str(text("id")?).ok()?.to_string(),
        cwd: PathBuf::from(text("cwd")?),
        started_ms: hades_core::journal::parse_iso(text("timestamp")?)?,
        interactive: text("parent_thread_id").is_none()
            && !source.is_object()
            && !matches!(source.as_str(), Some("exec" | "mcp")),
    })
}

fn same_dir(a: &Path, b: &Path) -> bool {
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    a == b || real(a) == real(b)
}

/// A Codex agent, as its rollouts can tell it from the others.
#[derive(Clone, Copy, Debug)]
pub struct CodexAgent<'a> {
    /// The conversation, when the agent was started to resume it.
    pub id: Option<&'a str>,
    pub dir: &'a Path,
    pub since_ms: i64,
}

impl CodexAgent<'_> {
    fn owns(&self, h: &RolloutHead) -> bool {
        match self.id {
            Some(id) => h.id == id,
            None => h.interactive && h.started_ms >= self.since_ms && same_dir(&h.cwd, self.dir),
        }
    }

    /// The newest rollout of the agent among `files` (from [`session_files`]). When none of them starts with
    /// `session_meta`, the newest one.
    pub fn rollout(&self, files: &[PathBuf]) -> Option<PathBuf> {
        let mut fallback = None;
        let mut only_others = true;
        for f in files {
            match first_line(f) {
                FirstLine::Head(h) if self.owns(&h) => return Some(f.clone()),
                FirstLine::Other => fallback = fallback.or(Some(f)),
                _ => only_others = false,
            }
        }
        fallback.filter(|_| only_others).cloned()
    }

    /// The id of the conversation, when only one of `files` can be the agent's.
    pub fn conversation(&self, files: &[PathBuf]) -> Option<String> {
        let mut found: Option<String> = None;
        for f in files {
            if let FirstLine::Head(h) = first_line(f)
                && self.owns(&h)
            {
                if found.as_ref().is_some_and(|id| *id != h.id) {
                    return None;
                }
                found = Some(h.id);
            }
        }
        found
    }
}

fn curinga(padrao: &str, nome: &str) -> bool {
    let partes: Vec<&str> = padrao.split('*').collect();
    let mut resto = nome;
    for (i, p) in partes.iter().enumerate() {
        if i == 0 {
            let Some(r) = resto.strip_prefix(p) else {
                return false;
            };
            resto = r;
        } else if i == partes.len() - 1 {
            return resto.ends_with(p);
        } else {
            let Some(pos) = resto.find(p) else {
                return false;
            };
            resto = &resto[pos + p.len()..];
        }
    }
    resto.is_empty()
}

fn mais_longo<'a, T>(mapa: &'a BTreeMap<String, T>, modelo: &str) -> Option<&'a T> {
    mapa.iter()
        .filter(|(k, _)| modelo.contains(k.as_str()))
        .max_by_key(|(k, _)| k.len())
        .map(|(_, v)| v)
}

fn custo(p: &Preco, entrada: u64, saida: u64, leitura: u64, escrita: u64) -> f64 {
    let leitura_p = p.leitura_cache.unwrap_or(p.entrada * 0.1);
    let escrita_p = p.escrita_cache.unwrap_or(p.entrada * 1.25);
    (entrada as f64 * p.entrada
        + saida as f64 * p.saida
        + leitura as f64 * leitura_p
        + escrita as f64 * escrita_p)
        / 1e6
}

fn num(v: Option<&Value>) -> u64 {
    v.and_then(Value::as_u64).unwrap_or(0)
}

/// The text blocks of a message of the model.
fn claude_text(msg: &Value) -> Option<String> {
    let blocks = msg.get("content")?.as_array()?;
    let texts: Vec<&str> = blocks
        .iter()
        .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|b| b.get("text").and_then(Value::as_str))
        .collect();
    answer(&texts.join(" "))
}

/// Leitor incremental de arquivo de sessão (Claude Code ou Codex).
#[derive(Clone, Debug)]
pub struct LeitorSessao {
    cauda: Cauda,
    leitor: Leitor,
    custo: Option<CustoContexto>,
    custo_por_msg: BTreeMap<String, f64>,
    custo_total: f64,
    modelo: Option<String>,
}

impl LeitorSessao {
    /// Leitor do arquivo, com a tabela de preço e janela do adaptador (quando há).
    pub fn novo(arquivo: PathBuf, leitor: Leitor, custo: Option<CustoContexto>) -> LeitorSessao {
        LeitorSessao {
            cauda: Cauda { arquivo, offset: 0 },
            leitor,
            custo,
            custo_por_msg: BTreeMap::new(),
            custo_total: 0.0,
            modelo: None,
        }
    }

    /// Recarga do adaptador (custo e contexto vale na hora).
    pub fn usar_custo(&mut self, custo: Option<CustoContexto>) {
        self.custo = custo;
    }

    fn janela(&self, modelo: Option<&str>) -> Option<u64> {
        let c = self.custo.as_ref()?;
        modelo
            .and_then(|m| mais_longo(&c.janelas, m).copied())
            .or(c.janela)
    }

    fn preco(&self, modelo: &str) -> Option<Preco> {
        mais_longo(&self.custo.as_ref()?.precos, modelo).copied()
    }

    /// Lê as linhas novas; `None` se nada mudou.
    pub fn ler(&mut self) -> Option<LeituraSessao> {
        let linhas = self.cauda.linhas_novas();
        if linhas.is_empty() {
            return None;
        }
        let mut l = LeituraSessao::default();
        for linha in linhas {
            let Ok(v) = serde_json::from_str::<Value>(&linha) else {
                continue;
            };
            match self.leitor {
                Leitor::ClaudeJsonl => self.linha_claude(&v, &mut l),
                Leitor::CodexJsonl => self.linha_codex(&v, &mut l),
            }
        }
        if !self.custo_por_msg.is_empty() || self.custo_total > 0.0 {
            l.custo_usd = Some(self.custo_total);
        }
        l.modelo = l.modelo.or_else(|| self.modelo.clone());
        Some(l)
    }

    fn linha_claude(&mut self, v: &Value, l: &mut LeituraSessao) {
        if v.get("isSidechain").and_then(Value::as_bool) == Some(true) {
            return;
        }
        match v.get("type").and_then(Value::as_str) {
            Some("user") => {
                l.estado = Some(OpiniaoSessao::Trabalhando);
                if v.get("isMeta").and_then(Value::as_bool) != Some(true) {
                    let c = v.pointer("/message/content").unwrap_or(&Value::Null);
                    for t in textos_claude(c) {
                        if !interna_claude(t) {
                            fala(l, QuemFala::Dono, t);
                        }
                    }
                }
            }
            Some("assistant") => {
                let msg = v.get("message").unwrap_or(&Value::Null);
                for t in textos_claude(msg.get("content").unwrap_or(&Value::Null)) {
                    fala(l, QuemFala::Agente, t);
                }
                let modelo = msg.get("model").and_then(Value::as_str).unwrap_or("");
                // `<synthetic>`: written by Claude Code itself, not by the model.
                if !modelo.starts_with('<') {
                    if !modelo.is_empty() {
                        self.modelo = Some(modelo.to_owned());
                        l.modelo = Some(modelo.to_owned());
                    }
                    if let Some(t) = claude_text(msg) {
                        l.last_answer = Some(t);
                    }
                }
                match msg.get("stop_reason").and_then(Value::as_str) {
                    Some("end_turn") | Some("stop_sequence") => {
                        l.estado = Some(OpiniaoSessao::Ocioso)
                    }
                    Some(_) => l.estado = Some(OpiniaoSessao::Trabalhando),
                    None => {}
                }
                if let Some(u) = msg.get("usage") {
                    let entrada = num(u.get("input_tokens"));
                    let leitura = num(u.get("cache_read_input_tokens"));
                    let escrita = num(u.get("cache_creation_input_tokens"));
                    let saida = num(u.get("output_tokens"));
                    l.contexto = Some(Contexto {
                        usados: entrada + leitura + escrita,
                        janela: self.janela(Some(modelo)),
                    });
                    if let Some(p) = self.preco(modelo) {
                        let id = msg
                            .get("id")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                            .unwrap_or_else(|| format!("#{}", self.custo_por_msg.len()));
                        let c = custo(&p, entrada, saida, leitura, escrita);
                        let antigo = self.custo_por_msg.insert(id, c).unwrap_or(0.0);
                        self.custo_total += c - antigo;
                    }
                }
            }
            _ => {}
        }
    }

    fn linha_codex(&mut self, v: &Value, l: &mut LeituraSessao) {
        let p = v.get("payload").unwrap_or(&Value::Null);
        match v.get("type").and_then(Value::as_str) {
            Some("turn_context") => {
                if let Some(m) = p.get("model").and_then(Value::as_str) {
                    self.modelo = Some(m.to_owned());
                    l.modelo = Some(m.to_owned());
                }
            }
            Some("event_msg") => match p.get("type").and_then(Value::as_str) {
                Some("task_started") => l.estado = Some(OpiniaoSessao::Trabalhando),
                Some("user_message") => {
                    l.estado = Some(OpiniaoSessao::Trabalhando);
                    if let Some(t) = p.get("message").and_then(Value::as_str) {
                        fala(l, QuemFala::Dono, t);
                    }
                }
                Some("agent_message") => {
                    if let Some(t) = p.get("message").and_then(Value::as_str) {
                        fala(l, QuemFala::Agente, t);
                    }
                }
                Some("task_complete") => {
                    l.estado = Some(OpiniaoSessao::Ocioso);
                    let last = p.get("last_agent_message").and_then(Value::as_str);
                    if let Some(t) = last.and_then(answer) {
                        l.last_answer = Some(t);
                    }
                }
                Some("token_count") => {
                    let info = p.get("info").unwrap_or(&Value::Null);
                    let modelo = self.modelo.clone().unwrap_or_default();
                    let janela = info
                        .get("model_context_window")
                        .and_then(Value::as_u64)
                        .or_else(|| self.janela(Some(&modelo)));
                    if let Some(ult) = info.get("last_token_usage") {
                        l.contexto = Some(Contexto {
                            usados: num(ult.get("input_tokens")),
                            janela,
                        });
                    }
                    if let (Some(t), Some(preco)) =
                        (info.get("total_token_usage"), self.preco(&modelo))
                    {
                        let entrada = num(t.get("input_tokens"));
                        let cache = num(t.get("cached_input_tokens"));
                        let saida = num(t.get("output_tokens"));
                        self.custo_total =
                            custo(&preco, entrada.saturating_sub(cache), saida, cache, 0);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptador::carregar;
    use std::io::Write;

    fn padroes(toml_tela: &str) -> Vec<PadraoTela> {
        carregar(&format!(
            "contrato = 1\n[identidade]\nid = \"t\"\nnome = \"T\"\n[iniciar]\nprograma = \"sh\"\n{toml_tela}"
        ))
        .unwrap()
        .ler_estado
        .tela
    }

    #[test]
    fn ultimas_linhas_corta_do_fim() {
        assert_eq!(ultimas_linhas("a\nb\nc\n\n", 2), "b\nc");
        assert_eq!(ultimas_linhas("a", 5), "a");
    }

    #[test]
    fn tela_so_olha_as_ultimas_linhas() {
        let p = padroes(
            "[[ler_estado.tela]]\nestado = \"esperando\"\npendencia = \"permissao\"\nregex = \"Allow\"\nlinhas = 2\n",
        );
        assert!(casar_tela(&p, "Allow\nx\ny\nz").is_none());
        let c = casar_tela(&p, "x\n  Allow command? \ny").unwrap();
        assert_eq!(c.trecho, "Allow command?");
        assert_eq!(c.pendencia, Some(TipoPendencia::Permissao));
    }

    #[test]
    fn slug_do_claude() {
        assert_eq!(dir_slug(Path::new("/home/a/b.c/")), "-home-a-b-c");
    }

    #[test]
    fn curinga_simples() {
        assert!(curinga("rollout-*.jsonl", "rollout-2026-x.jsonl"));
        assert!(!curinga("rollout-*.jsonl", "rollout-x.json"));
        assert!(curinga("*", "qualquer"));
    }

    fn eventos_claude() -> EventosDiario {
        EventosDiario {
            trabalhando: vec!["tool_pre".into(), "tool_post".into(), "prompt".into()],
            ocioso: vec!["stop".into()],
            permissao: vec!["permission".into()],
            ..Default::default()
        }
    }

    #[test]
    fn diario_le_incremental_filtra_sessao_e_infere_ferramenta() {
        let dir = tempfile::tempdir().unwrap();
        let arq = dir.path().join("a.jsonl");
        let linha = |kind: &str, tool: Option<&str>, sessao: &str| {
            let t = tool
                .map(|t| format!(",\"tool\":\"{t}\""))
                .unwrap_or_default();
            format!(
                "{{\"v\":1,\"ts\":\"2026-12-21T10:00:00.000Z\",\"agent\":\"\",\"session\":\"{sessao}\",\"source\":\"guard\",\"kind\":\"{kind}\"{t},\"summary\":\"s\",\"cwd\":\"/x\"}}\n"
            )
        };
        let mut f = File::create(&arq).unwrap();
        f.write_all(linha("tool_pre", Some("Bash"), "s1").as_bytes())
            .unwrap();
        f.write_all(linha("stop", None, "outra").as_bytes())
            .unwrap();
        f.write_all(linha("permission", None, "s1").as_bytes())
            .unwrap();
        f.write_all(b"{\"cortada").unwrap();
        let mut l = LeitorDiario::novo(arq.clone(), Some("s1".into()), eventos_claude());
        let s = l.ler();
        assert_eq!(
            s,
            vec![
                SinalEvento::Trabalhando,
                SinalEvento::Pendencia {
                    tipo: TipoPendencia::Permissao,
                    resumo: "Bash: s".into()
                }
            ]
        );
        assert!(l.ler().is_empty());
        f.write_all(b"\n").unwrap();
        f.write_all(linha("stop", None, "s1").as_bytes()).unwrap();
        assert_eq!(l.ler(), vec![SinalEvento::Ocioso]);
    }

    #[test]
    fn arquivo_do_diario_sem_agente_vai_para_sessoes() {
        let p = arquivo_diario(Path::new("/w"), None, "abc-1");
        assert_eq!(
            p,
            PathBuf::from("/w/_maquina/journal/_sessions/abc-1.jsonl")
        );
    }

    fn custo_claude() -> CustoContexto {
        let mut precos = BTreeMap::new();
        precos.insert(
            "opus".to_string(),
            Preco {
                entrada: 4.0,
                saida: 20.0,
                leitura_cache: Some(0.2),
                escrita_cache: Some(5.0),
            },
        );
        CustoContexto {
            leitor: Leitor::ClaudeJsonl,
            arquivo: None,
            precos,
            janela: Some(200_000),
            janelas: BTreeMap::new(),
        }
    }

    #[test]
    fn sessao_claude_custo_sem_contar_duas_vezes_e_estado() {
        let dir = tempfile::tempdir().unwrap();
        let arq = dir.path().join("s.jsonl");
        let msg = |stop: &str| {
            format!(
                "{{\"type\":\"assistant\",\"message\":{{\"id\":\"m1\",\"model\":\"claude-opus-5-5\",\"stop_reason\":\"{stop}\",\"usage\":{{\"input_tokens\":1000000,\"output_tokens\":0,\"cache_read_input_tokens\":0,\"cache_creation_input_tokens\":0}}}}}}\n"
            )
        };
        std::fs::write(
            &arq,
            format!(
                "{{\"type\":\"user\"}}\n{}{}{{\"type\":\"assistant\",\"isSidechain\":true,\"message\":{{\"model\":\"x\"}}}}\n",
                msg("tool_use"),
                msg("end_turn")
            ),
        )
        .unwrap();
        let mut l = LeitorSessao::novo(arq, Leitor::ClaudeJsonl, Some(custo_claude()));
        let r = l.ler().unwrap();
        assert_eq!(r.estado, Some(OpiniaoSessao::Ocioso));
        assert_eq!(r.modelo.as_deref(), Some("claude-opus-5-5"));
        assert_eq!(r.custo_usd, Some(4.0));
        assert_eq!(
            r.contexto,
            Some(Contexto {
                usados: 1_000_000,
                janela: Some(200_000)
            })
        );
        assert!(l.ler().is_none());
    }

    #[test]
    fn sessao_codex_token_count() {
        let dir = tempfile::tempdir().unwrap();
        let arq = dir.path().join("r.jsonl");
        std::fs::write(
            &arq,
            "{\"type\":\"turn_context\",\"payload\":{\"model\":\"gpt-5\"}}\n{\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":{\"input_tokens\":2000000,\"cached_input_tokens\":1000000,\"output_tokens\":0},\"last_token_usage\":{\"input_tokens\":5000},\"model_context_window\":272000}}}\n",
        )
        .unwrap();
        let mut precos = BTreeMap::new();
        precos.insert(
            "gpt-5".to_string(),
            Preco {
                entrada: 1.0,
                saida: 10.0,
                leitura_cache: Some(0.1),
                escrita_cache: None,
            },
        );
        let c = CustoContexto {
            leitor: Leitor::CodexJsonl,
            arquivo: None,
            precos,
            janela: None,
            janelas: BTreeMap::new(),
        };
        let r = LeitorSessao::novo(arq, Leitor::CodexJsonl, Some(c))
            .ler()
            .unwrap();
        assert_eq!(r.modelo.as_deref(), Some("gpt-5"));
        assert!((r.custo_usd.unwrap() - 1.1).abs() < 1e-9);
        assert_eq!(
            r.contexto,
            Some(Contexto {
                usados: 5000,
                janela: Some(272_000)
            })
        );
    }

    #[test]
    fn resolve_curinga_pelo_mais_novo() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("2026/12");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("rollout-a.jsonl"), "").unwrap();
        let molde = Molde::novo(&format!("{}/*/*/rollout-*.jsonl", dir.path().display())).unwrap();
        let achado = session_files(&molde, &Valores::new(), std::time::UNIX_EPOCH);
        assert!(achado[0].ends_with("rollout-a.jsonl"));
        let futuro = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
        assert!(session_files(&molde, &Valores::new(), futuro).is_empty());
    }

    fn builtin(toml: &str) -> Vec<PadraoTela> {
        carregar(toml).unwrap().ler_estado.tela
    }

    fn options(c: &CasamentoTela) -> Vec<(u32, &str, bool)> {
        c.opcoes
            .iter()
            .map(|o| (o.n, o.rotulo.as_str(), o.marcada))
            .collect()
    }

    const CODEX: &str = include_str!("../adaptador/fabrica/codex.toml");
    const GEMINI: &str = include_str!("../adaptador/fabrica/gemini.toml");

    /// The screens are the snapshots of openai/codex, rust-v0.180.0 (Apache-2.0),
    /// `codex-rs/tui/src/bottom_pane/request_user_input/snapshots`.
    #[test]
    fn codex_question_with_options() {
        let p = builtin(CODEX);
        let screen = "\
• I found three ways:
  1. not an option

  Question 1/2 (2 unanswered) · auto-resolves in 1m 00s
  What would you like
  to do next?

    1. Discuss a code change (Recommended)  Walk through a plan and edit code together.
  › 2. Run tests                            Pick a crate and run its tests.
    3. None of the above                    Optionally, add details in notes (tab)

  tab to add notes | enter to submit answer | ←/→ to navigate questions | esc to interrupt
";
        let c = casar_tela(&p, screen).unwrap();
        assert_eq!(c.pendencia, Some(TipoPendencia::Pergunta));
        assert_eq!(c.trecho, "What would you like to do next?");
        assert_eq!(
            options(&c),
            [
                (1, "Discuss a code change (Recommended)", false),
                (2, "Run tests", true),
                (3, "None of the above", false),
            ]
        );
        // Lower than the options: Codex shows some of them, with their own numbers.
        let hidden = "
  Question 1/1 (1 unanswered)
  What would you like to do next?

    2. Run tests      Pick a crate and run its tests.
    3. Review a diff  Summarize or review current changes.
  › 4. Refactor       Tighten structure and remove dead code.

  option 4/5 | tab to add notes | enter to submit answer | esc to interrupt
";
        let c = casar_tela(&p, hidden).unwrap();
        assert_eq!(
            options(&c),
            [
                (2, "Run tests", false),
                (3, "Review a diff", false),
                (4, "Refactor", true),
            ]
        );
    }

    /// Written by hand from the layout of the snapshots, to have a list and the words of a permission in the question.
    #[test]
    fn the_text_of_a_question_is_not_an_option_nor_a_permission() {
        let screen = "
  Question 1/1 (1 unanswered)
  Two plans exist.

    1. Drop the table
    2. Keep the table

  Would you like to run the following command?

  › 1. Keep the table  Nothing changes.
    2. Drop the table  The data is lost.

  tab to add notes | enter to submit answer | esc to interrupt
";
        let c = casar_tela(&builtin(CODEX), screen).unwrap();
        assert_eq!(c.pendencia, Some(TipoPendencia::Pergunta));
        assert_eq!(
            c.trecho,
            "Two plans exist. 1. Drop the table 2. Keep the table Would you like to run the following command?"
        );
        assert_eq!(
            options(&c),
            [(1, "Keep the table", true), (2, "Drop the table", false)]
        );
        // Without the blank line, the list cannot be told from the options.
        let mixed = "
  Question 1/1 (1 unanswered)
  Would you like to run the following command?

    1. Drop the table
    2. Keep the table
  › 1. Keep the table  Nothing changes.
    2. Drop the table  The data is lost.

  tab to add notes | enter to submit answer | esc to interrupt
";
        assert_eq!(casar_tela(&builtin(CODEX), mixed), None);

        let screen = "\
╭──────────────────────────────────────────────────────────────────────────────╮
│ Answer Questions                                                             │
│                                                                              │
│ The tests fail.                                                              │
│                                                                              │
│ Do you want to proceed?                                                      │
│                                                                              │
│ ● 1.  Abort                                                                  │
│       Leaves everything as it is                                             │
│   2.  Proceed                                                                │
│       Ignores the tests                                                      │
│   3.  Enter a custom value                                                   │
│                                                                              │
│ Enter to select · ↑/↓ to navigate · Esc to cancel                            │
╰──────────────────────────────────────────────────────────────────────────────╯
";
        let c = casar_tela(&builtin(GEMINI), screen).unwrap();
        assert_eq!(c.pendencia, Some(TipoPendencia::Pergunta));
        assert_eq!(c.trecho, "The tests fail. Do you want to proceed?");
        assert_eq!(options(&c), [(1, "Abort", true), (2, "Proceed", false)]);
    }

    /// Written by hand from the layout of the snapshots: Allow would answer the highlighted option, or type a letter.
    #[test]
    fn a_question_that_is_not_read_is_not_a_permission_either() {
        for screen in [
            "\
╭──────────────────────────────────────────────────────────────────────────────╮
│ Answer Questions                                                             │
│                                                                              │
│ ← □ Tests │ □ Styling │ ≡ Review →                                           │
│                                                                              │
│ The tests fail. Do you want to proceed?                                      │
│                                                                              │
│ ● 1.  Abort                                                                  │
│       Leaves everything as it is                                             │
│   2.  Enter a custom value                                                   │
│                                                                              │
│ Enter to select · ←/→ to switch questions · Esc to cancel                    │
╰──────────────────────────────────────────────────────────────────────────────╯
",
            "\
╭──────────────────────────────────────────────────────────────────────────────╮
│ Answer Questions                                                             │
│                                                                              │
│ Do you want to proceed?                                                      │
│                                                                              │
│   1.  Yes                                                                    │
│ ● 2.  No                                                                     │
│                                                                              │
│ Enter to select · ↑/↓ to navigate · Esc to cancel                            │
╰──────────────────────────────────────────────────────────────────────────────╯
",
            "\
╭──────────────────────────────────────────────────────────────────────────────╮
│ Answer Questions                                                             │
│                                                                              │
│ Do you want to proceed?                                                      │
│                                                                              │
│   1.  Abort                                                                  │
│       Leaves everything as it is                                             │
│ ● 2.  Enter a custom value                                                   │
│                                                                              │
│ Enter to select · ↑/↓ to navigate · Esc to cancel                            │
╰──────────────────────────────────────────────────────────────────────────────╯
",
        ] {
            assert_eq!(casar_tela(&builtin(GEMINI), screen), None, "{screen}");
        }
        let notes = "
  Question 1/1 (1 unanswered)
  Would you like to run the following command?

  › 1. Yes  First choice.
    2. No   Second choice.

  › Add notes

  tab or esc to clear notes | enter to submit answer
";
        assert_eq!(casar_tela(&builtin(CODEX), notes), None);
        // The permissions themselves are still read.
        for (adapter, screen) in [
            (
                CODEX,
                "  Would you like to run the following command?\n\n  $ ls\n",
            ),
            (
                CODEX,
                "Question 1/3: what does it do?\n\n  Would you like to run the following command?\n",
            ),
            (GEMINI, "│ Allow execution of: 'ls'?  │\n"),
        ] {
            let c = casar_tela(&builtin(adapter), screen).unwrap();
            assert_eq!(c.pendencia, Some(TipoPendencia::Permissao));
        }
    }

    /// Where a digit would be typed as text, or means something else.
    #[test]
    fn codex_screens_that_a_digit_does_not_answer() {
        let p = builtin(CODEX);
        for screen in [
            "
  Question 1/1 (1 unanswered)
  Share details.

  › Type your answer (optional)

  enter to submit answer | esc to interrupt
",
            "
  Question 1/1 (1 unanswered)
  Choose an option.

  › 1. Option 1  First choice.
    2. Option 2  Second choice.

  › Add notes

  tab or esc to clear notes | enter to submit answer
",
            "
  Submit with unanswered questions?
  2 unanswered questions

  › 1. Proceed  Submit with 2 unanswered questions
    2. Go back  Return to the first unanswered question

  Press enter to confirm or esc to go back
",
        ] {
            assert_eq!(casar_tela(&p, screen), None, "{screen}");
        }
    }

    /// The layout is the one of the snapshots of google-gemini/gemini-cli, v0.74.1 (Apache-2.0):
    /// `ToolConfirmationQueue.test.tsx.snap` and `AskUserDialog.test.tsx.snap`.
    #[test]
    fn gemini_question_with_options() {
        let p = builtin(GEMINI);
        let screen = "\
╭──────────────────────────────────────────────────────────────────────────────╮
│ Answer Questions                                                             │
│                                                                              │
│ Which authentication method                                                  │
│ should we use?                                                               │
│                                                                              │
│ ● 1.  OAuth 2.0                                                              │
│       Industry standard, supports SSO                                        │
│   2.  JWT tokens                                                             │
│       Stateless, good for APIs                                               │
│   3.  Enter a custom value                                                   │
│                                                                              │
│ Enter to select · ↑/↓ to navigate · Esc to cancel                            │
╰──────────────────────────────────────────────────────────────────────────────╯
";
        let c = casar_tela(&p, screen).unwrap();
        assert_eq!(c.pendencia, Some(TipoPendencia::Pergunta));
        assert_eq!(c.trecho, "Which authentication method should we use?");
        // The last one opens a text field: it is not an answer.
        assert_eq!(
            options(&c),
            [(1, "OAuth 2.0", true), (2, "JWT tokens", false)]
        );
    }

    #[test]
    fn gemini_screens_that_a_digit_does_not_answer() {
        let p = builtin(GEMINI);
        // Several options at once, and several questions with a review at the end.
        for screen in [
            "\
╭──────────────────────────────────────────────────────────────────────────────╮
│ Answer Questions                                                             │
│                                                                              │
│ Which features?                                                              │
│ (Select all that apply)                                                      │
│                                                                              │
│ ● 1. [ ] TypeScript                                                          │
│          Types                                                               │
│   2. [ ] Enter a custom value                                                │
│    Done                                                                      │
│    Finish selection                                                          │
│                                                                              │
│ Enter to select · ↑/↓ to navigate · Esc to cancel                            │
╰──────────────────────────────────────────────────────────────────────────────╯
",
            "\
╭──────────────────────────────────────────────────────────────────────────────╮
│ Answer Questions                                                             │
│                                                                              │
│ ← □ Framework │ □ Styling │ ≡ Review →                                       │
│                                                                              │
│ Which framework?                                                             │
│                                                                              │
│ ● 1.  React                                                                  │
│       Component library                                                      │
│   2.  Enter a custom value                                                   │
│                                                                              │
│ Enter to select · ←/→ to switch questions · Esc to cancel                    │
╰──────────────────────────────────────────────────────────────────────────────╯
",
        ] {
            assert_eq!(casar_tela(&p, screen), None, "{screen}");
        }
    }

    #[test]
    fn last_answer_of_claude_in_one_line_without_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("s.jsonl");
        let line = |model: &str, side: bool, content: &str| {
            format!(
                "{{\"type\":\"assistant\",\"isSidechain\":{side},\"message\":{{\"model\":\"{model}\",\"content\":{content}}}}}\n"
            )
        };
        std::fs::write(
            &file,
            [
                line("claude-opus-5-5", false, r#"[{"type":"text","text":"Looking."}]"#),
                line(
                    "claude-opus-5-5",
                    false,
                    r#"[{"type":"thinking","thinking":"hm"},{"type":"text","text":"Fixed\n\nthe API_TOKEN=abcdef123456 leak."}]"#,
                ),
                line("claude-opus-5-5", false, r#"[{"type":"tool_use","name":"Bash"}]"#),
                line("claude-opus-5-5", true, r#"[{"type":"text","text":"subagent"}]"#),
                line("<synthetic>", false, r#"[{"type":"text","text":"API Error"}]"#),
            ]
            .concat(),
        )
        .unwrap();
        let mut l = LeitorSessao::novo(file.clone(), Leitor::ClaudeJsonl, None);
        assert_eq!(
            l.ler().unwrap().last_answer.as_deref(),
            Some("Fixed the API_TOKEN=*** leak.")
        );
        let long = format!(r#"[{{"type":"text","text":"{}"}}]"#, "a".repeat(1000));
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap();
        f.write_all(line("claude-opus-5-5", false, &long).as_bytes())
            .unwrap();
        let cut = l.ler().unwrap().last_answer.unwrap();
        assert_eq!(cut.chars().count(), ANSWER_MAX);
    }

    #[test]
    fn last_answer_of_codex() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("r.jsonl");
        std::fs::write(
            &file,
            concat!(
                r#"{"type":"event_msg","payload":{"type":"task_complete","last_agent_message":"Tests pass."}}"#,
                "\n",
                r#"{"type":"event_msg","payload":{"type":"task_complete","last_agent_message":null}}"#,
                "\n"
            ),
        )
        .unwrap();
        let r = LeitorSessao::novo(file, Leitor::CodexJsonl, None)
            .ler()
            .unwrap();
        assert_eq!(r.last_answer.as_deref(), Some("Tests pass."));
        assert_eq!(r.estado, Some(OpiniaoSessao::Ocioso));
    }

    #[test]
    fn a_codex_conversation_is_known_only_when_it_can_be_no_other() {
        const A: &str = "5973b6c0-94b8-487b-a530-2aeb6098ae0e";
        const B: &str = "5973b6c0-94b8-487b-a530-2aeb6098ae0f";
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("proj");
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, id: &str, cwd: &Path, time: &str, source: &str| {
            let f = tmp.path().join(name);
            std::fs::write(
                &f,
                format!(
                    "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{id}\",\"cwd\":\"{}\",\"timestamp\":\"2026-12-27T{time}Z\",\"source\":{source}}}}}\n",
                    cwd.display()
                ),
            )
            .unwrap();
            f
        };
        let since_ms = hades_core::journal::parse_iso("2026-12-27T10:00:00.000Z").unwrap();
        let agent = CodexAgent {
            id: None,
            dir: &dir,
            since_ms,
        };
        let cli = "\"cli\"";
        let mine = write("mine", A, &dir, "10:00:05.000", cli);
        let others = [
            write("elsewhere", B, tmp.path(), "10:00:05.000", cli),
            write("older", B, &dir, "09:59:59.000", cli),
            write("exec", B, &dir, "10:00:05.000", "\"exec\""),
            write("child", B, &dir, "10:00:05.000", r#"{"subagent":"review"}"#),
            write("bad", "--last", &dir, "10:00:05.000", cli),
        ];
        for o in &others[..4] {
            assert_eq!(agent.conversation(std::slice::from_ref(o)), None, "{o:?}");
            assert_eq!(agent.rollout(std::slice::from_ref(o)), None, "{o:?}");
        }
        assert_eq!(agent.conversation(&others[4..]), None);
        let mut all = others[..4].to_vec();
        all.push(mine.clone());
        assert_eq!(agent.conversation(&all).as_deref(), Some(A));
        assert_eq!(agent.rollout(&all).as_ref(), Some(&mine));
        // Two that could be: neither.
        all.push(write("second", B, &dir, "10:07:00.000", cli));
        assert_eq!(agent.conversation(&all), None);
        // Started to resume a conversation: its file, however old.
        let resumed = CodexAgent {
            id: Some(B),
            ..agent
        };
        assert_eq!(resumed.rollout(&all).as_ref(), Some(&others[0]));
        // A first line still being written says nothing, and one that is not `session_meta` is taken as before.
        let half = tmp.path().join("half");
        std::fs::write(&half, "{\"type\":\"session_meta\"").unwrap();
        assert_eq!(agent.rollout(std::slice::from_ref(&half)), None);
        let old = tmp.path().join("old");
        std::fs::write(&old, "{\"type\":\"turn_context\",\"payload\":{}}\n").unwrap();
        assert_eq!(agent.rollout(std::slice::from_ref(&old)), Some(old));
    }
}
