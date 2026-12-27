//! A tela Adaptadores sem gpui: do registro do `argos-core` para a lista (De fábrica e Seus), o contrato do
//! escolhido em oito partes só leitura, a faixa da recarga, o comando do editor e os passos do teste.

use argos_core::tr;
use argos_core::trf;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use argos_core::adaptador::{
    Adaptador, ConfirmarTroca, Diferenca, EntradaRegistro, Leitor, MandarPrompt, Origem, Parte,
    PedirTroca, PromptInicial, Recarga, RefEnv, Registro,
};

use crate::modelo::{
    EstadoDoAdaptador, EstadoDoPasso, FaixaVm, GrupoDeAdaptadores, ItemDeAdaptador,
    LinhaDoContrato, ParteDoContrato, PassoDoTeste, PassosDoTesteVm, SecaoDoContratoVm, TomDaFaixa,
    filtrar_adaptadores,
};

/// O que a tela sabe além do registro.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contexto {
    /// Vivos por tipo.
    pub vivos: BTreeMap<String, u32>,
    /// Tipo que o coordenador usa.
    pub coordenador: Option<String>,
    /// Tipos cujo programa não está no PATH (conferido fora da thread de UI).
    pub sem_programa: BTreeSet<String>,
    /// Tipo em teste agora.
    pub testando: Option<String>,
}

fn parte_do_app(p: Parte) -> ParteDoContrato {
    match p {
        Parte::Identidade => ParteDoContrato::Identidade,
        Parte::Iniciar => ParteDoContrato::Iniciar,
        Parte::MandarPrompt => ParteDoContrato::MandarPrompt,
        Parte::Comandos => ParteDoContrato::Comandos,
        Parte::LerEstado => ParteDoContrato::LerEstado,
        Parte::Responder => ParteDoContrato::Responder,
        Parte::CustoContexto => ParteDoContrato::CustoEContexto,
        Parte::TrocarModelo => ParteDoContrato::TrocarModelo,
    }
}

/// Um item da lista a partir de uma entrada do registro.
pub fn item(e: &EntradaRegistro, ctx: &Contexto) -> ItemDeAdaptador {
    let nome = e
        .adaptador
        .as_ref()
        .map(|a| a.identidade.nome.clone())
        .unwrap_or_else(|| e.id.clone());
    let estado = if ctx.testando.as_deref() == Some(e.id.as_str()) {
        EstadoDoAdaptador::Testando
    } else if e.erro.is_some() {
        EstadoDoAdaptador::NaoCarrega
    } else if e
        .adaptador
        .as_ref()
        .is_some_and(|a| a.contrato > argos_core::adaptador::CONTRATO_ATUAL)
    {
        EstadoDoAdaptador::ContratoMaisNovo
    } else if ctx.sem_programa.contains(&e.id) {
        EstadoDoAdaptador::ProgramaNaoEncontrado
    } else {
        EstadoDoAdaptador::Pronto
    };
    let mut i = ItemDeAdaptador::new(&nome, &e.id, estado);
    i.vivos = ctx.vivos.get(&e.id).copied().unwrap_or(0);
    i.nota = if matches!(e.origem, Origem::Usuario(_)) && e.tem_fabrica {
        Some(
            tr(
                "yours · replaces the built-in one",
                "seu · substitui o de fábrica",
            )
            .to_owned(),
        )
    } else if ctx.coordenador.as_deref() == Some(e.id.as_str()) {
        Some(tr("the coordinator uses it", "o coordenador usa").to_owned())
    } else {
        None
    };
    i
}

/// A lista em dois grupos, filtrada. "Seus" aparece mesmo vazio (o componente mostra o vazio dele).
pub fn grupos(r: &Registro, ctx: &Contexto, filtro: &str) -> Vec<GrupoDeAdaptadores> {
    let (mut fabrica, mut seus) = (Vec::new(), Vec::new());
    for e in r.entradas() {
        let i = item(e, ctx);
        match e.origem {
            Origem::Fabrica => fabrica.push(i),
            Origem::Usuario(_) => seus.push(i),
        }
    }
    let ordem = |v: &mut Vec<ItemDeAdaptador>| {
        // Os de fábrica na ordem da proposta; o shell por último.
        v.sort_by_key(|i| {
            let pos = argos_core::adaptador::FABRICA
                .iter()
                .position(|(id, _)| *id == i.id)
                .unwrap_or(usize::MAX);
            (i.id == "shell", pos, i.nome.to_lowercase())
        });
    };
    ordem(&mut fabrica);
    ordem(&mut seus);
    vec![
        GrupoDeAdaptadores {
            titulo: tr("Built-in", "De fábrica").to_owned(),
            itens: filtrar_adaptadores(&fabrica, filtro),
        },
        GrupoDeAdaptadores {
            titulo: tr("Yours", "Seus").to_owned(),
            itens: filtrar_adaptadores(&seus, filtro),
        },
    ]
}

/// Ids na ordem da lista (para `↑ ↓`).
pub fn ordem(grupos: &[GrupoDeAdaptadores]) -> Vec<String> {
    grupos
        .iter()
        .flat_map(|g| g.itens.iter().map(|i| i.id.clone()))
        .collect()
}

/// O próximo (ou anterior) na lista, a partir do escolhido.
pub fn vizinho(ordem: &[String], atual: Option<&str>, passo: i32) -> Option<String> {
    if ordem.is_empty() {
        return None;
    }
    let i = atual
        .and_then(|a| ordem.iter().position(|x| x == a))
        .map(|i| (i as i32 + passo).clamp(0, ordem.len() as i32 - 1) as usize)
        .unwrap_or(0);
    ordem.get(i).cloned()
}

fn mono(r: &str, v: impl Into<String>) -> LinhaDoContrato {
    LinhaDoContrato::new(r, &v.into(), true)
}

fn texto(r: &str, v: impl Into<String>) -> LinhaDoContrato {
    LinhaDoContrato::new(r, &v.into(), false)
}

fn com_fonte(mut l: LinhaDoContrato, f: &str) -> LinhaDoContrato {
    l.fonte = Some(f.to_owned());
    l
}

fn juntar(m: &[argos_core::adaptador::Molde]) -> String {
    m.iter().map(|x| x.fonte()).collect::<Vec<_>>().join(" ")
}

fn nome_leitor(l: Leitor) -> &'static str {
    match l {
        Leitor::ClaudeJsonl => "claude-jsonl",
        Leitor::CodexJsonl => "codex-jsonl",
    }
}

/// As oito partes do contrato do adaptador, em leitura.
pub fn secoes(a: &Adaptador) -> Vec<SecaoDoContratoVm> {
    let mut v = Vec::new();
    // 1. Identidade
    v.push(SecaoDoContratoVm::new(
        ParteDoContrato::Identidade,
        vec![
            mono("Id", a.id()),
            texto(tr("Name", "Nome"), a.identidade.nome.clone()),
            texto(tr("Contract", "Contrato"), a.contrato.to_string()),
        ],
    ));
    // 2. Iniciar
    let i = &a.iniciar;
    let mut comando = vec![i.programa.clone()];
    if let Some(s) = &i.sessao
        && !s.fixar.is_empty()
    {
        comando.push(juntar(&s.fixar));
    }
    if !i.argumentos.is_empty() {
        comando.push(juntar(&i.argumentos));
    }
    if let Some(PromptInicial::Argumento { argumentos }) = &i.prompt_inicial {
        comando.push(juntar(argumentos));
    }
    let mut ini = vec![
        mono(tr("Command", "Comando"), comando.join(" ")),
        mono(tr("Directory", "Diretório"), i.diretorio.fonte()),
    ];
    for (nome, r) in &i.env {
        ini.push(match r {
            RefEnv::De(de) if de == nome => com_fonte(
                mono(tr("Environment", "Ambiente"), nome.clone()),
                tr(
                    "from your environment, by name",
                    "do seu ambiente, por nome",
                ),
            ),
            RefEnv::De(de) => com_fonte(
                mono(tr("Environment", "Ambiente"), format!("{nome} ← {de}")),
                tr(
                    "from your environment, by name",
                    "do seu ambiente, por nome",
                ),
            ),
            RefEnv::Fixo(valor) => com_fonte(
                mono(tr("Environment", "Ambiente"), format!("{nome}={valor}")),
                tr("fixed value", "valor fixo"),
            ),
        });
    }
    if !i.modelos.is_empty() {
        ini.push(mono(tr("Models", "Modelos"), i.modelos.join(" · ")));
    }
    ini.push(mono(
        tr("Ready deadline", "Prazo de pronto"),
        format!("{} s", i.prazo_pronto_s),
    ));
    if let Some(s) = &i.sessao
        && !s.retomar.is_empty()
    {
        ini.push(mono(
            tr("Resume", "Retomar"),
            format!("{} {}", i.programa, juntar(&s.retomar)),
        ));
    }
    v.push(SecaoDoContratoVm::new(ParteDoContrato::Iniciar, ini));
    // 3. Mandar prompt
    let mp = match &a.mandar_prompt {
        Some(MandarPrompt::Colar { enviar }) => com_fonte(
            texto(
                tr("How", "Como"),
                trf!(
                    "paste between markers and {}",
                    "colar entre marcadores e {}",
                    tecla_legivel(enviar.fonte())
                ),
            ),
            tr("in the terminal", "no terminal"),
        ),
        Some(MandarPrompt::Digitar { enviar }) => com_fonte(
            texto(
                tr("How", "Como"),
                trf!("type and {}", "digitar e {}", tecla_legivel(enviar.fonte())),
            ),
            tr("in the terminal", "no terminal"),
        ),
        Some(MandarPrompt::Arquivo { caminho, aviso, .. }) => com_fonte(
            mono(
                tr("How", "Como"),
                format!("{} → {}", caminho.fonte(), aviso.fonte()),
            ),
            tr(
                "writes to a file and says so in the terminal",
                "grava num arquivo e avisa no terminal",
            ),
        ),
        Some(MandarPrompt::Argumento { argumentos }) => com_fonte(
            mono(tr("How", "Como"), juntar(argumentos)),
            tr(
                "recreates the process with the text",
                "recria o processo com o texto",
            ),
        ),
        None => com_fonte(
            texto(tr("How", "Como"), tr("paste and Enter", "colar e Enter")),
            tr("Argos default", "padrão do Argos"),
        ),
    };
    v.push(SecaoDoContratoVm::new(
        ParteDoContrato::MandarPrompt,
        vec![mp],
    ));
    // 4. Comandos
    let mut cmd = SecaoDoContratoVm::new(ParteDoContrato::Comandos, Vec::new());
    match &a.comandos {
        Some(c) if !c.nativos.is_empty() || c.projeto.is_some() => {
            if !c.nativos.is_empty() {
                let nomes: Vec<_> = c.nativos.iter().map(|x| format!("/{}", x.nome.0)).collect();
                // Dois por linha, como no desenho: a quebra automática separava a barra do nome.
                let mostra = nomes
                    .iter()
                    .take(8)
                    .cloned()
                    .collect::<Vec<_>>()
                    .chunks(2)
                    .map(|par| par.join("  "))
                    .collect::<Vec<_>>()
                    .join("\n");
                let mut l = mono(tr("From the agent", "Do agente"), mostra);
                if nomes.len() > 8 {
                    l.fonte = Some(trf!(
                        "and {} more · {} in total",
                        "e mais {} · {} no total",
                        nomes.len() - 8,
                        nomes.len()
                    ));
                }
                cmd.linhas.push(l);
            }
            if let Some(p) = &c.projeto {
                let ext = match p.formato {
                    argos_core::adaptador::FormatoComando::Markdown => "md",
                    argos_core::adaptador::FormatoComando::Toml => "toml",
                };
                cmd.linhas.push(mono(
                    tr("From the project", "Do projeto"),
                    format!("{}/*.{ext}", p.pasta),
                ));
            }
        }
        _ => cmd.ausente = true,
    }
    v.push(cmd);
    // 5. Ler estado
    let le = &a.ler_estado;
    let mut ler = SecaoDoContratoVm::new(ParteDoContrato::LerEstado, Vec::new());
    if let Some(ev) = &le.eventos {
        let kinds = |r: &str, k: &[String]| {
            (!k.is_empty()).then(|| {
                let palavra = if k.len() == 1 {
                    tr("event", "evento")
                } else {
                    tr("events", "eventos")
                };
                let lista = match k {
                    [a] => a.clone(),
                    [init @ .., ult] => trf!("{} and {ult}", "{} e {ult}", init.join(", ")),
                    [] => String::new(),
                };
                com_fonte(
                    texto(r, format!("{palavra} {lista}")),
                    tr("events", "eventos"),
                )
            })
        };
        let esperando: Vec<String> = ev
            .permissao
            .iter()
            .chain(&ev.pergunta)
            .chain(&ev.plano)
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        for l in [
            kinds(tr("Waiting for you", "Esperando você"), &esperando),
            kinds(tr("Working", "Trabalhando"), &ev.trabalhando),
            kinds(tr("Idle", "Ocioso"), &ev.ocioso),
            kinds(tr("Error", "Erro"), &ev.erro),
        ]
        .into_iter()
        .flatten()
        {
            ler.linhas.push(l);
        }
    }
    if let Some(s) = &le.sessao {
        ler.linhas.push(com_fonte(
            mono(tr("Session file", "Arquivo de sessão"), s.arquivo.fonte()),
            &trf!("reader {}", "leitor {}", nome_leitor(s.leitor)),
        ));
    }
    for p in &le.tela {
        let rot = match p.estado {
            argos_core::adaptador::EstadoTela::Pronto => tr("Ready", "Pronto"),
            argos_core::adaptador::EstadoTela::Trabalhando => tr("Working", "Trabalhando"),
            argos_core::adaptador::EstadoTela::Ocioso => tr("Idle", "Ocioso"),
            argos_core::adaptador::EstadoTela::Esperando => tr("Waiting for you", "Esperando você"),
            argos_core::adaptador::EstadoTela::Erro => tr("Error", "Erro"),
        };
        ler.linhas.push(com_fonte(
            mono(rot, p.regex.0.as_str()),
            tr("screen pattern · inferred", "padrão de tela · inferido"),
        ));
    }
    if ler.linhas.is_empty() {
        ler.ausente = true;
    }
    v.push(ler);
    // 6. Responder
    let mut resp = SecaoDoContratoVm::new(ParteDoContrato::Responder, Vec::new());
    match &a.responder {
        Some(r) if r.permissao.is_some() || r.pergunta.is_some() || r.plano.is_some() => {
            if let Some(p) = &r.permissao {
                let mut s = trf!("{} yes", "{} sim", tecla_legivel(p.permitir.fonte()));
                if let Some(x) = &p.sempre {
                    s.push_str(&trf!(
                        " · {} always",
                        " · {} sempre",
                        tecla_legivel(x.fonte())
                    ));
                }
                s.push_str(&trf!(
                    " · {} no",
                    " · {} não",
                    tecla_legivel(p.negar.fonte())
                ));
                resp.linhas.push(texto(tr("Permission", "Permissão"), s));
            }
            if let Some(p) = &r.pergunta {
                let mut partes = Vec::new();
                if let Some(o) = &p.opcao {
                    partes.push(trf!("option {}", "opção {}", tecla_legivel(o.fonte())));
                }
                if p.texto {
                    partes.push(tr("text + Enter", "texto + Enter").to_owned());
                }
                resp.linhas
                    .push(texto(tr("Question", "Pergunta"), partes.join(" · ")));
            }
            if let Some(p) = &r.plano {
                resp.linhas.push(texto(
                    tr("Plan", "Plano"),
                    trf!(
                        "{} approve · {} decline",
                        "{} aprovar · {} recusar",
                        tecla_legivel(p.aprovar.fonte()),
                        tecla_legivel(p.recusar.fonte())
                    ),
                ));
            }
        }
        _ => resp.ausente = true,
    }
    v.push(resp);
    // 7. Custo e contexto
    let mut custo = SecaoDoContratoVm::new(ParteDoContrato::CustoEContexto, Vec::new());
    match &a.custo_contexto {
        Some(c) => {
            let fonte = match (&c.arquivo, &le.sessao) {
                (Some(m), _) => m.fonte().to_owned(),
                (None, Some(s)) => s.arquivo.fonte().to_owned(),
                (None, None) => tr("session file", "arquivo de sessão").to_owned(),
            };
            custo.linhas.push(com_fonte(
                mono(tr("Source", "Fonte"), fonte),
                tr("session file", "arquivo de sessão"),
            ));
            custo
                .linhas
                .push(mono(tr("Reader", "Leitor"), nome_leitor(c.leitor)));
            if let Some(j) = c.janela {
                custo.linhas.push(mono(
                    tr("Window", "Janela"),
                    format!("{} tokens", crate::telas::foco::milhar(j)),
                ));
            }
        }
        None => custo.ausente = true,
    }
    v.push(custo);
    // 8. Trocar modelo
    let mut troca = SecaoDoContratoVm::new(ParteDoContrato::TrocarModelo, Vec::new());
    match &a.trocar_modelo {
        Some(t) => {
            troca.linhas.push(match &t.pedir {
                PedirTroca::Comando { comando } => com_fonte(
                    mono(tr("Ask", "Pedir"), comando.fonte()),
                    tr("command in the session", "comando na sessão"),
                ),
                PedirTroca::Teclas { teclas } => com_fonte(
                    mono(tr("Ask", "Pedir"), teclas.fonte()),
                    tr("keys", "teclas"),
                ),
                PedirTroca::Retomar => com_fonte(
                    texto(
                        tr("Ask", "Pedir"),
                        tr(
                            "end and resume the session with the new model",
                            "encerrar e retomar a sessão com o modelo novo",
                        ),
                    ),
                    tr("resume argument", "argumento de retomada"),
                ),
            });
            troca.linhas.push(match &t.confirmar {
                ConfirmarTroca::Sessao => texto(
                    tr("Confirm", "Confirmar"),
                    tr("by the session file", "pelo arquivo de sessão"),
                ),
                ConfirmarTroca::Tela { regex } => com_fonte(
                    mono(tr("Confirm", "Confirmar"), regex.0.as_str()),
                    tr("screen pattern", "padrão de tela"),
                ),
            });
            troca
                .linhas
                .push(mono(tr("Deadline", "Prazo"), format!("{} s", t.prazo_s)));
            let modelos = a.modelos_troca();
            if !modelos.is_empty() {
                troca
                    .linhas
                    .push(mono(tr("Models", "Modelos"), modelos.join(" · ")));
            }
        }
        None => troca.ausente = true,
    }
    v.push(troca);
    v
}

/// `<enter>` vira "Enter"; teclas simples ficam como estão.
pub fn tecla_legivel(t: &str) -> String {
    t.replace("<enter>", "Enter")
        .replace("<esc>", "Esc")
        .replace("<tab>", "Tab")
        .replace("<space>", tr("Space", "Espaço"))
}

/// Tabelas de topo do TOML e a parte do contrato de cada uma.
const TABELAS: [(&str, ParteDoContrato); 8] = [
    ("trocar_modelo", ParteDoContrato::TrocarModelo),
    ("custo_contexto", ParteDoContrato::CustoEContexto),
    ("responder", ParteDoContrato::Responder),
    ("ler_estado", ParteDoContrato::LerEstado),
    ("comandos", ParteDoContrato::Comandos),
    ("mandar_prompt", ParteDoContrato::MandarPrompt),
    ("iniciar", ParteDoContrato::Iniciar),
    ("identidade", ParteDoContrato::Identidade),
];

/// A tabela de topo de um cabeçalho `[x.y]` ou `[[x.y]]`.
fn tabela_do_cabecalho(linha: &str) -> Option<&str> {
    let l = linha.trim();
    let dentro = l.strip_prefix('[')?.trim_start_matches('[');
    let fim = dentro.find(']')?;
    Some(dentro[..fim].split('.').next()?.trim().trim_matches('"'))
}

/// A parte do contrato em que cai a linha `linha` (contada de 1) do arquivo.
pub fn parte_da_linha(texto: &str, linha: usize) -> Option<ParteDoContrato> {
    let tabela = texto
        .lines()
        .take(linha)
        .filter_map(tabela_do_cabecalho)
        .last()?
        .to_owned();
    TABELAS
        .into_iter()
        .find(|(k, _)| *k == tabela)
        .map(|(_, p)| p)
}

/// O texto sem as tabelas de uma parte, para ler as outras de um arquivo que não carrega.
fn sem_a_parte(texto: &str, parte: ParteDoContrato) -> String {
    let Some((chave, _)) = TABELAS.into_iter().find(|(_, p)| *p == parte) else {
        return texto.to_owned();
    };
    let mut fora = false;
    let mut v = String::new();
    for l in texto.lines() {
        if let Some(t) = tabela_do_cabecalho(l) {
            fora = t == chave;
        }
        if !fora {
            v.push_str(l);
            v.push('\n');
        }
    }
    v
}

/// O que dá para ler de um arquivo do dono que não carrega: a parte do erro e, se ela for opcional,
/// as outras partes lidas sem ela.
#[derive(Clone, Debug, PartialEq)]
pub struct LeituraParcial {
    pub parte: Option<ParteDoContrato>,
    pub adaptador: Option<Adaptador>,
}

pub fn leitura_parcial(texto: &str, linha: Option<usize>, mensagem: &str) -> LeituraParcial {
    let parte = parte_do_erro(mensagem).or_else(|| linha.and_then(|l| parte_da_linha(texto, l)));
    let adaptador = parte
        .filter(|p| p.opcional())
        .and_then(|p| argos_core::adaptador::carregar(&sem_a_parte(texto, p)).ok());
    LeituraParcial { parte, adaptador }
}

/// Liga o erro de carga à parte do contrato que ele cita ("responder.permissao: ...").
pub fn parte_do_erro(mensagem: &str) -> Option<ParteDoContrato> {
    let m = mensagem.to_lowercase();
    let pares = [
        ("trocar_modelo", ParteDoContrato::TrocarModelo),
        ("custo_contexto", ParteDoContrato::CustoEContexto),
        ("responder", ParteDoContrato::Responder),
        ("ler_estado", ParteDoContrato::LerEstado),
        ("comandos", ParteDoContrato::Comandos),
        ("mandar_prompt", ParteDoContrato::MandarPrompt),
        ("iniciar", ParteDoContrato::Iniciar),
        ("identidade", ParteDoContrato::Identidade),
    ];
    pares
        .into_iter()
        .find(|(k, _)| m.contains(k))
        .map(|(_, p)| p)
}

/// As seções do escolhido com o erro de carga marcado na parte que ele cita e as partes mudadas na última recarga.
pub fn secoes_da_entrada(
    e: &EntradaRegistro,
    parcial: Option<&LeituraParcial>,
    recarga: Option<&RecargaVista>,
) -> Vec<SecaoDoContratoVm> {
    let parte_do_erro_ = e
        .erro
        .as_ref()
        .and_then(|erro| parte_do_erro(&erro.mensagem).or_else(|| parcial.and_then(|p| p.parte)));
    let mut v = match (&e.adaptador, parcial.and_then(|p| p.adaptador.as_ref())) {
        (Some(a), _) => secoes(a),
        (None, Some(a)) => {
            // As outras partes vêm do arquivo lido sem a parte quebrada; a quebrada não mostra valores.
            let mut v = secoes(a);
            if let Some(s) = v.iter_mut().find(|s| Some(s.parte) == parte_do_erro_) {
                s.linhas.clear();
                s.ausente = false;
            }
            v
        }
        (None, None) => ParteDoContrato::TODAS
            .iter()
            .map(|p| {
                let linhas = if Some(*p) == parte_do_erro_ {
                    Vec::new()
                } else {
                    vec![texto(
                        tr("Values", "Valores"),
                        tr(
                            "not read while the file does not load",
                            "não lidos enquanto o arquivo não carrega",
                        ),
                    )]
                };
                SecaoDoContratoVm::new(*p, linhas)
            })
            .collect(),
    };
    if let Some(erro) = &e.erro
        && let Some(p) = parte_do_erro_
        && let Some(s) = v.iter_mut().find(|s| s.parte == p)
    {
        s.erro = Some(match erro.linha {
            Some(l) => trf!("line {l} · {}", "linha {l} · {}", erro.mensagem),
            None => erro.mensagem.clone(),
        });
    }
    if let Some(r) = recarga
        && r.id == e.id
    {
        for s in &mut v {
            if r.na_hora.contains(&s.parte) {
                s.mudou = true;
                s.aplicado = Some(match r.vivos {
                    0 => trf!("applied · {}", "aplicado · {}", r.hora),
                    1 => trf!("applied live · {}", "aplicado ao vivo · {}", r.hora),
                    n => trf!(
                        "applied to {n} live agents · {}",
                        "aplicado aos {n} vivos · {}",
                        r.hora
                    ),
                });
            } else if r.para_proximos.contains(&s.parte) {
                s.mudou = true;
            }
        }
    }
    v
}

/// A última recarga, para a faixa e as marcas nas seções.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecargaVista {
    pub id: String,
    pub hora: String,
    pub vivos: u32,
    pub na_hora: Vec<ParteDoContrato>,
    pub para_proximos: Vec<ParteDoContrato>,
}

impl RecargaVista {
    pub fn de(id: &str, d: &Diferenca, vivos: u32, hora: &str) -> Self {
        Self {
            id: id.to_owned(),
            hora: hora.to_owned(),
            vivos,
            na_hora: d.na_hora().into_iter().map(parte_do_app).collect(),
            para_proximos: d.para_proximos().into_iter().map(parte_do_app).collect(),
        }
    }

    /// "Recarregado às 14h05. Ler estado e Responder valem na hora para os 3 vivos; Iniciar, para os próximos
    /// recrutas."
    pub fn faixa(&self) -> FaixaVm {
        let lista = |v: &[ParteDoContrato]| {
            let n: Vec<_> = v.iter().map(|p| p.titulo()).collect();
            match n.as_slice() {
                [] => String::new(),
                [a] => (*a).to_owned(),
                [init @ .., ult] => trf!("{} and {ult}", "{} e {ult}", init.join(", ")),
            }
        };
        let mut texto = String::new();
        if !self.na_hora.is_empty() {
            let alvo = match self.vivos {
                0 => tr(
                    "apply at once (none alive now)",
                    "valem na hora (nenhum vivo agora)",
                )
                .to_owned(),
                1 => tr("apply at once to the live one", "valem na hora para o vivo").to_owned(),
                n => trf!(
                    "apply at once to the {n} live ones",
                    "valem na hora para os {n} vivos"
                ),
            };
            texto.push_str(&format!(" {} {alvo}", lista(&self.na_hora)));
        }
        if !self.para_proximos.is_empty() {
            if !texto.is_empty() {
                texto.push(';');
            }
            texto.push_str(&trf!(
                " {}, for the next recruits",
                " {}, para os próximos recrutas",
                lista(&self.para_proximos)
            ));
        }
        texto.push('.');
        FaixaVm::new(
            TomDaFaixa::Info,
            trf!("Reloaded at {}.", "Recarregado às {}.", self.hora),
        )
        .texto(texto)
    }
}

/// Faixa do escolhido que não carrega: o motivo e a ação que resolve.
pub fn faixa_de_erro(e: &EntradaRegistro, vivos: u32) -> Option<FaixaVm> {
    let erro = e.erro.as_ref()?;
    let mantida = e.adaptador.is_some();
    let resto = match (mantida, vivos) {
        (true, 0) => tr(" The type stays on the last valid version and left Recruit until the file loads.", " O tipo segue na última versão válida e saiu do Recrutar até o arquivo carregar.").to_owned(),
        (true, 1) => tr(" The live agent of this type stays on the last valid version. The type left Recruit for the same reason.", " O agente vivo deste tipo segue na última versão válida. O tipo saiu do Recrutar com o mesmo motivo.").to_owned(),
        (true, n) => trf!(" The {n} live agents of this type stay on the last valid version. The type left Recruit for the same reason.", " Os {n} vivos deste tipo seguem na última versão válida. O tipo saiu do Recrutar com o mesmo motivo."),
        (false, _) => tr(" The type does not appear in Recruit until the file loads.", " O tipo não aparece no Recrutar até o arquivo carregar.").to_owned(),
    };
    let acao = match erro.linha {
        Some(l) => trf!("Open the file at line {l}", "Abrir o arquivo na linha {l}"),
        None => tr("Open the file", "Abrir o arquivo").to_owned(),
    };
    Some(
        FaixaVm::new(TomDaFaixa::Erro, tr("Does not load.", "Não carrega."))
            .texto(resto)
            .complemento(match erro.linha {
                Some(l) => trf!(
                    "Line {l}: {}.",
                    "Linha {l}: {}.",
                    erro.mensagem.trim_end_matches('.')
                ),
                None => format!("{}.", erro.mensagem.trim_end_matches('.')),
            })
            .acao(acao),
    )
}

/// Caminho do arquivo de um adaptador: o do dono, ou a cópia de leitura do de fábrica em `<estado>/fabrica`.
pub fn arquivo_do_adaptador(e: &EntradaRegistro, pasta_estado: &Path) -> PathBuf {
    match &e.origem {
        Origem::Usuario(p) => p.clone(),
        Origem::Fabrica => pasta_estado.join("fabrica").join(format!("{}.toml", e.id)),
    }
}

/// Texto do arquivo de fábrica de um id.
pub fn texto_de_fabrica(id: &str) -> Option<&'static str> {
    argos_core::adaptador::FABRICA
        .iter()
        .find(|(i, _)| *i == id)
        .map(|(_, t)| *t)
}

/// Id livre para a cópia de "Duplicar": `codex-2`, `codex-3`...
pub fn id_da_copia(id: &str, existentes: &BTreeSet<String>) -> String {
    (2..)
        .map(|n| format!("{id}-{n}"))
        .find(|c| !existentes.contains(c))
        .unwrap_or_else(|| format!("{id}-copia"))
}

/// O texto da cópia: o id e o nome trocados, o resto igual.
pub fn texto_da_copia(original: &str, id_antigo: &str, id_novo: &str) -> String {
    let mut saida = String::new();
    let mut na_identidade = false;
    for l in original.lines() {
        let t = l.trim();
        if t.starts_with('[') {
            na_identidade = t == "[identidade]";
        }
        if na_identidade && t.starts_with("id") && t.contains(&format!("\"{id_antigo}\"")) {
            saida.push_str(&format!("id = \"{id_novo}\""));
        } else if na_identidade && t.starts_with("nome") && t.contains('=') {
            let nome = t
                .split_once('=')
                .map(|x| x.1.trim().trim_matches('"'))
                .unwrap_or("");
            saida.push_str(&trf!(
                "nome = \"{nome} (copy)\"",
                "nome = \"{nome} (cópia)\""
            ));
        } else {
            saida.push_str(l);
        }
        saida.push('\n');
    }
    saida
}

/// Editores de terminal precisam de um emulador de terminal para abrir.
const EDITORES_DE_TERMINAL: &[&str] = &[
    "vi", "vim", "nvim", "nano", "micro", "hx", "helix", "kak", "emacs", "ne", "joe", "mg",
];

/// O comando que abre `arquivo` na `linha` no editor do dono: `$VISUAL`, depois `$EDITOR`, depois `xdg-open`. Editor
/// de terminal abre dentro de `$TERMINAL` (ou `x-terminal-emulator`).
pub fn comando_do_editor(
    visual: Option<&str>,
    editor: Option<&str>,
    terminal: Option<&str>,
    arquivo: &Path,
    linha: Option<usize>,
) -> Vec<String> {
    let arq = arquivo.display().to_string();
    let escolhido = visual
        .filter(|v| !v.trim().is_empty())
        .or(editor.filter(|v| !v.trim().is_empty()));
    let Some(ed) = escolhido else {
        return vec!["xdg-open".to_owned(), arq];
    };
    let mut partes: Vec<String> = ed.split_whitespace().map(str::to_owned).collect();
    let prog = Path::new(&partes[0])
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    match (prog.as_str(), linha) {
        ("code" | "codium" | "code-insiders" | "cursor", Some(l)) => {
            partes.push("-g".to_owned());
            partes.push(format!("{arq}:{l}"));
        }
        ("zed" | "subl" | "sublime_text", Some(l)) => partes.push(format!("{arq}:{l}")),
        ("kate", Some(l)) => {
            partes.extend(["-l".to_owned(), l.to_string(), arq.clone()]);
        }
        (_, Some(l)) => {
            partes.push(format!("+{l}"));
            partes.push(arq.clone());
        }
        (_, None) => partes.push(arq.clone()),
    }
    if EDITORES_DE_TERMINAL.contains(&prog.as_str()) {
        let term = terminal
            .filter(|t| !t.trim().is_empty())
            .unwrap_or("x-terminal-emulator");
        let mut v: Vec<String> = term.split_whitespace().map(str::to_owned).collect();
        v.push("-e".to_owned());
        v.extend(partes);
        return v;
    }
    partes
}

/// Os cinco passos do teste, à espera.
pub fn passos_iniciais(prazo_pronto_s: u64) -> PassosDoTesteVm {
    let p = |t: &str| PassoDoTeste {
        texto: t.to_owned(),
        estado: EstadoDoPasso::AEspera,
    };
    let _ = prazo_pronto_s;
    PassosDoTesteVm {
        resultado: None,
        passos: vec![
            p(tr("Started the process", "Iniciou o processo")),
            p(tr("Ready signal", "Sinal de pronto")),
            p(tr("Sent the trial prompt", "Mandou o prompt de prova")),
            p(tr("Read the state", "Leu o estado")),
            p(tr("Read cost and context", "Leu custo e contexto")),
        ],
    }
}

/// Recarga que muda a tela (as que não mudam nada não geram faixa).
pub fn recarga_vista(r: &Recarga, vivos: u32, hora: &str) -> Option<RecargaVista> {
    match r {
        Recarga::Aplicada { id, diferenca } if !diferenca.vazia() => {
            Some(RecargaVista::de(id, diferenca, vivos, hora))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn de_fabrica_em_um_grupo_e_seus_vazio() {
        let r = Registro::de_fabrica();
        let ctx = Contexto {
            vivos: [("claude-code".to_owned(), 3)].into(),
            coordenador: Some("claude-code".into()),
            ..Default::default()
        };
        let g = grupos(&r, &ctx, "");
        assert_eq!(g[0].titulo, "De fábrica");
        assert_eq!(g[1].titulo, "Seus");
        assert!(g[1].itens.is_empty());
        let cc = g[0].itens.iter().find(|i| i.id == "claude-code").unwrap();
        assert_eq!(cc.vivos, 3);
        assert_eq!(cc.nota.as_deref(), Some("o coordenador usa"));
        assert_eq!(g[0].itens.last().unwrap().id, "shell");
    }

    #[test]
    fn filtro_e_vizinhos() {
        let r = Registro::de_fabrica();
        let g = grupos(&r, &Contexto::default(), "co");
        let o = ordem(&g);
        assert!(o.contains(&"codex".to_owned()));
        assert!(!o.contains(&"shell".to_owned()));
        assert_eq!(vizinho(&o, None, 1), Some(o[0].clone()));
        assert_eq!(vizinho(&o, Some(&o[0]), -1), Some(o[0].clone()));
        assert_eq!(vizinho(&o, Some(&o[0]), 1), o.get(1).cloned());
    }

    #[test]
    fn oito_partes_e_claude_code_declara_o_que_precisa() {
        let r = Registro::de_fabrica();
        let a = r.adaptador("claude-code").unwrap();
        let s = secoes(&a);
        assert_eq!(s.len(), 8);
        assert_eq!(s[0].parte, ParteDoContrato::Identidade);
        assert!(
            s[1].linhas
                .iter()
                .any(|l| l.rotulo == "Comando" && l.valor.starts_with("claude"))
        );
        assert!(s[1].linhas.iter().any(|l| l.rotulo == "Retomar"));
        assert!(!s[3].ausente, "claude-code declara comandos");
        assert_eq!(s[7].parte, ParteDoContrato::TrocarModelo);
    }

    #[test]
    fn shell_tem_partes_opcionais_ausentes() {
        let r = Registro::de_fabrica();
        let a = r.adaptador("shell").unwrap();
        let s = secoes(&a);
        assert!(s.iter().any(|x| x.ausente));
        assert!(s.iter().filter(|x| !x.parte.opcional()).all(|x| !x.ausente));
    }

    #[test]
    fn erro_cai_na_parte_que_ele_cita() {
        assert_eq!(
            parte_do_erro("`responder.permissao`: falta a tecla de \"sempre\""),
            Some(ParteDoContrato::Responder)
        );
        assert_eq!(parte_do_erro("qualquer coisa"), None);
    }

    #[test]
    fn arquivo_quebrado_numa_parte_opcional_mostra_as_outras() {
        let mut t = texto_da_copia(texto_de_fabrica("shell").unwrap(), "shell", "aider");
        t.push_str("\n[responder.permissao]\npermitir = \"y\"\n");
        let erro = argos_core::adaptador::carregar(&t).unwrap_err();
        let p = leitura_parcial(&t, erro.linha, &erro.mensagem);
        assert_eq!(p.parte, Some(ParteDoContrato::Responder));
        let a = p.adaptador.expect("lê as outras partes sem a quebrada");
        assert_eq!(a.id(), "aider");
        assert_eq!(
            parte_da_linha(&t, t.lines().count()),
            Some(ParteDoContrato::Responder)
        );
        assert_eq!(parte_da_linha("contrato = 1\n", 1), None);
    }

    #[test]
    fn faixa_da_recarga_diz_o_que_valeu_na_hora() {
        let r = RecargaVista {
            id: "codex".into(),
            hora: "14h05".into(),
            vivos: 3,
            na_hora: vec![ParteDoContrato::LerEstado, ParteDoContrato::Responder],
            para_proximos: vec![ParteDoContrato::Iniciar],
        };
        let f = r.faixa();
        assert_eq!(f.titulo, "Recarregado às 14h05.");
        let t = crate::modelo::decisao::texto_plano(&f.texto);
        assert_eq!(
            t,
            " Ler estado e Responder valem na hora para os 3 vivos; Iniciar, para os próximos recrutas."
        );
    }

    #[test]
    fn editor_visual_primeiro_terminal_dentro_do_emulador_e_xdg_por_ultimo() {
        let a = Path::new("/c/aider.toml");
        assert_eq!(
            comando_do_editor(Some("code --wait"), Some("vim"), None, a, Some(14)),
            ["code", "--wait", "-g", "/c/aider.toml:14"]
        );
        assert_eq!(
            comando_do_editor(None, Some("nvim"), Some("kitty"), a, Some(14)),
            ["kitty", "-e", "nvim", "+14", "/c/aider.toml"]
        );
        assert_eq!(
            comando_do_editor(None, Some("gedit"), None, a, None),
            ["gedit", "/c/aider.toml"]
        );
        assert_eq!(
            comando_do_editor(Some(" "), None, None, a, Some(3)),
            ["xdg-open", "/c/aider.toml"]
        );
    }

    #[test]
    fn copia_troca_id_e_nome() {
        let t = "contrato = 1\n[identidade]\nid = \"codex\"\nnome = \"Codex\"\n[iniciar]\nprograma = \"codex\"\n";
        let c = texto_da_copia(t, "codex", "codex-2");
        assert!(c.contains("id = \"codex-2\""));
        assert!(c.contains("nome = \"Codex (cópia)\""));
        assert!(c.contains("programa = \"codex\""));
        let ex: BTreeSet<String> = ["codex".to_owned(), "codex-2".to_owned()].into();
        assert_eq!(id_da_copia("codex", &ex), "codex-3");
        // A cópia carrega.
        let r = argos_core::adaptador::carregar(&texto_da_copia(
            texto_de_fabrica("codex").unwrap(),
            "codex",
            "codex-2",
        ));
        assert_eq!(r.unwrap().id(), "codex-2");
    }
}
