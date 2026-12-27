//! Registro de adaptadores: os de fábrica, embutidos no binário, e os do dono em `<config>/adapters/<id>.toml`, que
//! vencem os de fábrica de mesmo id. Recarga por arquivo, com a diferença entre versões, e disponibilidade (programa
//! no PATH).

use crate::trf;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::carga::{ErroCarga, carregar, carregar_arquivo};
use super::contrato::{Adaptador, Parte};

/// Os adaptadores de fábrica: id e texto TOML.
pub const FABRICA: &[(&str, &str)] = &[
    ("claude-code", include_str!("fabrica/claude-code.toml")),
    ("codex", include_str!("fabrica/codex.toml")),
    ("gemini", include_str!("fabrica/gemini.toml")),
    ("opencode", include_str!("fabrica/opencode.toml")),
    ("agy", include_str!("fabrica/agy.toml")),
    ("shell", include_str!("fabrica/shell.toml")),
];

/// De onde veio a versão em uso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origem {
    Fabrica,
    /// Arquivo do dono.
    Usuario(PathBuf),
}

/// Um tipo de agente no registro.
#[derive(Clone, Debug)]
pub struct EntradaRegistro {
    pub id: String,
    pub origem: Origem,
    /// Última versão válida (a que os vivos e os próximos recrutas usam). `None`: nunca carregou.
    pub adaptador: Option<Arc<Adaptador>>,
    /// Erro da última carga, à vista na tela Adaptadores.
    pub erro: Option<ErroCarga>,
    /// Há um de fábrica com este id (o do dono vale no lugar dele).
    pub tem_fabrica: bool,
}

/// Diferença entre duas versões de um adaptador.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diferenca {
    /// Partes que mudaram, na ordem do contrato.
    pub partes: Vec<Parte>,
}

impl Diferenca {
    /// Partes que valem na hora para os agentes vivos.
    pub fn na_hora(&self) -> Vec<Parte> {
        self.partes
            .iter()
            .copied()
            .filter(|p| p.vale_na_hora())
            .collect()
    }

    /// Partes que só valem para os próximos recrutas.
    pub fn para_proximos(&self) -> Vec<Parte> {
        self.partes
            .iter()
            .copied()
            .filter(|p| !p.vale_na_hora())
            .collect()
    }

    pub fn vazia(&self) -> bool {
        self.partes.is_empty()
    }
}

/// Partes que mudaram de `antigo` para `novo`.
pub fn diferenca(antigo: &Adaptador, novo: &Adaptador) -> Diferenca {
    let mut partes = Vec::new();
    let mut se = |p: Parte, mudou: bool| {
        if mudou {
            partes.push(p);
        }
    };
    se(
        Parte::Identidade,
        antigo.identidade != novo.identidade || antigo.contrato != novo.contrato,
    );
    se(Parte::Iniciar, antigo.iniciar != novo.iniciar);
    se(
        Parte::MandarPrompt,
        antigo.mandar_prompt != novo.mandar_prompt,
    );
    se(Parte::Comandos, antigo.comandos != novo.comandos);
    se(Parte::LerEstado, antigo.ler_estado != novo.ler_estado);
    se(Parte::Responder, antigo.responder != novo.responder);
    se(
        Parte::CustoContexto,
        antigo.custo_contexto != novo.custo_contexto,
    );
    se(
        Parte::TrocarModelo,
        antigo.trocar_modelo != novo.trocar_modelo,
    );
    Diferenca { partes }
}

/// Resultado de recarregar um arquivo.
#[derive(Clone, Debug, PartialEq)]
pub enum Recarga {
    /// Tipo novo, carregado.
    Novo { id: String },
    /// Versão nova aplicada; a diferença diz o que vale na hora e o que vale para os próximos.
    Aplicada { id: String, diferenca: Diferenca },
    /// Arquivo salvo sem mudança no contrato.
    SemMudanca { id: String },
    /// Versão nova não carrega: os vivos seguem com a última válida (se `mantida`), e o erro fica à vista.
    Invalida {
        id: String,
        erro: ErroCarga,
        mantida: bool,
    },
    /// Arquivo apagado: some o tipo do dono; o de fábrica, se houver, volta.
    Removido { id: String, volta_fabrica: bool },
    /// Arquivo que não é `<id>.toml`.
    Ignorado,
}

/// O registro inteiro.
#[derive(Clone, Debug, Default)]
pub struct Registro {
    entradas: BTreeMap<String, EntradaRegistro>,
}

fn fabrica(id: &str) -> Option<Arc<Adaptador>> {
    FABRICA
        .iter()
        .find(|(i, _)| *i == id)
        .map(|(_, t)| Arc::new(carregar(t).expect("valid built-in adapter")))
}

fn id_do_arquivo(caminho: &Path) -> Option<String> {
    if caminho.extension()?.to_str()? != "toml" {
        return None;
    }
    Some(caminho.file_stem()?.to_str()?.to_owned())
}

fn carregar_do_dono(caminho: &Path, id: &str) -> Result<Adaptador, ErroCarga> {
    let a = carregar_arquivo(caminho)?;
    if a.id() != id {
        let texto = std::fs::read_to_string(caminho).unwrap_or_default();
        let pos = super::carga::posicao(
            &texto,
            &[
                super::carga::Trecho::Chave("identidade".into()),
                super::carga::Trecho::Chave("id".into()),
            ],
        )
        .map(|r| super::carga::linha_coluna(&texto, r.start));
        return Err(ErroCarga {
            arquivo: Some(caminho.to_path_buf()),
            linha: pos.map(|p| p.0),
            coluna: pos.map(|p| p.1),
            mensagem: trf!(
                "`identidade.id` is `{}`, but the file is called `{id}.toml`",
                "`identidade.id` é `{}`, mas o arquivo se chama `{id}.toml`",
                a.id()
            ),
        });
    }
    Ok(a)
}

impl Registro {
    /// Só os de fábrica.
    pub fn de_fabrica() -> Registro {
        let mut r = Registro::default();
        for (id, _) in FABRICA {
            r.entradas.insert(
                (*id).to_owned(),
                EntradaRegistro {
                    id: (*id).to_owned(),
                    origem: Origem::Fabrica,
                    adaptador: fabrica(id),
                    erro: None,
                    tem_fabrica: true,
                },
            );
        }
        r
    }

    /// Fábrica mais a pasta do dono (`<config>/adapters`). Arquivo do dono inválido aparece com erro e sem versão
    /// válida: não cai no de fábrica em silêncio.
    pub fn carregar(pasta: &Path) -> Registro {
        let mut r = Registro::de_fabrica();
        let mut arquivos: Vec<PathBuf> = std::fs::read_dir(pasta)
            .map(|rd| rd.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        arquivos.sort();
        for a in arquivos {
            let Some(id) = id_do_arquivo(&a) else {
                continue;
            };
            let (adaptador, erro) = match carregar_do_dono(&a, &id) {
                Ok(x) => (Some(Arc::new(x)), None),
                Err(e) => (None, Some(e)),
            };
            let tem_fabrica = r.entradas.contains_key(&id);
            r.entradas.insert(
                id.clone(),
                EntradaRegistro {
                    id,
                    origem: Origem::Usuario(a),
                    adaptador,
                    erro,
                    tem_fabrica,
                },
            );
        }
        r
    }

    /// Relê um arquivo da pasta do dono (salvo, criado ou apagado).
    pub fn recarregar(&mut self, caminho: &Path) -> Recarga {
        let Some(id) = id_do_arquivo(caminho) else {
            return Recarga::Ignorado;
        };
        if !caminho.exists() {
            let volta = fabrica(&id);
            let volta_fabrica = volta.is_some();
            match volta {
                Some(a) => {
                    self.entradas.insert(
                        id.clone(),
                        EntradaRegistro {
                            id: id.clone(),
                            origem: Origem::Fabrica,
                            adaptador: Some(a),
                            erro: None,
                            tem_fabrica: true,
                        },
                    );
                }
                None => {
                    self.entradas.remove(&id);
                }
            }
            return Recarga::Removido { id, volta_fabrica };
        }
        let tem_fabrica = FABRICA.iter().any(|(i, _)| *i == id);
        let anterior = self.entradas.get(&id).cloned();
        let era_do_dono = matches!(
            anterior.as_ref().map(|e| &e.origem),
            Some(Origem::Usuario(_))
        );
        match carregar_do_dono(caminho, &id) {
            Ok(novo) => {
                let antigo = anterior.as_ref().and_then(|e| e.adaptador.clone());
                self.entradas.insert(
                    id.clone(),
                    EntradaRegistro {
                        id: id.clone(),
                        origem: Origem::Usuario(caminho.to_path_buf()),
                        adaptador: Some(Arc::new(novo.clone())),
                        erro: None,
                        tem_fabrica,
                    },
                );
                match antigo {
                    None => Recarga::Novo { id },
                    Some(a) => {
                        let d = diferenca(&a, &novo);
                        if d.vazia() {
                            Recarga::SemMudanca { id }
                        } else {
                            Recarga::Aplicada { id, diferenca: d }
                        }
                    }
                }
            }
            Err(erro) => {
                // A versão em uso só continua se já era do dono; um de fábrica não serve de reserva para o do dono.
                let mantida_adaptador = if era_do_dono {
                    anterior.and_then(|e| e.adaptador)
                } else {
                    None
                };
                let mantida = mantida_adaptador.is_some();
                self.entradas.insert(
                    id.clone(),
                    EntradaRegistro {
                        id: id.clone(),
                        origem: Origem::Usuario(caminho.to_path_buf()),
                        adaptador: mantida_adaptador,
                        erro: Some(erro.clone()),
                        tem_fabrica,
                    },
                );
                Recarga::Invalida { id, erro, mantida }
            }
        }
    }

    /// Entrada de um tipo.
    pub fn entrada(&self, id: &str) -> Option<&EntradaRegistro> {
        self.entradas.get(id)
    }

    /// Versão válida em uso de um tipo.
    pub fn adaptador(&self, id: &str) -> Option<Arc<Adaptador>> {
        self.entradas.get(id).and_then(|e| e.adaptador.clone())
    }

    /// Todas as entradas, por id.
    pub fn entradas(&self) -> impl Iterator<Item = &EntradaRegistro> {
        self.entradas.values()
    }
}

/// Se o tipo pode ser recrutado nesta máquina.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Disponibilidade {
    Pronto { programa: PathBuf },
    Indisponivel { motivo: String },
}

/// Procura o programa do adaptador no `path` (o valor de `PATH`).
pub fn disponibilidade(a: &Adaptador, path: Option<&str>) -> Disponibilidade {
    let prog = &a.iniciar.programa;
    let executavel = |p: &Path| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p)
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    };
    if prog.contains('/') {
        let p = PathBuf::from(prog);
        return if executavel(&p) {
            Disponibilidade::Pronto { programa: p }
        } else {
            Disponibilidade::Indisponivel {
                motivo: trf!(
                    "`{prog}` does not exist or is not executable",
                    "`{prog}` não existe ou não é executável"
                ),
            }
        };
    }
    for dir in path.unwrap_or("").split(':').filter(|d| !d.is_empty()) {
        let p = Path::new(dir).join(prog);
        if executavel(&p) {
            return Disponibilidade::Pronto { programa: p };
        }
    }
    Disponibilidade::Indisponivel {
        motivo: trf!("`{prog}` is not on the PATH", "`{prog}` não está no PATH"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todos_os_de_fabrica_carregam_e_o_id_bate() {
        for (id, texto) in FABRICA {
            let a = carregar(texto).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert_eq!(a.id(), *id);
        }
        let r = Registro::de_fabrica();
        assert_eq!(r.entradas().count(), 6);
        assert!(r.adaptador("shell").is_some());
    }

    #[test]
    fn do_dono_vence_fabrica_e_invalido_nao_cai_na_fabrica() {
        let dir = tempfile::tempdir().unwrap();
        let mut texto = FABRICA[0]
            .1
            .replace("nome = \"Claude Code\"", "nome = \"Meu Claude\"");
        std::fs::write(dir.path().join("claude-code.toml"), &texto).unwrap();
        std::fs::write(
            dir.path().join("novo.toml"),
            "contrato = 1\n[identidade]\nid = \"novo\"\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("leia.md"), "x").unwrap();
        let r = Registro::carregar(dir.path());
        let e = r.entrada("claude-code").unwrap();
        assert_eq!(e.adaptador.as_ref().unwrap().identidade.nome, "Meu Claude");
        assert!(e.tem_fabrica);
        let n = r.entrada("novo").unwrap();
        assert!(n.adaptador.is_none());
        assert!(n.erro.is_some());
        assert_eq!(r.entradas().count(), 7);

        // versão nova inválida mantém a última válida
        texto.push_str("\ncampo_que_nao_existe = 1\n");
        let arq = dir.path().join("claude-code.toml");
        std::fs::write(&arq, &texto).unwrap();
        let mut r = r;
        let rec = r.recarregar(&arq);
        let Recarga::Invalida { mantida, erro, .. } = rec else {
            panic!("{rec:?}")
        };
        assert!(mantida);
        assert!(erro.linha.is_some());
        assert_eq!(
            r.adaptador("claude-code").unwrap().identidade.nome,
            "Meu Claude"
        );
    }

    #[test]
    fn recarga_diz_o_que_vale_na_hora() {
        let dir = tempfile::tempdir().unwrap();
        let arq = dir.path().join("shell.toml");
        let base = FABRICA.iter().find(|(i, _)| *i == "shell").unwrap().1;
        std::fs::write(&arq, base).unwrap();
        let mut r = Registro::carregar(dir.path());
        assert_eq!(
            r.recarregar(&arq),
            Recarga::SemMudanca { id: "shell".into() }
        );
        let mudado = base
            .replace("saida_trabalhando_s = 3", "saida_trabalhando_s = 5")
            .replace("prazo_pronto_s = 30", "prazo_pronto_s = 31");
        assert_ne!(mudado, base);
        std::fs::write(&arq, mudado).unwrap();
        let Recarga::Aplicada { diferenca, .. } = r.recarregar(&arq) else {
            panic!()
        };
        assert_eq!(diferenca.na_hora(), vec![Parte::LerEstado]);
        assert_eq!(diferenca.para_proximos(), vec![Parte::Iniciar]);
        std::fs::remove_file(&arq).unwrap();
        assert_eq!(
            r.recarregar(&arq),
            Recarga::Removido {
                id: "shell".into(),
                volta_fabrica: true
            }
        );
        assert_eq!(r.entrada("shell").unwrap().origem, Origem::Fabrica);
    }

    #[test]
    fn id_diferente_do_nome_do_arquivo() {
        let dir = tempfile::tempdir().unwrap();
        let arq = dir.path().join("outro.toml");
        std::fs::write(&arq, FABRICA[5].1).unwrap();
        let mut r = Registro::default();
        let Recarga::Invalida { erro, mantida, .. } = r.recarregar(&arq) else {
            panic!()
        };
        assert!(!mantida);
        assert!(erro.mensagem.contains("outro.toml"));
        assert!(erro.linha.is_some());
    }

    #[test]
    fn disponibilidade_pelo_path() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("sh");
        std::fs::write(&bin, "").unwrap();
        let a = carregar(FABRICA[5].1).unwrap();
        assert!(matches!(
            disponibilidade(&a, Some("/nao/existe")),
            Disponibilidade::Indisponivel { .. }
        ));
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let p = format!("/nao/existe:{}", dir.path().display());
        assert_eq!(
            disponibilidade(&a, Some(&p)),
            Disponibilidade::Pronto { programa: bin }
        );
        let c = carregar(FABRICA[1].1).unwrap();
        assert_eq!(
            disponibilidade(&c, Some("")),
            Disponibilidade::Indisponivel {
                motivo: "`codex` não está no PATH".into()
            }
        );
    }
}
