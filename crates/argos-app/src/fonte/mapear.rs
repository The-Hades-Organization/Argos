//! Do `argos-core` (no [`ModeloDoApp`]) para os view-models de [`crate::modelo`]. Funções puras, testadas.

use argos_core::canvas::ENCERRADO_NO_CANVAS_MS;
use argos_core::estado::{self as core, Escolha, Pendencia, TipoPendencia};
use argos_core::proposta::Proposta;
use argos_core::tr;
use argos_core::trf;

use super::modelo::{
    Agente, ConvocacaoViva, Espera, EstadoSupervisor, ModeloDoApp, Quem, SituacaoCanvas,
};
use crate::modelo::{
    self as vm, BarraDeEstadoVm, CelulaVm, ColunaVm, Contexto, DecisaoVm, EstadoDoAgente,
    FaixaDoSquadVm, FaixaVm, Leitura, NoDeAgenteVm, Opcao, PassoDoPlano, Pedido, Supervisor,
    TomDaFaixa, Trecho, formato,
};

/// `14h05` no fuso dado.
pub fn hora(ms: i64, fuso_min: i32) -> String {
    let min_dia = (ms.div_euclid(60_000) + i64::from(fuso_min)).rem_euclid(24 * 60);
    formato::hora((min_dia / 60) as u8, (min_dia % 60) as u8)
}

fn segundos(de_ms: i64, ate_ms: i64) -> u64 {
    (ate_ms - de_ms).max(0) as u64 / 1000
}

/// Estado do core para o do view-model (palavra, complemento e "(inferido)").
pub fn estado(e: &core::EstadoAgente, agora_ms: i64) -> EstadoDoAgente {
    use vm::Estado as V;
    let tempo = formato::tempo(segundos(e.desde_ms, agora_ms));
    let (v, comp) = match &e.estado {
        core::Estado::Iniciando => (V::Iniciando, Some(tempo)),
        core::Estado::Trabalhando => (V::Trabalhando, Some(tempo)),
        core::Estado::Ocioso => (V::Ocioso, Some(tempo)),
        core::Estado::EsperandoVoce { pendencia } => {
            (V::EsperandoVoce, Some(pendencia.tipo.nome().to_owned()))
        }
        core::Estado::Erro { motivo } => (V::Erro, Some(motivo.clone())),
        core::Estado::Encerrado { motivo } => (V::Encerrado, Some(motivo.clone())),
    };
    let mut r = EstadoDoAgente::new(v);
    if let Some(c) = comp.filter(|c| !c.is_empty()) {
        r = r.com(c);
    }
    if let Some(t) = &e.trocando {
        r = EstadoDoAgente::new(V::Trabalhando)
            .rotulo(tr("Switching the model", "Trocando o modelo"))
            .com(t.modelo.clone());
    }
    if e.inferido {
        r = r.inferido();
    }
    r
}

/// Complemento do encerrado no nó: "vai para o Histórico em 7 min".
pub fn encerrado_complemento(encerrado_em_ms: i64, agora_ms: i64) -> String {
    let falta = (encerrado_em_ms + ENCERRADO_NO_CANVAS_MS - agora_ms).max(0) as u64 / 1000;
    trf!(
        "goes to History in {}",
        "vai para o Histórico em {}",
        formato::tempo(falta.max(60) / 60 * 60)
    )
}

/// Nó de agente.
pub fn no_de_agente(a: &Agente, m: &ModeloDoApp) -> NoDeAgenteVm {
    let r = &a.resumo;
    let e = &r.estado;
    let mut no = NoDeAgenteVm::new(r.sessao.clone(), r.nome.clone(), r.adaptador.clone());
    no.estado = estado(e, m.agora_ms);
    if let core::Estado::Encerrado { .. } = &e.estado {
        let em = m
            .canvas
            .no_da_sessao(&r.sessao)
            .and_then(|n| n.agente())
            .and_then(|a| a.encerrado_em_ms)
            .unwrap_or(e.desde_ms);
        let fica = m
            .canvas
            .no_da_sessao(&r.sessao)
            .and_then(|n| n.agente())
            .is_some_and(|a| a.fica_ate_decidir);
        if !fica {
            no.estado = EstadoDoAgente::new(vm::Estado::Encerrado)
                .com(encerrado_complemento(em, m.agora_ms));
        }
    }
    no.modelo = e.modelo.as_ref().map(|md| match &a.esforco {
        Some(es) => format!("{md} · {es}"),
        None => md.clone(),
    });
    no.custo_usd = e.custo_usd;
    no.contexto = match e.contexto.and_then(|c| c.fracao()) {
        Some(f) => Contexto::Usado((f * 100.0).round() as u8),
        None => Contexto::NaoInformado,
    };
    no.leitura = match &m.supervisor {
        EstadoSupervisor::NaoResponde { desde_ms, .. } => Leitura::Desatualizado {
            hora: hora(*desde_ms, m.fuso_min),
        },
        EstadoSupervisor::Conectando => Leitura::Esqueleto,
        _ => Leitura::AoVivo,
    };
    no
}

/// Texto com `crase` vira trechos com o identificador em mono.
pub fn trechos(s: &str) -> Vec<Trecho> {
    s.split('`')
        .enumerate()
        .filter(|(_, p)| !p.is_empty())
        .map(|(i, p)| {
            if i % 2 == 1 {
                Trecho::id(p)
            } else {
                Trecho::texto(p)
            }
        })
        .collect()
}

/// Opção do core: a primeira linha é o título, o resto a descrição.
fn opcao(rotulo: &str, recomendada: bool) -> Opcao {
    let mut l = rotulo.splitn(2, '\n');
    let mut o = Opcao::new(l.next().unwrap_or_default().trim());
    if let Some(d) = l.next().map(str::trim).filter(|d| !d.is_empty()) {
        o = o.descricao(d);
    }
    if recomendada {
        o = o.recomendada();
    }
    o
}

fn pedido_da_pendencia(p: &Pendencia, ultimas: &[String]) -> Pedido {
    match p.tipo {
        TipoPendencia::Permissao => {
            let (f, c) = p
                .resumo
                .split_once(": ")
                .unwrap_or((tr("Command", "Comando"), p.resumo.as_str()));
            Pedido::Permissao {
                ferramenta: f.to_owned(),
                comando: c.to_owned(),
            }
        }
        TipoPendencia::Pergunta => {
            let opcoes: Vec<Opcao> = p
                .opcoes
                .iter()
                .enumerate()
                .map(|(i, o)| opcao(&o.rotulo, p.recomendada == Some(i)))
                .collect();
            let mut texto = trechos(&p.resumo);
            if opcoes.is_empty() && !ultimas.is_empty() && p.resumo.is_empty() {
                texto = vec![Trecho::texto(ultimas.join("\n"))];
            }
            Pedido::Pergunta {
                texto,
                opcoes,
                texto_livre: p.aceita_texto,
            }
        }
        TipoPendencia::Plano => {
            let mut l = p.resumo.lines();
            let resumo = l.next().unwrap_or_default().to_owned();
            let passos = l
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| {
                    let (texto, desvio) = match s
                        .split_once(" | se falhar: ")
                        .or_else(|| s.split_once(" | if it fails: "))
                    {
                        Some((t, d)) => (t, Some(d.to_owned())),
                        None => (s, None),
                    };
                    PassoDoPlano {
                        texto: trechos(texto),
                        desvio,
                    }
                })
                .collect();
            Pedido::Plano { resumo, passos }
        }
        TipoPendencia::Proposta => match &p.proposta {
            Some(pr) => pedido_da_proposta(pr),
            None => Pedido::Proposta {
                texto: p.resumo.clone(),
                itens: Vec::new(),
                aceitar: tr("Accept", "Aceitar").into(),
                resumo: p.resumo.clone(),
            },
        },
    }
}

/// Proposta do coordenador: o que mostra e o rótulo de Aceitar.
pub fn pedido_da_proposta(p: &Proposta) -> Pedido {
    match p {
        Proposta::Recrutar {
            agentes,
            custo_estimado_usd,
        } => {
            let itens = agentes
                .iter()
                .map(|a| {
                    let mut d = vec![a.adaptador.clone()];
                    d.extend(a.modelo.clone());
                    d.extend(a.esforco.clone());
                    Opcao::new(a.nome.clone().unwrap_or_else(|| a.adaptador.clone()))
                        .descricao(d.join(" · "))
                })
                .collect::<Vec<_>>();
            let n = agentes.len();
            let mut texto = match n {
                1 => tr("I will recruit 1 agent", "Vou recrutar 1 agente").to_owned(),
                n => trf!("I will recruit {n} agents", "Vou recrutar {n} agentes"),
            };
            if let Some(c) = custo_estimado_usd {
                texto.push_str(&trf!(
                    ", {} in total",
                    ", {} no total",
                    formato::custo_estimado(*c)
                ));
            }
            texto.push_str(tr(
                ". Nothing starts before your ok.",
                ". Nada nasce antes do seu ok.",
            ));
            Pedido::Proposta {
                texto,
                itens,
                aceitar: trf!("Recruit {n}", "Recrutar {n}"),
                resumo: p.resumo(),
            }
        }
        outra => Pedido::Proposta {
            texto: outra.resumo(),
            itens: Vec::new(),
            aceitar: match outra {
                Proposta::Dispensar { .. } => tr("Dismiss", "Dispensar").into(),
                Proposta::Convocar { .. } => tr("Summon", "Convocar").into(),
                Proposta::SalvarSquad { .. } => tr("Save", "Salvar").into(),
                _ => tr("Accept", "Aceitar").into(),
            },
            resumo: match outra {
                Proposta::SalvarSquad {
                    revisao_base: None, ..
                } => tr("new squad", "squad novo").into(),
                o => o.resumo(),
            },
        },
    }
}

/// Uma espera na caixa de decisões. `ultimas` são as últimas linhas do terminal do agente (erro e pergunta sem
/// opções).
pub fn decisao(e: &Espera, m: &ModeloDoApp, ultimas: &[String]) -> DecisaoVm {
    let ag = e.sessao().and_then(|s| m.agente(s));
    let (agente, tipo_agente, projeto) = match ag {
        Some(a) => (
            a.resumo.nome.clone(),
            a.resumo.adaptador.clone(),
            a.resumo
                .convocacao
                .as_ref()
                .map(|_| "squad".to_owned())
                .or_else(|| a.resumo.projeto.clone()),
        ),
        None => (
            tr("coordinator", "coordenador").into(),
            tr("coordinator", "coordenador").into(),
            None,
        ),
    };
    let idade = formato::idade(segundos(e.desde_ms(), m.agora_ms));
    let (pedido, inferido) = match e {
        Espera::Pendencia { pendencia, .. } => (
            pedido_da_pendencia(pendencia, ultimas),
            pendencia.inferida || ag.is_some_and(|a| a.estado().inferido),
        ),
        Espera::Atencao { motivo, .. } => (
            Pedido::Atencao {
                motivo: motivo.clone(),
                ultimas_linhas: ultimas.join("\n"),
            },
            false,
        ),
        Espera::Proposta(p) => (pedido_da_proposta(&p.proposta), false),
    };
    DecisaoVm {
        id: e.id(),
        agente,
        tipo_agente,
        projeto,
        idade,
        inferido,
        pedido,
    }
}

/// A escolha de um número (1 em diante) na ordem mostrada.
pub fn escolha_por_numero(e: &Espera, n: usize) -> Option<Escolha> {
    let pend = match e {
        Espera::Pendencia { pendencia, .. } => pendencia,
        Espera::Proposta(p) => &p.pendencia,
        Espera::Atencao { .. } => return None,
    };
    if pend.tipo == TipoPendencia::Pergunta {
        // A lista mostra a recomendada primeiro; o número segue a ordem mostrada.
        let mut ordem: Vec<usize> = pend.recomendada.into_iter().collect();
        ordem.extend((0..pend.opcoes.len()).filter(|i| Some(*i) != pend.recomendada));
        return ordem
            .get(n.checked_sub(1)?)
            .map(|i| pend.opcoes[*i].escolha.clone());
    }
    pend.opcoes
        .get(n.checked_sub(1)?)
        .map(|o| o.escolha.clone())
}

/// A escolha recomendada (Enter).
pub fn escolha_recomendada(e: &Espera) -> Option<Escolha> {
    match e {
        Espera::Pendencia { pendencia, .. } => {
            pendencia.opcao_recomendada().map(|o| o.escolha.clone())
        }
        Espera::Proposta(_) => Some(Escolha::Aceitar),
        Espera::Atencao { .. } => None,
    }
}

/// Lines of the conversation the column shows (the newest); the whole conversation stays in the coordinator's terminal.
pub const FALAS_NA_COLUNA: usize = 6;
/// Characters of a line in the column; the rest becomes "…".
pub const CARACTERES_DA_FALA: usize = 600;

/// The coordinator's conversation as lines for the column ("You · 14h10" and the text), with what it does now at the
/// end ("Coordinator · now" and "Thinking…").
pub fn conversa(m: &ModeloDoApp) -> Vec<String> {
    let c = &m.coordenador;
    let pular = c.conversa.len().saturating_sub(FALAS_NA_COLUNA);
    let mut v: Vec<String> = c
        .conversa
        .iter()
        .skip(pular)
        .map(|f| {
            let quem = match f.quem {
                Quem::Voce => tr("You", "Você"),
                Quem::Coordenador => tr("Coordinator", "Coordenador"),
            };
            format!(
                "{quem} · {}\n{}",
                hora(f.em_ms, m.fuso_min),
                cortar(&f.texto, CARACTERES_DA_FALA)
            )
        })
        .collect();
    if let Some(l) = &c.lendo {
        v.push(trf!("Coordinator · now\n{l}", "Coordenador · agora\n{l}"));
    }
    v
}

fn cortar(texto: &str, max: usize) -> String {
    let t = texto.trim();
    match t.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", t[..i].trim_end()),
        None => t.to_owned(),
    }
}

/// Coluna do coordenador.
pub fn coluna(
    m: &ModeloDoApp,
    esperas: &[Espera],
    aberta: usize,
    ultimas: &dyn Fn(&str) -> Vec<String>,
) -> ColunaVm {
    let decisoes = esperas
        .iter()
        .map(|e| decisao(e, m, &e.sessao().map(ultimas).unwrap_or_default()))
        .collect::<Vec<_>>();
    ColunaVm {
        coordenador: if m.coordenador.sessao.is_none() && m.coordenador.indisponivel.is_none() {
            // ainda não nasceu: ele sobe no primeiro pedido ao time, não ao abrir o app
            EstadoDoAgente {
                complemento: None,
                rotulo: Some(tr("Starts on the 1st request", "Sobe no 1º pedido").into()),
                ..estado(&m.coordenador.estado, m.agora_ms)
            }
        } else {
            estado(&m.coordenador.estado, m.agora_ms)
        },
        aberta: aberta.min(decisoes.len().saturating_sub(1)),
        decisoes,
        agentes_ativos: m
            .vivos()
            .filter(|a| {
                matches!(
                    a.estado().estado,
                    core::Estado::Trabalhando | core::Estado::Iniciando
                )
            })
            .count() as u32,
        ultima_resposta: m.ultima_resposta_ms.map(|t| hora(t, m.fuso_min)),
        erro_do_coordenador: m.coordenador.indisponivel.clone(),
        conversa: conversa(m),
    }
}

/// Quantos esperam você (pendências e propostas; o erro conta à parte, como "precisa de atenção").
pub fn esperando(esperas: &[Espera]) -> u32 {
    esperas
        .iter()
        .filter(|e| !matches!(e, Espera::Atencao { .. }))
        .count() as u32
}

/// Barra de estado.
pub fn barra(m: &ModeloDoApp, esperando: u32) -> BarraDeEstadoVm {
    BarraDeEstadoVm {
        supervisor: match &m.supervisor {
            EstadoSupervisor::NaoResponde { desde_ms, .. } => Supervisor::Desligado {
                estado_de: hora(*desde_ms, m.fuso_min),
            },
            EstadoSupervisor::NaoSubiu { .. } => Supervisor::Desligado {
                estado_de: hora(m.agora_ms, m.fuso_min),
            },
            _ => Supervisor::Ligado,
        },
        agentes: m.vivos().count() as u32,
        com_coordenador: m.coordenador.sessao.is_some(),
        esperando,
        custo_dia_usd: m.custos.dia_usd,
        custo_coordenador_usd: m.custos.coordenador_usd,
        limite_usd: m.custos.limite_usd,
        hora: hora(m.agora_ms, m.fuso_min),
    }
}

/// O que a ação principal de uma faixa faz.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AcaoDaFaixa {
    TentarSupervisor,
    /// Recrutar de novo os encerrados pela morte do supervisor (retomando a sessão quando dá).
    RecrutarDeNovo,
    UsarUltimaBoa,
    /// Conflito: grava a versão desta janela por cima.
    FicarComEsta,
    CriarWorkRoot,
    /// Gravar o canvas de novo.
    GravarDeNovo,
}

/// Uma faixa do sistema e a sua ação.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaixaDoSistema {
    pub vm: FaixaVm,
    pub acao: Option<AcaoDaFaixa>,
}

/// Faixas do sistema que o retrato pede (o app acrescenta as suas, como a verde de 5 s).
pub fn faixas(m: &ModeloDoApp) -> Vec<FaixaVm> {
    faixas_com_acao(m).into_iter().map(|f| f.vm).collect()
}

/// [`faixas`] com a ação de cada uma.
pub fn faixas_com_acao(m: &ModeloDoApp) -> Vec<FaixaDoSistema> {
    let mut v: Vec<FaixaDoSistema> = Vec::new();
    let mut por = |vm: FaixaVm, acao: Option<AcaoDaFaixa>| v.push(FaixaDoSistema { vm, acao });
    match &m.supervisor {
        EstadoSupervisor::NaoResponde {
            desde_ms,
            proxima_tentativa_ms,
        } => por(
            FaixaVm::new(
                TomDaFaixa::Erro,
                trf!(
                    "The supervisor has not responded since {}.",
                    "O supervisor não responde desde {}.",
                    hora(*desde_ms, m.fuso_min)
                ),
            )
            .texto(tr(
                "The agents keep running in it; what you see is the last state.",
                "Os agentes seguem rodando nele; o que você vê é o último estado.",
            ))
            .complemento(trf!(
                "next try in {}",
                "próxima tentativa em {}",
                formato::tempo(segundos(m.agora_ms, *proxima_tentativa_ms).max(1))
            ))
            .acao(tr("Try again", "Tentar de novo")),
            Some(AcaoDaFaixa::TentarSupervisor),
        ),
        EstadoSupervisor::Morreu { em_ms, motivo } => {
            let encerrados: Vec<&Agente> = m
                .agentes
                .iter()
                .filter(|a| {
                    m.canvas
                        .no_da_sessao(a.id())
                        .and_then(|n| n.agente())
                        .is_some_and(|n| n.fica_ate_decidir)
                })
                .collect();
            let n = encerrados.len();
            let retomam = encerrados.iter().filter(|a| a.retomavel).count();
            let mut f = FaixaVm::new(
                TomDaFaixa::Aviso,
                trf!(
                    "The supervisor stopped at {} and ended {}.",
                    "O supervisor parou às {} e encerrou {}.",
                    hora(*em_ms, m.fuso_min),
                    match n {
                        1 => tr("the agent", "o agente").to_owned(),
                        n => trf!("the {n} agents", "os {n} agentes"),
                    }
                ),
            )
            .texto(tr("It is already back. ", "Ele já voltou. "));
            if n > 0 {
                f = f.texto(match (retomam, n - retomam) {
                    (1, 0) => tr(
                        "It resumes its session where it stopped. ",
                        "Retoma a sessão onde parou. ",
                    )
                    .to_owned(),
                    (_, 0) => tr(
                        "They resume their sessions where they stopped. ",
                        "Retomam a sessão onde pararam. ",
                    )
                    .to_owned(),
                    (0, _) => tr(
                        "None resumes its session; they start from scratch. ",
                        "Nenhum retoma a sessão; começam do zero. ",
                    )
                    .to_owned(),
                    (r, z) => trf!(
                        "{} {}; {} from scratch. ",
                        "{} {}; {} do zero. ",
                        numero_por_extenso(r),
                        plural(
                            r,
                            tr("resumes where it stopped", "retoma a sessão onde parou"),
                            tr("resume where they stopped", "retomam a sessão onde pararam")
                        ),
                        plural(
                            z,
                            tr("one starts", "um começa"),
                            &trf!("{z} start", "{z} começam")
                        )
                    ),
                });
            }
            f = f.texto(if motivo.is_empty() {
                tr("The log does not say why.", "O log não diz a causa.").to_owned()
            } else {
                trf!(
                    "Cause in the log: {}.",
                    "Causa no log: {}.",
                    motivo.trim_end_matches('.')
                )
            });
            por(
                f.acao(match n {
                    1 => tr("Recruit again", "Recrutar de novo").to_owned(),
                    n => trf!("Recruit the {n} again", "Recrutar os {n} de novo"),
                }),
                Some(AcaoDaFaixa::RecrutarDeNovo),
            );
        }
        _ => {}
    }
    match &m.situacao_canvas {
        SituacaoCanvas::Ok => {}
        SituacaoCanvas::Ilegivel { erro, ultima_boa } => {
            let vivos = m.vivos().count();
            let mut f = FaixaVm::new(TomDaFaixa::Erro, tr("The saved canvas did not open:", "O canvas salvo não abriu:"))
                .caminho(m.pasta_estado.join("canvas.json").display().to_string())
                .texto(format!(" {erro}. "))
                .texto(trf!(
                    "{} side by side; rooms, notes and positions come back with the file. Until then, Argos does not write over it.", "{} lado a lado; salas, notas e posições voltam com o arquivo. Até lá, o Argos não grava por cima dele.",
                    match vivos {
                        1 => tr("The live agent appears", "O agente vivo aparece").to_owned(),
                        n => trf!("The {n} agents are alive and appear", "Os {n} agentes estão vivos e aparecem"),
                    }
                ));
            let acao = ultima_boa.is_some().then_some(AcaoDaFaixa::UsarUltimaBoa);
            if acao.is_some() {
                f = f.acao(tr("Use the last good copy", "Usar a última cópia boa"));
            }
            por(f, acao);
        }
        SituacaoCanvas::Conflito { em_disco, .. } => por(
            FaixaVm::new(
                TomDaFaixa::Aviso,
                tr("The canvas changed on disk while this window had unsaved changes.", "O canvas mudou no disco enquanto esta janela tinha mudanças por gravar."),
            )
            .texto(trf!(
                "Revision {} is on disk. Nothing was merged.", "No disco está a revisão {}. Nada foi mesclado.",
                em_disco.revisao
            ))
            .acao(tr("Keep this one", "Ficar com esta")),
            Some(AcaoDaFaixa::FicarComEsta),
        ),
        SituacaoCanvas::VersaoMaior { versao } => por(
            FaixaVm::new(
                TomDaFaixa::Aviso,
                trf!("The saved canvas is of version {versao}, newer than this Argos.", "O canvas salvo é da versão {versao}, mais nova que este Argos."),
            )
            .texto(tr(
                "Update Argos to open it. Until then nothing is written over it, not even what you change on the canvas of this window.",
                "Atualize o Argos para abri-lo. Até lá, nada é gravado por cima dele, nem o que você mudar no canvas desta janela.",
            )),
            None,
        ),
        SituacaoCanvas::ErroGravacao { mensagem } => por(
            FaixaVm::new(TomDaFaixa::Erro, tr("The canvas could not be saved.", "Não deu para gravar o canvas."))
                .texto(trf!("{mensagem}. The changes stay in this window.", "{mensagem}. As mudanças seguem nesta janela."))
                .acao(tr("Try again", "Tentar de novo")),
            Some(AcaoDaFaixa::GravarDeNovo),
        ),
    }
    if let argos_core::caminhos::WorkRoot::Ausente { sugerido } = &m.work_root {
        por(
            FaixaVm::new(
                TomDaFaixa::Aviso,
                tr("No Hades-Core: the loop and the panel do not see these agents, and the state comes without the journal.", "Sem o Hades-Core: o loop e o painel não enxergam estes agentes, e o estado vem sem o diário."),
            )
            .acao(trf!("Create in {}", "Criar em {}", encurtar_casa(&sugerido.display().to_string()))),
            Some(AcaoDaFaixa::CriarWorkRoot),
        );
    }
    v
}

fn plural(n: usize, um: &str, varios: &str) -> String {
    if n == 1 {
        um.to_owned()
    } else {
        varios.to_owned()
    }
}

fn numero_por_extenso(n: usize) -> String {
    match n {
        1 => tr("One", "Um").into(),
        2 => tr("Two", "Dois").into(),
        3 => tr("Three", "Três").into(),
        4 => tr("Four", "Quatro").into(),
        5 => tr("Five", "Cinco").into(),
        n => n.to_string(),
    }
}

/// `/home/x/.hades` vira `~/.hades`.
pub fn encurtar_casa(caminho: &str) -> String {
    match std::env::var("HOME") {
        Ok(h) if !h.is_empty() && caminho.starts_with(&h) => format!("~{}", &caminho[h.len()..]),
        _ => caminho.to_owned(),
    }
}

/// Faixa do squad convocado (dobrado).
pub fn faixa_do_squad(c: &ConvocacaoViva, m: &ModeloDoApp) -> FaixaDoSquadVm {
    let mut resumo = trf!(
        "summoned {} · {}",
        "convocado {} · {}",
        hora(c.inicio_ms, m.fuso_min),
        formato::custo(c.custo_usd)
    );
    if let Some(e) = c.estimado_usd {
        resumo.push_str(&trf!(" · budget {}", " · orçamento {}", formato::custo(e)));
    }
    if let Some(n) = &c.nota {
        resumo.push_str(&format!(" · {n}"));
    }
    let celulas: Vec<CelulaVm> = c
        .membros
        .iter()
        .map(|mb| {
            let est = if mb.entregue {
                EstadoDoAgente::new(vm::Estado::Encerrado).rotulo(tr("Delivered", "Entregue"))
            } else if let Some(a) = mb.sessao.as_deref().and_then(|s| m.agente(s)) {
                let e = estado(a.estado(), m.agora_ms);
                if e.estado == vm::Estado::EsperandoVoce {
                    EstadoDoAgente::new(vm::Estado::EsperandoVoce)
                } else {
                    e
                }
            } else {
                EstadoDoAgente::new(vm::Estado::Iniciando).rotulo(
                    mb.aguarda
                        .clone()
                        .unwrap_or_else(|| tr("Waiting", "Aguarda").into()),
                )
            };
            CelulaVm {
                nome: mb.papel.clone(),
                estado: est,
            }
        })
        .collect();
    FaixaDoSquadVm {
        nome: c.titulo.clone(),
        resumo,
        pronto: !c.membros.is_empty() && c.membros.iter().all(|m| m.entregue),
        celulas,
    }
}

/// Resumo do grupo de projeto: "3 agentes · US$ 0,62".
pub fn resumo_do_grupo(agentes: &[&Agente]) -> String {
    let n = agentes.len();
    let custo: f64 = agentes.iter().filter_map(|a| a.estado().custo_usd).sum();
    format!(
        "{} · {}",
        plural(
            n,
            tr("1 agent", "1 agente"),
            &trf!("{n} agents", "{n} agentes")
        ),
        formato::custo(custo)
    )
}

/// O que um botão de resposta de uma decisão faz.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AcaoDaResposta {
    /// Manda esta escolha.
    Escolher(Escolha),
    /// Pede texto antes (Pedir mudança no plano, Mudar na proposta).
    PedirTexto(TextoPedido),
    /// Agente com erro: recrutar de novo.
    RecrutarDeNovo,
    /// Agente com erro: abre o foco nas últimas linhas.
    VerUltimas,
    /// Agente com erro: dispensar.
    Dispensar,
}

/// Que texto a resposta pede.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextoPedido {
    /// Pergunta: resposta livre.
    Livre,
    /// Plano: pedir mudança.
    Mudanca,
    /// Proposta: mudar.
    Mudar,
}

impl TextoPedido {
    /// A escolha com o texto digitado.
    pub fn escolha(self, texto: &str) -> Escolha {
        match self {
            TextoPedido::Livre => Escolha::Texto(texto.to_owned()),
            TextoPedido::Mudanca => Escolha::PedirMudanca(texto.to_owned()),
            TextoPedido::Mudar => Escolha::Mudar(texto.to_owned()),
        }
    }
}

/// O botão `r` (na ordem de [`crate::modelo::DecisaoVm::respostas`]) da espera `e`, cujo cartão mostra `pedido`.
pub fn acao_da_resposta(e: &Espera, pedido: &Pedido, r: usize) -> Option<AcaoDaResposta> {
    use AcaoDaResposta::*;
    Some(match (pedido, r) {
        (Pedido::Permissao { .. }, r) => Escolher(escolha_por_numero(e, r + 1)?),
        (Pedido::Plano { .. }, 0) => Escolher(Escolha::AprovarPlano),
        (Pedido::Plano { .. }, 1) => PedirTexto(TextoPedido::Mudanca),
        (Pedido::Plano { .. }, 2) => Escolher(Escolha::RecusarPlano),
        (Pedido::Proposta { .. }, 0) => Escolher(Escolha::Aceitar),
        (Pedido::Proposta { .. }, 1) => PedirTexto(TextoPedido::Mudar),
        (Pedido::Proposta { .. }, 2) => Escolher(Escolha::Cancelar),
        (Pedido::Atencao { .. }, 0) => RecrutarDeNovo,
        (Pedido::Atencao { .. }, 1) => VerUltimas,
        (Pedido::Atencao { .. }, 2) => Dispensar,
        (Pedido::Pergunta { .. }, _) => return None,
        _ => return None,
    })
}

/// A tecla de número `n` (1–9) na decisão aberta: opção da pergunta na ordem mostrada, ou o botão numerado.
pub fn acao_do_numero(e: &Espera, pedido: &Pedido, n: usize) -> Option<AcaoDaResposta> {
    match pedido {
        Pedido::Pergunta { .. } => escolha_por_numero(e, n).map(AcaoDaResposta::Escolher),
        Pedido::Permissao { .. } => acao_da_resposta(e, pedido, n.checked_sub(1)?),
        // Só a primária tem número no plano; na proposta os três seguem a ordem dos botões.
        Pedido::Plano { .. } if n == 1 => Some(AcaoDaResposta::Escolher(Escolha::AprovarPlano)),
        Pedido::Proposta { .. } => acao_da_resposta(e, pedido, n.checked_sub(1)?),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::modelo::Fala;
    use super::*;
    use crate::fonte::{Cenario, Fonte, FonteDemo};
    use argos_core::estado::{Estado, Opcao as OpCore};

    const AGORA: i64 = 1_797_847_200_000; // 2026-12-21 10h00 UTC

    #[test]
    fn the_conversation_shows_the_newest_lines_cut_and_what_it_does_now() {
        let mut m = ModeloDoApp::vazio(AGORA);
        m.fuso_min = 0;
        for i in 0..8 {
            m.coordenador.conversa.push(Fala {
                quem: if i % 2 == 0 {
                    Quem::Voce
                } else {
                    Quem::Coordenador
                },
                em_ms: AGORA + i * 60_000,
                texto: format!("fala {i}"),
            });
        }
        m.coordenador.conversa.push(Fala {
            quem: Quem::Coordenador,
            em_ms: AGORA + 9 * 60_000,
            texto: "x".repeat(CARACTERES_DA_FALA + 50),
        });
        m.coordenador.lendo = Some("Pensando…".into());
        let c = conversa(&m);
        assert_eq!(c.len(), FALAS_NA_COLUNA + 1);
        assert_eq!(c[0], "Coordenador · 10h03\nfala 3");
        assert_eq!(c[1], "Você · 10h04\nfala 4");
        let longa = &c[FALAS_NA_COLUNA - 1];
        assert!(longa.ends_with('…'));
        assert_eq!(
            longa.split('\n').nth(1).unwrap().chars().count(),
            CARACTERES_DA_FALA + 1
        );
        assert_eq!(c[FALAS_NA_COLUNA], "Coordenador · agora\nPensando…");
        m.coordenador.lendo = None;
        assert_eq!(conversa(&m).len(), FALAS_NA_COLUNA);
    }

    #[test]
    fn hora_no_fuso() {
        assert_eq!(hora(AGORA, 0), "10h00");
        assert_eq!(hora(AGORA, -180), "7h00");
        assert_eq!(hora(AGORA + 5 * 60_000, -180), "7h05");
        assert_eq!(hora(0, -180), "21h00");
    }

    #[test]
    fn estado_tem_palavra_tempo_e_inferido() {
        let mut e = super::super::estado_agente(Estado::Trabalhando, AGORA - 12_000);
        assert_eq!(estado(&e, AGORA).texto(), "Trabalhando · 12s");
        e.estado = Estado::Ocioso;
        e.desde_ms = AGORA - 4 * 60_000;
        e.inferido = true;
        assert_eq!(
            estado(&e, AGORA).texto_acessivel(),
            "Ocioso · 4 min (inferido)"
        );
        e.estado = Estado::Erro {
            motivo: "saiu com código 101".into(),
        };
        assert_eq!(estado(&e, AGORA).texto(), "Erro · saiu com código 101");
    }

    #[test]
    fn trechos_marcam_o_que_vem_entre_crases() {
        let t = trechos("Manter o campo `ts` do diário?");
        assert_eq!(
            t,
            vec![
                Trecho::texto("Manter o campo "),
                Trecho::id("ts"),
                Trecho::texto(" do diário?")
            ]
        );
    }

    fn pergunta() -> Pendencia {
        let mut p = Pendencia::padrao("p1", TipoPendencia::Pergunta, "Qual?", AGORA, false);
        p.opcoes = vec![
            OpCore {
                rotulo: "A\ndesc a".into(),
                escolha: Escolha::Opcao(1),
            },
            OpCore {
                rotulo: "B".into(),
                escolha: Escolha::Opcao(2),
            },
        ];
        p.recomendada = Some(1);
        p
    }

    #[test]
    fn numero_segue_a_ordem_mostrada_com_a_recomendada_primeiro() {
        let e = Espera::Pendencia {
            sessao: "s".into(),
            pendencia: pergunta(),
        };
        assert_eq!(escolha_por_numero(&e, 1), Some(Escolha::Opcao(2)));
        assert_eq!(escolha_por_numero(&e, 2), Some(Escolha::Opcao(1)));
        assert_eq!(escolha_por_numero(&e, 3), None);
        assert_eq!(escolha_por_numero(&e, 0), None);
        assert_eq!(escolha_recomendada(&e), Some(Escolha::Opcao(2)));
        let Pedido::Pergunta { opcoes, .. } = pedido_da_pendencia(&pergunta(), &[]) else {
            panic!()
        };
        assert_eq!(opcoes[0].descricao.as_deref(), Some("desc a"));
        assert!(opcoes[1].recomendada);
    }

    #[test]
    fn permissao_separa_ferramenta_e_comando() {
        let p = Pendencia::padrao(
            "p",
            TipoPendencia::Permissao,
            "Bash: cargo test",
            AGORA,
            true,
        );
        assert_eq!(
            pedido_da_pendencia(&p, &[]),
            Pedido::Permissao {
                ferramenta: "Bash".into(),
                comando: "cargo test".into()
            }
        );
        let e = Espera::Pendencia {
            sessao: "s".into(),
            pendencia: p,
        };
        assert_eq!(escolha_por_numero(&e, 2), Some(Escolha::Sempre));
    }

    #[test]
    fn demo_padrao_vira_coluna_e_barra_coerentes() {
        let f = FonteDemo::nova(Cenario::Padrao, AGORA);
        let m = f.modelo();
        let esperas = m.esperas();
        assert_eq!(esperas.len(), 5);
        let c = coluna(m, &esperas, 0, &|_| Vec::new());
        assert_eq!(c.decisoes[0].agente, "diario-v2");
        assert_eq!(c.decisoes[0].tipo_e_projeto(), "opencode · Hades-Core");
        assert!(
            c.decisoes
                .iter()
                .any(|d| matches!(d.pedido, Pedido::Atencao { .. }))
        );
        // A barra conta quem espera você; o agente com erro fica na caixa como "precisa de atenção".
        assert_eq!(esperando(&esperas), 4);
        let b = barra(m, esperando(&esperas));
        assert_eq!(b.contagem(), "11 agentes + coordenador · 4 esperando você");
        assert!(faixas(m).is_empty());
    }

    #[test]
    fn faixas_dos_cenarios_de_falha() {
        for (c, tom) in [
            (Cenario::SupervisorNaoResponde, TomDaFaixa::Erro),
            (Cenario::SupervisorMorreu, TomDaFaixa::Aviso),
            (Cenario::CanvasIlegivel, TomDaFaixa::Erro),
            (Cenario::SemWorkRoot, TomDaFaixa::Aviso),
        ] {
            let f = FonteDemo::nova(c, AGORA);
            let fx = faixas(f.modelo());
            assert_eq!(fx.len(), 1, "{c:?}");
            assert_eq!(fx[0].tom, tom, "{c:?}");
            assert!(fx[0].acao.is_some(), "{c:?}");
        }
    }

    #[test]
    fn proposta_de_recrutar_mostra_itens_e_aceitar_com_numero() {
        let p = Proposta::Recrutar {
            agentes: vec![argos_core::proposta::PedidoRecrutar {
                adaptador: "codex".into(),
                nome: Some("revisor-codex".into()),
                modelo: Some("gpt-5".into()),
                ..Default::default()
            }],
            custo_estimado_usd: Some(0.4),
        };
        let Pedido::Proposta { itens, aceitar, .. } = pedido_da_proposta(&p) else {
            panic!()
        };
        assert_eq!(aceitar, "Recrutar 1");
        assert_eq!(itens[0].titulo, "revisor-codex");
        assert_eq!(itens[0].descricao.as_deref(), Some("codex · gpt-5"));
    }
    #[test]
    fn botoes_e_numeros_viram_a_acao_certa() {
        let f = FonteDemo::nova(Cenario::Padrao, AGORA);
        let m = f.modelo();
        let esperas = m.esperas();
        let col = coluna(m, &esperas, 0, &|_| Vec::new());
        let achar = |p: fn(&Pedido) -> bool| {
            let i = col.decisoes.iter().position(|d| p(&d.pedido)).unwrap();
            (&esperas[i], &col.decisoes[i].pedido)
        };
        let (e, p) = achar(|p| matches!(p, Pedido::Permissao { .. }));
        assert_eq!(
            acao_da_resposta(e, p, 0),
            Some(AcaoDaResposta::Escolher(Escolha::Permitir))
        );
        assert_eq!(
            acao_do_numero(e, p, 3),
            Some(AcaoDaResposta::Escolher(Escolha::Negar))
        );
        let (e, p) = achar(|p| matches!(p, Pedido::Plano { .. }));
        assert_eq!(
            acao_da_resposta(e, p, 1),
            Some(AcaoDaResposta::PedirTexto(TextoPedido::Mudanca))
        );
        assert_eq!(acao_do_numero(e, p, 2), None);
        let (e, p) = achar(|p| matches!(p, Pedido::Proposta { .. }));
        assert_eq!(
            acao_da_resposta(e, p, 2),
            Some(AcaoDaResposta::Escolher(Escolha::Cancelar))
        );
        let (e, p) = achar(|p| matches!(p, Pedido::Pergunta { .. }));
        assert_eq!(acao_da_resposta(e, p, 0), None);
        // A recomendada aparece primeiro: o 1 é ela.
        assert_eq!(
            acao_do_numero(e, p, 1).map(|a| match a {
                AcaoDaResposta::Escolher(x) => Some(x),
                _ => None,
            }),
            Some(escolha_recomendada(e))
        );
        assert_eq!(
            TextoPedido::Mudar.escolha("dois só"),
            Escolha::Mudar("dois só".into())
        );
    }
}
