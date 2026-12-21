//! O que o canvas desenha e onde, puro: squads dobrados em faixa (quem está abaixo sobe), quadros dos grupos, a
//! grade de células do zoom distante, os nós tracejados de uma proposta e os cabos.

use std::collections::{BTreeMap, BTreeSet};

use argos_core::canvas::{Canvas, FOLGA, FormaCabo, IdGrupo, NoAgente, Ponto, Retangulo};
use argos_core::proposta::PedidoRecrutar;

/// Respiro do quadro do grupo em volta dos nós (canvas).
pub const RESPIRO: f32 = 16.0;
/// Espaço do título do quadro, acima do respiro (canvas).
pub const TITULO: f32 = 18.0;
/// Altura do nó tracejado de uma proposta (canvas).
pub const ALTURA_PROPOSTO: f32 = 120.0;
/// Altura da faixa do squad dobrado (canvas, a 100%).
pub const ALTURA_FAIXA: f32 = 40.0;
/// Célula da faixa (canvas, a 100%) e o vão entre elas.
pub const CELULA_DA_FAIXA: f32 = 140.0;
pub const VAO_DA_FAIXA: f32 = 12.0;
/// A faixa nunca fica mais estreita que isso: o título do squad precisa caber.
pub const LARGURA_MINIMA_DA_FAIXA: f32 = 720.0;

/// Um nó na posição em que aparece.
#[derive(Clone, Debug, PartialEq)]
pub struct NoNaTela {
    pub id: String,
    pub caixa: Retangulo,
}

/// Uma convocação dobrada em faixa.
#[derive(Clone, Debug, PartialEq)]
pub struct FaixaNaTela {
    pub convocacao: String,
    pub caixa: Retangulo,
}

/// Quadro de um grupo.
#[derive(Clone, Debug, PartialEq)]
pub struct QuadroNaTela {
    pub grupo: IdGrupo,
    pub caixa: Retangulo,
    pub nos: Vec<String>,
}

/// O canvas como aparece (coordenadas do canvas).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exibicao {
    pub nos: Vec<NoNaTela>,
    pub faixas: Vec<FaixaNaTela>,
    pub quadros: Vec<QuadroNaTela>,
}

impl Exibicao {
    pub fn no(&self, id: &str) -> Option<&NoNaTela> {
        self.nos.iter().find(|n| n.id == id)
    }

    /// Caixa de tudo o que aparece.
    pub fn caixa(&self) -> Option<Retangulo> {
        self.nos
            .iter()
            .map(|n| n.caixa)
            .chain(self.faixas.iter().map(|f| f.caixa))
            .chain(self.quadros.iter().map(|q| q.caixa))
            .reduce(|a, b| a.uniao(&b))
    }
}

pub fn com_respiro(r: Retangulo) -> Retangulo {
    Retangulo {
        x: r.x - RESPIRO,
        y: r.y - RESPIRO - TITULO,
        w: r.w + 2.0 * RESPIRO,
        h: r.h + 2.0 * RESPIRO + TITULO,
    }
}

/// Monta a exibição: as convocações em `dobradas` viram faixa no lugar da caixa dos seus nós, e o que está abaixo
/// da caixa sobe a diferença.
pub fn exibir(canvas: &Canvas, dobradas: &BTreeSet<String>) -> Exibicao {
    let grupos = canvas.grupos();
    // Caixas das convocações dobradas, de cima para baixo.
    let mut dobras: Vec<(String, Retangulo)> = grupos
        .iter()
        .filter_map(|g| match &g.id {
            IdGrupo::Convocacao(c) if dobradas.contains(c) => Some((c.clone(), g.caixa)),
            _ => None,
        })
        .collect();
    dobras.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
    let sobe = |r: &Retangulo| -> f32 {
        dobras
            .iter()
            .filter(|(_, c)| r.y >= c.baixo() - 0.5)
            .map(|(_, c)| (c.h - ALTURA_FAIXA).max(0.0))
            .sum()
    };
    let mut e = Exibicao::default();
    for n in &canvas.nos {
        let dobrado = n
            .agente()
            .and_then(|a| a.convocacao.as_ref())
            .is_some_and(|c| dobradas.contains(c));
        if dobrado {
            continue;
        }
        let mut r = n.retangulo();
        r.y -= sobe(&r);
        e.nos.push(NoNaTela {
            id: n.id.clone(),
            caixa: r,
        });
    }
    for (c, caixa) in &dobras {
        // A faixa tem a largura das células (ou do título), não a dos nós desdobrados.
        let n = canvas
            .nos
            .iter()
            .filter(|n| {
                n.agente()
                    .and_then(|a| a.convocacao.as_ref())
                    .is_some_and(|cc| cc == c)
            })
            .count()
            .max(1) as f32;
        let celulas = n * CELULA_DA_FAIXA + (n - 1.0) * VAO_DA_FAIXA;
        let mut r = Retangulo {
            h: ALTURA_FAIXA,
            w: caixa.w.min(celulas.max(LARGURA_MINIMA_DA_FAIXA)),
            ..*caixa
        };
        r.y -= sobe(caixa);
        e.faixas.push(FaixaNaTela {
            convocacao: c.clone(),
            caixa: r,
        });
    }
    for g in grupos {
        if matches!(&g.id, IdGrupo::Convocacao(c) if dobradas.contains(c)) {
            continue;
        }
        let caixa = g
            .nos
            .iter()
            .filter_map(|id| e.no(id).map(|n| n.caixa))
            .reduce(|a, b| a.uniao(&b));
        if let Some(c) = caixa {
            e.quadros.push(QuadroNaTela {
                grupo: g.id,
                caixa: com_respiro(c),
                nos: g.nos,
            });
        }
    }
    e
}

/// Caixa da faixa de uma convocação dobrada, com o respiro do quadro.
pub fn quadro_da_faixa(f: &FaixaNaTela) -> Retangulo {
    com_respiro(f.caixa)
}

// ── Zoom distante: células em grade, agrupadas ─────────────────────────────────────────────────────────────────

/// Célula do zoom distante, em pixels de tela.
pub const CELULA: (f32, f32) = (168.0, 44.0);
pub const VAO_CELULA: f32 = 12.0;
/// Altura do título do grupo na grade.
pub const TITULO_GRADE: f32 = 30.0;
pub const VAO_GRUPO: f32 = 40.0;
pub const RESPIRO_GRADE: f32 = 12.0;

/// Um grupo na grade do zoom distante: o que entra nele, na ordem.
#[derive(Clone, Debug, PartialEq)]
pub enum ItemDaGrade {
    No(String),
    /// Convocação dobrada: a faixa ocupa a linha inteira.
    Faixa(String),
}

/// Grupo na grade, em pixels a partir da origem da grade.
#[derive(Clone, Debug, PartialEq)]
pub struct GrupoNaGrade {
    pub grupo: Option<IdGrupo>,
    pub caixa: Retangulo,
    pub itens: Vec<(ItemDaGrade, Retangulo)>,
}

/// Grade do zoom distante: os grupos de cima para baixo (pela posição no canvas), as células da esquerda para a
/// direita, `colunas` por linha. A faixa de um squad dobrado entra como um grupo de uma linha.
pub fn grade(
    exib: &Exibicao,
    canvas: &Canvas,
    colunas: usize,
    altura_faixa: f32,
) -> Vec<GrupoNaGrade> {
    let colunas = colunas.max(1);
    // Grupos na ordem do canvas: pelo canto de cima, depois pela esquerda.
    let mut blocos: Vec<(Option<IdGrupo>, Retangulo, Vec<ItemDaGrade>)> = Vec::new();
    for q in &exib.quadros {
        let mut nos: Vec<&NoNaTela> = q.nos.iter().filter_map(|id| exib.no(id)).collect();
        nos.sort_by(|a, b| {
            (a.caixa.y, a.caixa.x)
                .partial_cmp(&(b.caixa.y, b.caixa.x))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        blocos.push((
            Some(q.grupo.clone()),
            q.caixa,
            nos.into_iter()
                .map(|n| ItemDaGrade::No(n.id.clone()))
                .collect(),
        ));
    }
    for f in &exib.faixas {
        blocos.push((
            Some(IdGrupo::Convocacao(f.convocacao.clone())),
            f.caixa,
            vec![ItemDaGrade::Faixa(f.convocacao.clone())],
        ));
    }
    // Nós sem grupo, num bloco só.
    let soltos: Vec<&NoNaTela> = exib
        .nos
        .iter()
        .filter(|n| {
            canvas
                .no(&n.id)
                .is_some_and(|no| Canvas::grupo_do_no(no).is_none())
        })
        .collect();
    if !soltos.is_empty() {
        let caixa = soltos
            .iter()
            .map(|n| n.caixa)
            .reduce(|a, b| a.uniao(&b))
            .unwrap_or_default();
        blocos.push((
            None,
            caixa,
            soltos
                .iter()
                .map(|n| ItemDaGrade::No(n.id.clone()))
                .collect(),
        ));
    }
    blocos.sort_by(|a, b| {
        (a.1.y, a.1.x)
            .partial_cmp(&(b.1.y, b.1.x))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let (cw, ch) = CELULA;
    let largura_linha = colunas as f32 * cw + (colunas as f32 - 1.0) * VAO_CELULA;
    let mut y = 0.0;
    let mut out = Vec::new();
    for (grupo, _, itens) in blocos {
        let topo = y;
        let mut cy = y + TITULO_GRADE + RESPIRO_GRADE;
        let mut col = 0;
        let mut colocados = Vec::new();
        for it in itens {
            match it {
                ItemDaGrade::Faixa(_) => {
                    if col > 0 {
                        col = 0;
                        cy += ch + VAO_CELULA;
                    }
                    let r = Retangulo {
                        x: RESPIRO_GRADE,
                        y: cy,
                        w: largura_linha,
                        h: altura_faixa,
                    };
                    cy += altura_faixa + VAO_CELULA;
                    colocados.push((it, r));
                }
                ItemDaGrade::No(_) => {
                    let r = Retangulo {
                        x: RESPIRO_GRADE + col as f32 * (cw + VAO_CELULA),
                        y: cy,
                        w: cw,
                        h: ch,
                    };
                    colocados.push((it, r));
                    col += 1;
                    if col == colunas {
                        col = 0;
                        cy += ch + VAO_CELULA;
                    }
                }
            }
        }
        if col > 0 {
            cy += ch + VAO_CELULA;
        }
        let fundo = cy - VAO_CELULA + RESPIRO_GRADE;
        out.push(GrupoNaGrade {
            grupo,
            caixa: Retangulo {
                x: 0.0,
                y: topo,
                w: largura_linha + 2.0 * RESPIRO_GRADE,
                h: fundo - topo,
            },
            itens: colocados,
        });
        y = fundo + VAO_GRUPO;
    }
    out
}

/// Quantas colunas cabem na largura.
pub fn colunas_para(largura: f32) -> usize {
    let util = largura - 2.0 * RESPIRO_GRADE;
    (((util + VAO_CELULA) / (CELULA.0 + VAO_CELULA)).floor() as usize).clamp(1, 5)
}

// ── Proposta: nós tracejados até o dono aceitar ────────────────────────────────────────────────────────────────

/// Onde nasceriam os agentes de uma proposta de recrutar (a mesma regra do recrutado, num canvas de rascunho).
pub fn posicoes_da_proposta(
    canvas: &Canvas,
    pedidos: &[PedidoRecrutar],
) -> Vec<(String, Retangulo)> {
    let mut rascunho = canvas.clone();
    let mut v = Vec::new();
    for (i, p) in pedidos.iter().enumerate() {
        let id = format!("proposto-{i}");
        rascunho.adicionar_recrutado(
            id.clone(),
            NoAgente {
                sessao: id.clone(),
                nome: p.nome.clone().unwrap_or_else(|| p.adaptador.clone()),
                adaptador: p.adaptador.clone(),
                projeto: p.projeto.clone(),
                convocacao: p.convocacao.clone(),
                ..Default::default()
            },
        );
    }
    // A regra afasta vizinhos; os vivos não se mexem por uma proposta: os propostos ficam empilhados à direita
    // do projeto ou, se ali bate em outro grupo, embaixo dele (ou abaixo de tudo).
    let largura = rascunho
        .no("proposto-0")
        .map_or(argos_core::canvas::TAMANHO_AGENTE.w, |n| n.tam.w);
    let mut ocupado: Vec<Retangulo> = Vec::new();
    let mut projetos: Vec<Option<String>> = Vec::new();
    for p in pedidos {
        if !projetos.contains(&p.projeto) {
            projetos.push(p.projeto.clone());
        }
    }
    let mut por_projeto: BTreeMap<Option<String>, Vec<Retangulo>> = BTreeMap::new();
    for projeto in &projetos {
        let n = pedidos.iter().filter(|p| &p.projeto == projeto).count();
        let altura = n as f32 * ALTURA_PROPOSTO + (n.saturating_sub(1)) as f32 * FOLGA;
        let do_projeto = |o: &argos_core::canvas::No| {
            o.agente()
                .is_some_and(|a| projeto.is_some() && &a.projeto == projeto)
        };
        let base = canvas
            .nos
            .iter()
            .filter(|o| do_projeto(o))
            .map(|o| o.retangulo())
            .reduce(|a, b| a.uniao(&b));
        let outros: Vec<Retangulo> = canvas
            .nos
            .iter()
            .filter(|o| !do_projeto(o))
            .map(|o| com_respiro(o.retangulo()))
            .chain(ocupado.iter().copied())
            .collect();
        let tudo = canvas
            .nos
            .iter()
            .map(|o| o.retangulo())
            .reduce(|a, b| a.uniao(&b));
        let livre = |r: &Retangulo| !outros.iter().any(|o| sobrepoe(&com_respiro(*r), o));
        let candidatos: Vec<Retangulo> = match base {
            Some(b) => vec![
                Retangulo {
                    x: b.direita() + FOLGA,
                    y: b.y,
                    w: largura,
                    h: altura,
                },
                Retangulo {
                    x: b.x,
                    y: b.baixo() + FOLGA,
                    w: largura,
                    h: altura,
                },
            ],
            None => Vec::new(),
        };
        let coluna = candidatos
            .into_iter()
            .find(|r| livre(r))
            .unwrap_or_else(|| {
                // Abaixo de tudo, alinhado ao projeto (ou à esquerda do canvas).
                let x = base.or(tudo).map_or(0.0, |b| b.x);
                let y = tudo.map_or(0.0, |t| t.baixo() + 2.0 * (RESPIRO + TITULO) + FOLGA);
                Retangulo {
                    x,
                    y,
                    w: largura,
                    h: altura,
                }
            });
        ocupado.push(com_respiro(coluna));
        let rs = (0..n)
            .map(|k| Retangulo {
                x: coluna.x,
                y: coluna.y + k as f32 * (ALTURA_PROPOSTO + FOLGA),
                w: largura,
                h: ALTURA_PROPOSTO,
            })
            .collect();
        por_projeto.insert(projeto.clone(), rs);
    }
    for (i, p) in pedidos.iter().enumerate() {
        if let Some(fila) = por_projeto.get_mut(&p.projeto)
            && !fila.is_empty()
        {
            v.push((format!("proposto-{i}"), fila.remove(0)));
        }
    }
    v
}

pub fn sobrepoe(a: &Retangulo, b: &Retangulo) -> bool {
    a.x < b.direita() && b.x < a.direita() && a.y < b.baixo() && b.y < a.baixo()
}

// ── Cabos ──────────────────────────────────────────────────────────────────────────────────────────────────────

/// Pontos de um cabo entre duas caixas: sai do lado mais próximo de uma e entra no da outra. Reto: dois pontos.
/// Ângulo: horizontal, vertical, horizontal.
pub fn cabo(de: &Retangulo, para: &Retangulo, forma: FormaCabo) -> Vec<Ponto> {
    let (a, b) = if para.x >= de.direita() {
        (
            Ponto {
                x: de.direita(),
                y: de.centro().y,
            },
            Ponto {
                x: para.x,
                y: para.centro().y,
            },
        )
    } else if de.x >= para.direita() {
        (
            Ponto {
                x: de.x,
                y: de.centro().y,
            },
            Ponto {
                x: para.direita(),
                y: para.centro().y,
            },
        )
    } else if para.y >= de.baixo() {
        (
            Ponto {
                x: de.centro().x,
                y: de.baixo(),
            },
            Ponto {
                x: para.centro().x,
                y: para.y,
            },
        )
    } else {
        (
            Ponto {
                x: de.centro().x,
                y: de.y,
            },
            Ponto {
                x: para.centro().x,
                y: para.baixo(),
            },
        )
    };
    match forma {
        FormaCabo::Reto => vec![a, b],
        FormaCabo::Angulo => {
            // Saiu pelo lado: anda na horizontal, sobe ou desce no meio e entra pelo lado do outro.
            let horizontal = (a.y - de.centro().y).abs() < 0.5;
            if horizontal {
                let mx = (a.x + b.x) / 2.0;
                vec![a, Ponto { x: mx, y: a.y }, Ponto { x: mx, y: b.y }, b]
            } else {
                let my = (a.y + b.y) / 2.0;
                vec![a, Ponto { x: a.x, y: my }, Ponto { x: b.x, y: my }, b]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use argos_core::canvas::{No, Tamanho, TipoNo};

    fn no(id: &str, x: f32, y: f32, projeto: Option<&str>, conv: Option<&str>) -> No {
        No {
            id: id.into(),
            pos: Ponto { x, y },
            tam: Tamanho { w: 100.0, h: 100.0 },
            tipo: TipoNo::Agente(NoAgente {
                sessao: format!("s-{id}"),
                nome: id.into(),
                adaptador: "shell".into(),
                projeto: projeto.map(str::to_owned),
                convocacao: conv.map(str::to_owned),
                ..Default::default()
            }),
        }
    }

    fn canvas() -> Canvas {
        let mut c = Canvas::novo();
        c.nos = vec![
            no("a", 0.0, 0.0, Some("P"), None),
            no("s1", 0.0, 200.0, Some("P"), Some("C")),
            no("s2", 0.0, 400.0, Some("P"), Some("C")),
            no("b", 0.0, 600.0, Some("Q"), None),
        ];
        c
    }

    #[test]
    fn dobrar_troca_os_nos_pela_faixa_e_sobe_quem_esta_abaixo() {
        let c = canvas();
        let aberta = exibir(&c, &BTreeSet::new());
        assert_eq!(aberta.nos.len(), 4);
        assert!(aberta.faixas.is_empty());
        assert_eq!(aberta.quadros.len(), 3);

        let dob: BTreeSet<String> = ["C".to_owned()].into();
        let e = exibir(&c, &dob);
        assert_eq!(e.nos.len(), 2);
        assert_eq!(e.faixas.len(), 1);
        assert_eq!(e.faixas[0].caixa.y, 200.0);
        assert_eq!(e.faixas[0].caixa.h, ALTURA_FAIXA);
        // A caixa da convocação tinha 300 de altura; b sobe o que a faixa não ocupa.
        assert_eq!(e.no("b").unwrap().caixa.y, 600.0 - (300.0 - ALTURA_FAIXA));
        assert_eq!(e.no("a").unwrap().caixa.y, 0.0);
        assert_eq!(e.quadros.len(), 2);
    }

    #[test]
    fn quadro_tem_respiro_e_titulo() {
        let e = exibir(&canvas(), &BTreeSet::new());
        let q = e
            .quadros
            .iter()
            .find(|q| q.grupo == IdGrupo::Projeto("P".into()))
            .unwrap();
        assert_eq!(q.caixa.x, -RESPIRO);
        assert_eq!(q.caixa.y, -RESPIRO - TITULO);
        assert_eq!(q.caixa.w, 100.0 + 2.0 * RESPIRO);
    }

    #[test]
    fn grade_agrupa_em_linhas_de_n_colunas_na_ordem_do_canvas() {
        let mut c = Canvas::novo();
        for i in 0..7 {
            c.nos
                .push(no(&format!("n{i}"), i as f32 * 120.0, 0.0, Some("P"), None));
        }
        c.nos.push(no("q", 0.0, 500.0, Some("Q"), None));
        let e = exibir(&c, &BTreeSet::new());
        let g = grade(&e, &c, 5, 76.0);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].grupo, Some(IdGrupo::Projeto("P".into())));
        assert_eq!(g[0].itens.len(), 7);
        assert_eq!(g[0].itens[5].1.x, RESPIRO_GRADE);
        assert!(g[0].itens[5].1.y > g[0].itens[0].1.y);
        assert!(g[1].caixa.y >= g[0].caixa.baixo() + VAO_GRUPO - 0.01);
        assert_eq!(colunas_para(1000.0), 5);
        assert_eq!(colunas_para(400.0), 2);
        assert_eq!(colunas_para(10.0), 1);
    }

    #[test]
    fn proposta_empilha_a_direita_do_projeto_sem_mexer_nos_vivos() {
        let c = canvas();
        let pedidos = vec![
            PedidoRecrutar {
                adaptador: "codex".into(),
                projeto: Some("Q".into()),
                ..Default::default()
            };
            2
        ];
        let p = posicoes_da_proposta(&c, &pedidos);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].1.x, 100.0 + FOLGA);
        assert_eq!(p[0].1.y, 600.0);
        assert!(p[1].1.y >= p[0].1.baixo());
        assert_eq!(c.no("b").unwrap().pos.x, 0.0);
    }

    #[test]
    fn proposta_nao_cai_em_cima_de_outro_grupo() {
        let mut c = canvas();
        // Um grupo R logo à direita de Q: a coluna da proposta não cabe ali e desce para baixo de Q.
        c.nos.push(no("r", 130.0, 600.0, Some("R"), None));
        let pedidos = vec![
            PedidoRecrutar {
                adaptador: "codex".into(),
                projeto: Some("Q".into()),
                ..Default::default()
            };
            2
        ];
        let p = posicoes_da_proposta(&c, &pedidos);
        let r = c.no("r").unwrap().retangulo();
        for (_, q) in &p {
            assert!(!sobrepoe(&com_respiro(*q), &com_respiro(r)), "{q:?}");
        }
        assert_eq!(p[0].1.x, 0.0);
        assert!(p[0].1.y > 600.0);
    }

    #[test]
    fn cabo_reto_e_em_angulo() {
        let a = Retangulo {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        };
        let b = Retangulo {
            x: 200.0,
            y: 300.0,
            w: 100.0,
            h: 100.0,
        };
        let r = cabo(&a, &b, FormaCabo::Reto);
        assert_eq!(
            r,
            vec![Ponto { x: 100.0, y: 50.0 }, Ponto { x: 200.0, y: 350.0 }]
        );
        let o = cabo(&a, &b, FormaCabo::Angulo);
        assert_eq!(o.len(), 4);
        assert_eq!(o[1], Ponto { x: 150.0, y: 50.0 });
        assert_eq!(o[2], Ponto { x: 150.0, y: 350.0 });
        // Um abaixo do outro: sai por baixo.
        let c = Retangulo { y: 300.0, ..a };
        assert_eq!(
            cabo(&a, &c, FormaCabo::Reto)[0],
            Ponto { x: 50.0, y: 100.0 }
        );
    }
}
