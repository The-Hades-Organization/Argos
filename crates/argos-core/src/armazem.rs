//! Gravação do canvas em disco: atômica, com lock do `hades-core`, cópia da última versão boa e conflito devolvido com
//! as duas versões. Nunca sobrescreve em silêncio e nunca regrava um canvas ilegível.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use hades_core::atomic::{write_file_atomic, write_json_atomic};
use hades_core::lock::{LockError, with_flock_timeout};

use crate::canvas::{Canvas, ErroDeLeitura, ErroDoModelo};

/// Quanto esperar o lock de outro processo antes de desistir.
const ESPERA_DO_LOCK_S: f64 = 5.0;
const SUFIXO_LOCK: &str = ".lock";
const SUFIXO_COPIA_BOA: &str = ".bom";
const SUFIXO_ILEGIVEL: &str = ".ilegivel-";

/// Duas gravações disputaram o canvas: a do disco e a que se tentava fazer. Nada foi escrito.
#[derive(Debug, PartialEq)]
pub struct Conflito {
    /// `None` quando o arquivo sumiu depois que o dono o carregou.
    pub em_disco: Option<Canvas>,
    pub local: Canvas,
}

impl Conflito {
    /// A versão local, na revisão que está no disco: gravá-la é a escolha explícita do dono de ficar com ela.
    pub fn manter_local(&self) -> Canvas {
        let mut canvas = self.local.clone();
        canvas.revisao = self.em_disco.as_ref().map_or(0, |c| c.revisao);
        canvas
    }
}

#[derive(Debug)]
pub enum ErroDoArmazem {
    Io(io::Error),
    Lock(LockError),
    Modelo(ErroDoModelo),
    /// O arquivo no disco não é lido; nada é gravado por cima dele.
    Ilegivel(ErroDeLeitura),
    Conflito(Box<Conflito>),
    SemCopiaBoa,
    /// A operação só vale para canvas ilegível e o arquivo está legível.
    ArquivoLegivel,
    RevisaoEsgotada,
    Serializacao(String),
}

impl ErroDoArmazem {
    pub fn codigo(&self) -> &'static str {
        match self {
            ErroDoArmazem::Io(_) => "armazem.io",
            ErroDoArmazem::Lock(_) => "armazem.lock",
            ErroDoArmazem::Modelo(_) => "armazem.modelo",
            ErroDoArmazem::Ilegivel(_) => "armazem.ilegivel",
            ErroDoArmazem::Conflito(_) => "armazem.conflito",
            ErroDoArmazem::SemCopiaBoa => "armazem.sem_copia_boa",
            ErroDoArmazem::ArquivoLegivel => "armazem.arquivo_legivel",
            ErroDoArmazem::RevisaoEsgotada => "armazem.revisao_esgotada",
            ErroDoArmazem::Serializacao(_) => "armazem.serializacao",
        }
    }
}

impl std::fmt::Display for ErroDoArmazem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.codigo())
    }
}

impl std::error::Error for ErroDoArmazem {}

impl From<io::Error> for ErroDoArmazem {
    fn from(e: io::Error) -> Self {
        ErroDoArmazem::Io(e)
    }
}

/// O que há no disco quando o canvas é carregado.
#[derive(Debug)]
pub enum Carregamento {
    /// Primeira abertura: não há arquivo.
    Ausente,
    Lido(Canvas),
    /// O arquivo existe e não é lido. Os agentes vivos aparecem lado a lado e a interface oferece `copia_boa`.
    Ilegivel {
        motivo: ErroDeLeitura,
        copia_boa: Option<Canvas>,
    },
}

/// O arquivo do canvas e os vizinhos dele: `<arquivo>.lock`, `<arquivo>.bom` (última versão boa) e, quando o dono
/// descarta um arquivo ilegível, `<arquivo>.ilegivel-<ms>`.
#[derive(Clone, Debug)]
pub struct ArmazemDoCanvas {
    arquivo: PathBuf,
}

fn com_sufixo(arquivo: &Path, sufixo: &str) -> PathBuf {
    let mut nome = arquivo
        .file_name()
        .map(|n| n.to_owned())
        .unwrap_or_default();
    nome.push(sufixo);
    arquivo.with_file_name(nome)
}

fn ler_arquivo(caminho: &Path) -> Result<Option<Vec<u8>>, ErroDoArmazem> {
    match fs::read(caminho) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn interpretar(bytes: &[u8]) -> Result<Canvas, ErroDeLeitura> {
    let texto = std::str::from_utf8(bytes)
        .map_err(|e| ErroDeLeitura::JsonInvalido(format!("UTF-8: {e}")))?;
    Canvas::de_json(texto)
}

impl ArmazemDoCanvas {
    pub fn new(arquivo: impl Into<PathBuf>) -> Self {
        Self {
            arquivo: arquivo.into(),
        }
    }

    pub fn arquivo(&self) -> &Path {
        &self.arquivo
    }

    fn copia_boa_path(&self) -> PathBuf {
        com_sufixo(&self.arquivo, SUFIXO_COPIA_BOA)
    }

    fn sob_lock<T>(
        &self,
        f: impl FnOnce() -> Result<T, ErroDoArmazem>,
    ) -> Result<T, ErroDoArmazem> {
        if let Some(pasta) = self.arquivo.parent() {
            fs::create_dir_all(pasta)?;
        }
        let lock = com_sufixo(&self.arquivo, SUFIXO_LOCK);
        with_flock_timeout(&lock, Some(ESPERA_DO_LOCK_S), f).map_err(ErroDoArmazem::Lock)?
    }

    pub fn carregar(&self) -> Result<Carregamento, ErroDoArmazem> {
        let Some(bytes) = ler_arquivo(&self.arquivo)? else {
            return Ok(Carregamento::Ausente);
        };
        match interpretar(&bytes) {
            Ok(canvas) => Ok(Carregamento::Lido(canvas)),
            Err(motivo) => {
                let copia_boa =
                    ler_arquivo(&self.copia_boa_path())?.and_then(|b| interpretar(&b).ok());
                Ok(Carregamento::Ilegivel { motivo, copia_boa })
            }
        }
    }

    /// Grava `canvas`, que tem de estar na revisão que está no disco (a que o dono carregou). Devolve o canvas gravado,
    /// com a revisão seguinte. Se a revisão do disco é outra, devolve `Conflito` com as duas versões e não escreve.
    pub fn gravar(&self, canvas: &Canvas) -> Result<Canvas, ErroDoArmazem> {
        canvas.validar().map_err(ErroDoArmazem::Modelo)?;
        self.sob_lock(|| self.gravar_sob_lock(canvas))
    }

    fn gravar_sob_lock(&self, canvas: &Canvas) -> Result<Canvas, ErroDoArmazem> {
        let bytes_no_disco = ler_arquivo(&self.arquivo)?;
        let no_disco = match &bytes_no_disco {
            None => None,
            Some(bytes) => Some(interpretar(bytes).map_err(ErroDoArmazem::Ilegivel)?),
        };
        let revisao_no_disco = no_disco.as_ref().map_or(0, |c| c.revisao);
        if canvas.revisao != revisao_no_disco {
            return Err(ErroDoArmazem::Conflito(Box::new(Conflito {
                em_disco: no_disco,
                local: canvas.clone(),
            })));
        }
        if let Some(bytes) = &bytes_no_disco {
            write_file_atomic(&self.copia_boa_path(), bytes)?;
        }
        let mut novo = canvas.clone();
        novo.revisao = revisao_no_disco
            .checked_add(1)
            .ok_or(ErroDoArmazem::RevisaoEsgotada)?;
        let valor =
            serde_json::to_value(&novo).map_err(|e| ErroDoArmazem::Serializacao(e.to_string()))?;
        write_json_atomic(&self.arquivo, &valor)?;
        Ok(novo)
    }

    /// Troca o arquivo ilegível pela última cópia boa. O ilegível fica ao lado, com o instante no nome.
    pub fn restaurar_copia_boa(&self, agora_ms: i64) -> Result<Canvas, ErroDoArmazem> {
        self.sob_lock(|| {
            self.exigir_ilegivel()?;
            let bytes = ler_arquivo(&self.copia_boa_path())?.ok_or(ErroDoArmazem::SemCopiaBoa)?;
            let copia = interpretar(&bytes).map_err(|_| ErroDoArmazem::SemCopiaBoa)?;
            self.por_de_lado(agora_ms)?;
            write_file_atomic(&self.arquivo, &bytes)?;
            Ok(copia)
        })
    }

    /// O dono escolheu recomeçar: o arquivo ilegível vai para o lado e o próximo `gravar` cria um novo.
    pub fn descartar_ilegivel(&self, agora_ms: i64) -> Result<(), ErroDoArmazem> {
        self.sob_lock(|| {
            self.exigir_ilegivel()?;
            self.por_de_lado(agora_ms)?;
            Ok(())
        })
    }

    fn exigir_ilegivel(&self) -> Result<(), ErroDoArmazem> {
        match ler_arquivo(&self.arquivo)? {
            Some(bytes) if interpretar(&bytes).is_err() => Ok(()),
            _ => Err(ErroDoArmazem::ArquivoLegivel),
        }
    }

    fn por_de_lado(&self, agora_ms: i64) -> Result<(), ErroDoArmazem> {
        let destino = com_sufixo(&self.arquivo, &format!("{SUFIXO_ILEGIVEL}{agora_ms}"));
        fs::rename(&self.arquivo, destino)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::{ConteudoDoNo, No, Ponto, Tamanho};

    fn no(id: &str, agente: &str) -> No {
        No {
            id: id.into(),
            posicao: Ponto { x: 0.0, y: 0.0 },
            tamanho: Tamanho {
                largura: 100.0,
                altura: 80.0,
            },
            conteudo: ConteudoDoNo::Agente {
                agente: agente.into(),
            },
        }
    }

    fn armazem() -> (tempfile::TempDir, ArmazemDoCanvas) {
        let pasta = tempfile::tempdir().unwrap();
        let armazem = ArmazemDoCanvas::new(pasta.path().join("argos").join("canvas.json"));
        (pasta, armazem)
    }

    fn lido(armazem: &ArmazemDoCanvas) -> Canvas {
        match armazem.carregar().unwrap() {
            Carregamento::Lido(c) => c,
            outro => panic!("esperava canvas lido, veio {outro:?}"),
        }
    }

    #[test]
    fn sem_arquivo_a_carga_e_ausente() {
        let (_p, a) = armazem();
        assert!(matches!(a.carregar().unwrap(), Carregamento::Ausente));
    }

    #[test]
    fn primeira_gravacao_cria_pasta_arquivo_e_revisao_um() {
        let (_p, a) = armazem();
        let gravado = a.gravar(&Canvas::vazio()).unwrap();
        assert_eq!(gravado.revisao, 1);
        assert_eq!(lido(&a), gravado);
    }

    #[test]
    fn gravacoes_seguidas_sobem_a_revisao_de_um_em_um() {
        let (_p, a) = armazem();
        let r1 = a.gravar(&Canvas::vazio()).unwrap();
        let mut c = r1.clone();
        c.adicionar_no(no("n1", "a1")).unwrap();
        let r2 = a.gravar(&c).unwrap();
        assert_eq!(r2.revisao, 2);
        assert_eq!(lido(&a).nos.len(), 1);
    }

    #[test]
    fn nao_deixa_tmp_nem_lixo_alem_do_lock_e_da_copia() {
        let (_p, a) = armazem();
        let r1 = a.gravar(&Canvas::vazio()).unwrap();
        a.gravar(&r1).unwrap();
        let mut nomes = hades_core::fsx::list_dir(a.arquivo().parent().unwrap());
        nomes.sort();
        assert_eq!(
            nomes,
            ["canvas.json", "canvas.json.bom", "canvas.json.lock"]
        );
    }

    #[test]
    fn segunda_gravacao_guarda_a_versao_anterior_como_copia_boa() {
        let (_p, a) = armazem();
        let r1 = a.gravar(&Canvas::vazio()).unwrap();
        let mut c = r1.clone();
        c.adicionar_no(no("n1", "a1")).unwrap();
        a.gravar(&c).unwrap();
        let bom = interpretar(&fs::read(a.copia_boa_path()).unwrap()).unwrap();
        assert_eq!(bom, r1);
    }

    #[test]
    fn revisao_desatualizada_devolve_conflito_com_as_duas_versoes_e_nao_escreve() {
        let (_p, a) = armazem();
        let r1 = a.gravar(&Canvas::vazio()).unwrap();
        let mut de_outro = r1.clone();
        de_outro.adicionar_no(no("n1", "outro")).unwrap();
        let no_disco = a.gravar(&de_outro).unwrap();

        let mut meu = r1.clone();
        meu.adicionar_no(no("n2", "meu")).unwrap();
        let Err(ErroDoArmazem::Conflito(conflito)) = a.gravar(&meu) else {
            panic!("esperava conflito");
        };
        assert_eq!(conflito.em_disco.as_ref(), Some(&no_disco));
        assert_eq!(conflito.local, meu);
        assert_eq!(lido(&a), no_disco);
    }

    #[test]
    fn manter_local_grava_sobre_o_disco_so_por_escolha_explicita() {
        let (_p, a) = armazem();
        let r1 = a.gravar(&Canvas::vazio()).unwrap();
        a.gravar(&r1).unwrap();
        let mut meu = r1.clone();
        meu.adicionar_no(no("n2", "meu")).unwrap();
        let Err(ErroDoArmazem::Conflito(conflito)) = a.gravar(&meu) else {
            panic!("esperava conflito");
        };
        let gravado = a.gravar(&conflito.manter_local()).unwrap();
        assert_eq!(gravado.revisao, 3);
        assert_eq!(gravado.nos, meu.nos);
    }

    #[test]
    fn arquivo_que_sumiu_com_revisao_acima_de_zero_e_conflito_sem_versao_em_disco() {
        let (_p, a) = armazem();
        let r1 = a.gravar(&Canvas::vazio()).unwrap();
        fs::remove_file(a.arquivo()).unwrap();
        let Err(ErroDoArmazem::Conflito(conflito)) = a.gravar(&r1) else {
            panic!("esperava conflito");
        };
        assert!(conflito.em_disco.is_none());
    }

    #[test]
    fn canvas_invalido_nao_e_gravado() {
        let (_p, a) = armazem();
        let mut c = Canvas::vazio();
        c.camera.zoom = 0.0;
        assert!(matches!(a.gravar(&c), Err(ErroDoArmazem::Modelo(_))));
        assert!(matches!(a.carregar().unwrap(), Carregamento::Ausente));
    }

    #[test]
    fn canvas_ilegivel_e_carregado_como_ilegivel_com_a_copia_boa() {
        let (_p, a) = armazem();
        let r1 = a.gravar(&Canvas::vazio()).unwrap();
        a.gravar(&r1).unwrap();
        fs::write(a.arquivo(), "{corrompido").unwrap();
        let Carregamento::Ilegivel { motivo, copia_boa } = a.carregar().unwrap() else {
            panic!("esperava ilegível");
        };
        assert_eq!(motivo.codigo(), "canvas.leitura.json_invalido");
        assert_eq!(copia_boa, Some(r1));
    }

    #[test]
    fn canvas_ilegivel_nao_e_regravado() {
        let (_p, a) = armazem();
        let r1 = a.gravar(&Canvas::vazio()).unwrap();
        fs::write(a.arquivo(), "{corrompido").unwrap();
        assert!(matches!(a.gravar(&r1), Err(ErroDoArmazem::Ilegivel(_))));
        assert_eq!(fs::read_to_string(a.arquivo()).unwrap(), "{corrompido");
    }

    #[test]
    fn versao_nova_do_formato_conta_como_ilegivel_e_nao_e_regravada() {
        let (_p, a) = armazem();
        a.gravar(&Canvas::vazio()).unwrap();
        fs::write(a.arquivo(), r#"{"versao":99,"revisao":3}"#).unwrap();
        let Err(ErroDoArmazem::Ilegivel(motivo)) = a.gravar(&Canvas::vazio()) else {
            panic!("esperava ilegível");
        };
        assert_eq!(motivo.codigo(), "canvas.leitura.versao_nova");
        assert!(fs::read_to_string(a.arquivo()).unwrap().contains("99"));
    }

    #[test]
    fn restaurar_copia_boa_poe_a_copia_no_lugar_e_guarda_o_ilegivel_ao_lado() {
        let (_p, a) = armazem();
        let r1 = a.gravar(&Canvas::vazio()).unwrap();
        a.gravar(&r1).unwrap();
        fs::write(a.arquivo(), "{corrompido").unwrap();
        let restaurado = a.restaurar_copia_boa(1234).unwrap();
        assert_eq!(restaurado, r1);
        assert_eq!(lido(&a), r1);
        let ao_lado = com_sufixo(a.arquivo(), ".ilegivel-1234");
        assert_eq!(fs::read_to_string(ao_lado).unwrap(), "{corrompido");
    }

    #[test]
    fn restaurar_sem_copia_boa_e_erro_e_o_ilegivel_continua_no_lugar() {
        let (_p, a) = armazem();
        fs::create_dir_all(a.arquivo().parent().unwrap()).unwrap();
        fs::write(a.arquivo(), "{corrompido").unwrap();
        assert!(matches!(
            a.restaurar_copia_boa(1),
            Err(ErroDoArmazem::SemCopiaBoa)
        ));
        assert_eq!(fs::read_to_string(a.arquivo()).unwrap(), "{corrompido");
    }

    #[test]
    fn restaurar_e_descartar_recusam_arquivo_legivel() {
        let (_p, a) = armazem();
        a.gravar(&Canvas::vazio()).unwrap();
        assert!(matches!(
            a.restaurar_copia_boa(1),
            Err(ErroDoArmazem::ArquivoLegivel)
        ));
        assert!(matches!(
            a.descartar_ilegivel(1),
            Err(ErroDoArmazem::ArquivoLegivel)
        ));
        assert!(matches!(a.carregar().unwrap(), Carregamento::Lido(_)));
    }

    #[test]
    fn descartar_ilegivel_libera_uma_gravacao_nova_do_zero() {
        let (_p, a) = armazem();
        fs::create_dir_all(a.arquivo().parent().unwrap()).unwrap();
        fs::write(a.arquivo(), "{corrompido").unwrap();
        a.descartar_ilegivel(77).unwrap();
        let novo = a.gravar(&Canvas::vazio()).unwrap();
        assert_eq!(novo.revisao, 1);
        let ao_lado = com_sufixo(a.arquivo(), ".ilegivel-77");
        assert!(ao_lado.exists());
    }

    #[test]
    fn gravacao_espera_lock_de_outro_processo_e_estoura_o_prazo_sem_escrever() {
        let (_p, a) = armazem();
        fs::create_dir_all(a.arquivo().parent().unwrap()).unwrap();
        let lock = com_sufixo(a.arquivo(), SUFIXO_LOCK);
        let _segurando = hades_core::lock::lock(&lock).unwrap();
        let t0 = std::time::Instant::now();
        let resultado = a.gravar(&Canvas::vazio());
        assert!(matches!(
            resultado,
            Err(ErroDoArmazem::Lock(LockError::Timeout(_)))
        ));
        assert!(t0.elapsed() >= std::time::Duration::from_secs(4));
        assert!(matches!(a.carregar().unwrap(), Carregamento::Ausente));
    }
}
