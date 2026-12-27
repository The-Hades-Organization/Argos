//! `--json`: what the commands print for programs.
//!
//! The keys and values that existed before 1.0 are in Portuguese and stay as they are. Next to each value that names
//! a state or a kind goes a code in English, under an English key, which does not change with the language either. What
//! is meant for people (`motivo`, `resumo`, `rotulo`, `mensagem`) follows the language and has no code of its own.

use serde_json::{Map, Value};

use super::{Falha, Resultado, codigo};

type Codes = &'static [(&'static str, &'static str)];

/// (key, key of the code, codes).
const CODES: &[(&str, &str, Codes)] = &[
    (
        "estado",
        "state",
        &[
            ("iniciando", "starting"),
            ("trabalhando", "working"),
            ("ocioso", "idle"),
            ("esperando_voce", "waiting"),
            ("erro", "error"),
            ("encerrado", "ended"),
            ("ativo", "active"),
            ("aposentado", "retired"),
        ],
    ),
    (
        "fonte",
        "source",
        &[
            ("saida", "output"),
            ("tela", "screen"),
            ("sessao", "session"),
            ("evento", "event"),
            ("processo", "process"),
        ],
    ),
    (
        "tipo",
        "kind",
        &[
            ("permissao", "permission"),
            ("pergunta", "question"),
            ("plano", "plan"),
            ("proposta", "proposal"),
        ],
    ),
    (
        "escolha",
        "choice",
        &[
            ("permitir", "allow"),
            ("sempre", "always"),
            ("negar", "deny"),
            ("opcao", "option"),
            ("texto", "text"),
            ("aprovar_plano", "approve_plan"),
            ("pedir_mudanca", "ask_for_changes"),
            ("recusar_plano", "decline_plan"),
            ("aceitar", "accept"),
            ("mudar", "change"),
            ("cancelar", "cancel"),
        ],
    ),
    (
        "acao",
        "action",
        &[
            ("recrutar", "recruit"),
            ("dispensar", "dismiss"),
            ("salvar_squad", "save_squad"),
            ("convocar", "summon"),
            ("enquadrar", "frame"),
        ],
    ),
    (
        "escopo",
        "scope",
        &[("global", "global"), ("projeto", "project")],
    ),
];

/// Puts the codes in every object. What the owner or an agent wrote (`briefs`) is not looked into.
fn add_codes(v: &mut Value) {
    match v {
        Value::Array(l) => l.iter_mut().for_each(add_codes),
        Value::Object(m) => {
            for (_, inner) in m.iter_mut().filter(|(k, _)| *k != "briefs") {
                add_codes(inner);
            }
            for (key, name, codes) in CODES {
                if let Some(code) = code_of(m, key, codes)
                    && !m.contains_key(*name)
                {
                    m.insert((*name).to_owned(), code.into());
                }
            }
        }
        _ => {}
    }
}

fn code_of(m: &Map<String, Value>, key: &str, codes: Codes) -> Option<&'static str> {
    let value = m.get(key)?.as_str()?;
    codes.iter().find(|(v, _)| *v == value).map(|(_, c)| *c)
}

/// Prints for programs, indented.
pub fn imprimir_json<T: serde::Serialize>(v: &T) -> Resultado {
    let text = serde_json::to_value(v)
        .and_then(|mut v| {
            add_codes(&mut v);
            serde_json::to_string_pretty(&v)
        })
        .map_err(|e| Falha::nova(codigo::FALHA, format!("JSON: {e}")))?;
    println!("{text}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use argos_core::estado::{Escolha, Estado, Fonte, Pendencia, TipoPendencia};
    use argos_core::proposta::Proposta;
    use argos_core::squad::Escopo;

    fn coded<T: serde::Serialize>(v: &T) -> Value {
        let mut v = serde_json::to_value(v).unwrap();
        add_codes(&mut v);
        v
    }

    /// A value added to one of these types without a code fails here.
    #[test]
    fn every_value_has_a_code() {
        let pending = Pendencia::padrao("p", TipoPendencia::Permissao, "x", 0, true);
        for s in [
            Estado::Iniciando,
            Estado::Trabalhando,
            Estado::Ocioso,
            Estado::EsperandoVoce { pendencia: pending },
            Estado::Erro { motivo: "x".into() },
            Estado::Encerrado { motivo: "x".into() },
        ] {
            assert!(coded(&s)["state"].is_string(), "{s:?}");
        }
        for f in [
            Fonte::Saida,
            Fonte::Tela,
            Fonte::Sessao,
            Fonte::Evento,
            Fonte::Processo,
        ] {
            assert!(
                coded(&serde_json::json!({ "fonte": f }))["source"].is_string(),
                "{f:?}"
            );
        }
        for k in [
            TipoPendencia::Permissao,
            TipoPendencia::Pergunta,
            TipoPendencia::Plano,
            TipoPendencia::Proposta,
        ] {
            assert!(
                coded(&Pendencia::padrao("p", k, "x", 0, true))["kind"].is_string(),
                "{k:?}"
            );
        }
        for c in [
            Escolha::Permitir,
            Escolha::Sempre,
            Escolha::Negar,
            Escolha::Opcao(1),
            Escolha::Texto("x".into()),
            Escolha::AprovarPlano,
            Escolha::PedirMudanca("x".into()),
            Escolha::RecusarPlano,
            Escolha::Aceitar,
            Escolha::Mudar("x".into()),
            Escolha::Cancelar,
        ] {
            assert!(coded(&c)["choice"].is_string(), "{c:?}");
        }
        for s in [Escopo::Global, Escopo::Projeto] {
            assert!(
                coded(&serde_json::json!({ "escopo": s }))["scope"].is_string(),
                "{s:?}"
            );
        }
    }

    #[test]
    fn a_proposal_keeps_what_it_had_and_gains_codes() {
        let p = Proposta::SalvarSquad {
            escopo: Escopo::Projeto,
            id: "s".into(),
            manifesto: String::new(),
            briefs: [("estado".to_owned(), "ocioso".to_owned())].into(),
            revisao_base: None,
        };
        let before = serde_json::to_value(&p).unwrap();
        let v = coded(&p);
        assert_eq!(v["action"], "save_squad");
        assert_eq!(v["scope"], "project");
        assert_eq!(v["briefs"], before["briefs"], "a role with that name");
        for (k, old) in before.as_object().unwrap() {
            assert_eq!(&v[k], old, "{k}");
        }
    }
}
