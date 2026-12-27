//! Do retrato da `fonte` ([`ModeloDoApp`]) para o estado das telas: o foco, o Recrutar, os Adaptadores, os squads e
//! o Histórico. Funções puras, testadas.

use argos_core::trf;
use std::collections::{BTreeMap, BTreeSet};

use argos_core::adaptador::Disponibilidade;
use argos_core::estado::{Escolha, Estado as EstadoCore};
use chrono::Datelike;

use crate::fonte::mapear;
use crate::fonte::{Agente, Espera, EstadoSupervisor, ModeloDoApp};
use crate::modelo::{DetalhesVm, Estado, EstadoDoAgente, LinhaDaSessaoVm, LinhaDeTerminal};
use crate::telas::foco::{AgenteEmFoco, TrocaOferecida};
use crate::telas::recrutar::{AgenteAnterior, PedidoDeRecrutar, Quando};

/// Prazo da troca quando o adaptador não declara um.
const PRAZO_DA_TROCA_S: u64 = 20;

/// Título do squad de uma convocação viva ("Concorrência no hades-core").
fn squad_da_sessao(a: &Agente, m: &ModeloDoApp) -> Option<String> {
    let conv = a.resumo.convocacao.as_deref()?;
    Some(
        m.convocacoes
            .iter()
            .find(|c| c.id == conv)
            .map(|c| c.titulo.clone())
            .unwrap_or_else(|| conv.to_owned()),
    )
}

/// Um agente da fonte, como o foco o mostra. `ultimas` são as últimas linhas da tela dele.
pub fn agente_em_foco(a: &Agente, m: &ModeloDoApp, ultimas: &[String]) -> AgenteEmFoco {
    let r = &a.resumo;
    let e = &r.estado;
    let no = mapear::no_de_agente(a, m);
    let mut f = AgenteEmFoco::new(&r.sessao, &r.nome, &r.adaptador, no.estado.clone());
    f.projeto = r.projeto.clone();
    let diretorio = mapear::encurtar_casa(&r.dir);
    let squad = squad_da_sessao(a, m);
    f.sessao = LinhaDaSessaoVm {
        modelo: no.modelo.clone(),
        custo_usd: no.custo_usd,
        contexto: e.contexto.map(|_| no.contexto),
        branch: a.branch.clone(),
        diretorio: Some(diretorio.clone()),
        squad: squad.clone(),
    };
    let dia = |ms: i64| (ms.div_euclid(86_400_000), ms);
    let iniciado = {
        let h = mapear::hora(r.inicio_ms, m.fuso_min);
        let fuso = i64::from(m.fuso_min) * 60_000;
        if dia(r.inicio_ms + fuso).0 == dia(m.agora_ms + fuso).0 {
            trf!("today at {h}", "hoje às {h}")
        } else {
            h
        }
    };
    f.detalhes = DetalhesVm {
        modelo: no.modelo.clone(),
        diretorio: Some(diretorio),
        branch: a.branch.clone(),
        iniciado: Some(iniciado),
        squad,
    };
    f.pendencia = m
        .esperas()
        .iter()
        .find(|x| x.sessao() == Some(r.sessao.as_str()))
        .map(|x| mapear::decisao(x, m, ultimas));
    f.linhas = ultimas
        .iter()
        .map(|l| LinhaDeTerminal::new(l.clone()))
        .collect();
    f.total_linhas = ultimas.len() as u64;
    match &e.estado {
        EstadoCore::Encerrado { motivo } => {
            f.encerrado = Some((motivo.clone(), mapear::hora(e.desde_ms, m.fuso_min)));
            f.estado = EstadoDoAgente::new(Estado::Encerrado);
        }
        EstadoCore::Erro { motivo } => {
            f.erro = Some((motivo.clone(), ultimas.last().cloned().unwrap_or_default()));
        }
        _ => {}
    }
    f.retoma = a.retomavel;
    f.reconectando = matches!(m.supervisor, EstadoSupervisor::NaoResponde { .. });
    let prazo_s = m
        .registro
        .adaptador(&r.adaptador)
        .and_then(|ad| ad.trocar_modelo.as_ref().map(|t| t.prazo_s))
        .unwrap_or(PRAZO_DA_TROCA_S);
    f.troca = TrocaOferecida {
        modelos: a.modelos.clone(),
        atual: e.modelo.clone(),
        prazo_s,
        motivo_sem_troca: (!a.troca_modelo).then(|| {
            trf!(
                "The {} adapter does not declare model switching",
                "O adaptador {} não declara a troca de modelo",
                r.adaptador
            )
        }),
    };
    f
}

/// Ids das sessões na ordem da caixa de decisões (para "1 de 4 esperando").
pub fn fila(m: &ModeloDoApp) -> Vec<String> {
    m.esperas()
        .iter()
        .filter_map(|e| e.sessao().map(str::to_owned))
        .collect()
}

/// Tipos cujo programa a fonte não achou.
pub fn sem_programa(m: &ModeloDoApp) -> BTreeSet<String> {
    m.disponibilidade
        .iter()
        .filter(|(_, d)| matches!(d, Disponibilidade::Indisponivel { .. }))
        .map(|(id, _)| id.clone())
        .collect()
}

/// Vivos por tipo de agente.
pub fn vivos_por_tipo(m: &ModeloDoApp) -> BTreeMap<String, u32> {
    let mut v = BTreeMap::new();
    for a in m.vivos() {
        *v.entry(a.resumo.adaptador.clone()).or_insert(0) += 1;
    }
    v
}

/// Tipo do coordenador, quando ele já está recrutado.
pub fn tipo_do_coordenador(m: &ModeloDoApp) -> Option<String> {
    let s = m.coordenador.sessao.as_deref()?;
    m.agente(s).map(|a| a.resumo.adaptador.clone())
}

/// Quando, para o lançador ("13h40", "ontem", "25/11").
fn quando(ms: i64, m: &ModeloDoApp) -> Quando {
    let fuso = i64::from(m.fuso_min) * 60_000;
    let dia = |x: i64| (x + fuso).div_euclid(86_400_000);
    match dia(m.agora_ms) - dia(ms) {
        0 => Quando::Hoje(mapear::hora(ms, m.fuso_min)),
        1 => Quando::Ontem,
        _ => {
            let d = chrono::DateTime::from_timestamp_millis(ms + fuso).unwrap_or_default();
            Quando::Dia(crate::modelo::formato::day(d.month(), d.day()))
        }
    }
}

/// O que o lançador copia: os agentes do canvas, do mais recente para o mais antigo. O Histórico não guarda a pasta,
/// então não entra.
pub fn anteriores(m: &ModeloDoApp) -> Vec<AgenteAnterior> {
    let mut v = m
        .agentes
        .iter()
        .map(|a| {
            let r = &a.resumo;
            AgenteAnterior {
                tipo: r.adaptador.clone(),
                nome: r.nome.clone(),
                diretorio: mapear::encurtar_casa(&r.dir),
                modelo: r.estado.modelo.as_ref().map(|md| match &a.esforco {
                    Some(es) => format!("{md} · {es}"),
                    None => md.clone(),
                }),
                prompt: None,
                quando: quando(r.inicio_ms, m),
                ordem: r.inicio_ms.max(0) as u64,
            }
        })
        .collect::<Vec<_>>();
    v.retain(|x| !x.diretorio.is_empty());
    v.sort_by_key(|x| std::cmp::Reverse(x.ordem));
    v
}

/// Nomes dos vivos (o nome sugerido não repete nenhum).
pub fn nomes_vivos(m: &ModeloDoApp) -> BTreeSet<String> {
    m.vivos().map(|a| a.resumo.nome.clone()).collect()
}

/// O pedido do lançador no formato do supervisor.
pub fn pedido(p: &PedidoDeRecrutar) -> argos_core::proposta::PedidoRecrutar {
    argos_core::proposta::PedidoRecrutar {
        adaptador: p.tipo.clone(),
        dir: p.diretorio.clone(),
        dir_chosen: false,
        prompt_inicial: p.prompt.clone().filter(|x| !x.trim().is_empty()),
        modelo: p.modelo.clone(),
        esforco: p.esforco.clone(),
        nome: Some(p.nome.clone()).filter(|x| !x.trim().is_empty()),
        retomar_sessao: None,
        projeto: p.projeto.clone(),
        convocacao: None,
    }
}

/// "Recrutar de novo": o mesmo tipo, pasta e nome; com a mesma sessão quando o adaptador retoma.
pub fn pedido_de_novo(a: &Agente) -> argos_core::proposta::PedidoRecrutar {
    let r = &a.resumo;
    argos_core::proposta::PedidoRecrutar {
        adaptador: r.adaptador.clone(),
        dir: r.dir.clone(),
        dir_chosen: false,
        prompt_inicial: None,
        modelo: r.estado.modelo.clone(),
        esforco: a.esforco.clone(),
        nome: Some(r.nome.clone()),
        retomar_sessao: r.sessao_agente.clone().filter(|_| a.retomavel),
        projeto: r.projeto.clone(),
        convocacao: r.convocacao.clone(),
    }
}

/// A espera de id `decisao` e a escolha do botão `i` (na ordem de `DecisaoVm::respostas`) ou da opção `i`.
pub fn escolha(m: &ModeloDoApp, decisao: &str, i: usize) -> Option<(Espera, Escolha)> {
    let e = m.esperas().into_iter().find(|e| e.id() == decisao)?;
    let esc = match &e {
        Espera::Proposta(_) => match i {
            0 => Escolha::Aceitar,
            _ => Escolha::Cancelar,
        },
        _ => mapear::escolha_por_numero(&e, i + 1)?,
    };
    Some((e, esc))
}

/// Hora de agora no fuso do retrato ("14h05").
pub fn hora_do_retrato(m: &ModeloDoApp) -> String {
    mapear::hora(m.agora_ms, m.fuso_min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonte::{Cenario, Fonte, FonteDemo};

    #[test]
    fn todo_agente_da_demo_abre_no_foco() {
        let f = FonteDemo::nova(Cenario::Padrao, 1_766_340_000_000);
        let m = f.modelo();
        assert!(!m.agentes.is_empty());
        for a in &m.agentes {
            let x = agente_em_foco(a, m, &["linha".to_owned()]);
            assert_eq!(x.id, a.resumo.sessao);
            assert_eq!(x.linhas.len(), 1);
            assert!(x.detalhes.iniciado.is_some());
            assert_eq!(x.troca.motivo_sem_troca.is_some(), !a.troca_modelo);
        }
        // Quem espera tem a pendência no pé e está na fila.
        let fila_ = fila(m);
        for s in &fila_ {
            let a = m.agente(s).unwrap();
            assert!(agente_em_foco(a, m, &[]).pendencia.is_some());
        }
    }

    #[test]
    fn pedido_do_lancador_sem_campos_vazios() {
        let p = PedidoDeRecrutar {
            tipo: "codex".into(),
            nome: " ".into(),
            diretorio: "/tmp".into(),
            modelo: None,
            esforco: None,
            prompt: Some("".into()),
            projeto: None,
        };
        let r = pedido(&p);
        assert_eq!(r.adaptador, "codex");
        assert_eq!(r.nome, None);
        assert_eq!(r.prompt_inicial, None);
    }

    #[test]
    fn escolha_da_proposta_e_da_permissao() {
        let f = FonteDemo::nova(Cenario::Padrao, 1_766_340_000_000);
        let m = f.modelo();
        for e in m.esperas() {
            match &e {
                Espera::Proposta(_) => {
                    assert_eq!(escolha(m, &e.id(), 0).unwrap().1, Escolha::Aceitar);
                    assert_eq!(escolha(m, &e.id(), 2).unwrap().1, Escolha::Cancelar);
                }
                Espera::Pendencia { .. } => {
                    assert!(escolha(m, &e.id(), 0).is_some());
                }
                Espera::Atencao { .. } => assert!(escolha(m, &e.id(), 0).is_none()),
            }
        }
        assert!(escolha(m, "nao-existe", 0).is_none());
    }
}
