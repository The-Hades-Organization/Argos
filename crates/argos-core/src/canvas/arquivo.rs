//! Arquivo do canvas: JSON com `versao` e `revisao`, escrita atômica com o lock do Hades-Core, conflito detectado
//! pela revisão (devolve as duas versões e nunca mescla), arquivo ilegível nunca regravado sozinho e uma "última
//! cópia boa" ao lado.

use std::io;
use std::path::{Path, PathBuf};

use super::{Canvas, VERSAO_CANVAS};

/// Resultado de ler o arquivo do canvas.
#[derive(Clone, Debug, PartialEq)]
pub enum LeituraCanvas {
    /// Ainda não existe: canvas vazio.
    Vazio,
    Ok(Canvas),
    /// Existe e não se lê: o app mostra os vivos lado a lado e oferece a última cópia boa; nada é regravado até o
    /// dono escolher.
    Ilegivel {
        erro: String,
        ultima_boa: Option<Canvas>,
    },
}

/// Por que a gravação não aconteceu.
#[derive(Clone, Debug, PartialEq)]
pub enum ErroGravacao {
    /// Outra gravação passou na frente: as duas versões, para o dono escolher.
    Conflito {
        minha: Box<Canvas>,
        em_disco: Box<Canvas>,
    },
    /// O arquivo em disco está ilegível: não se regrava por cima sem o dono escolher ([`ArquivoCanvas::substituir`]).
    DiscoIlegivel {
        erro: String,
    },
    /// O arquivo em disco é de uma versão mais nova do Argos.
    VersaoMaior {
        versao: u32,
    },
    Io(String),
}

impl std::fmt::Display for ErroGravacao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroGravacao::Conflito { em_disco, .. } => write!(
                f,
                "o canvas foi gravado por outro (revisão {}) enquanto você mexia",
                em_disco.revisao
            ),
            ErroGravacao::DiscoIlegivel { erro } => {
                write!(f, "o canvas salvo está ilegível: {erro}")
            }
            ErroGravacao::VersaoMaior { versao } => write!(
                f,
                "o canvas salvo é da versão {versao}, mais nova que esta ({VERSAO_CANVAS})"
            ),
            ErroGravacao::Io(e) => write!(f, "não deu para gravar o canvas: {e}"),
        }
    }
}

impl std::error::Error for ErroGravacao {}

impl From<io::Error> for ErroGravacao {
    fn from(e: io::Error) -> Self {
        ErroGravacao::Io(e.to_string())
    }
}

/// O arquivo do canvas (`<estado>/canvas.json`), o lock e a última cópia boa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArquivoCanvas {
    pub caminho: PathBuf,
}

fn com_sufixo(p: &Path, sufixo: &str) -> PathBuf {
    let mut nome = p.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    nome.push(sufixo);
    p.with_file_name(nome)
}

fn ler_canvas(p: &Path) -> Result<Option<Canvas>, String> {
    let texto = match std::fs::read_to_string(p) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    serde_json::from_str::<Canvas>(&texto)
        .map(Some)
        .map_err(|e| e.to_string())
}

impl ArquivoCanvas {
    pub fn novo(caminho: impl Into<PathBuf>) -> ArquivoCanvas {
        ArquivoCanvas {
            caminho: caminho.into(),
        }
    }

    /// `<canvas>.lock`.
    pub fn caminho_lock(&self) -> PathBuf {
        com_sufixo(&self.caminho, ".lock")
    }

    /// `<canvas>.boa`: a última versão gravada que se leu de volta.
    pub fn caminho_ultima_boa(&self) -> PathBuf {
        com_sufixo(&self.caminho, ".boa")
    }

    /// Lê o canvas.
    pub fn ler(&self) -> LeituraCanvas {
        match ler_canvas(&self.caminho) {
            Ok(None) => LeituraCanvas::Vazio,
            Ok(Some(c)) => LeituraCanvas::Ok(c),
            Err(erro) => LeituraCanvas::Ilegivel {
                erro,
                ultima_boa: ler_canvas(&self.caminho_ultima_boa()).ok().flatten(),
            },
        }
    }

    fn escrever(&self, c: &Canvas) -> io::Result<()> {
        if let Some(d) = self.caminho.parent() {
            std::fs::create_dir_all(d)?;
        }
        let mut texto = serde_json::to_string_pretty(c).map_err(io::Error::other)?;
        texto.push('\n');
        hades_core::atomic::write_file_atomic(&self.caminho, texto.as_bytes())?;
        hades_core::atomic::write_file_atomic(&self.caminho_ultima_boa(), texto.as_bytes())
    }

    fn com_lock<T>(&self, f: impl FnOnce() -> Result<T, ErroGravacao>) -> Result<T, ErroGravacao> {
        if let Some(d) = self.caminho.parent() {
            std::fs::create_dir_all(d)?;
        }
        let _g = hades_core::lock::lock(&self.caminho_lock())?;
        f()
    }

    /// Grava `canvas`, cuja `revisao` é a que foi lida. Se o disco está noutra revisão, é conflito; se está ilegível
    /// ou é de versão maior, não grava. Devolve o canvas com a revisão nova.
    pub fn gravar(&self, canvas: &Canvas) -> Result<Canvas, ErroGravacao> {
        self.com_lock(|| {
            let atual =
                ler_canvas(&self.caminho).map_err(|erro| ErroGravacao::DiscoIlegivel { erro })?;
            if let Some(d) = &atual {
                if d.versao > VERSAO_CANVAS {
                    return Err(ErroGravacao::VersaoMaior { versao: d.versao });
                }
                if d.revisao != canvas.revisao {
                    return Err(ErroGravacao::Conflito {
                        minha: Box::new(canvas.clone()),
                        em_disco: Box::new(d.clone()),
                    });
                }
            }
            let mut novo = canvas.clone();
            novo.versao = VERSAO_CANVAS;
            novo.revisao = canvas.revisao + 1;
            self.escrever(&novo)?;
            Ok(novo)
        })
    }

    /// Escolha do dono depois de conflito ou de arquivo ilegível: grava `canvas` por cima, com revisão acima das
    /// duas.
    pub fn substituir(&self, canvas: &Canvas) -> Result<Canvas, ErroGravacao> {
        self.com_lock(|| {
            let disco = ler_canvas(&self.caminho)
                .ok()
                .flatten()
                .map_or(0, |d| d.revisao);
            let mut novo = canvas.clone();
            novo.versao = VERSAO_CANVAS;
            novo.revisao = canvas.revisao.max(disco) + 1;
            self.escrever(&novo)?;
            Ok(novo)
        })
    }

    /// Volta para a última cópia boa (escolha do dono na faixa de canvas ilegível).
    pub fn restaurar_ultima_boa(&self) -> Result<Canvas, ErroGravacao> {
        let boa = ler_canvas(&self.caminho_ultima_boa())
            .map_err(|erro| ErroGravacao::DiscoIlegivel { erro })?
            .ok_or_else(|| ErroGravacao::Io("não há cópia boa".into()))?;
        self.substituir(&boa)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Ponto;

    fn arquivo() -> (tempfile::TempDir, ArquivoCanvas) {
        let d = tempfile::tempdir().unwrap();
        let a = ArquivoCanvas::novo(d.path().join("estado/canvas.json"));
        (d, a)
    }

    #[test]
    fn grava_sobe_revisao_e_le_de_volta() {
        let (_d, a) = arquivo();
        assert_eq!(a.ler(), LeituraCanvas::Vazio);
        let mut c = Canvas::novo();
        c.adicionar_nota("n", Ponto::default(), "x");
        let g = a.gravar(&c).unwrap();
        assert_eq!(g.revisao, 1);
        assert_eq!(a.ler(), LeituraCanvas::Ok(g.clone()));
        let g2 = a.gravar(&g).unwrap();
        assert_eq!(g2.revisao, 2);
    }

    #[test]
    fn conflito_devolve_as_duas_e_nao_mescla() {
        let (_d, a) = arquivo();
        let base = a.gravar(&Canvas::novo()).unwrap();
        let mut outro = base.clone();
        outro.adicionar_nota("deles", Ponto::default(), "x");
        a.gravar(&outro).unwrap();
        let mut meu = base.clone();
        meu.adicionar_nota("meu", Ponto::default(), "y");
        let ErroGravacao::Conflito { minha, em_disco } = a.gravar(&meu).unwrap_err() else {
            panic!()
        };
        assert!(minha.no("meu").is_some() && minha.no("deles").is_none());
        assert!(em_disco.no("deles").is_some() && em_disco.no("meu").is_none());
        let LeituraCanvas::Ok(disco) = a.ler() else {
            panic!()
        };
        assert!(disco.no("meu").is_none());
        let s = a.substituir(&meu).unwrap();
        assert_eq!(s.revisao, 3);
        assert!(s.no("meu").is_some());
    }

    #[test]
    fn ilegivel_nao_e_regravado_e_oferece_a_ultima_boa() {
        let (_d, a) = arquivo();
        let mut c = Canvas::novo();
        c.adicionar_nota("n", Ponto::default(), "x");
        let g = a.gravar(&c).unwrap();
        std::fs::write(&a.caminho, "{quebrado").unwrap();
        let LeituraCanvas::Ilegivel { ultima_boa, .. } = a.ler() else {
            panic!()
        };
        assert_eq!(ultima_boa, Some(g.clone()));
        assert!(matches!(
            a.gravar(&Canvas::novo()),
            Err(ErroGravacao::DiscoIlegivel { .. })
        ));
        assert_eq!(std::fs::read_to_string(&a.caminho).unwrap(), "{quebrado");
        let r = a.restaurar_ultima_boa().unwrap();
        assert!(r.no("n").is_some());
        assert!(matches!(a.ler(), LeituraCanvas::Ok(_)));
    }

    #[test]
    fn versao_maior_nao_e_regravada() {
        let (_d, a) = arquivo();
        let mut c = Canvas::novo();
        c.versao = 9;
        std::fs::create_dir_all(a.caminho.parent().unwrap()).unwrap();
        std::fs::write(&a.caminho, serde_json::to_string(&c).unwrap()).unwrap();
        assert!(matches!(a.ler(), LeituraCanvas::Ok(_)));
        assert_eq!(
            a.gravar(&Canvas::novo()),
            Err(ErroGravacao::VersaoMaior { versao: 9 })
        );
    }
}
