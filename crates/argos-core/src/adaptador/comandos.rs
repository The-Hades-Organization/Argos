//! Comandos (slash commands): os nativos do adaptador, os do projeto e o completar do prompt.

use crate::lang::tr;
use crate::trf;
use std::path::{Path, PathBuf};

use super::contrato::{Comandos, ComandosProjeto, FormatoComando, NomeComando};

/// Um comando de projeto válido.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComandoProjeto {
    pub nome: String,
    pub descricao: Option<String>,
    /// Dica do argumento (`argument-hint`).
    pub argumento: Option<String>,
    pub arquivo: PathBuf,
}

/// Arquivo de comando que ficou fora da lista, com o motivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComandoInvalido {
    pub arquivo: PathBuf,
    pub motivo: String,
}

/// Comandos do projeto: válidos e os que ficaram de fora.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListaComandosProjeto {
    pub validos: Vec<ComandoProjeto>,
    pub invalidos: Vec<ComandoInvalido>,
}

fn arquivos(
    base: &Path,
    rel: &Path,
    separador: Option<&str>,
    ext: &str,
    out: &mut Vec<(String, PathBuf)>,
) {
    let Ok(rd) = std::fs::read_dir(base.join(rel)) else {
        return;
    };
    let mut ents: Vec<_> = rd.flatten().collect();
    ents.sort_by_key(|e| e.file_name());
    for e in ents {
        let p = e.path();
        let nome = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if separador.is_some() {
                arquivos(base, &rel.join(&nome), separador, ext, out);
            }
            continue;
        }
        let Some(raiz) = nome.strip_suffix(&format!(".{ext}")) else {
            continue;
        };
        let mut partes: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        partes.push(raiz.to_owned());
        out.push((partes.join(separador.unwrap_or("")), p));
    }
}

/// Descrição e dica de argumento lidas do arquivo.
type Campos = (Option<String>, Option<String>);
/// Campos do frontmatter e o corpo.
type Frontmatter<'a> = (Vec<(String, String)>, &'a str);

fn frontmatter(texto: &str) -> Result<Frontmatter<'_>, String> {
    let Some(resto) = texto
        .strip_prefix("---\n")
        .or_else(|| texto.strip_prefix("---\r\n"))
    else {
        return Ok((Vec::new(), texto));
    };
    let fim = resto.find("\n---").ok_or(tr(
        "frontmatter opened with `---` and without the closing `---`",
        "frontmatter aberto com `---` e sem o `---` que fecha",
    ))?;
    let campos = resto[..fim]
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            let v = v.trim().trim_matches('"').trim_matches('\'');
            Some((k.trim().to_owned(), v.to_owned()))
        })
        .collect();
    let corpo = resto[fim + 4..].trim_start_matches(['-', '\r', '\n']);
    Ok((campos, corpo))
}

fn ler_markdown(texto: &str) -> Result<Campos, String> {
    let (campos, corpo) = frontmatter(texto)?;
    if corpo.trim().is_empty() {
        return Err(tr(
            "file without the text of the command",
            "arquivo sem o texto do comando",
        )
        .into());
    }
    let campo = |k: &str| {
        campos
            .iter()
            .find(|(c, _)| c == k)
            .map(|(_, v)| v.clone())
            .filter(|v| !v.is_empty())
    };
    Ok((campo("description"), campo("argument-hint")))
}

fn ler_toml(texto: &str) -> Result<Campos, String> {
    let t: toml::Table = toml::from_str(texto).map_err(|e| {
        let (l, _) = e
            .span()
            .map(|s| super::carga::linha_coluna(texto, s.start))
            .unwrap_or((0, 0));
        trf!(
            "invalid TOML at line {l}: {}",
            "TOML inválido na linha {l}: {}",
            e.message()
        )
    })?;
    match t.get("prompt") {
        Some(toml::Value::String(s)) if !s.trim().is_empty() => {}
        Some(_) => return Err(tr("`prompt` has to be text", "`prompt` precisa ser texto").into()),
        None => return Err(tr("the field `prompt` is missing", "falta o campo `prompt`").into()),
    }
    let desc = match t.get("description") {
        None => None,
        Some(toml::Value::String(s)) => Some(s.clone()),
        Some(_) => {
            return Err(tr(
                "`description` has to be text",
                "`description` precisa ser texto",
            )
            .into());
        }
    };
    Ok((desc, None))
}

/// Lê os comandos do projeto em `dir` (o diretório do agente). Arquivo inválido fica fora com o motivo; a lista
/// segue com os outros.
pub fn comandos_do_projeto(c: &ComandosProjeto, dir: &Path) -> ListaComandosProjeto {
    let base = dir.join(&c.pasta);
    let ext = match c.formato {
        FormatoComando::Markdown => "md",
        FormatoComando::Toml => "toml",
    };
    let mut achados = Vec::new();
    arquivos(
        &base,
        Path::new(""),
        c.separador.as_deref(),
        ext,
        &mut achados,
    );
    let mut lista = ListaComandosProjeto::default();
    for (nome, arquivo) in achados {
        let r = NomeComando::validar(&nome)
            .and_then(|_| {
                std::fs::read_to_string(&arquivo)
                    .map_err(|e| trf!("could not read it: {e}", "não deu para ler: {e}"))
            })
            .and_then(|texto| match c.formato {
                FormatoComando::Markdown => ler_markdown(&texto),
                FormatoComando::Toml => ler_toml(&texto),
            });
        match r {
            Ok((descricao, argumento)) => lista.validos.push(ComandoProjeto {
                nome,
                descricao,
                argumento,
                arquivo,
            }),
            Err(motivo) => lista.invalidos.push(ComandoInvalido { arquivo, motivo }),
        }
    }
    lista
}

/// Grupo de uma sugestão.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrupoComando {
    Nativo,
    Projeto,
}

/// Uma linha da lista de comandos do prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sugestao {
    /// O que entra no campo ao completar (`/model ` ou `/model opus`).
    pub completar: String,
    pub nome: String,
    pub descricao: String,
    /// Assinatura do argumento (`[instruções]`, `<modelo>`).
    pub assinatura: Option<String>,
    pub grupo: GrupoComando,
    /// Sugestão de valor fixo de argumento (não de comando).
    pub valor: bool,
}

/// Lista o que completar para o texto do prompt, que começa com `/`. Filtra só pelo nome (prefixo primeiro, depois
/// o que contém). Depois do nome e de um espaço, lista os valores fixos do argumento.
pub fn completar(
    comandos: Option<&Comandos>,
    projeto: &[ComandoProjeto],
    texto: &str,
) -> Vec<Sugestao> {
    let Some(resto) = texto.strip_prefix('/') else {
        return Vec::new();
    };
    let nativos = comandos.map(|c| c.nativos.as_slice()).unwrap_or(&[]);
    if let Some((nome, arg)) = resto.split_once(' ') {
        let Some(c) = nativos.iter().find(|c| c.nome.0 == nome) else {
            return Vec::new();
        };
        let Some(a) = &c.argumento else {
            return Vec::new();
        };
        return a
            .valores
            .iter()
            .filter(|v| v.starts_with(arg.trim()))
            .map(|v| Sugestao {
                completar: format!("/{nome} {v}"),
                nome: v.clone(),
                descricao: String::new(),
                assinatura: None,
                grupo: GrupoComando::Nativo,
                valor: true,
            })
            .collect();
    }
    let filtro = resto.to_lowercase();
    let mut out: Vec<(u8, Sugestao)> = Vec::new();
    let ordem = |nome: &str| -> Option<u8> {
        let n = nome.to_lowercase();
        if n.starts_with(&filtro) {
            Some(0)
        } else if n.contains(&filtro) {
            Some(1)
        } else {
            None
        }
    };
    for c in nativos {
        if let Some(o) = ordem(&c.nome.0) {
            let assinatura = c.argumento.as_ref().map(|a| {
                if a.obrigatorio {
                    format!("<{}>", a.nome)
                } else {
                    format!("[{}]", a.nome)
                }
            });
            out.push((
                o,
                Sugestao {
                    completar: format!(
                        "/{}{}",
                        c.nome.0,
                        if c.argumento.is_some() { " " } else { "" }
                    ),
                    nome: c.nome.0.clone(),
                    descricao: c.descricao.clone(),
                    assinatura,
                    grupo: GrupoComando::Nativo,
                    valor: false,
                },
            ));
        }
    }
    for c in projeto {
        if let Some(o) = ordem(&c.nome) {
            out.push((
                o,
                Sugestao {
                    completar: format!("/{} ", c.nome),
                    nome: c.nome.clone(),
                    descricao: c.descricao.clone().unwrap_or_default(),
                    assinatura: c.argumento.clone(),
                    grupo: GrupoComando::Projeto,
                    valor: false,
                },
            ));
        }
    }
    out.sort_by_key(|(o, s)| (s.grupo == GrupoComando::Projeto, *o));
    out.into_iter().map(|(_, s)| s).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptador::contrato::{ArgumentoComando, Comando};

    fn proj(formato: FormatoComando, pasta: &str, sep: Option<&str>) -> ComandosProjeto {
        ComandosProjeto {
            pasta: pasta.into(),
            formato,
            separador: sep.map(str::to_owned),
        }
    }

    #[test]
    fn markdown_com_e_sem_frontmatter_e_invalidos() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(".claude/commands");
        std::fs::create_dir_all(p.join("sub")).unwrap();
        std::fs::write(
            p.join("ok.md"),
            "---\ndescription: Faz algo\nargument-hint: [arq]\n---\nFaça $ARGUMENTS\n",
        )
        .unwrap();
        std::fs::write(p.join("simples.md"), "Só texto\n").unwrap();
        std::fs::write(p.join("aberto.md"), "---\ndescription: x\nCorpo\n").unwrap();
        std::fs::write(p.join("vazio.md"), "---\ndescription: x\n---\n\n").unwrap();
        std::fs::write(p.join("com espaco.md"), "x").unwrap();
        std::fs::write(p.join("sub/fora.md"), "x").unwrap();
        let l = comandos_do_projeto(
            &proj(FormatoComando::Markdown, ".claude/commands", None),
            dir.path(),
        );
        let nomes: Vec<_> = l.validos.iter().map(|c| c.nome.as_str()).collect();
        assert_eq!(nomes, ["ok", "simples"]);
        assert_eq!(l.validos[0].descricao.as_deref(), Some("Faz algo"));
        assert_eq!(l.validos[0].argumento.as_deref(), Some("[arq]"));
        assert_eq!(l.invalidos.len(), 3);
        assert!(l.invalidos.iter().any(|i| i.motivo.contains("frontmatter")));
        assert!(l.invalidos.iter().any(|i| i.motivo.contains("sem o texto")));
        assert!(l.invalidos.iter().any(|i| i.motivo.contains("inválido")));
    }

    #[test]
    fn toml_com_subpasta_e_separador() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(".gemini/commands");
        std::fs::create_dir_all(p.join("git")).unwrap();
        std::fs::write(
            p.join("git/commit.toml"),
            "description = \"Commita\"\nprompt = \"faça {{args}}\"\n",
        )
        .unwrap();
        std::fs::write(p.join("ruim.toml"), "description = \"x\"\n").unwrap();
        std::fs::write(p.join("quebrado.toml"), "prompt = \n").unwrap();
        let l = comandos_do_projeto(
            &proj(FormatoComando::Toml, ".gemini/commands", Some(":")),
            dir.path(),
        );
        assert_eq!(l.validos.len(), 1);
        assert_eq!(l.validos[0].nome, "git:commit");
        assert_eq!(l.invalidos.len(), 2);
        assert!(
            l.invalidos
                .iter()
                .any(|i| i.motivo == "falta o campo `prompt`")
        );
        assert!(l.invalidos.iter().any(|i| i.motivo.contains("linha 1")));
    }

    #[test]
    fn pasta_ausente_e_lista_vazia() {
        let dir = tempfile::tempdir().unwrap();
        let l = comandos_do_projeto(&proj(FormatoComando::Markdown, "nada", None), dir.path());
        assert_eq!(l, ListaComandosProjeto::default());
    }

    fn nativos() -> Comandos {
        Comandos {
            nativos: vec![
                Comando {
                    nome: NomeComando("model".into()),
                    descricao: "Troca o modelo".into(),
                    argumento: Some(ArgumentoComando {
                        nome: "modelo".into(),
                        obrigatorio: false,
                        valores: vec!["opus".into(), "sonnet".into()],
                    }),
                },
                Comando {
                    nome: NomeComando("clear".into()),
                    descricao: "Limpa".into(),
                    argumento: None,
                },
                Comando {
                    nome: NomeComando("compact".into()),
                    descricao: "Compacta".into(),
                    argumento: Some(ArgumentoComando {
                        nome: "instruções".into(),
                        obrigatorio: false,
                        valores: vec![],
                    }),
                },
            ],
            projeto: None,
        }
    }

    #[test]
    fn completar_por_nome_e_valores() {
        let c = nativos();
        let projeto = vec![ComandoProjeto {
            nome: "deploy-c".into(),
            descricao: None,
            argumento: None,
            arquivo: PathBuf::new(),
        }];
        let s = completar(Some(&c), &projeto, "/c");
        let nomes: Vec<_> = s.iter().map(|s| s.nome.as_str()).collect();
        assert_eq!(nomes, ["clear", "compact", "deploy-c"]);
        assert_eq!(s[1].assinatura.as_deref(), Some("[instruções]"));
        assert_eq!(s[1].completar, "/compact ");
        assert_eq!(s[0].completar, "/clear");
        let v = completar(Some(&c), &[], "/model s");
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].completar, "/model sonnet");
        assert!(completar(Some(&c), &[], "sem barra").is_empty());
    }
}
