//! The canvas file: JSON with `versao` (file format) and `revisao` (one per save), written atomically under the
//! Hades-Core lock. A save over another revision is a conflict (both versions come back, nothing is merged), an
//! unreadable file is never overwritten on its own, and the last good copy sits next to it.
//!
//! `versao` is read before anything else. Each format up to [`VERSAO_CANVAS`] stays readable; when the format
//! changes, [`parse`] is where the older ones are brought up. A newer one is refused by reads and writes alike:
//! guessing at it could drop what a newer Argos saved.

use crate::lang::tr;
use crate::trf;
use std::io;
use std::path::{Path, PathBuf};

use super::{Canvas, VERSAO_CANVAS};

/// Result of reading the canvas file.
#[derive(Clone, Debug, PartialEq)]
pub enum LeituraCanvas {
    /// Does not exist yet: empty canvas.
    Vazio,
    Ok(Canvas),
    /// Exists and cannot be read: the app lays the live agents side by side and offers the last good copy; nothing
    /// is overwritten until the owner chooses.
    Ilegivel {
        erro: String,
        ultima_boa: Option<Canvas>,
    },
    /// Saved by a newer Argos, in a format this one does not know. Nothing is overwritten.
    VersaoMaior {
        versao: u32,
    },
}

/// Why the save did not happen.
#[derive(Clone, Debug, PartialEq)]
pub enum ErroGravacao {
    /// Another save got there first: both versions, for the owner to choose.
    Conflito {
        minha: Box<Canvas>,
        em_disco: Box<Canvas>,
    },
    /// The file on disk is unreadable: only the owner overwrites it ([`ArquivoCanvas::substituir`]).
    DiscoIlegivel {
        erro: String,
    },
    /// The file on disk was saved by a newer Argos. Not even [`ArquivoCanvas::substituir`] writes over it.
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
                "{}",
                trf!(
                    "the canvas was saved by someone else (revision {}) while you were changing it",
                    "o canvas foi gravado por outro (revisão {}) enquanto você mexia",
                    em_disco.revisao
                )
            ),
            ErroGravacao::DiscoIlegivel { erro } => {
                write!(
                    f,
                    "{}",
                    trf!(
                        "the saved canvas cannot be read: {erro}",
                        "o canvas salvo está ilegível: {erro}"
                    )
                )
            }
            ErroGravacao::VersaoMaior { versao } => write!(
                f,
                "{}",
                trf!(
                    "the saved canvas is of version {versao}, newer than this one ({VERSAO_CANVAS})",
                    "o canvas salvo é da versão {versao}, mais nova que esta ({VERSAO_CANVAS})"
                )
            ),
            ErroGravacao::Io(e) => write!(
                f,
                "{}",
                trf!(
                    "could not save the canvas: {e}",
                    "não deu para gravar o canvas: {e}"
                )
            ),
        }
    }
}

impl std::error::Error for ErroGravacao {}

impl From<io::Error> for ErroGravacao {
    fn from(e: io::Error) -> Self {
        ErroGravacao::Io(e.to_string())
    }
}

/// The canvas file (`<state>/canvas.json`), its lock and the last good copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArquivoCanvas {
    pub caminho: PathBuf,
}

fn com_sufixo(p: &Path, sufixo: &str) -> PathBuf {
    let mut nome = p.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    nome.push(sufixo);
    p.with_file_name(nome)
}

/// Why a canvas file does not become a [`Canvas`].
#[derive(Debug)]
enum ReadError {
    Unreadable(String),
    Newer(u32),
}

impl From<ReadError> for ErroGravacao {
    fn from(e: ReadError) -> Self {
        match e {
            ReadError::Unreadable(erro) => ErroGravacao::DiscoIlegivel { erro },
            ReadError::Newer(versao) => ErroGravacao::VersaoMaior { versao },
        }
    }
}

/// Only the format number, so that a newer file is recognized even when the rest no longer parses.
#[derive(serde::Deserialize)]
struct FormatVersion {
    versao: u32,
}

/// Canvas from the file's text, checking the format number first.
fn parse(text: &str) -> Result<Canvas, ReadError> {
    let unreadable = |e: serde_json::Error| ReadError::Unreadable(e.to_string());
    let FormatVersion { versao } = serde_json::from_str(text).map_err(unreadable)?;
    if versao > VERSAO_CANVAS {
        return Err(ReadError::Newer(versao));
    }
    serde_json::from_str(text).map_err(unreadable)
}

fn ler_canvas(p: &Path) -> Result<Option<Canvas>, ReadError> {
    match std::fs::read_to_string(p) {
        Ok(t) => parse(&t).map(Some),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ReadError::Unreadable(e.to_string())),
    }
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

    /// `<canvas>.boa`: a copy of the last save.
    pub fn caminho_ultima_boa(&self) -> PathBuf {
        com_sufixo(&self.caminho, ".boa")
    }

    /// Reads the canvas.
    pub fn ler(&self) -> LeituraCanvas {
        match ler_canvas(&self.caminho) {
            Ok(None) => LeituraCanvas::Vazio,
            Ok(Some(c)) => LeituraCanvas::Ok(c),
            Err(ReadError::Newer(versao)) => LeituraCanvas::VersaoMaior { versao },
            Err(ReadError::Unreadable(erro)) => LeituraCanvas::Ilegivel {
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
        // The canvas is saved by now: a copy that fails, or one that a newer Argos left, does not undo that.
        let copy = self.caminho_ultima_boa();
        if !matches!(ler_canvas(&copy), Err(ReadError::Newer(_)))
            && let Err(e) = hades_core::atomic::write_file_atomic(&copy, texto.as_bytes())
        {
            eprintln!("argos: could not update {}: {e}", copy.display());
        }
        Ok(())
    }

    fn com_lock<T>(&self, f: impl FnOnce() -> Result<T, ErroGravacao>) -> Result<T, ErroGravacao> {
        if let Some(d) = self.caminho.parent() {
            std::fs::create_dir_all(d)?;
        }
        let _g = hades_core::lock::lock(&self.caminho_lock())?;
        f()
    }

    /// Saves `canvas`, whose `revisao` is the one that was read. Another revision on disk is a conflict; an
    /// unreadable or newer file is left alone. Returns the canvas with its new revision.
    pub fn gravar(&self, canvas: &Canvas) -> Result<Canvas, ErroGravacao> {
        self.com_lock(|| {
            if let Some(d) = ler_canvas(&self.caminho)?
                && d.revisao != canvas.revisao
            {
                return Err(ErroGravacao::Conflito {
                    minha: Box::new(canvas.clone()),
                    em_disco: Box::new(d),
                });
            }
            let mut novo = canvas.clone();
            novo.versao = VERSAO_CANVAS;
            novo.revisao = canvas.revisao + 1;
            self.escrever(&novo)?;
            Ok(novo)
        })
    }

    /// The owner's choice after a conflict or an unreadable file: writes `canvas` over it, with a revision above
    /// both. A file from a newer Argos is still refused.
    pub fn substituir(&self, canvas: &Canvas) -> Result<Canvas, ErroGravacao> {
        self.com_lock(|| {
            let disco = match ler_canvas(&self.caminho) {
                Ok(d) => d.map_or(0, |d| d.revisao),
                Err(ReadError::Unreadable(_)) => 0,
                Err(e) => return Err(e.into()),
            };
            let mut novo = canvas.clone();
            novo.versao = VERSAO_CANVAS;
            novo.revisao = canvas.revisao.max(disco) + 1;
            self.escrever(&novo)?;
            Ok(novo)
        })
    }

    /// Goes back to the last good copy (the owner's choice in the unreadable canvas banner).
    pub fn restaurar_ultima_boa(&self) -> Result<Canvas, ErroGravacao> {
        let boa = ler_canvas(&self.caminho_ultima_boa())?.ok_or_else(|| {
            ErroGravacao::Io(tr("there is no good copy", "não há cópia boa").into())
        })?;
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

    /// A canvas exactly as Argos 0.2.0 writes it: agent, note, cable, camera.
    const SAVED_BY_0_2_0: &str = r#"{
  "versao": 1,
  "revisao": 12,
  "nos": [
    {
      "id": "no-s1",
      "pos": {
        "x": 0.0,
        "y": 24.5
      },
      "tam": {
        "w": 520.0,
        "h": 340.0
      },
      "tipo": "agente",
      "sessao": "s1",
      "nome": "revisor",
      "adaptador": "claude-code",
      "projeto": "/home/x/proj",
      "encerrado_em_ms": 1797847200000,
      "fica_ate_decidir": true
    },
    {
      "id": "n1",
      "pos": {
        "x": 544.0,
        "y": 0.0
      },
      "tam": {
        "w": 240.0,
        "h": 160.0
      },
      "tipo": "nota",
      "texto": "olhar a PR 12"
    }
  ],
  "cabos": [
    {
      "id": "c1",
      "de": "n1",
      "para": "no-s1",
      "forma": "angulo",
      "rotulo": "contexto"
    }
  ],
  "camera": {
    "centro": {
      "x": 260.0,
      "y": 170.0
    },
    "zoom": 0.75
  }
}
"#;

    fn write_raw(a: &ArquivoCanvas, text: &str) {
        std::fs::create_dir_all(a.caminho.parent().unwrap()).unwrap();
        std::fs::write(&a.caminho, text).unwrap();
    }

    #[test]
    fn reads_and_saves_over_what_0_2_0_wrote() {
        let (_d, a) = arquivo();
        write_raw(&a, SAVED_BY_0_2_0);
        let LeituraCanvas::Ok(c) = a.ler() else {
            panic!("{:?}", a.ler())
        };
        assert_eq!((c.versao, c.revisao, c.nos.len()), (1, 12, 2));
        let agent = c.no_da_sessao("s1").unwrap().agente().unwrap();
        assert!(agent.fica_ate_decidir);
        assert_eq!(agent.projeto.as_deref(), Some("/home/x/proj"));
        assert_eq!(c.cabos[0].rotulo.as_deref(), Some("contexto"));
        assert_eq!(c.camera.zoom, 0.75);
        let saved = a.gravar(&c).unwrap();
        assert_eq!((saved.versao, saved.revisao), (VERSAO_CANVAS, 13));
        assert_eq!(a.ler(), LeituraCanvas::Ok(saved));
    }

    #[test]
    fn a_newer_format_is_refused_and_never_overwritten() {
        // The second one no longer parses as today's canvas: the version still has to be what is reported.
        for newer in [
            SAVED_BY_0_2_0.replace("\"versao\": 1", "\"versao\": 9"),
            r#"{"versao": 9, "nodes": {}}"#.to_owned(),
        ] {
            let (_d, a) = arquivo();
            // A last good copy this Argos can read, to prove that it is not used either.
            a.gravar(&Canvas::novo()).unwrap();
            write_raw(&a, &newer);
            let refused = ErroGravacao::VersaoMaior { versao: 9 };
            assert_eq!(a.ler(), LeituraCanvas::VersaoMaior { versao: 9 });
            assert_eq!(a.gravar(&Canvas::novo()), Err(refused.clone()));
            assert_eq!(a.substituir(&Canvas::novo()), Err(refused.clone()));
            assert_eq!(a.restaurar_ultima_boa(), Err(refused));
            assert_eq!(std::fs::read_to_string(&a.caminho).unwrap(), newer);
        }
    }

    #[test]
    fn the_last_good_copy_never_fails_a_save_nor_replaces_a_newer_one() {
        let (_d, a) = arquivo();
        let newer = SAVED_BY_0_2_0.replace("\"versao\": 1", "\"versao\": 9");
        std::fs::create_dir_all(a.caminho.parent().unwrap()).unwrap();
        std::fs::write(a.caminho_ultima_boa(), &newer).unwrap();
        let saved = a.gravar(&Canvas::novo()).unwrap();
        let kept = std::fs::read_to_string(a.caminho_ultima_boa()).unwrap();
        assert_eq!(kept, newer);

        // A folder in the way of the copy: the canvas is still saved, and the next save is no conflict.
        std::fs::remove_file(a.caminho_ultima_boa()).unwrap();
        std::fs::create_dir(a.caminho_ultima_boa()).unwrap();
        let saved = a.gravar(&saved).unwrap();
        assert_eq!(a.gravar(&saved).unwrap().revisao, 3);
    }

    #[test]
    fn a_file_without_version_is_unreadable() {
        let (_d, a) = arquivo();
        write_raw(&a, r#"{"revisao": 1}"#);
        assert!(matches!(a.ler(), LeituraCanvas::Ilegivel { .. }));
    }
}
