//! Responder, mandar prompt e pedir troca de modelo: o que mandar ao PTY, pelo contrato do adaptador.
//!
//! O núcleo só produz os bytes (e o arquivo, no modo `arquivo`); quem escreve no PTY é o supervisor.

use crate::lang::tr;
use crate::trf;
use std::fmt;
use std::path::PathBuf;

use hades_core::journal::{JournalEvent, Source, SourceFields, event_of_source};

use crate::adaptador::molde::Valores;
use crate::adaptador::{Adaptador, MandarPrompt, PedirTroca};
use crate::estado::{Escolha, Pendencia, TipoPendencia};

/// Marcador de início de colagem (bracketed paste).
pub const COLAGEM_INICIO: &[u8] = b"\x1b[200~";
/// Marcador de fim de colagem.
pub const COLAGEM_FIM: &[u8] = b"\x1b[201~";

/// Uma ação sobre o agente, em ordem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Envio {
    /// Bytes para o PTY.
    Bytes(Vec<u8>),
    /// Gravar `conteudo` em `caminho` antes dos próximos envios.
    Arquivo { caminho: PathBuf, conteudo: String },
    /// Recriar o processo com estes argumentos a mais (modo `argumento`).
    Recriar { argumentos: Vec<String> },
}

/// Por que não deu para responder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroResponder {
    /// A escolha não serve ao tipo da pendência.
    TipoErrado {
        pendencia: TipoPendencia,
        escolha: TipoPendencia,
    },
    /// O adaptador não declara esta resposta.
    NaoDeclarado(String),
    /// Opção fora da lista.
    OpcaoInexistente(u32),
    /// Texto vazio onde se pede texto.
    TextoVazio,
}

impl fmt::Display for ErroResponder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroResponder::TipoErrado { pendencia, escolha } => write!(
                f,
                "{}",
                trf!(
                    "the request is a {}, and the answer is for a {}",
                    "a pendência é de {}, e a resposta é de {}",
                    pendencia.nome(),
                    escolha.nome()
                )
            ),
            ErroResponder::NaoDeclarado(o) => write!(
                f,
                "{}",
                trf!(
                    "the adapter does not declare {o}",
                    "o adaptador não declara {o}"
                )
            ),
            ErroResponder::OpcaoInexistente(n) => {
                write!(f, "{}", trf!("there is no option {n}", "não há opção {n}"))
            }
            ErroResponder::TextoVazio => f.write_str(tr(
                "write the text before sending",
                "escreva o texto antes de enviar",
            )),
        }
    }
}

impl std::error::Error for ErroResponder {}

fn sem_marcadores(texto: &str) -> Vec<u8> {
    let mut b = texto.as_bytes().to_vec();
    for m in [COLAGEM_INICIO, COLAGEM_FIM] {
        while let Some(i) = b.windows(m.len()).position(|w| w == m) {
            b.drain(i..i + m.len());
        }
    }
    b
}

/// O que mandar para que `texto` chegue ao agente como prompt. Texto multilinha é preservado: no modo `colar`, vai
/// inteiro entre os marcadores de colagem (e marcadores dentro do texto são removidos); depois vem a tecla de envio.
pub fn mandar_prompt(
    a: &Adaptador,
    texto: &str,
    valores: &Valores<'_>,
) -> Result<Vec<Envio>, ErroResponder> {
    if texto.trim().is_empty() {
        return Err(ErroResponder::TextoVazio);
    }
    let modo = a.mandar_prompt.as_ref().ok_or_else(|| {
        ErroResponder::NaoDeclarado(tr("how to send a prompt", "como mandar prompt").into())
    })?;
    Ok(match modo {
        MandarPrompt::Colar { enviar } => {
            let mut b = COLAGEM_INICIO.to_vec();
            b.extend(sem_marcadores(texto));
            b.extend_from_slice(COLAGEM_FIM);
            b.extend(enviar.bytes(valores));
            vec![Envio::Bytes(b)]
        }
        MandarPrompt::Digitar { enviar } => {
            let mut b = sem_marcadores(texto);
            b.extend(enviar.bytes(valores));
            vec![Envio::Bytes(b)]
        }
        MandarPrompt::Arquivo {
            caminho,
            aviso,
            enviar,
        } => {
            let arq = caminho.expandir(valores);
            let mut v = valores.clone();
            v.insert("arquivo", arq.clone());
            let mut b = aviso.expandir(&v).into_bytes();
            b.extend(enviar.bytes(&v));
            vec![
                Envio::Arquivo {
                    caminho: PathBuf::from(arq),
                    conteudo: texto.to_owned(),
                },
                Envio::Bytes(b),
            ]
        }
        MandarPrompt::Argumento { argumentos } => {
            let mut v = valores.clone();
            v.insert("texto", texto.to_owned());
            vec![Envio::Recriar {
                argumentos: argumentos.iter().map(|m| m.expandir(&v)).collect(),
            }]
        }
    })
}

/// Quem respondeu o quê, para o diário.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventoRespondido {
    /// Quem respondeu (`dono`, `dono pela CLI`).
    pub quem: String,
    /// Nome do agente.
    pub agente: String,
    /// Sessão do agente, quando conhecida.
    pub sessao: String,
    pub tipo: TipoPendencia,
    pub pendencia: String,
    pub escolha: String,
    pub cwd: String,
}

/// `kind` do diário para respostas.
pub const KIND_RESPONDIDO: &str = "argos.respondido";

impl EventoRespondido {
    /// Linha do diário (fonte `orch`, `kind` [`KIND_RESPONDIDO`]); o resumo passa pelo mascaramento do Hades-Core.
    pub fn para_diario(&self, agora_ms: i64) -> JournalEvent {
        let resumo = trf!(
            "{} answered {} ({}): {}",
            "{} respondeu {} ({}): {}",
            self.quem,
            self.tipo.nome(),
            self.pendencia,
            self.escolha
        );
        event_of_source(
            Source::Orch,
            KIND_RESPONDIDO,
            &resumo,
            SourceFields {
                agent: Some(self.agente.clone()),
                session: Some(self.sessao.clone()),
                cwd: Some(self.cwd.clone()),
                decision: None,
            },
            agora_ms,
        )
    }
}

/// Resultado de responder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resposta {
    /// O que mandar ao agente, em ordem (vazio para Aceitar e Cancelar proposta).
    pub envios: Vec<Envio>,
    /// Proposta aceita: o Argos executa a ação agora.
    pub executar_proposta: bool,
    /// Proposta cancelada: nada se executa.
    pub cancelar_proposta: bool,
    pub evento: EventoRespondido,
}

/// Quem é o agente, para o evento.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuemResponde {
    pub quem: String,
    pub agente: String,
    pub sessao: String,
    pub cwd: String,
}

fn teclas(
    t: Option<&crate::adaptador::Teclas>,
    o_que: &str,
    v: &Valores<'_>,
) -> Result<Vec<Envio>, ErroResponder> {
    let t = t.ok_or_else(|| ErroResponder::NaoDeclarado(o_que.into()))?;
    Ok(vec![Envio::Bytes(t.bytes(v))])
}

/// Traduz a escolha do dono numa pendência em envios ao PTY e no evento "respondido".
pub fn responder(
    a: &Adaptador,
    p: &Pendencia,
    escolha: &Escolha,
    quem: &QuemResponde,
    valores: &Valores<'_>,
) -> Result<Resposta, ErroResponder> {
    if escolha.tipo() != p.tipo {
        return Err(ErroResponder::TipoErrado {
            pendencia: p.tipo,
            escolha: escolha.tipo(),
        });
    }
    let r = a.responder.clone().unwrap_or_default();
    let perm = r.permissao.as_ref();
    let plano = r.plano.as_ref();
    let mut executar_proposta = false;
    let mut cancelar_proposta = false;
    let envios = match escolha {
        Escolha::Permitir => teclas(
            perm.map(|x| &x.permitir),
            tr("how to allow", "como permitir"),
            valores,
        )?,
        Escolha::Sempre => teclas(
            perm.and_then(|x| x.sempre.as_ref()),
            tr("\"always in this project\"", "\"sempre neste projeto\""),
            valores,
        )?,
        Escolha::Negar => teclas(
            perm.map(|x| &x.negar),
            tr("how to deny", "como negar"),
            valores,
        )?,
        Escolha::Opcao(n) => {
            if !p.opcoes.is_empty() && !p.opcoes.iter().any(|o| o.escolha == Escolha::Opcao(*n)) {
                return Err(ErroResponder::OpcaoInexistente(*n));
            }
            match p.cursor {
                Some(cursor) => {
                    let cursor = u32::from(cursor);
                    let m = r
                        .pergunta
                        .as_ref()
                        .and_then(|x| x.menu.as_ref())
                        .ok_or_else(|| {
                            ErroResponder::NaoDeclarado(
                                tr(
                                    "how to move in a cursor menu",
                                    "como andar num menu de cursor",
                                )
                                .into(),
                            )
                        })?;
                    let passo = if *n >= cursor { &m.abaixo } else { &m.acima };
                    let mut b = Vec::new();
                    for _ in 0..n.abs_diff(cursor) {
                        b.extend(passo.bytes(valores));
                    }
                    b.extend(m.confirmar.bytes(valores));
                    vec![Envio::Bytes(b)]
                }
                None => {
                    let mut v = valores.clone();
                    v.insert("n", n.to_string());
                    teclas(
                        r.pergunta.as_ref().and_then(|x| x.opcao.as_ref()),
                        tr("how to choose an option", "como escolher uma opção"),
                        &v,
                    )?
                }
            }
        }
        Escolha::Texto(t) => {
            if !p.aceita_texto || r.pergunta.as_ref().is_some_and(|x| !x.texto) {
                return Err(ErroResponder::NaoDeclarado(
                    tr("an answer in text", "resposta em texto").into(),
                ));
            }
            mandar_prompt(a, t, valores)?
        }
        Escolha::AprovarPlano => teclas(
            plano.map(|x| &x.aprovar),
            tr("how to approve a plan", "como aprovar plano"),
            valores,
        )?,
        Escolha::RecusarPlano => teclas(
            plano.map(|x| &x.recusar),
            tr("how to decline a plan", "como recusar plano"),
            valores,
        )?,
        Escolha::PedirMudanca(t) => {
            if t.trim().is_empty() {
                return Err(ErroResponder::TextoVazio);
            }
            let mut e = teclas(
                plano.and_then(|x| x.mudar.as_ref()),
                tr(
                    "how to ask for changes in the plan",
                    "como pedir mudança no plano",
                ),
                valores,
            )?;
            e.extend(mandar_prompt(a, t, valores)?);
            e
        }
        Escolha::Aceitar => {
            executar_proposta = true;
            Vec::new()
        }
        Escolha::Cancelar => {
            cancelar_proposta = true;
            Vec::new()
        }
        Escolha::Mudar(t) => mandar_prompt(a, t, valores)?,
    };
    Ok(Resposta {
        envios,
        executar_proposta,
        cancelar_proposta,
        evento: EventoRespondido {
            quem: quem.quem.clone(),
            agente: quem.agente.clone(),
            sessao: quem.sessao.clone(),
            tipo: p.tipo,
            pendencia: p.resumo.clone(),
            escolha: escolha.descricao(),
            cwd: quem.cwd.clone(),
        },
    })
}

/// Como pedir a troca de modelo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PedidoTroca {
    /// Mandar estes envios ao PTY e esperar a confirmação (estado "trocando").
    Envios(Vec<Envio>),
    /// Encerrar e recrutar de novo retomando a sessão com o modelo novo.
    Retomar,
}

/// Traduz "Trocar modelo" pelo contrato. Erro traz o motivo para o botão desabilitado.
pub fn pedir_troca(
    a: &Adaptador,
    modelo: &str,
    valores: &Valores<'_>,
) -> Result<PedidoTroca, String> {
    let t = a
        .trocar_modelo
        .as_ref()
        .ok_or_else(|| a.motivo_sem_troca().unwrap_or_default().to_owned())?;
    if modelo.trim().is_empty() {
        return Err(tr("Choose the model", "Escolha o modelo").into());
    }
    let mut v = valores.clone();
    v.insert("modelo", modelo.to_owned());
    match &t.pedir {
        PedirTroca::Comando { comando } => mandar_prompt(a, &comando.expandir(&v), &v)
            .map(PedidoTroca::Envios)
            .map_err(|e| e.to_string()),
        PedirTroca::Teclas { teclas } => {
            Ok(PedidoTroca::Envios(vec![Envio::Bytes(teclas.bytes(&v))]))
        }
        PedirTroca::Retomar => Ok(PedidoTroca::Retomar),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptador::{FABRICA, carregar};

    fn fab(id: &str) -> Adaptador {
        carregar(FABRICA.iter().find(|(i, _)| *i == id).unwrap().1).unwrap()
    }

    fn bytes(e: &[Envio]) -> Vec<u8> {
        e.iter()
            .flat_map(|x| match x {
                Envio::Bytes(b) => b.clone(),
                _ => Vec::new(),
            })
            .collect()
    }

    #[test]
    fn colar_entre_marcadores_preserva_multilinha_e_tira_marcador_injetado() {
        let e = mandar_prompt(&fab("claude-code"), "a\nb\x1b[201~c", &Valores::new()).unwrap();
        assert_eq!(bytes(&e), b"\x1b[200~a\nbc\x1b[201~\r");
        assert_eq!(
            mandar_prompt(&fab("claude-code"), "  \n", &Valores::new()),
            Err(ErroResponder::TextoVazio)
        );
    }

    #[test]
    fn digitar_no_shell() {
        let e = mandar_prompt(&fab("shell"), "ls -la", &Valores::new()).unwrap();
        assert_eq!(bytes(&e), b"ls -la\r");
    }

    #[test]
    fn modo_arquivo_grava_e_avisa() {
        let a = carregar(
            "contrato = 1\n[identidade]\nid = \"t\"\nnome = \"T\"\n[iniciar]\nprograma = \"x\"\n[mandar_prompt]\nmodo = \"arquivo\"\ncaminho = \"{dir}/.prompt.md\"\naviso = \"Leia {arquivo}\"\n",
        )
        .unwrap();
        let mut v = Valores::new();
        v.insert("dir", "/p".into());
        let e = mandar_prompt(&a, "texto\nlongo", &v).unwrap();
        assert_eq!(
            e,
            vec![
                Envio::Arquivo {
                    caminho: PathBuf::from("/p/.prompt.md"),
                    conteudo: "texto\nlongo".into()
                },
                Envio::Bytes(b"Leia /p/.prompt.md\r".to_vec())
            ]
        );
    }

    fn quem() -> QuemResponde {
        QuemResponde {
            quem: "dono".into(),
            agente: "rev-1".into(),
            sessao: "s1".into(),
            cwd: "/p".into(),
        }
    }

    #[test]
    fn permissao_pelas_teclas_do_adaptador_e_evento() {
        let a = fab("codex");
        let p = Pendencia::padrao("p1", TipoPendencia::Permissao, "Bash: rm", 0, true);
        let r = responder(&a, &p, &Escolha::Sempre, &quem(), &Valores::new()).unwrap();
        assert_eq!(bytes(&r.envios), b"a");
        let ev = r.evento.para_diario(1_000);
        assert_eq!(ev.kind, KIND_RESPONDIDO);
        assert_eq!(ev.agent, "rev-1");
        assert_eq!(
            ev.summary,
            "dono respondeu permissão (Bash: rm): sempre neste projeto"
        );
        let g = fab("gemini");
        assert_eq!(
            responder(&g, &p, &Escolha::Sempre, &quem(), &Valores::new()),
            Err(ErroResponder::NaoDeclarado(
                "\"sempre neste projeto\"".into()
            ))
        );
        assert!(matches!(
            responder(&a, &p, &Escolha::AprovarPlano, &quem(), &Valores::new()),
            Err(ErroResponder::TipoErrado { .. })
        ));
    }

    #[test]
    fn pergunta_por_numero_ou_texto() {
        let a = fab("claude-code");
        let mut p = Pendencia::padrao("p1", TipoPendencia::Pergunta, "Confia?", 0, false);
        p.opcoes = vec![crate::estado::Opcao {
            rotulo: "Sim".into(),
            escolha: Escolha::Opcao(1),
        }];
        let r = responder(&a, &p, &Escolha::Opcao(1), &quem(), &Valores::new()).unwrap();
        assert_eq!(bytes(&r.envios), b"1");
        assert_eq!(
            responder(&a, &p, &Escolha::Opcao(4), &quem(), &Valores::new()),
            Err(ErroResponder::OpcaoInexistente(4))
        );
        let r = responder(
            &a,
            &p,
            &Escolha::Texto("sim".into()),
            &quem(),
            &Valores::new(),
        )
        .unwrap();
        assert_eq!(bytes(&r.envios), b"\x1b[200~sim\x1b[201~\r");
    }

    #[test]
    fn plano_mudanca_e_proposta() {
        let a = fab("claude-code");
        let p = Pendencia::padrao("p1", TipoPendencia::Plano, "Plano", 0, false);
        let r = responder(
            &a,
            &p,
            &Escolha::PedirMudanca("menos passos".into()),
            &quem(),
            &Valores::new(),
        )
        .unwrap();
        assert_eq!(bytes(&r.envios), b"3\x1b[200~menos passos\x1b[201~\r");
        let p = Pendencia::padrao("p2", TipoPendencia::Proposta, "Recrutar", 0, false);
        let r = responder(&a, &p, &Escolha::Aceitar, &quem(), &Valores::new()).unwrap();
        assert!(r.executar_proposta && r.envios.is_empty());
        let r = responder(&a, &p, &Escolha::Cancelar, &quem(), &Valores::new()).unwrap();
        assert!(r.cancelar_proposta && !r.executar_proposta);
    }

    #[test]
    fn troca_de_modelo_pelo_contrato() {
        let a = fab("claude-code");
        let PedidoTroca::Envios(e) = pedir_troca(&a, "sonnet", &Valores::new()).unwrap() else {
            panic!()
        };
        assert_eq!(bytes(&e), b"\x1b[200~/model sonnet\x1b[201~\r");
        assert_eq!(
            pedir_troca(&fab("shell"), "x", &Valores::new()).unwrap_err(),
            "O adaptador não declara como trocar o modelo"
        );
    }
}
