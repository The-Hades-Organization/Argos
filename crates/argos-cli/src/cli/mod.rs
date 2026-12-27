//! Os comandos da CLI e o que eles têm em comum: falha com código de saída, conexão com o supervisor, achar um
//! agente pelo nome ou pelo id, e formatar para gente.

pub mod adaptadores;
pub mod agentes;
pub mod help;
pub mod propostas;
pub mod squads;

use argos_core::tr;
use argos_core::trf;
use std::io::Read;
use std::time::Duration;

use argos_core::Env;
use argos_core::caminhos::Caminhos;
use argos_core::estado::Estado;
use argos_core::protocolo::{CodigoErro, CorpoPedido, CorpoServidor, ResumoSessao, TipoCliente};
use argos_sessao::{Conexao, ErroCliente};

/// Códigos de saída (0 é sucesso).
pub mod codigo {
    /// Falha inesperada (disco, erro interno do supervisor).
    pub const FALHA: i32 = 1;
    /// Uso inválido (argumentos; o `clap` também usa 2).
    pub const USO: i32 = 2;
    /// Supervisor fora: não está rodando, não responde ou não subiu.
    pub const SUPERVISOR: i32 = 3;
    /// Não achou o agente, a pendência, a proposta, o adaptador ou o squad.
    pub const NAO_ACHOU: i32 = 4;
    /// Recusado: o adaptador não declara, a janela venceu, o pedido não vale agora, só o dono pode.
    pub const RECUSADO: i32 = 5;
}

/// Falha de um comando: o código de saída e a mensagem.
#[derive(Debug)]
pub struct Falha {
    pub codigo: i32,
    pub mensagem: String,
}

impl Falha {
    pub fn nova(codigo: i32, mensagem: impl Into<String>) -> Falha {
        Falha {
            codigo,
            mensagem: mensagem.into(),
        }
    }

    pub fn uso(m: impl Into<String>) -> Falha {
        Falha::nova(codigo::USO, m)
    }
}

impl From<ErroCliente> for Falha {
    fn from(e: ErroCliente) -> Falha {
        let c = match &e {
            ErroCliente::SemSupervisor | ErroCliente::NaoResponde(_) | ErroCliente::Caiu => {
                codigo::SUPERVISOR
            }
            ErroCliente::Servidor { codigo: c, .. } => match c {
                CodigoErro::SessaoDesconhecida
                | CodigoErro::PendenciaDesconhecida
                | CodigoErro::PropostaDesconhecida => codigo::NAO_ACHOU,
                CodigoErro::AdaptadorIndisponivel
                | CodigoErro::NaoDeclarado
                | CodigoErro::JanelaVencida
                | CodigoErro::PedidoInvalido => codigo::RECUSADO,
                CodigoErro::VersaoIncompativel => codigo::SUPERVISOR,
                CodigoErro::Interno | CodigoErro::Outro => codigo::FALHA,
            },
            ErroCliente::Protocolo(_) => codigo::FALHA,
        };
        let mut m = e.to_string();
        if matches!(e, ErroCliente::SemSupervisor) {
            m.push_str(tr(
                "; start it with `argos serve`",
                "; suba com `argos serve`",
            ));
        }
        Falha::nova(c, m)
    }
}

pub type Resultado = Result<(), Falha>;

/// Ambiente e pastas.
pub fn caminhos() -> (Env, Caminhos) {
    let env = Env::from_process();
    let c = Caminhos::do_ambiente(&env);
    (env, c)
}

/// Connects to the supervisor; with `subir`, starts one when there is none.
pub fn conectar(subir: bool) -> Result<Conexao, Falha> {
    connect_within(subir, Duration::from_secs(15))
}

fn connect_within(subir: bool, limit: Duration) -> Result<Conexao, Falha> {
    let (_, c) = caminhos();
    let tentar = || Conexao::conectar(&c, TipoCliente::Cli, Some("argos-cli"), limit);
    match tentar() {
        Err(ErroCliente::SemSupervisor) if subir => {
            let prog = std::env::current_exe().map_err(|e| {
                Falha::nova(
                    codigo::FALHA,
                    trf!(
                        "could not find the binary itself: {e}",
                        "não achei o próprio binário: {e}"
                    ),
                )
            })?;
            argos_sessao::subir(&c, &prog).map_err(|m| Falha::nova(codigo::SUPERVISOR, m))?;
            Ok(tentar()?)
        }
        r => Ok(r?),
    }
}

/// Does this CLI run inside an agent? For what it does without the supervisor: write a squad, stop it. The supervisor
/// says, by the process; without an answer, the environment of the agents does.
pub fn inside_an_agent() -> bool {
    // `argos stop` asks this too, and must not wait long for a supervisor that does not answer.
    connect_within(false, Duration::from_secs(2))
        .ok()
        .and_then(|c| c.inside)
        .unwrap_or_else(|| std::env::var_os(argos_sessao::ENV_SESSAO).is_some())
}

/// Texto do argumento; `-` lê a entrada padrão.
pub fn texto_ou_stdin(t: &str) -> Result<String, Falha> {
    if t != "-" {
        return Ok(t.to_owned());
    }
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).map_err(|e| {
        Falha::nova(
            codigo::FALHA,
            trf!(
                "could not read the input: {e}",
                "não deu para ler a entrada: {e}"
            ),
        )
    })?;
    Ok(s.trim_end_matches('\n').to_owned())
}

/// As sessões do supervisor.
pub fn sessoes(c: &mut Conexao) -> Result<Vec<ResumoSessao>, Falha> {
    match c.pedir(CorpoPedido::ListarSessoes)? {
        CorpoServidor::Sessoes { sessoes } => Ok(sessoes),
        outro => Err(inesperada(&outro)),
    }
}

pub fn inesperada(c: &CorpoServidor) -> Falha {
    Falha::nova(
        codigo::FALHA,
        trf!(
            "unexpected answer from the supervisor: {c:?}",
            "resposta inesperada do supervisor: {c:?}"
        ),
    )
}

/// Acha um agente: id exato, nome exato (sem caixa), começo do id ou começo do nome. Com empate, vale o vivo.
pub fn achar<'a>(lista: &'a [ResumoSessao], q: &str) -> Result<&'a ResumoSessao, Falha> {
    let q = q.trim();
    let ql = q.to_lowercase();
    let regras: [&dyn Fn(&ResumoSessao) -> bool; 4] = [
        &|s| s.sessao == q,
        &|s| s.nome.to_lowercase() == ql,
        &|s| s.sessao.starts_with(q),
        &|s| s.nome.to_lowercase().starts_with(&ql),
    ];
    for r in regras {
        let achados: Vec<&ResumoSessao> = lista.iter().filter(|s| r(s)).collect();
        let vivos: Vec<&&ResumoSessao> = achados
            .iter()
            .filter(|s| !s.estado.estado.terminal())
            .collect();
        match (achados.len(), vivos.len()) {
            (0, _) => continue,
            (1, _) => return Ok(achados[0]),
            (_, 1) => return Ok(vivos[0]),
            _ => {
                let nomes: Vec<String> = achados
                    .iter()
                    .map(|s| format!("{} ({})", s.nome, s.sessao))
                    .collect();
                return Err(Falha::nova(
                    codigo::USO,
                    trf!(
                        "`{q}` matches more than one agent: {}",
                        "`{q}` serve a mais de um agente: {}",
                        nomes.join(", ")
                    ),
                ));
            }
        }
    }
    Err(Falha::nova(
        codigo::NAO_ACHOU,
        trf!(
            "There is no agent `{q}`; see `argos list`",
            "Não há agente `{q}`; veja `argos list`"
        ),
    ))
}

/// Conecta (sem subir) e acha o agente.
pub fn conectar_e_achar(q: &str, subir: bool) -> Result<(Conexao, ResumoSessao), Falha> {
    let mut c = conectar(subir)?;
    let l = sessoes(&mut c)?;
    let s = achar(&l, q)?.clone();
    Ok((c, s))
}

/// "12 s", "3 min", "2 h", "4 d".
pub fn ha(ms: i64) -> String {
    let s = (ms / 1000).max(0);
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min", s / 60),
        3600..86_400 => format!("{} h", s / 3600),
        _ => format!("{} d", s / 86_400),
    }
}

/// "US$ 0.25", or "US$ 0,25" in Portuguese.
pub fn dolares(v: f64) -> String {
    format!("US$ {}", argos_core::decimal(v, 2))
}

/// A palavra do estado, com a pendência e "(inferido)".
pub fn palavra_do_estado(e: &argos_core::estado::EstadoAgente) -> String {
    let mut p = e.estado.palavra().to_owned();
    if let Estado::EsperandoVoce { pendencia } = &e.estado {
        p.push_str(&format!(" ({})", pendencia.tipo.nome()));
    }
    if e.trocando.is_some() {
        p.push_str(tr(" · switching model", " · trocando modelo"));
    }
    if e.inferido {
        p.push_str(tr(" (inferred)", " (inferido)"));
    }
    p
}

/// Tabela de texto simples: colunas alinhadas, a última livre.
pub fn tabela(cabecalho: &[&str], linhas: &[Vec<String>]) -> String {
    let n = cabecalho.len();
    let mut larg: Vec<usize> = cabecalho.iter().map(|c| c.chars().count()).collect();
    for l in linhas {
        for (i, c) in l.iter().enumerate().take(n.saturating_sub(1)) {
            larg[i] = larg[i].max(c.chars().count());
        }
    }
    let fmt = |cel: &[String]| {
        let mut s = String::new();
        for (i, c) in cel.iter().enumerate() {
            if i + 1 < n {
                s.push_str(c);
                s.push_str(&" ".repeat(larg[i] - c.chars().count() + 2));
            } else {
                s.push_str(c);
            }
        }
        s.trim_end().to_owned()
    };
    let mut out = fmt(&cabecalho
        .iter()
        .map(|c| (*c).to_owned())
        .collect::<Vec<_>>());
    for l in linhas {
        out.push('\n');
        out.push_str(&fmt(l));
    }
    out
}

/// JSON bonito na saída.
pub fn imprimir_json<T: serde::Serialize>(v: &T) -> Resultado {
    let t = serde_json::to_string_pretty(v)
        .map_err(|e| Falha::nova(codigo::FALHA, format!("JSON: {e}")))?;
    println!("{t}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use argos_core::estado::{EstadoAgente, Fonte};

    fn s(id: &str, nome: &str, vivo: bool) -> ResumoSessao {
        ResumoSessao {
            sessao: id.into(),
            nome: nome.into(),
            adaptador: "shell".into(),
            dir: "/x".into(),
            projeto: None,
            convocacao: None,
            sessao_agente: None,
            pid: None,
            inicio_ms: 0,
            estado: EstadoAgente {
                estado: if vivo {
                    Estado::Ocioso
                } else {
                    Estado::Encerrado { motivo: "x".into() }
                },
                fonte: Fonte::Saida,
                inferido: false,
                desde_ms: 0,
                ultimo_sinal_ms: 0,
                modelo: None,
                custo_usd: None,
                contexto: None,
                trocando: None,
                avisos: vec![],
            },
            dispensando_ate_ms: None,
            coordenador: false,
            teste: false,
        }
    }

    #[test]
    fn acha_por_id_nome_e_prefixo_e_prefere_o_vivo() {
        let l = vec![
            s("a1b2c3d4", "Shell 1", false),
            s("a1ffffff", "Shell 1", true),
            s("99999999", "Revisor", true),
        ];
        assert_eq!(achar(&l, "a1b2c3d4").unwrap().sessao, "a1b2c3d4");
        assert_eq!(achar(&l, "shell 1").unwrap().sessao, "a1ffffff");
        assert_eq!(achar(&l, "rev").unwrap().sessao, "99999999");
        assert_eq!(achar(&l, "zzz").unwrap_err().codigo, codigo::NAO_ACHOU);
        let l = vec![s("a1", "x", true), s("a2", "y", true)];
        assert_eq!(achar(&l, "a").unwrap_err().codigo, codigo::USO);
    }

    #[test]
    fn formatos_em_pt_br() {
        assert_eq!(ha(12_400), "12 s");
        assert_eq!(ha(180_000), "3 min");
        assert_eq!(dolares(0.254), "US$ 0,25");
        let t = tabela(
            &["A", "B", "C"],
            &[vec!["x".into(), "yyy".into(), "fim livre".into()]],
        );
        assert_eq!(t, "A  B    C\nx  yyy  fim livre");
    }

    #[test]
    fn erro_do_supervisor_vira_codigo() {
        let f: Falha = ErroCliente::Servidor {
            codigo: CodigoErro::JanelaVencida,
            mensagem: "x".into(),
        }
        .into();
        assert_eq!(f.codigo, codigo::RECUSADO);
        let f: Falha = ErroCliente::SemSupervisor.into();
        assert_eq!(f.codigo, codigo::SUPERVISOR);
        assert!(f.mensagem.contains("argos serve"));
    }
}
