//! Leitores das três fontes: diário do Hades-Core, arquivo de sessão e padrões de tela.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::maquina::SinalEvento;
use super::{Contexto, TipoPendencia};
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
    /// A linha em que o padrão casou, aparada.
    pub trecho: String,
    pub opcoes: Vec<OpcaoTela>,
}

/// Aplica os padrões, na ordem do arquivo, às últimas linhas da tela; o primeiro que casa vale.
pub fn casar_tela(padroes: &[PadraoTela], tela: &str) -> Option<CasamentoTela> {
    for p in padroes {
        let janela = ultimas_linhas(tela, p.linhas);
        let Some(m) = p.regex.0.find(janela) else {
            continue;
        };
        let ini = janela[..m.start()].rfind('\n').map_or(0, |i| i + 1);
        let fim = janela[m.end()..]
            .find('\n')
            .map_or(janela.len(), |i| m.end() + i);
        let trecho = janela[ini..fim].trim().to_owned();
        let opcoes = p
            .opcoes
            .as_ref()
            .map(|o| {
                o.0.captures_iter(janela)
                    .filter_map(|c| {
                        Some(OpcaoTela {
                            n: c.name("n")?.as_str().parse().ok()?,
                            rotulo: c.name("rotulo")?.as_str().trim().to_owned(),
                            marcada: c.name("marca").is_some(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        return Some(CasamentoTela {
            estado: p.estado,
            pendencia: p.pendencia,
            trecho,
            opcoes,
        });
    }
    None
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
}

/// Resolve o caminho do arquivo de sessão. `*` num trecho do caminho casa qualquer nome e vale o arquivo mais
/// novo modificado desde `desde` (início do agente); sem `*`, o caminho expandido, se existir.
pub fn resolver_arquivo_sessao(
    molde: &Molde,
    valores: &Valores<'_>,
    desde: std::time::SystemTime,
) -> Option<PathBuf> {
    let texto = molde.expandir(valores);
    if !texto.contains('*') {
        let p = PathBuf::from(texto);
        return p.is_file().then_some(p);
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
    candidatos
        .into_iter()
        .filter_map(|p| {
            let m = std::fs::metadata(&p).ok()?.modified().ok()?;
            (p.is_file() && m >= desde).then_some((m, p))
        })
        .max_by_key(|(m, _)| *m)
        .map(|(_, p)| p)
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
            Some("user") => l.estado = Some(OpiniaoSessao::Trabalhando),
            Some("assistant") => {
                let msg = v.get("message").unwrap_or(&Value::Null);
                let modelo = msg.get("model").and_then(Value::as_str).unwrap_or("");
                if !modelo.is_empty() && !modelo.starts_with('<') {
                    self.modelo = Some(modelo.to_owned());
                    l.modelo = Some(modelo.to_owned());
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
                Some("task_started") | Some("user_message") => {
                    l.estado = Some(OpiniaoSessao::Trabalhando)
                }
                Some("task_complete") => l.estado = Some(OpiniaoSessao::Ocioso),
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
        let achado =
            resolver_arquivo_sessao(&molde, &Valores::new(), std::time::UNIX_EPOCH).unwrap();
        assert!(achado.ends_with("rollout-a.jsonl"));
        let futuro = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
        assert!(resolver_arquivo_sessao(&molde, &Valores::new(), futuro).is_none());
    }
}
