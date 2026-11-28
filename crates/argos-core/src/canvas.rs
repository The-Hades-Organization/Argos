//! Modelo do canvas: nós de agente e de nota, cabos, grupos e câmera. Dados puros; a gravação é do `armazem`.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Versão do formato do arquivo. Só cresce; arquivo de versão maior que esta não é lido nem regravado.
pub const VERSAO_DO_FORMATO: u64 = 1;
/// Teto do arquivo lido: a entrada vem do disco e pode ter sido editada à mão.
pub const TAMANHO_MAXIMO_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ponto {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tamanho {
    pub largura: f64,
    pub altura: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    /// Ponto do canvas que fica no centro da janela.
    pub centro: Ponto,
    pub zoom: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            centro: Ponto { x: 0.0, y: 0.0 },
            zoom: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum ConteudoDoNo {
    Agente { agente: String },
    Nota { texto: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct No {
    pub id: String,
    pub posicao: Ponto,
    pub tamanho: Tamanho,
    pub conteudo: ConteudoDoNo,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cabo {
    pub id: String,
    pub de: String,
    pub para: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grupo {
    pub id: String,
    pub nome: String,
    pub nos: Vec<String>,
}

/// Regra do modelo violada. O código é estável (só ganha valores); a mensagem não é contrato.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroDoModelo {
    IdVazio,
    NoDuplicado(String),
    CaboDuplicado(String),
    GrupoDuplicado(String),
    AgenteComDoisNos(String),
    GeometriaInvalida(String),
    CameraInvalida,
    CaboLigadoAEleMesmo(String),
    CaboComExtremoInexistente { cabo: String, no: String },
    GrupoComNoInexistente { grupo: String, no: String },
    NoEmDoisGrupos(String),
    NoInexistente(String),
    CaboInexistente(String),
    GrupoInexistente(String),
}

impl ErroDoModelo {
    pub fn codigo(&self) -> &'static str {
        match self {
            ErroDoModelo::IdVazio => "canvas.id_vazio",
            ErroDoModelo::NoDuplicado(_) => "canvas.no_duplicado",
            ErroDoModelo::CaboDuplicado(_) => "canvas.cabo_duplicado",
            ErroDoModelo::GrupoDuplicado(_) => "canvas.grupo_duplicado",
            ErroDoModelo::AgenteComDoisNos(_) => "canvas.agente_com_dois_nos",
            ErroDoModelo::GeometriaInvalida(_) => "canvas.geometria_invalida",
            ErroDoModelo::CameraInvalida => "canvas.camera_invalida",
            ErroDoModelo::CaboLigadoAEleMesmo(_) => "canvas.cabo_ligado_a_ele_mesmo",
            ErroDoModelo::CaboComExtremoInexistente { .. } => "canvas.cabo_com_extremo_inexistente",
            ErroDoModelo::GrupoComNoInexistente { .. } => "canvas.grupo_com_no_inexistente",
            ErroDoModelo::NoEmDoisGrupos(_) => "canvas.no_em_dois_grupos",
            ErroDoModelo::NoInexistente(_) => "canvas.no_inexistente",
            ErroDoModelo::CaboInexistente(_) => "canvas.cabo_inexistente",
            ErroDoModelo::GrupoInexistente(_) => "canvas.grupo_inexistente",
        }
    }
}

impl std::fmt::Display for ErroDoModelo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.codigo())
    }
}

impl std::error::Error for ErroDoModelo {}

/// Por que um arquivo de canvas não vira `Canvas`.
#[derive(Debug)]
pub enum ErroDeLeitura {
    GrandeDemais {
        bytes: usize,
    },
    JsonInvalido(String),
    SemVersao,
    /// Versão maior que a que este núcleo conhece: ler e regravar perderia campos.
    VersaoNova {
        encontrada: u64,
    },
    Formato(String),
    Modelo(ErroDoModelo),
}

impl ErroDeLeitura {
    pub fn codigo(&self) -> &'static str {
        match self {
            ErroDeLeitura::GrandeDemais { .. } => "canvas.leitura.grande_demais",
            ErroDeLeitura::JsonInvalido(_) => "canvas.leitura.json_invalido",
            ErroDeLeitura::SemVersao => "canvas.leitura.sem_versao",
            ErroDeLeitura::VersaoNova { .. } => "canvas.leitura.versao_nova",
            ErroDeLeitura::Formato(_) => "canvas.leitura.formato",
            ErroDeLeitura::Modelo(_) => "canvas.leitura.modelo",
        }
    }
}

impl std::fmt::Display for ErroDeLeitura {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.codigo())
    }
}

impl std::error::Error for ErroDeLeitura {}

/// O estado do canvas que fica em arquivo próprio do Argos.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Canvas {
    pub versao: u64,
    /// Sobe a cada gravação; é como o armazém acusa conflito.
    pub revisao: u64,
    pub camera: Camera,
    pub nos: Vec<No>,
    pub cabos: Vec<Cabo>,
    pub grupos: Vec<Grupo>,
}

impl Default for Canvas {
    fn default() -> Self {
        Self::vazio()
    }
}

fn finito(n: f64) -> bool {
    n.is_finite()
}

impl Canvas {
    pub fn vazio() -> Self {
        Self {
            versao: VERSAO_DO_FORMATO,
            revisao: 0,
            camera: Camera::default(),
            nos: Vec::new(),
            cabos: Vec::new(),
            grupos: Vec::new(),
        }
    }

    /// Lê o arquivo, valida na fronteira e devolve um canvas em que o resto do núcleo pode confiar.
    pub fn de_json(texto: &str) -> Result<Self, ErroDeLeitura> {
        if texto.len() > TAMANHO_MAXIMO_BYTES {
            return Err(ErroDeLeitura::GrandeDemais { bytes: texto.len() });
        }
        let valor: Value =
            serde_json::from_str(texto).map_err(|e| ErroDeLeitura::JsonInvalido(e.to_string()))?;
        let versao = valor
            .get("versao")
            .and_then(Value::as_u64)
            .ok_or(ErroDeLeitura::SemVersao)?;
        if versao > VERSAO_DO_FORMATO {
            return Err(ErroDeLeitura::VersaoNova { encontrada: versao });
        }
        let canvas: Canvas =
            serde_json::from_value(valor).map_err(|e| ErroDeLeitura::Formato(e.to_string()))?;
        canvas.validar().map_err(ErroDeLeitura::Modelo)?;
        Ok(canvas)
    }

    /// Confere todas as regras do modelo. É a única definição delas: as mutações a reaproveitam.
    pub fn validar(&self) -> Result<(), ErroDoModelo> {
        let camera = &self.camera;
        if !(finito(camera.centro.x) && finito(camera.centro.y) && finito(camera.zoom))
            || camera.zoom <= 0.0
        {
            return Err(ErroDoModelo::CameraInvalida);
        }
        let mut ids_de_no = HashSet::new();
        let mut agentes = HashSet::new();
        for no in &self.nos {
            if no.id.is_empty() {
                return Err(ErroDoModelo::IdVazio);
            }
            if !ids_de_no.insert(no.id.as_str()) {
                return Err(ErroDoModelo::NoDuplicado(no.id.clone()));
            }
            let medidas = [
                no.posicao.x,
                no.posicao.y,
                no.tamanho.largura,
                no.tamanho.altura,
            ];
            if !medidas.iter().copied().all(finito)
                || no.tamanho.largura <= 0.0
                || no.tamanho.altura <= 0.0
            {
                return Err(ErroDoModelo::GeometriaInvalida(no.id.clone()));
            }
            if let ConteudoDoNo::Agente { agente } = &no.conteudo
                && !agentes.insert(agente.as_str())
            {
                return Err(ErroDoModelo::AgenteComDoisNos(agente.clone()));
            }
        }
        let mut ids_de_cabo = HashSet::new();
        for cabo in &self.cabos {
            if cabo.id.is_empty() {
                return Err(ErroDoModelo::IdVazio);
            }
            if !ids_de_cabo.insert(cabo.id.as_str()) {
                return Err(ErroDoModelo::CaboDuplicado(cabo.id.clone()));
            }
            if cabo.de == cabo.para {
                return Err(ErroDoModelo::CaboLigadoAEleMesmo(cabo.id.clone()));
            }
            for extremo in [&cabo.de, &cabo.para] {
                if !ids_de_no.contains(extremo.as_str()) {
                    return Err(ErroDoModelo::CaboComExtremoInexistente {
                        cabo: cabo.id.clone(),
                        no: extremo.clone(),
                    });
                }
            }
        }
        let mut ids_de_grupo = HashSet::new();
        let mut agrupados = HashSet::new();
        for grupo in &self.grupos {
            if grupo.id.is_empty() {
                return Err(ErroDoModelo::IdVazio);
            }
            if !ids_de_grupo.insert(grupo.id.as_str()) {
                return Err(ErroDoModelo::GrupoDuplicado(grupo.id.clone()));
            }
            for no in &grupo.nos {
                if !ids_de_no.contains(no.as_str()) {
                    return Err(ErroDoModelo::GrupoComNoInexistente {
                        grupo: grupo.id.clone(),
                        no: no.clone(),
                    });
                }
                if !agrupados.insert(no.as_str()) {
                    return Err(ErroDoModelo::NoEmDoisGrupos(no.clone()));
                }
            }
        }
        Ok(())
    }

    /// Aplica a mudança e a desfaz se o resultado viola o modelo.
    fn alterar(&mut self, mudanca: impl FnOnce(&mut Canvas)) -> Result<(), ErroDoModelo> {
        let antes = self.clone();
        mudanca(self);
        self.validar().inspect_err(|_| *self = antes)
    }

    pub fn adicionar_no(&mut self, no: No) -> Result<(), ErroDoModelo> {
        self.alterar(|c| c.nos.push(no))
    }

    pub fn mover_no(&mut self, id: &str, posicao: Ponto) -> Result<(), ErroDoModelo> {
        if !self.nos.iter().any(|n| n.id == id) {
            return Err(ErroDoModelo::NoInexistente(id.to_owned()));
        }
        self.alterar(|c| {
            if let Some(no) = c.nos.iter_mut().find(|n| n.id == id) {
                no.posicao = posicao;
            }
        })
    }

    /// Tira o nó e o que dependia dele: os cabos que o tocam e a vaga no grupo.
    pub fn remover_no(&mut self, id: &str) -> Result<(), ErroDoModelo> {
        if !self.nos.iter().any(|n| n.id == id) {
            return Err(ErroDoModelo::NoInexistente(id.to_owned()));
        }
        self.alterar(|c| {
            c.nos.retain(|n| n.id != id);
            c.cabos.retain(|cabo| cabo.de != id && cabo.para != id);
            for grupo in &mut c.grupos {
                grupo.nos.retain(|n| n != id);
            }
        })
    }

    pub fn adicionar_cabo(&mut self, cabo: Cabo) -> Result<(), ErroDoModelo> {
        self.alterar(|c| c.cabos.push(cabo))
    }

    pub fn remover_cabo(&mut self, id: &str) -> Result<(), ErroDoModelo> {
        if !self.cabos.iter().any(|c| c.id == id) {
            return Err(ErroDoModelo::CaboInexistente(id.to_owned()));
        }
        self.alterar(|c| c.cabos.retain(|cabo| cabo.id != id))
    }

    pub fn adicionar_grupo(&mut self, grupo: Grupo) -> Result<(), ErroDoModelo> {
        self.alterar(|c| c.grupos.push(grupo))
    }

    pub fn remover_grupo(&mut self, id: &str) -> Result<(), ErroDoModelo> {
        if !self.grupos.iter().any(|g| g.id == id) {
            return Err(ErroDoModelo::GrupoInexistente(id.to_owned()));
        }
        self.alterar(|c| c.grupos.retain(|g| g.id != id))
    }

    pub fn definir_camera(&mut self, camera: Camera) -> Result<(), ErroDoModelo> {
        self.alterar(|c| c.camera = camera)
    }

    /// O nó de cada agente, por nome do agente.
    pub fn nos_de_agente(&self) -> HashMap<&str, &No> {
        self.nos
            .iter()
            .filter_map(|n| match &n.conteudo {
                ConteudoDoNo::Agente { agente } => Some((agente.as_str(), n)),
                ConteudoDoNo::Nota { .. } => None,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn no_de_agente(id: &str, agente: &str) -> No {
        No {
            id: id.into(),
            posicao: Ponto { x: 10.0, y: 20.0 },
            tamanho: Tamanho {
                largura: 400.0,
                altura: 300.0,
            },
            conteudo: ConteudoDoNo::Agente {
                agente: agente.into(),
            },
        }
    }

    fn nota(id: &str, texto: &str) -> No {
        No {
            conteudo: ConteudoDoNo::Nota {
                texto: texto.into(),
            },
            ..no_de_agente(id, "-")
        }
    }

    fn cabo(id: &str, de: &str, para: &str) -> Cabo {
        Cabo {
            id: id.into(),
            de: de.into(),
            para: para.into(),
        }
    }

    fn com_dois_nos() -> Canvas {
        let mut c = Canvas::vazio();
        c.adicionar_no(no_de_agente("n1", "a1")).unwrap();
        c.adicionar_no(nota("n2", "lembrar do deploy")).unwrap();
        c
    }

    #[test]
    fn canvas_vazio_e_valido_e_nasce_na_versao_atual_sem_revisao() {
        let c = Canvas::vazio();
        assert!(c.validar().is_ok());
        assert_eq!((c.versao, c.revisao), (VERSAO_DO_FORMATO, 0));
    }

    #[test]
    fn json_ida_e_volta_preserva_tudo() {
        let mut c = com_dois_nos();
        c.adicionar_cabo(cabo("k1", "n2", "n1")).unwrap();
        c.adicionar_grupo(Grupo {
            id: "g1".into(),
            nome: "Projeto".into(),
            nos: vec!["n1".into()],
        })
        .unwrap();
        c.revisao = 7;
        let texto = serde_json::to_string(&c).unwrap();
        assert_eq!(Canvas::de_json(&texto).unwrap(), c);
    }

    #[test]
    fn leitura_recusa_json_quebrado_sem_versao_e_formato_errado() {
        assert_eq!(
            Canvas::de_json("{nao e json").unwrap_err().codigo(),
            "canvas.leitura.json_invalido"
        );
        assert_eq!(
            Canvas::de_json("{}").unwrap_err().codigo(),
            "canvas.leitura.sem_versao"
        );
        assert_eq!(
            Canvas::de_json(r#"{"versao":1,"nos":"x"}"#)
                .unwrap_err()
                .codigo(),
            "canvas.leitura.formato"
        );
    }

    #[test]
    fn leitura_recusa_versao_maior_que_a_conhecida() {
        let texto = r#"{"versao":2,"revisao":1,"campo_novo":true}"#;
        assert!(matches!(
            Canvas::de_json(texto),
            Err(ErroDeLeitura::VersaoNova { encontrada: 2 })
        ));
    }

    #[test]
    fn leitura_recusa_arquivo_acima_do_teto() {
        let enorme = " ".repeat(TAMANHO_MAXIMO_BYTES + 1);
        assert!(matches!(
            Canvas::de_json(&enorme),
            Err(ErroDeLeitura::GrandeDemais { .. })
        ));
    }

    #[test]
    fn leitura_valida_o_modelo_do_arquivo_editado_a_mao() {
        let mut c = com_dois_nos();
        c.cabos.push(cabo("k1", "n1", "fantasma"));
        let texto = serde_json::to_string(&c).unwrap();
        assert!(matches!(
            Canvas::de_json(&texto),
            Err(ErroDeLeitura::Modelo(
                ErroDoModelo::CaboComExtremoInexistente { .. }
            ))
        ));
    }

    #[test]
    fn no_duplicado_e_agente_com_dois_nos_sao_recusados_e_o_canvas_nao_muda() {
        let mut c = com_dois_nos();
        let antes = c.clone();
        assert_eq!(
            c.adicionar_no(no_de_agente("n1", "a9")),
            Err(ErroDoModelo::NoDuplicado("n1".into()))
        );
        assert_eq!(
            c.adicionar_no(no_de_agente("n3", "a1")),
            Err(ErroDoModelo::AgenteComDoisNos("a1".into()))
        );
        assert_eq!(c, antes);
    }

    #[test]
    fn id_vazio_e_geometria_invalida_sao_recusados() {
        let mut c = Canvas::vazio();
        assert_eq!(
            c.adicionar_no(no_de_agente("", "a1")),
            Err(ErroDoModelo::IdVazio)
        );
        let mut sem_largura = no_de_agente("n1", "a1");
        sem_largura.tamanho.largura = 0.0;
        assert_eq!(
            c.adicionar_no(sem_largura),
            Err(ErroDoModelo::GeometriaInvalida("n1".into()))
        );
        let mut nan = no_de_agente("n2", "a2");
        nan.posicao.x = f64::NAN;
        assert_eq!(
            c.adicionar_no(nan),
            Err(ErroDoModelo::GeometriaInvalida("n2".into()))
        );
        assert!(c.nos.is_empty());
    }

    #[test]
    fn cabo_precisa_de_dois_nos_existentes_e_distintos() {
        let mut c = com_dois_nos();
        assert_eq!(
            c.adicionar_cabo(cabo("k", "n1", "n1")),
            Err(ErroDoModelo::CaboLigadoAEleMesmo("k".into()))
        );
        assert!(matches!(
            c.adicionar_cabo(cabo("k", "n1", "n9")),
            Err(ErroDoModelo::CaboComExtremoInexistente { .. })
        ));
        c.adicionar_cabo(cabo("k", "n1", "n2")).unwrap();
        assert_eq!(
            c.adicionar_cabo(cabo("k", "n2", "n1")),
            Err(ErroDoModelo::CaboDuplicado("k".into()))
        );
    }

    #[test]
    fn no_so_pode_estar_em_um_grupo() {
        let mut c = com_dois_nos();
        let g = |id: &str, nos: &[&str]| Grupo {
            id: id.into(),
            nome: id.into(),
            nos: nos.iter().map(|n| (*n).to_owned()).collect(),
        };
        c.adicionar_grupo(g("g1", &["n1"])).unwrap();
        assert_eq!(
            c.adicionar_grupo(g("g2", &["n1", "n2"])),
            Err(ErroDoModelo::NoEmDoisGrupos("n1".into()))
        );
        assert!(matches!(
            c.adicionar_grupo(g("g3", &["n9"])),
            Err(ErroDoModelo::GrupoComNoInexistente { .. })
        ));
        assert_eq!(c.grupos.len(), 1);
    }

    #[test]
    fn remover_no_leva_os_cabos_e_a_vaga_no_grupo() {
        let mut c = com_dois_nos();
        c.adicionar_cabo(cabo("k", "n1", "n2")).unwrap();
        c.adicionar_grupo(Grupo {
            id: "g".into(),
            nome: "G".into(),
            nos: vec!["n1".into(), "n2".into()],
        })
        .unwrap();
        c.remover_no("n1").unwrap();
        assert!(c.cabos.is_empty());
        assert_eq!(c.grupos[0].nos, ["n2"]);
        assert_eq!(
            c.remover_no("n1"),
            Err(ErroDoModelo::NoInexistente("n1".into()))
        );
    }

    #[test]
    fn mover_no_muda_so_a_posicao_e_recusa_valor_invalido() {
        let mut c = com_dois_nos();
        c.mover_no("n1", Ponto { x: -5.0, y: 8.0 }).unwrap();
        assert_eq!(c.nos[0].posicao, Ponto { x: -5.0, y: 8.0 });
        let antes = c.clone();
        assert!(
            c.mover_no(
                "n1",
                Ponto {
                    x: f64::INFINITY,
                    y: 0.0
                }
            )
            .is_err()
        );
        assert_eq!(c, antes);
        assert_eq!(
            c.mover_no("n9", Ponto { x: 0.0, y: 0.0 }),
            Err(ErroDoModelo::NoInexistente("n9".into()))
        );
    }

    #[test]
    fn remover_cabo_e_grupo_inexistentes_sao_erro() {
        let mut c = com_dois_nos();
        assert_eq!(
            c.remover_cabo("x"),
            Err(ErroDoModelo::CaboInexistente("x".into()))
        );
        assert_eq!(
            c.remover_grupo("x"),
            Err(ErroDoModelo::GrupoInexistente("x".into()))
        );
    }

    #[test]
    fn camera_com_zoom_zero_ou_nao_finito_e_recusada() {
        let mut c = Canvas::vazio();
        for zoom in [0.0, -1.0, f64::NAN] {
            let camera = Camera {
                zoom,
                ..Camera::default()
            };
            assert_eq!(c.definir_camera(camera), Err(ErroDoModelo::CameraInvalida));
        }
        assert_eq!(c.camera, Camera::default());
        c.definir_camera(Camera {
            centro: Ponto { x: 3.0, y: 4.0 },
            zoom: 0.5,
        })
        .unwrap();
    }

    #[test]
    fn nos_de_agente_ignora_notas() {
        let c = com_dois_nos();
        let mapa = c.nos_de_agente();
        assert_eq!(mapa.len(), 1);
        assert_eq!(mapa["a1"].id, "n1");
    }
}
