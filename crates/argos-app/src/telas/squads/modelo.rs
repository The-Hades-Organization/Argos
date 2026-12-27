//! Squads sem gpui: da biblioteca e do histórico do `argos-core` para a paleta, a planta, o balão e a faixa; e a
//! sequência proposta → solto → convocando → convocado.

use argos_core::tr;
use argos_core::trf;
use std::collections::BTreeMap;

use argos_core::canvas::EntradaHistorico;
use argos_core::squad::{EntradaBiblioteca, EstadoSquad, Manifesto, ordem_topologica};

use crate::modelo::{
    BalaoDeTarefaVm, CaboDaPlanta, CelulaVm, Convocacao, EstadoDoAgente, EstadoDoBalao,
    EstadoDoPapel, FaixaDoSquadVm, ItemDeSquad, PaletaDeSquadsVm, PapelDaPlantaVm, PlantaDoSquadVm,
    UsoDoSquad,
};

/// "US$ 1.22", or "US$ 1,22" in Portuguese.
pub fn dinheiro(v: f64) -> String {
    format!("US$ {}", argos_core::decimal(v, 2))
}

/// Uma convocação passada, juntando os agentes do histórico que vieram dela.
#[derive(Clone, Debug, PartialEq)]
pub struct ConvocacaoPassada {
    pub id: String,
    pub squad: String,
    /// Fim da última entrega, em ms.
    pub fim_ms: i64,
    pub custo: f64,
    pub ok: bool,
    /// "Pronto" ou "Parou: revisor sem crédito".
    pub resultado: String,
    /// Projeto (o alvo, na paleta).
    pub alvo: String,
}

/// Separa o id do squad do id da convocação (`<squad>-AAAAMMDD-HHMMSS`).
pub fn squad_da_convocacao(id: &str) -> &str {
    let partes: Vec<&str> = id.rsplitn(3, '-').collect();
    match partes.as_slice() {
        [hora, data, squad]
            if hora.len() == 6
                && data.len() == 8
                && hora.chars().all(|c| c.is_ascii_digit())
                && data.chars().all(|c| c.is_ascii_digit()) =>
        {
            squad
        }
        _ => id,
    }
}

/// Motivos de encerramento que contam como entrega.
fn motivo_ok(m: &str) -> bool {
    let m = m.to_lowercase();
    // The history keeps the text of the language it was written in.
    [
        "pronto",
        "entreg",
        tr("dismissed", "dispensado"),
        "done",
        "ready",
        "deliver",
        "dismissed",
    ]
    .iter()
    .any(|x| m.contains(x))
        || m == "fim"
}

/// Agrupa o histórico por convocação, da mais nova para a mais velha.
pub fn convocacoes(h: &[EntradaHistorico]) -> Vec<ConvocacaoPassada> {
    let mut m: BTreeMap<String, ConvocacaoPassada> = BTreeMap::new();
    for e in h {
        let Some(c) = &e.convocacao else {
            continue;
        };
        let x = m.entry(c.clone()).or_insert_with(|| ConvocacaoPassada {
            id: c.clone(),
            squad: squad_da_convocacao(c).to_owned(),
            fim_ms: 0,
            custo: 0.0,
            ok: true,
            resultado: tr("Ready", "Pronto").into(),
            alvo: e.projeto.clone().unwrap_or_default(),
        });
        x.fim_ms = x.fim_ms.max(e.encerrado_em_ms);
        x.custo += e.custo_usd.unwrap_or(0.0);
        if !motivo_ok(&e.motivo) && x.ok {
            x.ok = false;
            x.resultado = trf!("Stopped: {} {}", "Parou: {} {}", e.nome, e.motivo);
        }
    }
    let mut v: Vec<_> = m.into_values().collect();
    v.sort_by_key(|c| std::cmp::Reverse(c.fim_ms));
    v
}

/// "27/11" de um instante em ms (UTC; o histórico é por dia).
pub fn dia(ms: i64) -> String {
    let dias = ms.div_euclid(86_400_000);
    // Algoritmo de dias civis (Howard Hinnant).
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    crate::modelo::formato::day(mes as u32, d as u32)
}

/// Os papéis na ordem em que trabalham (dependências primeiro).
pub fn papeis_em_ordem(m: &Manifesto) -> Vec<String> {
    ordem_topologica(&m.membros)
        .unwrap_or_else(|_| m.membros.iter().map(|x| x.papel.clone()).collect())
}

/// O uso de um squad: "12× · US$ 1,22 em média · última 27/11".
pub fn uso(e: &EntradaBiblioteca, passadas: &[ConvocacaoPassada]) -> UsoDoSquad {
    let s = match &e.squad {
        Ok(s) => s,
        Err(err) => {
            return UsoDoSquad::Invalido {
                arquivo: err
                    .arquivo
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "squad.toml".into()),
                erro: match err.linha {
                    Some(l) => trf!("line {l}: {}", "linha {l}: {}", err.mensagem),
                    None => err.mensagem.clone(),
                },
            };
        }
    };
    let minhas: Vec<_> = passadas.iter().filter(|c| c.squad == e.id).collect();
    if s.manifesto.estado == EstadoSquad::Aposentado {
        return UsoDoSquad::Aposentado(match minhas.first() {
            Some(c) => trf!("retired · last {}", "aposentado · última {}", dia(c.fim_ms)),
            None => tr("retired", "aposentado").into(),
        });
    }
    if minhas.is_empty() {
        return UsoDoSquad::Proposta;
    }
    let media = minhas.iter().map(|c| c.custo).sum::<f64>() / minhas.len() as f64;
    UsoDoSquad::Convocado(trf!(
        "{}× · {} on average · last {}",
        "{}× · {} em média · última {}",
        minhas.len(),
        dinheiro(media),
        dia(minhas[0].fim_ms)
    ))
}

/// Item da paleta.
pub fn item(e: &EntradaBiblioteca, passadas: &[ConvocacaoPassada]) -> ItemDeSquad {
    let (nome, papeis) = match &e.squad {
        Ok(s) => (
            s.manifesto.nome.clone(),
            papeis_em_ordem(&s.manifesto).join(" · "),
        ),
        Err(_) => (e.id.clone(), String::new()),
    };
    ItemDeSquad {
        nome,
        papeis,
        uso: uso(e, passadas),
    }
}

/// A paleta: ativos e inválidos (aposentados contam à parte), filtrados pela busca, com as convocações do
/// escolhido.
pub fn paleta(
    bib: &[EntradaBiblioteca],
    passadas: &[ConvocacaoPassada],
    busca: &str,
    selecionado: Option<&str>,
) -> (PaletaDeSquadsVm, Vec<String>) {
    let q = busca.trim().to_lowercase();
    let mut ids = Vec::new();
    let mut itens = Vec::new();
    let mut aposentados = 0;
    for e in bib {
        let it = item(e, passadas);
        if matches!(it.uso, UsoDoSquad::Aposentado(_)) {
            aposentados += 1;
            continue;
        }
        if !q.is_empty()
            && !it.nome.to_lowercase().contains(&q)
            && !it.papeis.to_lowercase().contains(&q)
        {
            continue;
        }
        ids.push(e.id.clone());
        itens.push(it);
    }
    let sel = selecionado.and_then(|s| ids.iter().position(|x| x == s));
    let do_escolhido: Vec<_> = sel
        .map(|i| passadas.iter().filter(|c| c.squad == ids[i]).collect())
        .unwrap_or_default();
    let historico = do_escolhido
        .iter()
        .take(3)
        .map(|c| Convocacao {
            data: dia(c.fim_ms),
            alvo: c.alvo.clone(),
            resultado: c.resultado.clone(),
            ok: c.ok,
            custo: dinheiro(c.custo),
        })
        .collect();
    (
        PaletaDeSquadsVm {
            busca: busca.to_owned(),
            itens,
            selecionado: sel,
            historico,
            total_convocacoes: do_escolhido.len() as u32,
            aposentados,
        },
        ids,
    )
}

/// Estimated cost: the average of the past summons; without them, the budget of the manifest, which Argos only shows;
/// without both, nothing.
pub fn custo_estimado(
    m: &Manifesto,
    squad: &str,
    passadas: &[ConvocacaoPassada],
) -> Option<String> {
    let minhas: Vec<_> = passadas.iter().filter(|c| c.squad == squad).collect();
    if !minhas.is_empty() {
        let media = minhas.iter().map(|c| c.custo).sum::<f64>() / minhas.len() as f64;
        return Some(format!("~{}", dinheiro(media)));
    }
    m.orcamento.map(|o| {
        trf!(
            "budget {}, not a limit",
            "orçamento {}, não é limite",
            dinheiro(o)
        )
    })
}

/// A planta de um manifesto, com o estado de cada papel. `anterior` marca o que mudou numa edição.
pub fn planta(
    m: &Manifesto,
    estado: EstadoDoPapel,
    anterior: Option<&Manifesto>,
    resumo: &str,
) -> PlantaDoSquadVm {
    let ordem = papeis_em_ordem(m);
    let papeis: Vec<PapelDaPlantaVm> = ordem
        .iter()
        .filter_map(|p| m.membros.iter().find(|x| &x.papel == p))
        .map(|x| {
            let era = anterior
                .and_then(|a| a.membros.iter().find(|y| y.papel == x.papel))
                .and_then(|y| {
                    let mut mud = Vec::new();
                    if y.adaptador != x.adaptador {
                        mud.push(y.adaptador.clone());
                    }
                    if y.modelo != x.modelo {
                        mud.push(y.modelo.clone());
                    }
                    (!mud.is_empty()).then(|| mud.join(" · "))
                });
            let novo = anterior.is_some_and(|a| !a.membros.iter().any(|y| y.papel == x.papel));
            PapelDaPlantaVm {
                papel: x.papel.clone(),
                tipo: x.adaptador.clone(),
                modelo: x.modelo.clone(),
                entrega: x.entrega.descricao.clone(),
                estado: match (era, novo) {
                    (Some(era), _) => EstadoDoPapel::Mudou { era },
                    (None, true) => EstadoDoPapel::Mudou {
                        era: tr("new role", "papel novo").into(),
                    },
                    _ => estado.clone(),
                },
            }
        })
        .collect();
    let mut cabos = Vec::new();
    for (i, x) in papeis.iter().enumerate().skip(1) {
        let anterior_ = &papeis[i - 1].papel;
        let membro = m.membros.iter().find(|y| y.papel == x.papel);
        if membro.is_some_and(|y| y.depende_de.iter().any(|d| d == anterior_)) {
            let arquivo = m
                .membros
                .iter()
                .find(|y| &y.papel == anterior_)
                .map(|y| y.entrega.arquivo.clone())
                .unwrap_or_default();
            let rotulo = std::path::Path::new(&arquivo)
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or(arquivo);
            cabos.push(CaboDaPlanta {
                de: i - 1,
                para: i,
                rotulo,
            });
        }
    }
    PlantaDoSquadVm {
        nome: m.nome.clone(),
        resumo: resumo.to_owned(),
        papeis,
        cabos,
    }
}

/// Quantos papéis mudaram de uma revisão para outra (novos, removidos ou com tipo/modelo trocado).
pub fn mudancas(novo: &Manifesto, anterior: &Manifesto) -> usize {
    let trocados = novo
        .membros
        .iter()
        .filter(|x| {
            anterior
                .membros
                .iter()
                .find(|y| y.papel == x.papel)
                .is_none_or(|y| y.adaptador != x.adaptador || y.modelo != x.modelo)
        })
        .count();
    let removidos = anterior
        .membros
        .iter()
        .filter(|y| !novo.membros.iter().any(|x| x.papel == y.papel))
        .count();
    trocados + removidos
}

/// "1 mudança", "3 mudanças".
pub fn texto_de_mudancas(n: usize) -> String {
    match n {
        1 => tr("1 change", "1 mudança").into(),
        n => trf!("{n} changes", "{n} mudanças"),
    }
}

/// Onde o squad está agora. Há uma só por tela: o tamanho da variante com o manifesto não pesa.
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum Fase {
    /// Só a paleta (ou nada) no quadro.
    Livre,
    /// O coordenador propôs um squad (novo ou editado); a planta tracejada espera aprovação.
    Proposta {
        id: String,
        manifesto: Manifesto,
        anterior: Option<Manifesto>,
        versao: u32,
    },
    /// Solto no quadro, esperando a tarefa.
    Solto { id: String, tarefa: String },
    /// Pedido feito, esperando o supervisor.
    Convocando { id: String, tarefa: String },
    /// Convocação falhou; o balão mostra o motivo e "Tentar de novo".
    Falhou {
        id: String,
        tarefa: String,
        motivo: String,
    },
    /// Convocado: a faixa com uma célula por membro.
    Convocado {
        id: String,
        convocacao: String,
        hora: String,
        desdobrado: bool,
        celulas: Vec<CelulaVm>,
    },
}

impl Fase {
    pub fn id(&self) -> Option<&str> {
        match self {
            Fase::Livre => None,
            Fase::Proposta { id, .. }
            | Fase::Solto { id, .. }
            | Fase::Convocando { id, .. }
            | Fase::Falhou { id, .. }
            | Fase::Convocado { id, .. } => Some(id),
        }
    }

    /// `Esc`: tira o squad solto do quadro (o convocado e a proposta ficam).
    pub fn esc(&mut self) -> bool {
        match self {
            Fase::Solto { .. } | Fase::Falhou { .. } => {
                *self = Fase::Livre;
                true
            }
            _ => false,
        }
    }

    /// `F`: recolhe ou desdobra o convocado.
    pub fn dobrar(&mut self) -> bool {
        if let Fase::Convocado { desdobrado, .. } = self {
            *desdobrado = !*desdobrado;
            return true;
        }
        false
    }

    /// Pode convocar agora (tarefa escrita, nada em curso).
    pub fn pode_convocar(&self) -> bool {
        matches!(self, Fase::Solto { tarefa, .. } | Fase::Falhou { tarefa, .. } if !tarefa.trim().is_empty())
    }

    /// Passa a convocando.
    pub fn convocar(&mut self) -> Option<(String, String)> {
        if !self.pode_convocar() {
            return None;
        }
        let (Fase::Solto { id, tarefa } | Fase::Falhou { id, tarefa, .. }) = self.clone() else {
            return None;
        };
        *self = Fase::Convocando {
            id: id.clone(),
            tarefa: tarefa.clone(),
        };
        Some((id, tarefa))
    }

    pub fn definir_tarefa(&mut self, texto: &str) {
        if let Fase::Solto { tarefa, .. } | Fase::Falhou { tarefa, .. } = self {
            *tarefa = texto.to_owned();
        }
    }
}

/// O balão da tarefa para a fase.
pub fn balao(
    fase: &Fase,
    nome: &str,
    membros: u32,
    worktree: &str,
    custo: Option<String>,
) -> Option<BalaoDeTarefaVm> {
    let estado = match fase {
        Fase::Solto { tarefa, .. } if tarefa.trim().is_empty() => EstadoDoBalao::Vazio,
        Fase::Solto { .. } => EstadoDoBalao::Preenchido,
        Fase::Convocando { .. } => EstadoDoBalao::Convocando,
        Fase::Falhou { motivo, .. } => EstadoDoBalao::Erro(motivo.clone()),
        _ => return None,
    };
    Some(BalaoDeTarefaVm {
        squad: nome.to_owned(),
        membros,
        worktree: worktree.to_owned(),
        custo_estimado: custo.unwrap_or_else(|| tr("no estimate", "sem estimativa").into()),
        estado,
    })
}

/// Nome de worktree sugerido pela tarefa: "issue #212: lock não libera" → "lock-nao-libera".
pub fn worktree_da_tarefa(tarefa: &str) -> String {
    let sem_prefixo = tarefa.split_once(':').map(|(_, d)| d).unwrap_or(tarefa);
    let mut s = String::new();
    for c in sem_prefixo.chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            c => c.to_ascii_lowercase(),
        };
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let partes: Vec<&str> = s.trim_matches('-').split('-').take(3).collect();
    if partes.is_empty() || partes[0].is_empty() {
        "squad".into()
    } else {
        partes.join("-")
    }
}

/// A faixa do convocado: "convocado 14h12 · US$ 1,02 de ~US$ 2,40".
pub fn faixa(
    nome: &str,
    hora: &str,
    gasto: Option<f64>,
    estimado: Option<&str>,
    celulas: &[CelulaVm],
) -> FaixaDoSquadVm {
    let mut resumo = trf!("summoned {hora}", "convocado {hora}");
    if let Some(g) = gasto {
        resumo.push_str(&format!(" · {}", dinheiro(g)));
        if let Some(e) = estimado {
            // Only an average of past summons is an amount to compare with.
            if e.starts_with('~') {
                resumo.push_str(&trf!(" of {e}", " de {e}"));
            } else {
                resumo.push_str(&format!(" · {e}"));
            }
        }
    }
    let pronto = !celulas.is_empty()
        && celulas
            .iter()
            .all(|c| matches!(c.estado.estado, crate::modelo::Estado::Encerrado));
    FaixaDoSquadVm {
        nome: nome.to_owned(),
        resumo,
        celulas: celulas.to_vec(),
        pronto,
    }
}

/// Células iniciais de uma convocação: o primeiro trabalha, os outros aguardam a entrega do anterior.
pub fn celulas_iniciais(m: &Manifesto) -> Vec<CelulaVm> {
    let ordem = papeis_em_ordem(m);
    ordem
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let membro = m.membros.iter().find(|x| &x.papel == p);
            let estado = match membro.and_then(|x| x.depende_de.first()) {
                None => EstadoDoAgente::new(crate::modelo::Estado::Trabalhando),
                Some(_) if i == 0 => EstadoDoAgente::new(crate::modelo::Estado::Trabalhando),
                Some(d) => {
                    let arq = m
                        .membros
                        .iter()
                        .find(|x| &x.papel == d)
                        .map(|x| {
                            std::path::Path::new(&x.entrega.arquivo)
                                .file_name()
                                .map(|f| f.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        })
                        .unwrap_or_default();
                    EstadoDoAgente::new(crate::modelo::Estado::Iniciando)
                        .rotulo(trf!("Waiting for {arq}", "Aguarda {arq}"))
                }
            };
            CelulaVm {
                nome: p.clone(),
                estado,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use argos_core::squad::ler_manifesto;

    const M: &str = r#"contrato = 1
id = "conc"
nome = "Concorrência no hades-core"
especialidade = "Bugs de concorrência"
estado = "ativo"
revisao = 2
pronto_quando = "o teste de repro passa 1000 vezes"
orcamento = 5.0

[entrada]
tarefa = "O issue"
dir = "Raiz"

[[membros]]
papel = "investigador"
adaptador = "claude-code"
modelo = "opus"
brief = "membros/investigador.md"
le = ["crates/hades-core/src/lock.rs"]
entrega = { descricao = "Causa", arquivo = "causa.md" }

[[membros]]
papel = "autor"
adaptador = "codex"
modelo = "gpt-5"
brief = "membros/autor.md"
le = ["{entrega:investigador}"]
entrega = { descricao = "Patch", arquivo = "patch.diff" }
depende_de = ["investigador"]

[[membros]]
papel = "revisor"
adaptador = "gemini-cli"
modelo = "2.5 pro"
brief = "membros/revisor.md"
le = ["{entrega:autor}"]
entrega = { descricao = "Parecer", arquivo = "parecer.md" }
depende_de = ["autor"]
"#;

    fn h(conv: &str, nome: &str, fim: i64, custo: f64, motivo: &str) -> EntradaHistorico {
        EntradaHistorico {
            sessao: format!("s-{nome}-{fim}"),
            nome: nome.into(),
            adaptador: "codex".into(),
            projeto: Some("Hades-Core".into()),
            convocacao: Some(conv.into()),
            sessao_agente: None,
            inicio_ms: None,
            encerrado_em_ms: fim,
            motivo: motivo.into(),
            custo_usd: Some(custo),
            resumo: None,
        }
    }

    #[test]
    fn id_da_convocacao_separa_o_squad() {
        assert_eq!(
            squad_da_convocacao("revisao-pr-20261127-141200"),
            "revisao-pr"
        );
        assert_eq!(squad_da_convocacao("solto"), "solto");
    }

    #[test]
    fn convocacoes_somam_custo_e_marcam_quem_parou() {
        let v = convocacoes(&[
            h("rev-20261127-100000", "a", 1_796_000_000_000, 0.5, "pronto"),
            h(
                "rev-20261127-100000",
                "b",
                1_796_000_100_000,
                0.68,
                "pronto",
            ),
            h(
                "rev-20261120-100000",
                "revisor",
                1_795_000_000_000,
                0.41,
                "sem crédito",
            ),
        ]);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].squad, "rev");
        assert!((v[0].custo - 1.18).abs() < 1e-9);
        assert!(v[0].ok);
        assert!(!v[1].ok);
        assert_eq!(v[1].resultado, "Parou: revisor sem crédito");
        assert_eq!(dinheiro(v[0].custo), "US$ 1,18");
    }

    #[test]
    fn dia_em_utc() {
        assert_eq!(dia(0), "01/01");
        // 2026-11-27 12:00 UTC
        assert_eq!(dia(1_795_780_800_000), "27/11");
    }

    #[test]
    fn planta_em_ordem_com_cabos_e_mudancas() {
        let novo = ler_manifesto(M).unwrap();
        let mut velho = novo.clone();
        velho.membros[2].adaptador = "claude-code".into();
        velho.membros[2].modelo = "sonnet".into();
        let p = planta(&novo, EstadoDoPapel::Proposta, Some(&velho), "proposta");
        assert_eq!(
            p.papeis
                .iter()
                .map(|x| x.papel.as_str())
                .collect::<Vec<_>>(),
            ["investigador", "autor", "revisor"]
        );
        assert_eq!(p.cabos.len(), 2);
        assert_eq!(p.cabos[0].rotulo, "causa.md");
        assert_eq!(
            p.papeis[2].estado,
            EstadoDoPapel::Mudou {
                era: "claude-code · sonnet".into()
            }
        );
        assert_eq!(p.papeis[0].estado, EstadoDoPapel::Proposta);
        assert_eq!(mudancas(&novo, &velho), 1);
        assert_eq!(texto_de_mudancas(1), "1 mudança");
    }

    #[test]
    fn fase_solto_convoca_so_com_tarefa_e_esc_tira() {
        let mut f = Fase::Solto {
            id: "conc".into(),
            tarefa: String::new(),
        };
        assert!(!f.pode_convocar());
        assert!(f.convocar().is_none());
        f.definir_tarefa("issue #212");
        assert_eq!(f.convocar(), Some(("conc".into(), "issue #212".into())));
        assert!(matches!(f, Fase::Convocando { .. }));
        assert!(!f.esc(), "convocando não sai com Esc");
        let mut g = Fase::Solto {
            id: "x".into(),
            tarefa: String::new(),
        };
        assert!(g.esc());
        assert_eq!(g, Fase::Livre);
    }

    #[test]
    fn worktree_e_custo() {
        assert_eq!(
            worktree_da_tarefa("issue #212: lock não libera quando o dono morre"),
            "lock-nao-libera"
        );
        let m = ler_manifesto(M).unwrap();
        assert_eq!(
            custo_estimado(&m, "conc", &[]).as_deref(),
            Some("orçamento US$ 5,00, não é limite")
        );
        // The strip compares the cost with an average, never with the budget.
        let strip = |e: &str| faixa("conc", "14h12", Some(1.02), Some(e), &[]).resumo;
        assert_eq!(
            strip("~US$ 2,40"),
            "convocado 14h12 · US$ 1,02 de ~US$ 2,40"
        );
        assert_eq!(
            strip("orçamento US$ 5,00, não é limite"),
            "convocado 14h12 · US$ 1,02 · orçamento US$ 5,00, não é limite"
        );
    }

    #[test]
    fn celulas_comecam_pelo_primeiro() {
        let m = ler_manifesto(M).unwrap();
        let c = celulas_iniciais(&m);
        assert_eq!(c.len(), 3);
        assert_eq!(c[0].estado.estado, crate::modelo::Estado::Trabalhando);
        assert_eq!(c[1].estado.estado, crate::modelo::Estado::Iniciando);
        assert_eq!(c[1].estado.palavra(), "Aguarda causa.md");
    }
}
