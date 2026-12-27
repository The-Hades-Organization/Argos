//! Modelo do canvas: nós de agente e de nota, cabos, grupos (por projeto e por convocação), câmera, e as regras de
//! posição (o recruta nasce ao lado dos do mesmo projeto, afastando os vizinhos), de saída para o Histórico,
//! de enquadrar e de zoom semântico. A seleção não persiste ([`Selecao`] fica fora do [`Canvas`]).
//!
//! O arquivo próprio, com `revisao`, escrita atômica e conflito, está em [`ArquivoCanvas`].

mod arquivo;
mod historico;

use crate::lang::tr;
use crate::trf;
pub use arquivo::{ArquivoCanvas, ErroGravacao, LeituraCanvas};
pub use historico::{EntradaHistorico, ler_historico, registrar_historico};

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::proposta::AlvoEnquadrar;

/// Format of the canvas file. It goes up only when an older Argos could no longer read the file or would lose data by
/// saving it; every earlier format stays readable. Argos 0.1.0 to 0.3.0 write format 1.
pub const VERSAO_CANVAS: u32 = 1;
/// Quanto tempo um nó encerrado fica no canvas antes de ir para o Histórico.
pub const ENCERRADO_NO_CANVAS_MS: i64 = 10 * 60 * 1000;
/// Abaixo deste zoom o nó troca o terminal pelo resumo (nome e estado).
pub const LIMIAR_ZOOM_SEMANTICO: f32 = 0.55;
/// Folga da histerese do zoom semântico, para o nó não piscar no limiar.
pub const HISTERESE_ZOOM: f32 = 0.05;
/// Distância mínima entre nós.
pub const FOLGA: f32 = 24.0;
/// Tamanho padrão do nó de agente.
pub const TAMANHO_AGENTE: Tamanho = Tamanho { w: 520.0, h: 340.0 };
/// Tamanho padrão do nó de nota.
pub const TAMANHO_NOTA: Tamanho = Tamanho { w: 240.0, h: 160.0 };

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ponto {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tamanho {
    pub w: f32,
    pub h: f32,
}

/// Retângulo no espaço do canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Retangulo {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Retangulo {
    pub fn de(p: Ponto, t: Tamanho) -> Retangulo {
        Retangulo {
            x: p.x,
            y: p.y,
            w: t.w,
            h: t.h,
        }
    }

    pub fn direita(&self) -> f32 {
        self.x + self.w
    }

    pub fn baixo(&self) -> f32 {
        self.y + self.h
    }

    pub fn centro(&self) -> Ponto {
        Ponto {
            x: self.x + self.w / 2.0,
            y: self.y + self.h / 2.0,
        }
    }

    /// Menor retângulo que cobre os dois.
    pub fn uniao(&self, o: &Retangulo) -> Retangulo {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Retangulo {
            x,
            y,
            w: self.direita().max(o.direita()) - x,
            h: self.baixo().max(o.baixo()) - y,
        }
    }

    /// Se ficam a menos de `folga` um do outro (sobrepostos inclusive).
    pub fn perto(&self, o: &Retangulo, folga: f32) -> bool {
        self.x < o.direita() + folga
            && o.x < self.direita() + folga
            && self.y < o.baixo() + folga
            && o.y < self.baixo() + folga
    }
}

/// Nó do canvas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct No {
    pub id: String,
    pub pos: Ponto,
    pub tam: Tamanho,
    #[serde(flatten)]
    pub tipo: TipoNo,
}

impl No {
    pub fn retangulo(&self) -> Retangulo {
        Retangulo::de(self.pos, self.tam)
    }

    /// O agente, quando é nó de agente.
    pub fn agente(&self) -> Option<&NoAgente> {
        match &self.tipo {
            TipoNo::Agente(a) => Some(a),
            TipoNo::Nota { .. } => None,
        }
    }
}

/// Tipo do nó.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum TipoNo {
    Agente(NoAgente),
    Nota { texto: String },
}

/// Dados do nó de agente (o estado vivo vem do supervisor; aqui só o que a arrumação precisa).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NoAgente {
    /// Id da sessão no supervisor.
    pub sessao: String,
    pub nome: String,
    pub adaptador: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projeto: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub convocacao: Option<String>,
    /// Quando encerrou (ms); some do canvas [`ENCERRADO_NO_CANVAS_MS`] depois.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encerrado_em_ms: Option<i64>,
    /// Encerrado porque o supervisor morreu: fica até o dono recrutar de novo ou dispensar.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fica_ate_decidir: bool,
}

/// Forma do cabo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormaCabo {
    #[default]
    Reto,
    Angulo,
}

/// Ligação entre dois nós.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cabo {
    pub id: String,
    pub de: String,
    pub para: String,
    #[serde(default)]
    pub forma: FormaCabo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotulo: Option<String>,
}

/// Câmera: o ponto do canvas no centro da janela e o zoom.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub centro: Ponto,
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            centro: Ponto::default(),
            zoom: 1.0,
        }
    }
}

/// Grupo de nós.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "grupo", content = "id", rename_all = "snake_case")]
pub enum IdGrupo {
    Projeto(String),
    Convocacao(String),
}

/// Um grupo e a caixa que o cobre.
#[derive(Clone, Debug, PartialEq)]
pub struct Grupo {
    pub id: IdGrupo,
    pub nos: Vec<String>,
    pub caixa: Retangulo,
}

/// Seleção atual: não persiste.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selecao(pub BTreeSet<String>);

/// Nível de detalhe do nó pelo zoom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detalhe {
    Terminal,
    Resumo,
}

/// Detalhe pelo zoom, sem histerese.
pub fn detalhe(zoom: f32) -> Detalhe {
    if zoom < LIMIAR_ZOOM_SEMANTICO {
        Detalhe::Resumo
    } else {
        Detalhe::Terminal
    }
}

/// Detalhe pelo zoom, com histerese em torno do limiar.
pub fn detalhe_com_histerese(atual: Detalhe, zoom: f32) -> Detalhe {
    match atual {
        Detalhe::Terminal if zoom < LIMIAR_ZOOM_SEMANTICO - HISTERESE_ZOOM => Detalhe::Resumo,
        Detalhe::Resumo if zoom >= LIMIAR_ZOOM_SEMANTICO + HISTERESE_ZOOM => Detalhe::Terminal,
        d => d,
    }
}

/// O canvas salvo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Canvas {
    pub versao: u32,
    /// Sobe a cada gravação; o arquivo usa para detectar conflito.
    pub revisao: u64,
    #[serde(default)]
    pub nos: Vec<No>,
    #[serde(default)]
    pub cabos: Vec<Cabo>,
    #[serde(default)]
    pub camera: Camera,
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas::novo()
    }
}

impl Canvas {
    /// Canvas vazio, revisão 0.
    pub fn novo() -> Canvas {
        Canvas {
            versao: VERSAO_CANVAS,
            revisao: 0,
            nos: Vec::new(),
            cabos: Vec::new(),
            camera: Camera::default(),
        }
    }

    pub fn no(&self, id: &str) -> Option<&No> {
        self.nos.iter().find(|n| n.id == id)
    }

    /// Nó do agente da sessão.
    pub fn no_da_sessao(&self, sessao: &str) -> Option<&No> {
        self.nos
            .iter()
            .find(|n| n.agente().is_some_and(|a| a.sessao == sessao))
    }

    /// Grupo de um nó de agente: a convocação, se houver; senão o projeto.
    pub fn grupo_do_no(no: &No) -> Option<IdGrupo> {
        let a = no.agente()?;
        a.convocacao
            .clone()
            .map(IdGrupo::Convocacao)
            .or_else(|| a.projeto.clone().map(IdGrupo::Projeto))
    }

    /// Os grupos, com os nós e a caixa.
    pub fn grupos(&self) -> Vec<Grupo> {
        let mut m: BTreeMap<IdGrupo, (Vec<String>, Retangulo)> = BTreeMap::new();
        for n in &self.nos {
            if let Some(g) = Canvas::grupo_do_no(n) {
                let r = n.retangulo();
                m.entry(g)
                    .and_modify(|(ids, cx)| {
                        ids.push(n.id.clone());
                        *cx = cx.uniao(&r);
                    })
                    .or_insert((vec![n.id.clone()], r));
            }
        }
        m.into_iter()
            .map(|(id, (nos, caixa))| Grupo { id, nos, caixa })
            .collect()
    }

    fn caixa_de<'a>(nos: impl Iterator<Item = &'a No>) -> Option<Retangulo> {
        nos.map(No::retangulo).reduce(|a, b| a.uniao(&b))
    }

    /// Acrescenta o nó de um agente recrutado: ao lado dos agentes do mesmo projeto (à direita deles, na linha de
    /// cima); sem projeto conhecido, abaixo de tudo. Os vizinhos que ficariam a menos de [`FOLGA`] se afastam para
    /// a direita, em cascata, e nenhum nó fica por cima de outro. Devolve a posição.
    pub fn adicionar_recrutado(&mut self, id: impl Into<String>, agente: NoAgente) -> Ponto {
        let mesmo = Canvas::caixa_de(self.nos.iter().filter(|n| {
            n.agente().is_some_and(|a| {
                (agente.convocacao.is_some() && a.convocacao == agente.convocacao)
                    || (agente.convocacao.is_none()
                        && agente.projeto.is_some()
                        && a.projeto == agente.projeto
                        && a.convocacao.is_none())
            })
        }));
        let pos = match (mesmo, Canvas::caixa_de(self.nos.iter())) {
            (Some(c), _) => Ponto {
                x: c.direita() + FOLGA,
                y: c.y,
            },
            (None, Some(tudo)) => Ponto {
                x: tudo.x,
                y: tudo.baixo() + FOLGA * 2.0,
            },
            (None, None) => Ponto::default(),
        };
        let id = id.into();
        self.nos.push(No {
            id: id.clone(),
            pos,
            tam: TAMANHO_AGENTE,
            tipo: TipoNo::Agente(agente),
        });
        self.afastar_vizinhos(&id);
        pos
    }

    /// Acrescenta uma nota na posição dada, afastando vizinhos.
    pub fn adicionar_nota(&mut self, id: impl Into<String>, pos: Ponto, texto: impl Into<String>) {
        let id = id.into();
        self.nos.push(No {
            id: id.clone(),
            pos,
            tam: TAMANHO_NOTA,
            tipo: TipoNo::Nota {
                texto: texto.into(),
            },
        });
        self.afastar_vizinhos(&id);
    }

    /// Empurra para a direita, em cascata, os nós a menos de [`FOLGA`] de `fixo`.
    pub fn afastar_vizinhos(&mut self, fixo: &str) {
        let mut fila = vec![fixo.to_owned()];
        let mut passos = 0usize;
        let limite = self.nos.len() * self.nos.len() * 4 + 16;
        while let Some(f) = fila.pop() {
            let Some(rf) = self.no(&f).map(No::retangulo) else {
                continue;
            };
            for i in 0..self.nos.len() {
                passos += 1;
                if passos > limite {
                    return;
                }
                let n = &mut self.nos[i];
                if n.id == f || n.id == fixo {
                    continue;
                }
                if n.retangulo().perto(&rf, FOLGA) {
                    n.pos.x = rf.direita() + FOLGA;
                    fila.push(n.id.clone());
                }
            }
        }
    }

    /// Move um nó e afasta quem ficaria por baixo.
    pub fn mover(&mut self, id: &str, pos: Ponto) -> bool {
        let Some(n) = self.nos.iter_mut().find(|n| n.id == id) else {
            return false;
        };
        n.pos = pos;
        self.afastar_vizinhos(id);
        true
    }

    /// Remove o nó e os cabos dele.
    pub fn remover(&mut self, id: &str) -> Option<No> {
        let i = self.nos.iter().position(|n| n.id == id)?;
        self.cabos.retain(|c| c.de != id && c.para != id);
        Some(self.nos.remove(i))
    }

    /// Liga dois nós existentes; erro se um deles não existe ou se ligaria o nó a ele mesmo.
    pub fn ligar(
        &mut self,
        de: &str,
        para: &str,
        forma: FormaCabo,
        rotulo: Option<String>,
    ) -> Result<String, String> {
        if de == para {
            return Err(tr(
                "a cable links two different nodes",
                "um cabo liga dois nós diferentes",
            )
            .into());
        }
        for id in [de, para] {
            if self.no(id).is_none() {
                return Err(trf!(
                    "the node `{id}` does not exist",
                    "nó `{id}` não existe"
                ));
            }
        }
        let id = format!("cabo-{de}-{para}");
        if self.cabos.iter().any(|c| c.id == id) {
            return Err(tr("that cable already exists", "já existe esse cabo").into());
        }
        self.cabos.push(Cabo {
            id: id.clone(),
            de: de.into(),
            para: para.into(),
            forma,
            rotulo,
        });
        Ok(id)
    }

    /// Marca o agente da sessão como encerrado agora. `fica_ate_decidir`: o supervisor morreu, e o nó não sai
    /// sozinho.
    pub fn marcar_encerrado(
        &mut self,
        sessao: &str,
        agora_ms: i64,
        fica_ate_decidir: bool,
    ) -> bool {
        for n in &mut self.nos {
            if let TipoNo::Agente(a) = &mut n.tipo
                && a.sessao == sessao
            {
                a.encerrado_em_ms.get_or_insert(agora_ms);
                a.fica_ate_decidir = fica_ate_decidir;
                return true;
            }
        }
        false
    }

    /// Tira do canvas os agentes encerrados há [`ENCERRADO_NO_CANVAS_MS`] ou mais (menos os que ficam até o dono
    /// decidir) e os devolve, para o Histórico.
    pub fn expirar_encerrados(&mut self, agora_ms: i64) -> Vec<No> {
        let saem: Vec<String> = self
            .nos
            .iter()
            .filter(|n| {
                n.agente().is_some_and(|a| {
                    !a.fica_ate_decidir
                        && a.encerrado_em_ms
                            .is_some_and(|t| agora_ms - t >= ENCERRADO_NO_CANVAS_MS)
                })
            })
            .map(|n| n.id.clone())
            .collect();
        saem.iter().filter_map(|id| self.remover(id)).collect()
    }

    /// Caixa do alvo: um agente (pela sessão), um projeto ou uma convocação.
    pub fn caixa(&self, alvo: &AlvoEnquadrar) -> Option<Retangulo> {
        match alvo {
            AlvoEnquadrar::Agente(s) => self.no_da_sessao(s).map(No::retangulo),
            AlvoEnquadrar::Projeto(p) => Canvas::caixa_de(
                self.nos
                    .iter()
                    .filter(|n| n.agente().is_some_and(|a| a.projeto.as_ref() == Some(p))),
            ),
            AlvoEnquadrar::Convocacao(c) => Canvas::caixa_de(
                self.nos
                    .iter()
                    .filter(|n| n.agente().is_some_and(|a| a.convocacao.as_ref() == Some(c))),
            ),
        }
    }

    /// Câmera que mostra o alvo inteiro na janela `janela`, com `margem` em pixels de tela; zoom entre 0,1 e 1.
    pub fn enquadrar(&self, alvo: &AlvoEnquadrar, janela: Tamanho, margem: f32) -> Option<Camera> {
        let c = self.caixa(alvo)?;
        Some(enquadrar_caixa(c, janela, margem))
    }
}

/// Câmera que mostra a caixa inteira na janela.
pub fn enquadrar_caixa(c: Retangulo, janela: Tamanho, margem: f32) -> Camera {
    let uw = (janela.w - 2.0 * margem).max(1.0);
    let uh = (janela.h - 2.0 * margem).max(1.0);
    let zoom = (uw / c.w.max(1.0)).min(uh / c.h.max(1.0)).clamp(0.1, 1.0);
    Camera {
        centro: c.centro(),
        zoom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ag(sessao: &str, projeto: Option<&str>) -> NoAgente {
        NoAgente {
            sessao: sessao.into(),
            nome: sessao.into(),
            adaptador: "shell".into(),
            projeto: projeto.map(str::to_owned),
            ..Default::default()
        }
    }

    fn sem_sobreposicao(c: &Canvas) {
        for (i, a) in c.nos.iter().enumerate() {
            for b in &c.nos[i + 1..] {
                assert!(
                    !a.retangulo().perto(&b.retangulo(), FOLGA - 0.01),
                    "{} e {} se sobrepõem",
                    a.id,
                    b.id
                );
            }
        }
    }

    #[test]
    fn recruta_nasce_ao_lado_do_mesmo_projeto_e_afasta_vizinhos() {
        let mut c = Canvas::novo();
        c.adicionar_recrutado("a1", ag("a1", Some("A")));
        let p = c.adicionar_recrutado("b1", ag("b1", Some("B")));
        assert_eq!(p.x, 0.0);
        assert!(p.y > TAMANHO_AGENTE.h);
        // um nó solto logo à direita de a1, na mesma linha
        c.adicionar_nota(
            "n",
            Ponto {
                x: TAMANHO_AGENTE.w + FOLGA,
                y: 0.0,
            },
            "x",
        );
        let p2 = c.adicionar_recrutado("a2", ag("a2", Some("A")));
        assert_eq!(
            p2,
            Ponto {
                x: TAMANHO_AGENTE.w + FOLGA,
                y: 0.0
            }
        );
        assert!(c.no("n").unwrap().pos.x >= p2.x + TAMANHO_AGENTE.w + FOLGA);
        for i in 3..12 {
            let id = format!("a{i}");
            c.adicionar_recrutado(id.clone(), ag(&id, Some("A")));
        }
        sem_sobreposicao(&c);
    }

    #[test]
    fn grupos_por_projeto_e_convocacao() {
        let mut c = Canvas::novo();
        c.adicionar_recrutado("a", ag("a", Some("P")));
        let mut m = ag("m", Some("P"));
        m.convocacao = Some("conv-1".into());
        c.adicionar_recrutado("m", m);
        let g = c.grupos();
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].id, IdGrupo::Projeto("P".into()));
        assert_eq!(g[1].id, IdGrupo::Convocacao("conv-1".into()));
        assert_eq!(g[1].nos, vec!["m".to_string()]);
    }

    #[test]
    fn encerrado_sai_depois_de_10_min_menos_supervisor_morto() {
        let mut c = Canvas::novo();
        c.adicionar_recrutado("a", ag("a", None));
        c.adicionar_recrutado("b", ag("b", None));
        c.adicionar_nota("n", Ponto { x: 5000.0, y: 0.0 }, "nota");
        c.ligar("n", "a", FormaCabo::Reto, None).unwrap();
        assert!(c.marcar_encerrado("a", 1_000, false));
        assert!(c.marcar_encerrado("b", 1_000, true));
        assert!(
            c.expirar_encerrados(1_000 + ENCERRADO_NO_CANVAS_MS - 1)
                .is_empty()
        );
        let saiu = c.expirar_encerrados(1_000 + ENCERRADO_NO_CANVAS_MS);
        assert_eq!(saiu.len(), 1);
        assert_eq!(saiu[0].id, "a");
        assert!(c.cabos.is_empty());
        assert!(c.no("b").is_some());
    }

    #[test]
    fn enquadrar_agente_e_grupo() {
        let mut c = Canvas::novo();
        c.adicionar_recrutado("a", ag("a", Some("P")));
        c.adicionar_recrutado("b", ag("b", Some("P")));
        let cam = c
            .enquadrar(
                &AlvoEnquadrar::Agente("a".into()),
                Tamanho {
                    w: 1000.0,
                    h: 800.0,
                },
                20.0,
            )
            .unwrap();
        assert_eq!(cam.zoom, 1.0);
        assert_eq!(cam.centro, Ponto { x: 260.0, y: 170.0 });
        let caixa = c.caixa(&AlvoEnquadrar::Projeto("P".into())).unwrap();
        assert_eq!(caixa.w, 2.0 * TAMANHO_AGENTE.w + FOLGA);
        let cam = c
            .enquadrar(
                &AlvoEnquadrar::Projeto("P".into()),
                Tamanho { w: 600.0, h: 800.0 },
                0.0,
            )
            .unwrap();
        assert!((cam.zoom - 600.0 / caixa.w).abs() < 1e-6);
        assert!(
            c.enquadrar(
                &AlvoEnquadrar::Convocacao("x".into()),
                Tamanho { w: 1.0, h: 1.0 },
                0.0
            )
            .is_none()
        );
    }

    #[test]
    fn zoom_semantico_com_histerese() {
        assert_eq!(detalhe(0.5), Detalhe::Resumo);
        assert_eq!(detalhe(0.6), Detalhe::Terminal);
        assert_eq!(
            detalhe_com_histerese(Detalhe::Terminal, 0.52),
            Detalhe::Terminal
        );
        assert_eq!(
            detalhe_com_histerese(Detalhe::Terminal, 0.49),
            Detalhe::Resumo
        );
        assert_eq!(
            detalhe_com_histerese(Detalhe::Resumo, 0.58),
            Detalhe::Resumo
        );
        assert_eq!(
            detalhe_com_histerese(Detalhe::Resumo, 0.61),
            Detalhe::Terminal
        );
    }

    #[test]
    fn cabo_invalido() {
        let mut c = Canvas::novo();
        c.adicionar_nota("n", Ponto::default(), "x");
        assert!(c.ligar("n", "n", FormaCabo::Reto, None).is_err());
        assert!(c.ligar("n", "x", FormaCabo::Reto, None).is_err());
    }

    #[test]
    fn json_ida_e_volta_sem_selecao() {
        let mut c = Canvas::novo();
        c.adicionar_recrutado("a", ag("a", Some("P")));
        c.adicionar_nota("n", Ponto { x: 0.0, y: 900.0 }, "oi");
        let j = serde_json::to_string(&c).unwrap();
        assert!(!j.contains("selec"));
        assert!(j.contains("\"tipo\":\"agente\""));
        assert_eq!(serde_json::from_str::<Canvas>(&j).unwrap(), c);
    }
}
