//! Recarga: observar a pasta do dono, e dizer o que uma versão nova mudou em relação à anterior.
//!
//! Ler estado, Responder, Comandos e Custo e contexto valem na hora também para os agentes vivos do tipo; Identidade,
//! Iniciar e Mandar prompt mudam como o processo nasce e valem só para os recrutados depois.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use super::contrato::Adaptador;
use super::erro::ErroDeCarga;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Parte {
    Identidade,
    Iniciar,
    MandarPrompt,
    Comandos,
    LerEstado,
    Responder,
    CustoEContexto,
}

impl Parte {
    pub const TODAS: [Parte; 7] = [
        Parte::Identidade,
        Parte::Iniciar,
        Parte::MandarPrompt,
        Parte::Comandos,
        Parte::LerEstado,
        Parte::Responder,
        Parte::CustoEContexto,
    ];

    /// Vale na hora para os agentes vivos (não muda como o processo nasce).
    pub fn vale_na_hora(self) -> bool {
        match self {
            Parte::Comandos | Parte::LerEstado | Parte::Responder | Parte::CustoEContexto => true,
            Parte::Identidade | Parte::Iniciar | Parte::MandarPrompt => false,
        }
    }
}

/// Quais partes diferem entre duas versões válidas do mesmo adaptador.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartesMudadas {
    mudadas: Vec<Parte>,
}

impl PartesMudadas {
    pub fn entre(antes: &Adaptador, depois: &Adaptador) -> Self {
        let diferencas = [
            (Parte::Identidade, antes.identidade != depois.identidade),
            (Parte::Iniciar, antes.iniciar != depois.iniciar),
            (Parte::MandarPrompt, antes.prompt != depois.prompt),
            (Parte::Comandos, antes.comandos != depois.comandos),
            (Parte::LerEstado, antes.estado != depois.estado),
            (Parte::Responder, antes.responder != depois.responder),
            (Parte::CustoEContexto, antes.custo != depois.custo),
        ];
        Self {
            mudadas: diferencas
                .into_iter()
                .filter_map(|(parte, mudou)| mudou.then_some(parte))
                .collect(),
        }
    }

    pub fn vazio(&self) -> bool {
        self.mudadas.is_empty()
    }

    pub fn todas(&self) -> &[Parte] {
        &self.mudadas
    }

    /// As que valem na hora para os agentes vivos.
    pub fn na_hora(&self) -> Vec<Parte> {
        self.mudadas.iter().copied().filter(|p| p.vale_na_hora()).collect()
    }

    /// As que valem só para os próximos recrutas.
    pub fn so_para_novos(&self) -> Vec<Parte> {
        self.mudadas.iter().copied().filter(|p| !p.vale_na_hora()).collect()
    }
}

/// O resultado de reler um arquivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recarga {
    pub id: String,
    pub partes: PartesMudadas,
    /// A versão salva não carrega: os vivos seguem com a última válida e o erro fica à vista.
    pub erro: Option<ErroDeCarga>,
    /// O arquivo do dono saiu da pasta (o tipo volta ao de fábrica, se houver).
    pub removido: bool,
}

impl Adaptador {
    /// O adaptador de um agente vivo depois de uma recarga: mantém Identidade, Iniciar e Mandar prompt do recrutamento
    /// e toma as partes vivas da versão vigente.
    pub fn com_partes_vivas_de(&self, vigente: &Adaptador) -> Adaptador {
        Adaptador {
            identidade: self.identidade.clone(),
            iniciar: self.iniciar.clone(),
            prompt: self.prompt.clone(),
            comandos: vigente.comandos.clone(),
            estado: vigente.estado.clone(),
            responder: vigente.responder.clone(),
            custo: vigente.custo.clone(),
        }
    }
}

#[derive(Debug)]
pub struct ErroDeObservacao(pub String);

impl std::fmt::Display for ErroDeObservacao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "adaptador.observacao: {}", self.0)
    }
}

impl std::error::Error for ErroDeObservacao {}

/// Observa a pasta de adaptadores do dono. Ao ser descartado, o observador para de vigiar.
pub struct Observador {
    _vigia: RecommendedWatcher,
    eventos: Receiver<notify::Result<Event>>,
}

/// Depois do primeiro aviso, espera o editor terminar de gravar antes de devolver os arquivos.
const ASSENTAR: Duration = Duration::from_millis(150);

impl Observador {
    /// Começa a observar `pasta`, criando-a se não existir.
    pub fn novo(pasta: &Path) -> Result<Self, ErroDeObservacao> {
        std::fs::create_dir_all(pasta).map_err(|e| ErroDeObservacao(format!("criar a pasta: {e}")))?;
        let (envio, eventos) = channel();
        let mut vigia = notify::recommended_watcher(move |evento| {
            // O receptor some quando o observador é descartado; sem ouvinte, o aviso não tem para quem ir.
            envio.send(evento).ok();
        })
        .map_err(|e| ErroDeObservacao(e.to_string()))?;
        vigia
            .watch(pasta, RecursiveMode::NonRecursive)
            .map_err(|e| ErroDeObservacao(e.to_string()))?;
        Ok(Self {
            _vigia: vigia,
            eventos,
        })
    }

    /// Espera até `limite` por mudanças e devolve os arquivos tocados (sem repetição). Vazio quando nada mudou.
    pub fn arquivos_alterados(&self, limite: Duration) -> Vec<PathBuf> {
        let mut tocados: Vec<PathBuf> = Vec::new();
        let mut prazo = Instant::now() + limite;
        loop {
            let espera = prazo.saturating_duration_since(Instant::now());
            match self.eventos.recv_timeout(espera) {
                Ok(Ok(evento)) => {
                    if matches!(evento.kind, EventKind::Access(_)) {
                        continue;
                    }
                    for caminho in evento.paths {
                        if !tocados.contains(&caminho) {
                            tocados.push(caminho);
                        }
                    }
                    prazo = Instant::now() + ASSENTAR;
                }
                Ok(Err(_)) => continue,
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return tocados,
            }
        }
    }
}
