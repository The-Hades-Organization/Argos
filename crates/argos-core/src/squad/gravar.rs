//! Gravar squad: a pasta inteira é escrita ao lado e trocada de uma vez (`renameat2` com `RENAME_EXCHANGE`), com o
//! lock do Hades-Core e a `revisao` subindo. Edição à mão é percebida pela assinatura e também sobe a revisão.

use crate::lang::tr;
use crate::trf;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{ErroSquad, Escopo, Squad, carregar_squad, validar_squad};

/// Squad em texto, como o coordenador propõe ou o dono edita.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SquadTexto {
    /// `squad.toml`; a `revisao` escrita nele é trocada pela nova na gravação.
    pub manifesto: String,
    /// `membros/<papel>.md`, por papel.
    pub briefs: BTreeMap<String, String>,
}

fn io(e: std::io::Error) -> ErroSquad {
    ErroSquad::novo(trf!("could not write: {e}", "não deu para gravar: {e}"))
}

fn com_revisao(manifesto: &str, revisao: u64) -> String {
    let re = regex::Regex::new(r"(?m)^revisao\s*=.*$").expect("fixed regex");
    if re.is_match(manifesto) {
        re.replace(manifesto, format!("revisao = {revisao}").as_str())
            .into_owned()
    } else {
        format!("revisao = {revisao}\n{manifesto}")
    }
}

fn lock_de(base: &Path, id: &str) -> PathBuf {
    base.join(format!(".{id}.lock"))
}

fn revisao_no_disco(pasta: &Path) -> Option<u64> {
    let t = std::fs::read_to_string(pasta.join("squad.toml")).ok()?;
    let v: toml::Table = toml::from_str(&t).ok()?;
    v.get("revisao")?.as_integer().map(|n| n.max(0) as u64)
}

fn escrever_pasta(
    destino: &Path,
    manifesto: &str,
    briefs: &BTreeMap<String, String>,
) -> Result<(), ErroSquad> {
    let base = destino
        .parent()
        .ok_or_else(|| ErroSquad::novo(tr("folder without a parent", "pasta sem pai")))?;
    let nome = destino.file_name().unwrap_or_default().to_string_lossy();
    let tmp = base.join(format!(".{nome}.novo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("membros")).map_err(io)?;
    let r = (|| -> std::io::Result<()> {
        std::fs::write(tmp.join("squad.toml"), manifesto)?;
        for (papel, t) in briefs {
            std::fs::write(tmp.join("membros").join(format!("{papel}.md")), t)?;
        }
        std::fs::File::open(&tmp)?.sync_all()?;
        if destino.exists() {
            rustix::fs::renameat_with(
                rustix::fs::CWD,
                &tmp,
                rustix::fs::CWD,
                destino,
                rustix::fs::RenameFlags::EXCHANGE,
            )
            .map_err(std::io::Error::from)?;
            std::fs::remove_dir_all(&tmp)
        } else {
            std::fs::rename(&tmp, destino)
        }
    })();
    if r.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    r.map_err(io)
}

/// Grava o squad em `<base>/<id>/`. `revisao_base`: a revisão sobre a qual a edição foi feita (`None` para squad
/// novo); se o disco está em outra, é conflito e nada se grava. Tudo é conferido antes: squad inválido não grava
/// nada. Devolve o squad gravado, com a revisão nova.
pub fn gravar_squad(
    base: &Path,
    escopo: Escopo,
    s: &SquadTexto,
    revisao_base: Option<u64>,
) -> Result<Squad, ErroSquad> {
    let m = validar_squad(&s.manifesto, &s.briefs)?;
    std::fs::create_dir_all(base).map_err(io)?;
    let destino = base.join(&m.id);
    let _g = hades_core::lock::lock(&lock_de(base, &m.id)).map_err(io)?;
    let atual = if destino.exists() {
        Some(revisao_no_disco(&destino).unwrap_or(0))
    } else {
        None
    };
    match (atual, revisao_base) {
        (Some(a), Some(b)) if a != b => {
            return Err(ErroSquad::novo(trf!(
                "the squad `{}` changed on disk (revision {a}) after revision {b}",
                "o squad `{}` mudou no disco (revisão {a}) depois da revisão {b}",
                m.id
            )));
        }
        (Some(a), None) => {
            return Err(ErroSquad::novo(trf!(
                "there is already a squad `{}` (revision {a})",
                "já existe um squad `{}` (revisão {a})",
                m.id
            )));
        }
        _ => {}
    }
    let nova = atual.map_or(1, |a| a + 1);
    escrever_pasta(&destino, &com_revisao(&s.manifesto, nova), &s.briefs)?;
    carregar_squad(&destino, escopo)
}

/// Aposenta o squad: `estado = "aposentado"`, revisão + 1. Os arquivos ficam.
pub fn aposentar(pasta: &Path, escopo: Escopo) -> Result<Squad, ErroSquad> {
    let s = carregar_squad(pasta, escopo)?;
    let base = pasta
        .parent()
        .ok_or_else(|| ErroSquad::novo(tr("folder without a parent", "pasta sem pai")))?;
    let texto = std::fs::read_to_string(pasta.join("squad.toml")).map_err(io)?;
    let re = regex::Regex::new(r#"(?m)^estado\s*=.*$"#).expect("fixed regex");
    let novo = re.replace(&texto, "estado = \"aposentado\"").into_owned();
    gravar_squad(
        base,
        escopo,
        &SquadTexto {
            manifesto: novo,
            briefs: s.briefs.clone(),
        },
        Some(s.manifesto.revisao),
    )
}

/// Assinatura do conteúdo (FNV-1a de 64 bits do manifesto sem a linha `revisao` e dos briefs), estável entre
/// versões do Argos; quem chama guarda a última vista.
pub fn assinatura(s: &Squad) -> String {
    let texto = std::fs::read_to_string(s.pasta.join("squad.toml")).unwrap_or_default();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mistura = |b: &[u8]| {
        for x in b {
            h ^= u64::from(*x);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for l in texto
        .lines()
        .filter(|l| !l.trim_start().starts_with("revisao"))
    {
        mistura(l.as_bytes());
        mistura(b"\n");
    }
    for (k, v) in &s.briefs {
        mistura(k.as_bytes());
        mistura(b"\0");
        mistura(v.as_bytes());
    }
    format!("{h:016x}")
}

/// Releitura depois de edição à mão: se o conteúdo mudou desde `vista` (revisão e assinatura lidas da última vez)
/// e a revisão não subiu, sobe a revisão. Devolve o squad e a assinatura atual.
pub fn conferir_edicao(
    pasta: &Path,
    escopo: Escopo,
    vista: Option<(u64, &str)>,
) -> Result<(Squad, String), ErroSquad> {
    let s = carregar_squad(pasta, escopo)?;
    let a = assinatura(&s);
    match vista {
        Some((rev, ass)) if rev == s.manifesto.revisao && ass != a => {
            let base = pasta
                .parent()
                .ok_or_else(|| ErroSquad::novo(tr("folder without a parent", "pasta sem pai")))?;
            let texto = std::fs::read_to_string(pasta.join("squad.toml")).map_err(io)?;
            let novo = gravar_squad(
                base,
                escopo,
                &SquadTexto {
                    manifesto: texto,
                    briefs: s.briefs.clone(),
                },
                Some(rev),
            )?;
            let a = assinatura(&novo);
            Ok((novo, a))
        }
        _ => Ok((s, a)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::squad::EstadoSquad;
    use crate::squad::tests::{MANIFESTO, briefs};

    fn texto() -> SquadTexto {
        SquadTexto {
            manifesto: MANIFESTO.to_owned(),
            briefs: briefs(),
        }
    }

    #[test]
    fn grava_novo_e_edicao_sobe_revisao() {
        let d = tempfile::tempdir().unwrap();
        let s = gravar_squad(d.path(), Escopo::Global, &texto(), None).unwrap();
        assert_eq!(s.manifesto.revisao, 1);
        assert!(gravar_squad(d.path(), Escopo::Global, &texto(), None).is_err());
        let mut t = texto();
        t.manifesto = t.manifesto.replace("orcamento = 5.0", "orcamento = 7.0");
        let s2 = gravar_squad(d.path(), Escopo::Global, &t, Some(1)).unwrap();
        assert_eq!(s2.manifesto.revisao, 2);
        assert_eq!(s2.manifesto.orcamento, Some(7.0));
        let e = gravar_squad(d.path(), Escopo::Global, &t, Some(1)).unwrap_err();
        assert!(e.mensagem.contains("mudou no disco"), "{e}");
        let restos: Vec<_> = std::fs::read_dir(d.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".novo-"))
            .collect();
        assert!(restos.is_empty());
    }

    #[test]
    fn invalido_nao_grava_nada() {
        let d = tempfile::tempdir().unwrap();
        let mut t = texto();
        t.briefs.insert("autor".into(), "sem seções".into());
        assert!(gravar_squad(d.path(), Escopo::Global, &t, None).is_err());
        assert!(!d.path().join("conc").exists());
    }

    #[test]
    fn aposentar_mantem_arquivos() {
        let d = tempfile::tempdir().unwrap();
        let s = gravar_squad(d.path(), Escopo::Projeto, &texto(), None).unwrap();
        let a = aposentar(&s.pasta, Escopo::Projeto).unwrap();
        assert_eq!(a.manifesto.estado, EstadoSquad::Aposentado);
        assert_eq!(a.manifesto.revisao, 2);
        assert!(a.pasta.join("membros/autor.md").exists());
    }

    #[test]
    fn edicao_a_mao_sobe_revisao() {
        let d = tempfile::tempdir().unwrap();
        let s = gravar_squad(d.path(), Escopo::Global, &texto(), None).unwrap();
        let ass = assinatura(&s);
        let (s, a2) = conferir_edicao(&s.pasta, Escopo::Global, Some((1, &ass))).unwrap();
        assert_eq!((s.manifesto.revisao, a2.as_str()), (1, ass.as_str()));
        let b = s.pasta.join("membros/autor.md");
        let t = std::fs::read_to_string(&b)
            .unwrap()
            .replace("Teste passa", "Teste e lint passam");
        std::fs::write(&b, t).unwrap();
        let (s, a3) = conferir_edicao(&s.pasta, Escopo::Global, Some((1, &ass))).unwrap();
        assert_eq!(s.manifesto.revisao, 2);
        assert_ne!(a3, ass);
    }
}
