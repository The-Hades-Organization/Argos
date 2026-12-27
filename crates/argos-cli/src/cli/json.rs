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
        "alvo",
        "target",
        &[
            ("agente", "agent"),
            ("projeto", "project"),
            ("convocacao", "summons"),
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
    use argos_core::proposta::{AlvoEnquadrar, Proposta};
    use argos_core::squad::Escopo;

    fn coded<T: serde::Serialize>(v: &T) -> Value {
        let mut v = serde_json::to_value(v).unwrap();
        add_codes(&mut v);
        v
    }

    /// The values, next to an exhaustive `match`: a new variant does not compile until it is listed here, and then
    /// needs its code.
    macro_rules! every {
        ($t:ty: $($p:pat => $v:expr),+ $(,)?) => {{
            fn _exhaustive(v: &$t) {
                match v { $($p => {})+ }
            }
            vec![$($v),+]
        }};
    }

    #[test]
    fn every_value_has_a_code() {
        let has = |v: Value, name: &str| assert!(v[name].is_string(), "{name}: {v}");
        let x = || "x".to_owned();
        for v in every!(Estado:
            Estado::Iniciando => Estado::Iniciando,
            Estado::Trabalhando => Estado::Trabalhando,
            Estado::Ocioso => Estado::Ocioso,
            Estado::EsperandoVoce { .. } => Estado::EsperandoVoce {
                pendencia: Pendencia::padrao("p", TipoPendencia::Permissao, "x", 0, true),
            },
            Estado::Erro { .. } => Estado::Erro { motivo: x() },
            Estado::Encerrado { .. } => Estado::Encerrado { motivo: x() },
        ) {
            has(coded(&v), "state");
        }
        for v in every!(Fonte:
            Fonte::Saida => Fonte::Saida,
            Fonte::Tela => Fonte::Tela,
            Fonte::Sessao => Fonte::Sessao,
            Fonte::Evento => Fonte::Evento,
            Fonte::Processo => Fonte::Processo,
        ) {
            has(coded(&serde_json::json!({ "fonte": v })), "source");
        }
        for v in every!(TipoPendencia:
            TipoPendencia::Permissao => TipoPendencia::Permissao,
            TipoPendencia::Pergunta => TipoPendencia::Pergunta,
            TipoPendencia::Plano => TipoPendencia::Plano,
            TipoPendencia::Proposta => TipoPendencia::Proposta,
        ) {
            has(coded(&Pendencia::padrao("p", v, "x", 0, true)), "kind");
        }
        for v in every!(Escolha:
            Escolha::Permitir => Escolha::Permitir,
            Escolha::Sempre => Escolha::Sempre,
            Escolha::Negar => Escolha::Negar,
            Escolha::Opcao(_) => Escolha::Opcao(1),
            Escolha::Texto(_) => Escolha::Texto(x()),
            Escolha::AprovarPlano => Escolha::AprovarPlano,
            Escolha::PedirMudanca(_) => Escolha::PedirMudanca(x()),
            Escolha::RecusarPlano => Escolha::RecusarPlano,
            Escolha::Aceitar => Escolha::Aceitar,
            Escolha::Mudar(_) => Escolha::Mudar(x()),
            Escolha::Cancelar => Escolha::Cancelar,
        ) {
            has(coded(&v), "choice");
        }
        for v in every!(AlvoEnquadrar:
            AlvoEnquadrar::Agente(_) => AlvoEnquadrar::Agente(x()),
            AlvoEnquadrar::Projeto(_) => AlvoEnquadrar::Projeto(x()),
            AlvoEnquadrar::Convocacao(_) => AlvoEnquadrar::Convocacao(x()),
        ) {
            has(coded(&v), "target");
        }
        for v in every!(Escopo:
            Escopo::Global => Escopo::Global,
            Escopo::Projeto => Escopo::Projeto,
        ) {
            has(coded(&serde_json::json!({ "escopo": v })), "scope");
        }
        for v in every!(Proposta:
            Proposta::Recrutar { .. } => Proposta::Recrutar {
                agentes: Vec::new(),
                custo_estimado_usd: None,
            },
            Proposta::Dispensar { .. } => Proposta::Dispensar { sessoes: Vec::new() },
            Proposta::SalvarSquad { .. } => Proposta::SalvarSquad {
                escopo: Escopo::Global,
                id: x(),
                manifesto: x(),
                briefs: Default::default(),
                revisao_base: None,
            },
            Proposta::Convocar { .. } => Proposta::Convocar {
                squad: x(),
                tarefa: x(),
                dir: x(),
                branch: None,
                referencias: Vec::new(),
            },
            Proposta::Enquadrar { .. } => Proposta::Enquadrar {
                alvo: AlvoEnquadrar::Projeto(x()),
            },
        ) {
            has(coded(&v), "action");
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
