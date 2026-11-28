//! Registro de adaptadores: os de fábrica, os da pasta do dono (que vencem os de mesmo id), o estado de cada tipo e a
//! recarga ao salvar um arquivo.
//!
//! O que lê disco ou o PATH entra por parâmetro (`ProgramaNoPath`), então tudo aqui se testa sem tocar na máquina.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::contrato::{Adaptador, TAMANHO_MAXIMO_DO_ARQUIVO};
use super::erro::{CodigoDeCarga, ErroDeCarga};
use super::fabrica::{ADAPTADORES_DE_FABRICA, rotulo_da_fabrica};
use super::recarga::{PartesMudadas, Recarga};

/// Responde se um programa existe. Injetado para o registro não depender do PATH da máquina de quem testa.
pub trait ProgramaNoPath {
    fn existe(&self, comando: &str) -> bool;
}

/// O PATH de verdade, lido de um valor recebido (`std::env::var_os("PATH")`).
pub struct PathDoSistema<'a>(pub &'a OsStr);

impl ProgramaNoPath for PathDoSistema<'_> {
    fn existe(&self, comando: &str) -> bool {
        let candidato = Path::new(comando);
        if candidato.components().count() > 1 {
            return e_executavel(candidato);
        }
        std::env::split_paths(self.0).any(|pasta| e_executavel(&pasta.join(comando)))
    }
}

fn e_executavel(caminho: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(caminho).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrigemDoTipo {
    Fabrica,
    Usuario,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SituacaoDoTipo {
    Pronto,
    /// O adaptador carregou, mas o programa não está no PATH; o motivo é o que a tela mostra na linha.
    ProgramaForaDoPath { programa: String },
    /// Nenhuma versão válida do arquivo.
    ErroDeCarga(ErroDeCarga),
}

#[derive(Clone, Debug)]
pub struct TipoDeAgente {
    pub id: String,
    pub origem: OrigemDoTipo,
    /// A última versão válida; os recrutas novos nascem dela e os vivos recebem as partes vivas dela.
    pub adaptador: Option<Arc<Adaptador>>,
    pub situacao: SituacaoDoTipo,
    /// O erro da versão salva mais recente, quando ela não carrega e `adaptador` ainda é a versão anterior.
    pub erro_da_versao_nova: Option<ErroDeCarga>,
    pub arquivo: Option<PathBuf>,
}

impl TipoDeAgente {
    pub fn recrutavel(&self) -> bool {
        self.adaptador.is_some() && self.situacao == SituacaoDoTipo::Pronto
    }

    /// O erro que a tela de adaptadores mostra: o da versão nova, ou o de um arquivo que nunca carregou.
    pub fn erro(&self) -> Option<&ErroDeCarga> {
        match (&self.erro_da_versao_nova, &self.situacao) {
            (Some(e), _) => Some(e),
            (None, SituacaoDoTipo::ErroDeCarga(e)) => Some(e),
            _ => None,
        }
    }
}

pub struct Registro {
    pasta_do_usuario: PathBuf,
    tipos: BTreeMap<String, TipoDeAgente>,
    fabrica: BTreeMap<String, Result<Arc<Adaptador>, ErroDeCarga>>,
}

fn situacao_do(adaptador: &Adaptador, path: &dyn ProgramaNoPath) -> SituacaoDoTipo {
    let programa = &adaptador.iniciar.comando;
    // O shell de fábrica sempre funciona: `/bin/sh` é do sistema, não depende do PATH de quem abriu o Argos.
    let shell_de_fabrica = adaptador.identidade.id == "shell" && programa == "/bin/sh";
    if shell_de_fabrica || path.existe(programa) {
        SituacaoDoTipo::Pronto
    } else {
        SituacaoDoTipo::ProgramaForaDoPath {
            programa: programa.clone(),
        }
    }
}

fn id_do_arquivo(caminho: &Path) -> Option<String> {
    if caminho.extension()? != "toml" {
        return None;
    }
    Some(caminho.file_stem()?.to_str()?.to_owned())
}

fn ler_do_disco(caminho: &Path) -> Result<Adaptador, ErroDeCarga> {
    let nome = caminho
        .file_name()
        .map_or_else(|| caminho.display().to_string(), |n| n.to_string_lossy().into_owned());
    let erro_de_leitura = |motivo: String| ErroDeCarga {
        arquivo: nome.clone(),
        linha: None,
        codigo: CodigoDeCarga::Leitura,
        detalhe: motivo,
    };
    let metadados = fs::metadata(caminho).map_err(|e| erro_de_leitura(format!("não foi possível ler: {e}")))?;
    if !metadados.is_file() {
        return Err(erro_de_leitura("não é um arquivo".to_owned()));
    }
    if metadados.len() > TAMANHO_MAXIMO_DO_ARQUIVO as u64 {
        return Err(erro_de_leitura(format!(
            "arquivo maior que {TAMANHO_MAXIMO_DO_ARQUIVO} bytes"
        )));
    }
    let texto = fs::read_to_string(caminho)
        .map_err(|e| erro_de_leitura(format!("não foi possível ler como texto UTF-8: {e}")))?;
    Adaptador::carregar(&nome, &texto)
}

impl Registro {
    /// Carrega os de fábrica e todos os `*.toml` da pasta do dono.
    pub fn carregar(pasta_do_usuario: &Path, path: &dyn ProgramaNoPath) -> Self {
        let mut fabrica = BTreeMap::new();
        for (arquivo, texto) in ADAPTADORES_DE_FABRICA {
            let id = arquivo.trim_end_matches(".toml").to_owned();
            let carregado = Adaptador::carregar(&rotulo_da_fabrica(arquivo), texto).map(Arc::new);
            fabrica.insert(id, carregado);
        }
        let mut registro = Registro {
            pasta_do_usuario: pasta_do_usuario.to_path_buf(),
            tipos: BTreeMap::new(),
            fabrica,
        };
        registro.montar_a_fabrica(path);
        for caminho in arquivos_do_usuario(pasta_do_usuario) {
            registro.aplicar_arquivo(&caminho, path);
        }
        registro
    }

    fn montar_a_fabrica(&mut self, path: &dyn ProgramaNoPath) {
        let ids: Vec<String> = self.fabrica.keys().cloned().collect();
        for id in ids {
            self.restaurar_fabrica(&id, path);
        }
    }

    fn restaurar_fabrica(&mut self, id: &str, path: &dyn ProgramaNoPath) {
        let Some(carregado) = self.fabrica.get(id) else {
            self.tipos.remove(id);
            return;
        };
        let tipo = match carregado {
            Ok(adaptador) => TipoDeAgente {
                id: id.to_owned(),
                origem: OrigemDoTipo::Fabrica,
                situacao: situacao_do(adaptador, path),
                adaptador: Some(Arc::clone(adaptador)),
                erro_da_versao_nova: None,
                arquivo: None,
            },
            Err(erro) => TipoDeAgente {
                id: id.to_owned(),
                origem: OrigemDoTipo::Fabrica,
                adaptador: None,
                situacao: SituacaoDoTipo::ErroDeCarga(erro.clone()),
                erro_da_versao_nova: None,
                arquivo: None,
            },
        };
        self.tipos.insert(id.to_owned(), tipo);
    }

    pub fn pasta_do_usuario(&self) -> &Path {
        &self.pasta_do_usuario
    }

    pub fn tipo(&self, id: &str) -> Option<&TipoDeAgente> {
        self.tipos.get(id)
    }

    /// Os tipos em ordem de id.
    pub fn tipos(&self) -> impl Iterator<Item = &TipoDeAgente> {
        self.tipos.values()
    }

    /// Relê um arquivo da pasta do dono (salvo, criado ou removido) e diz o que mudou. `None` quando o caminho não é
    /// um arquivo de adaptador da pasta.
    pub fn aplicar_arquivo(&mut self, caminho: &Path, path: &dyn ProgramaNoPath) -> Option<Recarga> {
        if caminho.parent() != Some(self.pasta_do_usuario.as_path()) {
            return None;
        }
        let id = id_do_arquivo(caminho)?;
        if !caminho.exists() {
            return Some(self.remover_do_usuario(&id, path));
        }
        let lido = ler_do_disco(caminho);
        Some(self.aplicar_leitura(&id, caminho, lido, path))
    }

    fn remover_do_usuario(&mut self, id: &str, path: &dyn ProgramaNoPath) -> Recarga {
        let antes = self.tipos.get(id).and_then(|t| t.adaptador.clone());
        let era_do_usuario = self.tipos.get(id).is_some_and(|t| t.origem == OrigemDoTipo::Usuario);
        if era_do_usuario {
            self.restaurar_fabrica(id, path);
        }
        let depois = self.tipos.get(id).and_then(|t| t.adaptador.clone());
        Recarga {
            id: id.to_owned(),
            partes: match (&antes, &depois) {
                (Some(a), Some(d)) => PartesMudadas::entre(a, d),
                _ => PartesMudadas::default(),
            },
            erro: None,
            removido: era_do_usuario,
        }
    }

    fn aplicar_leitura(
        &mut self,
        id: &str,
        caminho: &Path,
        lido: Result<Adaptador, ErroDeCarga>,
        path: &dyn ProgramaNoPath,
    ) -> Recarga {
        let anterior = self.tipos.get(id).and_then(|t| t.adaptador.clone());
        let anterior_do_usuario = self.tipos.get(id).is_some_and(|t| t.origem == OrigemDoTipo::Usuario);
        match lido {
            Ok(novo) => {
                let novo = Arc::new(novo);
                let partes = anterior
                    .as_ref()
                    .map_or_else(PartesMudadas::default, |a| PartesMudadas::entre(a, &novo));
                self.tipos.insert(
                    id.to_owned(),
                    TipoDeAgente {
                        id: id.to_owned(),
                        origem: OrigemDoTipo::Usuario,
                        situacao: situacao_do(&novo, path),
                        adaptador: Some(novo),
                        erro_da_versao_nova: None,
                        arquivo: Some(caminho.to_path_buf()),
                    },
                );
                Recarga {
                    id: id.to_owned(),
                    partes,
                    erro: None,
                    removido: false,
                }
            }
            Err(erro) => {
                // Só se mantém a versão anterior se ela era a do próprio dono: o de fábrica não é "a última válida"
                // do arquivo dele, e cair na fábrica seria trocar o contrato em silêncio.
                let tipo = if anterior_do_usuario && anterior.is_some() {
                    let mut t = self.tipos[id].clone();
                    t.erro_da_versao_nova = Some(erro.clone());
                    t
                } else {
                    TipoDeAgente {
                        id: id.to_owned(),
                        origem: OrigemDoTipo::Usuario,
                        adaptador: None,
                        situacao: SituacaoDoTipo::ErroDeCarga(erro.clone()),
                        erro_da_versao_nova: None,
                        arquivo: Some(caminho.to_path_buf()),
                    }
                };
                self.tipos.insert(id.to_owned(), tipo);
                Recarga {
                    id: id.to_owned(),
                    partes: PartesMudadas::default(),
                    erro: Some(erro),
                    removido: false,
                }
            }
        }
    }
}

fn arquivos_do_usuario(pasta: &Path) -> Vec<PathBuf> {
    let Ok(entradas) = fs::read_dir(pasta) else {
        return Vec::new();
    };
    let mut arquivos: Vec<PathBuf> = entradas
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| id_do_arquivo(p).is_some())
        .collect();
    arquivos.sort();
    arquivos
}
