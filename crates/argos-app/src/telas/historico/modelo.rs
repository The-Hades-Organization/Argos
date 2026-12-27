//! Histórico sem gpui: os agentes encerrados e as convocações, por dia, com filtro por squad e por texto, o que
//! cada agente fez e quanto custou.

use argos_core::tr;
use argos_core::trf;
use std::collections::BTreeMap;

use argos_core::canvas::EntradaHistorico;

use crate::telas::squads::modelo::{dinheiro, squad_da_convocacao};

/// Um agente encerrado, pronto para a linha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDoHistorico {
    pub sessao: String,
    pub nome: String,
    pub tipo: String,
    pub projeto: Option<String>,
    /// "14h05".
    pub hora: String,
    /// "38 min", "2 h 10 min"; `None` sem início.
    pub duracao: Option<String>,
    /// Motivo do fim ("pronto", "dispensado por você", "erro: ...").
    pub motivo: String,
    /// O fim foi um problema (erro, sem crédito): o motivo aparece em vermelho.
    pub problema: bool,
    pub custo: Option<String>,
    /// O que o agente fez (última resposta, resumida).
    pub resumo: Option<String>,
}

/// Uma linha da lista: um agente solto ou uma convocação com os membros dentro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemDoHistorico {
    Agente(LinhaDoHistorico),
    Convocacao {
        id: String,
        squad: String,
        hora: String,
        custo: Option<String>,
        ok: bool,
        membros: Vec<LinhaDoHistorico>,
    },
}

impl ItemDoHistorico {
    fn fim(&self, h: &[EntradaHistorico]) -> i64 {
        let sessao = match self {
            ItemDoHistorico::Agente(l) => &l.sessao,
            ItemDoHistorico::Convocacao { membros, .. } => match membros.first() {
                Some(m) => &m.sessao,
                None => return 0,
            },
        };
        h.iter()
            .find(|e| &e.sessao == sessao)
            .map(|e| e.encerrado_em_ms)
            .unwrap_or(0)
    }
}

/// Um dia da lista.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiaDoHistorico {
    /// "Hoje", "Ontem", "27/11".
    pub titulo: String,
    pub custo: String,
    pub itens: Vec<ItemDoHistorico>,
}

/// O filtro de cima.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FiltroDoHistorico {
    /// Só as convocações deste squad.
    pub squad: Option<String>,
    pub texto: String,
}

/// Hora local "14h05" de um instante, com o deslocamento do fuso em segundos.
pub fn hora(ms: i64, fuso_s: i64) -> String {
    let s = ms.div_euclid(1000) + fuso_s;
    let m = s.div_euclid(60).rem_euclid(60);
    let h = s.div_euclid(3600).rem_euclid(24);
    crate::modelo::formato::hora(h as u8, m as u8)
}

/// Dia local (número de dias desde 1970) de um instante.
pub fn dia_local(ms: i64, fuso_s: i64) -> i64 {
    (ms.div_euclid(1000) + fuso_s).div_euclid(86_400)
}

/// "38 min", "2 h 10 min", "menos de 1 min".
pub fn duracao(ms: i64) -> String {
    let min = ms / 60_000;
    match min {
        0 => tr("less than 1 min", "menos de 1 min").into(),
        m if m < 60 => format!("{m} min"),
        m if m % 60 == 0 => format!("{} h", m / 60),
        m => format!("{} h {} min", m / 60, m % 60),
    }
}

fn problema(motivo: &str) -> bool {
    let m = motivo.to_lowercase();
    // The history keeps the text of the language it was written in.
    [
        "erro", "falh", "crédito", "credito", "morreu", "caiu", "limite", "fail", "credit", "died",
        "limit", "crash",
    ]
    .iter()
    .any(|p| m.contains(p))
}

/// Linha de um agente.
pub fn linha_do_historico(e: &EntradaHistorico, fuso_s: i64) -> LinhaDoHistorico {
    LinhaDoHistorico {
        sessao: e.sessao.clone(),
        nome: e.nome.clone(),
        tipo: e.adaptador.clone(),
        projeto: e.projeto.clone(),
        hora: hora(e.encerrado_em_ms, fuso_s),
        duracao: e
            .inicio_ms
            .filter(|i| *i <= e.encerrado_em_ms)
            .map(|i| duracao(e.encerrado_em_ms - i)),
        motivo: e.motivo.clone(),
        problema: problema(&e.motivo),
        custo: e.custo_usd.map(dinheiro),
        resumo: e.resumo.clone().filter(|r| !r.trim().is_empty()),
    }
}

fn casa(e: &EntradaHistorico, f: &FiltroDoHistorico) -> bool {
    if let Some(sq) = &f.squad
        && e.convocacao.as_deref().map(squad_da_convocacao) != Some(sq.as_str())
    {
        return false;
    }
    let q = f.texto.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    [
        Some(e.nome.as_str()),
        Some(e.adaptador.as_str()),
        e.projeto.as_deref(),
        e.resumo.as_deref(),
        Some(e.motivo.as_str()),
        e.convocacao.as_deref(),
    ]
    .into_iter()
    .flatten()
    .any(|c| c.to_lowercase().contains(&q))
}

/// A lista por dia, do mais novo para o mais velho; convocações agrupam os membros.
pub fn dias(
    h: &[EntradaHistorico],
    f: &FiltroDoHistorico,
    agora_ms: i64,
    fuso_s: i64,
) -> Vec<DiaDoHistorico> {
    let hoje = dia_local(agora_ms, fuso_s);
    let mut por_dia: BTreeMap<i64, (Vec<ItemDoHistorico>, f64)> = BTreeMap::new();
    let mut convs: BTreeMap<String, (i64, Vec<&EntradaHistorico>)> = BTreeMap::new();
    for e in h.iter().filter(|e| casa(e, f)) {
        match &e.convocacao {
            Some(c) => {
                let x = convs.entry(c.clone()).or_insert((i64::MIN, Vec::new()));
                x.0 = x.0.max(e.encerrado_em_ms);
                x.1.push(e);
            }
            None => {
                let d = por_dia
                    .entry(dia_local(e.encerrado_em_ms, fuso_s))
                    .or_default();
                d.0.push(ItemDoHistorico::Agente(linha_do_historico(e, fuso_s)));
                d.1 += e.custo_usd.unwrap_or(0.0);
            }
        }
    }
    for (id, (fim, mut membros)) in convs {
        membros.sort_by_key(|e| e.encerrado_em_ms);
        let custo: Option<f64> = membros
            .iter()
            .filter_map(|e| e.custo_usd)
            .fold(None, |acc, c| Some(acc.unwrap_or(0.0) + c));
        let ok = membros.iter().all(|e| !problema(&e.motivo));
        let d = por_dia.entry(dia_local(fim, fuso_s)).or_default();
        d.1 += custo.unwrap_or(0.0);
        d.0.push(ItemDoHistorico::Convocacao {
            squad: squad_da_convocacao(&id).to_owned(),
            id,
            hora: hora(fim, fuso_s),
            custo: custo.map(dinheiro),
            ok,
            membros: membros
                .into_iter()
                .map(|e| linha_do_historico(e, fuso_s))
                .collect(),
        });
    }
    let mut v: Vec<DiaDoHistorico> = por_dia
        .into_iter()
        .rev()
        .map(|(d, (mut itens, custo))| {
            itens.sort_by_key(|i| std::cmp::Reverse(i.fim(h)));
            DiaDoHistorico {
                titulo: match hoje - d {
                    0 => tr("Today", "Hoje").into(),
                    1 => tr("Yesterday", "Ontem").into(),
                    _ => crate::telas::squads::modelo::dia(d * 86_400_000),
                },
                custo: dinheiro(custo),
                itens,
            }
        })
        .collect();
    v.retain(|d| !d.itens.is_empty());
    v
}

/// Squads que aparecem no histórico (para o filtro), em ordem alfabética.
pub fn squads(h: &[EntradaHistorico]) -> Vec<String> {
    let mut v: Vec<String> = h
        .iter()
        .filter_map(|e| e.convocacao.as_deref().map(squad_da_convocacao))
        .map(str::to_owned)
        .collect();
    v.sort();
    v.dedup();
    v
}

/// "12 agentes · 3 convocações · US$ 8,40".
pub fn resumo(d: &[DiaDoHistorico], h: &[EntradaHistorico], f: &FiltroDoHistorico) -> String {
    let agentes = h.iter().filter(|e| casa(e, f)).count();
    let convs: usize = d
        .iter()
        .flat_map(|x| &x.itens)
        .filter(|i| matches!(i, ItemDoHistorico::Convocacao { .. }))
        .count();
    let custo: f64 = h
        .iter()
        .filter(|e| casa(e, f))
        .filter_map(|e| e.custo_usd)
        .sum();
    let a = if agentes == 1 {
        tr("1 agent", "1 agente").to_owned()
    } else {
        trf!("{agentes} agents", "{agentes} agentes")
    };
    let c = match convs {
        0 => String::new(),
        1 => tr(" · 1 summons", " · 1 convocação").to_owned(),
        n => trf!(" · {n} summons", " · {n} convocações"),
    };
    format!("{a}{c} · {}", dinheiro(custo))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIA: i64 = 86_400_000;
    // 2026-12-21 15:00 UTC
    const AGORA: i64 = 1_797_865_200_000;

    fn e(nome: &str, fim: i64, conv: Option<&str>, custo: f64, motivo: &str) -> EntradaHistorico {
        EntradaHistorico {
            sessao: format!("s-{nome}-{fim}"),
            nome: nome.into(),
            adaptador: "codex".into(),
            projeto: Some("Hades-Core".into()),
            convocacao: conv.map(str::to_owned),
            sessao_agente: None,
            inicio_ms: Some(fim - 38 * 60_000),
            encerrado_em_ms: fim,
            motivo: motivo.into(),
            custo_usd: Some(custo),
            resumo: Some(format!("{nome} fez a parte dele")),
        }
    }

    fn h() -> Vec<EntradaHistorico> {
        vec![
            e("lock-ttl", AGORA - 3_600_000, None, 0.4, "pronto"),
            e(
                "investigador",
                AGORA - DIA,
                Some("conc-20261220-100000"),
                0.5,
                "pronto",
            ),
            e(
                "autor",
                AGORA - DIA + 60_000,
                Some("conc-20261220-100000"),
                0.7,
                "pronto",
            ),
            e(
                "revisor",
                AGORA - 5 * DIA,
                Some("rev-20261216-100000"),
                0.41,
                "sem crédito",
            ),
        ]
    }

    #[test]
    fn por_dia_com_convocacoes_agrupadas() {
        let d = dias(&h(), &FiltroDoHistorico::default(), AGORA, 0);
        assert_eq!(d.len(), 3);
        assert_eq!(d[0].titulo, "Hoje");
        assert_eq!(d[1].titulo, "Ontem");
        assert_eq!(d[2].titulo, "16/12");
        match &d[1].itens[0] {
            ItemDoHistorico::Convocacao {
                squad,
                membros,
                custo,
                ok,
                ..
            } => {
                assert_eq!(squad, "conc");
                assert_eq!(membros.len(), 2);
                assert_eq!(custo.as_deref(), Some("US$ 1,20"));
                assert!(ok);
            }
            x => panic!("{x:?}"),
        }
        match &d[2].itens[0] {
            ItemDoHistorico::Convocacao { ok, membros, .. } => {
                assert!(!ok);
                assert!(membros[0].problema);
            }
            x => panic!("{x:?}"),
        }
    }

    #[test]
    fn filtro_por_squad_e_texto() {
        let f = FiltroDoHistorico {
            squad: Some("conc".into()),
            texto: String::new(),
        };
        let d = dias(&h(), &f, AGORA, 0);
        assert_eq!(d.len(), 1);
        let f = FiltroDoHistorico {
            squad: None,
            texto: "lock".into(),
        };
        let d = dias(&h(), &f, AGORA, 0);
        assert_eq!(d.len(), 1);
        assert_eq!(squads(&h()), ["conc", "rev"]);
        assert_eq!(
            resumo(
                &dias(&h(), &FiltroDoHistorico::default(), AGORA, 0),
                &h(),
                &FiltroDoHistorico::default()
            ),
            "4 agentes · 2 convocações · US$ 2,01"
        );
    }

    #[test]
    fn hora_e_duracao() {
        assert_eq!(hora(AGORA, -3 * 3600), "12h00");
        assert_eq!(duracao(38 * 60_000), "38 min");
        assert_eq!(duracao(130 * 60_000), "2 h 10 min");
        assert_eq!(duracao(10_000), "menos de 1 min");
        let l = linha_do_historico(&h()[0], 0);
        assert_eq!(l.duracao.as_deref(), Some("38 min"));
        assert_eq!(l.custo.as_deref(), Some("US$ 0,40"));
    }
}
