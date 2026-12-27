//! Parte Iniciar: monta o processo de um recruta (programa, argumentos, diretório, ambiente, sessão do agente).

use crate::trf;
use std::path::{Path, PathBuf};

use hades_core::Env;

use super::contrato::{Adaptador, PromptInicial, RefEnv};
use super::molde::{Molde, Valores};
use crate::caminhos::expandir_casa;
use crate::estado::dir_slug;
use crate::proposta::PedidoRecrutar;

/// O que o supervisor precisa para abrir o PTY do agente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessoAgente {
    pub programa: String,
    pub argumentos: Vec<String>,
    pub diretorio: PathBuf,
    /// Variáveis a acrescentar ao ambiente do supervisor (só as declaradas e presentes).
    pub env: Vec<(String, String)>,
    /// Id da sessão do agente, quando o Argos o fixou ou retoma.
    pub sessao: Option<String>,
    /// Prompt a mandar depois do primeiro sinal de pronto (modo `colar` do prompt inicial).
    pub prompt_depois: Option<String>,
}

/// Id novo de sessão do agente (UUID v4).
pub fn novo_id_sessao() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Valores dos marcadores comuns.
pub fn valores_base<'a>(
    env: &Env,
    dir: &Path,
    sessao: Option<&str>,
    modelo: Option<&str>,
    esforco: Option<&str>,
) -> Valores<'a> {
    let mut v = Valores::new();
    v.insert("casa", env.home().to_string_lossy().into_owned());
    v.insert("dir", dir.to_string_lossy().into_owned());
    v.insert("dir_slug", dir_slug(dir));
    if let Some(s) = sessao {
        v.insert("sessao", s.to_owned());
    }
    if let Some(m) = modelo {
        v.insert("modelo", m.to_owned());
    }
    if let Some(e) = esforco {
        v.insert("esforco", e.to_owned());
    }
    v
}

fn expandir_todos(ms: &[Molde], v: &Valores<'_>) -> Vec<String> {
    ms.iter().map(|m| m.expandir(v)).collect()
}

/// Monta o processo do recruta. Erro (em pt-BR, para a faixa) quando o pedido usa algo que o adaptador não declara.
pub fn montar_processo(
    a: &Adaptador,
    pedido: &PedidoRecrutar,
    env: &Env,
) -> Result<ProcessoAgente, String> {
    let dir = expandir_casa(&pedido.dir, env);
    let i = &a.iniciar;
    let sessao_decl = i.sessao.as_ref();
    let (sessao, args_sessao) = match &pedido.retomar_sessao {
        Some(s) => {
            let r = sessao_decl.map(|d| d.retomar.as_slice()).unwrap_or(&[]);
            if r.is_empty() {
                return Err(trf!(
                    "{} does not declare how to resume a session",
                    "{} não declara como retomar uma sessão",
                    a.identidade.nome
                ));
            }
            (Some(s.clone()), r.to_vec())
        }
        None => match sessao_decl.filter(|d| !d.fixar.is_empty()) {
            Some(d) => (Some(novo_id_sessao()), d.fixar.clone()),
            None => (None, Vec::new()),
        },
    };
    let mut v = valores_base(
        env,
        &dir,
        sessao.as_deref(),
        pedido.modelo.as_deref(),
        pedido.esforco.as_deref(),
    );
    let mut argumentos = expandir_todos(&i.argumentos, &v);
    argumentos.extend(expandir_todos(&args_sessao, &v));
    if pedido.modelo.is_some() {
        if i.argumentos_modelo.is_empty() {
            return Err(trf!(
                "{} does not declare how to choose the model",
                "{} não declara como escolher o modelo",
                a.identidade.nome
            ));
        }
        argumentos.extend(expandir_todos(&i.argumentos_modelo, &v));
    }
    if pedido.esforco.is_some() {
        if i.argumentos_esforco.is_empty() {
            return Err(trf!(
                "{} does not declare how to choose the effort",
                "{} não declara como escolher o esforço",
                a.identidade.nome
            ));
        }
        argumentos.extend(expandir_todos(&i.argumentos_esforco, &v));
    }
    let mut prompt_depois = None;
    if let Some(p) = pedido
        .prompt_inicial
        .as_ref()
        .filter(|p| !p.trim().is_empty())
    {
        match (&i.prompt_inicial, pedido.retomar_sessao.is_some()) {
            (Some(PromptInicial::Argumento { argumentos: ms }), false) => {
                v.insert("prompt_inicial", p.clone());
                argumentos.extend(expandir_todos(ms, &v));
            }
            _ if a.mandar_prompt.is_some() => prompt_depois = Some(p.clone()),
            _ => {
                return Err(trf!(
                    "{} does not declare how to take the first prompt",
                    "{} não declara como receber o prompt inicial",
                    a.identidade.nome
                ));
            }
        }
    }
    let mut envs = Vec::new();
    for (k, r) in &i.env {
        match r {
            RefEnv::De(origem) => {
                if let Some(val) = env.get_raw(origem) {
                    envs.push((k.clone(), val.to_owned()));
                }
            }
            RefEnv::Fixo(val) => envs.push((k.clone(), val.clone())),
        }
    }
    Ok(ProcessoAgente {
        programa: i.programa.clone(),
        argumentos,
        diretorio: PathBuf::from(i.diretorio.expandir(&v)),
        env: envs,
        sessao,
        prompt_depois,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptador::{FABRICA, carregar};

    fn fab(id: &str) -> Adaptador {
        carregar(FABRICA.iter().find(|(i, _)| *i == id).unwrap().1).unwrap()
    }

    #[test]
    fn claude_com_sessao_fixa_modelo_e_prompt_multilinha() {
        let env = Env::empty().with("HOME", "/h");
        let p = montar_processo(
            &fab("claude-code"),
            &PedidoRecrutar {
                adaptador: "claude-code".into(),
                dir: "~/proj".into(),
                prompt_inicial: Some("linha 1\nlinha 2".into()),
                modelo: Some("sonnet".into()),
                ..Default::default()
            },
            &env,
        )
        .unwrap();
        let s = p.sessao.clone().unwrap();
        assert_eq!(s.len(), 36);
        assert_eq!(
            p.argumentos,
            vec![
                "--session-id".to_string(),
                s,
                "--model".into(),
                "sonnet".into(),
                "linha 1\nlinha 2".into()
            ]
        );
        assert_eq!(p.diretorio, PathBuf::from("/h/proj"));
        assert!(p.prompt_depois.is_none());
    }

    #[test]
    fn retomar_sem_declaracao_e_erro_e_prompt_colado_depois() {
        let env = Env::empty().with("HOME", "/h");
        let pedido = PedidoRecrutar {
            adaptador: "shell".into(),
            dir: "/x".into(),
            retomar_sessao: Some("abc".into()),
            ..Default::default()
        };
        assert!(
            montar_processo(&fab("shell"), &pedido, &env)
                .unwrap_err()
                .contains("retomar")
        );
        let pedido = PedidoRecrutar {
            retomar_sessao: None,
            prompt_inicial: Some("ls".into()),
            ..pedido
        };
        let p = montar_processo(&fab("shell"), &pedido, &env).unwrap();
        assert_eq!(p.prompt_depois.as_deref(), Some("ls"));
        assert!(p.sessao.is_none());
        let pedido = PedidoRecrutar {
            modelo: Some("x".into()),
            ..pedido
        };
        assert!(montar_processo(&fab("shell"), &pedido, &env).is_err());
    }

    #[test]
    fn retomada_do_codex_e_env_por_referencia() {
        let mut a = fab("codex");
        a.iniciar
            .env
            .insert("OPENAI_API_KEY".into(), RefEnv::De("MINHA_CHAVE".into()));
        a.iniciar
            .env
            .insert("AUSENTE".into(), RefEnv::De("NAO_TEM".into()));
        let env = Env::empty().with("HOME", "/h").with("MINHA_CHAVE", "sk");
        let p = montar_processo(
            &a,
            &PedidoRecrutar {
                adaptador: "codex".into(),
                dir: "/x".into(),
                retomar_sessao: Some("r1".into()),
                prompt_inicial: Some("continue".into()),
                ..Default::default()
            },
            &env,
        )
        .unwrap();
        assert_eq!(p.argumentos, vec!["resume".to_string(), "r1".into()]);
        assert_eq!(p.prompt_depois.as_deref(), Some("continue"));
        assert_eq!(
            p.env,
            vec![("OPENAI_API_KEY".to_string(), "sk".to_string())]
        );
    }
}
