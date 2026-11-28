//! Contratos em disco do Hades-Core usados pelo Argos, sem reescrevê-los: work root, registro de agentes e diário.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use hades_core::Env;
use hades_core::atomic::write_file_atomic;
use hades_core::fsx::{first_line, is_dir, is_file};
use hades_core::journal::{
    self, EmitOptions, JournalEvent, Query, Source, is_agent_name, read_events,
};
use hades_core::paths::{hades_home, work_root};
use hades_core::registry::{iso_from_epoch, reg_replace, reg_set};
use hades_core::work::{
    Json, WorkEnv, WorkOptions, agent_file, agent_files, ensure_dirs, load_work_env, read_json,
};
use serde_json::Value;

use crate::relogio::Relogio;

/// Pasta que a faixa "Criar em ~/.hades" oferece quando o Hades não tem work root.
const PASTA_PADRAO_AVULSO: &str = ".hades";
/// Arquivo em `<hades_home>` cuja primeira linha aponta o work root; é o que o `hades-core` lê.
const ARQUIVO_DO_PONTEIRO: &str = "work-root";

/// Erro do contrato com o Hades-Core, com código estável.
#[derive(Debug)]
pub enum ErroDoHades {
    Io(io::Error),
    NomeDeAgenteInvalido(String),
    AgenteJaRegistrado(String),
    AgenteNaoRegistrado(String),
    /// `load_work_env` recusou (fora de repositório e sem `origin`, por exemplo).
    SemProjeto(String),
    Relogio(String),
    /// O diário não gravou a linha (desligado, lock ocupado ou disco).
    DiarioNaoGravado,
}

impl ErroDoHades {
    pub fn codigo(&self) -> &'static str {
        match self {
            ErroDoHades::Io(_) => "hades.io",
            ErroDoHades::NomeDeAgenteInvalido(_) => "hades.nome_de_agente_invalido",
            ErroDoHades::AgenteJaRegistrado(_) => "hades.agente_ja_registrado",
            ErroDoHades::AgenteNaoRegistrado(_) => "hades.agente_nao_registrado",
            ErroDoHades::SemProjeto(_) => "hades.sem_projeto",
            ErroDoHades::Relogio(_) => "hades.relogio",
            ErroDoHades::DiarioNaoGravado => "hades.diario_nao_gravado",
        }
    }
}

impl fmt::Display for ErroDoHades {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.codigo())
    }
}

impl std::error::Error for ErroDoHades {}

impl From<io::Error> for ErroDoHades {
    fn from(e: io::Error) -> Self {
        ErroDoHades::Io(e)
    }
}

// ---------------------------------------------------------------------------------------------- work root

/// O work root que o `hades-core` resolve e que existe em disco.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RaizDeTrabalho {
    pub raiz: PathBuf,
}

/// Sem work root: o Argos funciona com agentes avulsos, e o loop e o painel não os enxergam.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Avulso {
    /// Onde a faixa "Criar em ~/.hades" criaria o work root.
    pub pasta_sugerida: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AmbienteHades {
    ComRaiz(RaizDeTrabalho),
    Avulso(Avulso),
}

/// A pasta apontada por `HADES_WORK_ROOT` ou pelo arquivo `work-root`, quando um dos dois existe.
fn raiz_apontada(env: &Env) -> Option<PathBuf> {
    let apontada = env.get("HADES_WORK_ROOT").is_some()
        || !first_line(&hades_home(env).join(ARQUIVO_DO_PONTEIRO))
            .trim()
            .is_empty();
    apontada.then(|| work_root(env))
}

pub fn descobrir(env: &Env) -> AmbienteHades {
    let raiz = work_root(env);
    if is_dir(&raiz) {
        return AmbienteHades::ComRaiz(RaizDeTrabalho { raiz });
    }
    AmbienteHades::Avulso(Avulso {
        pasta_sugerida: raiz_apontada(env).unwrap_or_else(|| env.home().join(PASTA_PADRAO_AVULSO)),
    })
}

/// Cria o work root sugerido. Quando nada o apontava, grava o ponteiro do `hades-core` para que o loop e o painel
/// enxerguem a mesma pasta. Só roda a pedido do dono.
pub fn criar_raiz(env: &Env, avulso: &Avulso) -> Result<RaizDeTrabalho, ErroDoHades> {
    std::fs::create_dir_all(&avulso.pasta_sugerida)?;
    if raiz_apontada(env).is_none() {
        let ponteiro = hades_home(env).join(ARQUIVO_DO_PONTEIRO);
        if let Some(pasta) = ponteiro.parent() {
            std::fs::create_dir_all(pasta)?;
        }
        let texto = format!("{}\n", avulso.pasta_sugerida.display());
        write_file_atomic(&ponteiro, texto.as_bytes())?;
    }
    Ok(RaizDeTrabalho {
        raiz: avulso.pasta_sugerida.clone(),
    })
}

// ---------------------------------------------------------------------------------------------- registro

/// O registro de agentes de um projeto: `<work root>/<slug>/orchestration/agents/<nome>.json`.
#[derive(Clone, Debug)]
pub struct RegistroDeAgentes {
    work: WorkEnv,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgenteRegistrado {
    pub nome: String,
    pub campos: Json,
}

/// O que o Argos grava ao recrutar. Os nomes dos campos são os que o diário do Hades usa para achar o agente
/// (`name`, `worktree`, `state`, `createdAt`, as mesmas chaves do registro do loop); `adapter` e `origem` são chaves
/// novas, só do Argos, e a leitura tolera chaves que não conhece.
#[derive(Clone, Copy, Debug)]
pub struct NovoAgente<'a> {
    pub nome: &'a str,
    pub adaptador: &'a str,
    pub diretorio: &'a str,
}

fn validar_nome(nome: &str) -> Result<(), ErroDoHades> {
    if is_agent_name(nome) && !nome.starts_with('.') {
        Ok(())
    } else {
        Err(ErroDoHades::NomeDeAgenteInvalido(nome.to_owned()))
    }
}

fn iso_de(relogio: &dyn Relogio) -> Result<String, ErroDoHades> {
    let ms = relogio
        .agora_ms()
        .map_err(|e| ErroDoHades::Relogio(e.to_string()))?;
    Ok(iso_from_epoch(ms.div_euclid(1000)))
}

impl RegistroDeAgentes {
    pub fn de_work_env(work: WorkEnv) -> Self {
        Self { work }
    }

    /// O registro do projeto que contém `cwd` (git com `origin`).
    pub fn carregar(env: &Env, cwd: &Path) -> Result<Self, ErroDoHades> {
        let opcoes = WorkOptions {
            cwd: Some(cwd.to_path_buf()),
            ..WorkOptions::default()
        };
        load_work_env(&opcoes, env)
            .map(Self::de_work_env)
            .map_err(|e| ErroDoHades::SemProjeto(e.to_string()))
    }

    pub fn work_env(&self) -> &WorkEnv {
        &self.work
    }

    pub fn listar(&self) -> Vec<AgenteRegistrado> {
        agent_files(&self.work)
            .into_iter()
            .filter_map(|arquivo| {
                let nome = arquivo.file_stem()?.to_str()?.to_owned();
                Some(AgenteRegistrado {
                    campos: read_json(&arquivo)?,
                    nome,
                })
            })
            .collect()
    }

    /// Registra o agente recrutado para o loop e o painel enxergarem o mesmo agente. Não toma o lugar de um registro
    /// que já existe.
    pub fn registrar(
        &self,
        agente: &NovoAgente<'_>,
        relogio: &dyn Relogio,
    ) -> Result<(), ErroDoHades> {
        validar_nome(agente.nome)?;
        if is_file(&agent_file(&self.work, agente.nome)) {
            return Err(ErroDoHades::AgenteJaRegistrado(agente.nome.to_owned()));
        }
        let mut registro = Json::new();
        registro.insert("name".into(), agente.nome.into());
        registro.insert("worktree".into(), agente.diretorio.into());
        registro.insert("state".into(), "working".into());
        registro.insert("origem".into(), "argos".into());
        registro.insert("adapter".into(), agente.adaptador.into());
        registro.insert("createdAt".into(), iso_de(relogio)?.into());
        ensure_dirs(&self.work)?;
        reg_replace(&self.work, agente.nome, registro)?;
        Ok(())
    }

    /// Marca o agente como encerrado (`state: done`), como o Hades faz, e guarda quando.
    pub fn marcar_dispensado(&self, nome: &str, relogio: &dyn Relogio) -> Result<(), ErroDoHades> {
        validar_nome(nome)?;
        if !is_file(&agent_file(&self.work, nome)) {
            return Err(ErroDoHades::AgenteNaoRegistrado(nome.to_owned()));
        }
        let mut patch = Json::new();
        patch.insert("state".into(), "done".into());
        patch.insert("dispensadoEm".into(), iso_de(relogio)?.into());
        reg_set(&self.work, nome, patch)?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------- diário

/// Eventos que o Argos acrescenta ao diário (v1, só aditivo). Os demais são lidos, nunca escritos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventoProprio {
    Recrutado,
    Respondido,
    Dispensado,
}

impl EventoProprio {
    pub fn tipo(self) -> &'static str {
        match self {
            EventoProprio::Recrutado => "recrutado",
            EventoProprio::Respondido => "respondido",
            EventoProprio::Dispensado => "dispensado",
        }
    }
}

/// Acrescenta um evento próprio ao diário do agente. O agente já tem de estar registrado: sem registro o `hades-core`
/// manda a linha para o diário da máquina, onde nenhum painel a associa ao agente, e isso aqui é erro.
pub fn registrar_evento(
    raiz: &RaizDeTrabalho,
    agente: &str,
    evento: EventoProprio,
    resumo: &str,
    diretorio: &str,
    relogio: &dyn Relogio,
) -> Result<(), ErroDoHades> {
    validar_nome(agente)?;
    if journal::agent_home_by_name(agente, &raiz.raiz).is_none() {
        return Err(ErroDoHades::AgenteNaoRegistrado(agente.to_owned()));
    }
    let agora = relogio
        .agora_ms()
        .map_err(|e| ErroDoHades::Relogio(e.to_string()))?;
    let gravou = journal::emit(
        Source::Orch,
        evento.tipo(),
        resumo,
        EmitOptions {
            agent: Some(agente.to_owned()),
            cwd: Some(diretorio.to_owned()),
            now_ms: Some(agora),
            root: Some(raiz.raiz.clone()),
            ..EmitOptions::default()
        },
    );
    if gravou {
        Ok(())
    } else {
        Err(ErroDoHades::DiarioNaoGravado)
    }
}

/// Os `limite` eventos mais recentes do agente (0 devolve todos), em ordem de tempo. Linha cortada ou fora do formato é
/// pulada pelo `hades-core`.
pub fn ler_eventos(
    raiz: &RaizDeTrabalho,
    agente: &str,
    desde_ms: Option<i64>,
    limite: usize,
) -> Vec<JournalEvent> {
    let consulta = Query {
        agent: Some(agente.to_owned()),
        since_ms: desde_ms,
        kind: None,
        limit: limite,
    };
    read_events(&consulta, &raiz.raiz)
}

pub fn valor_de(campos: &Json, chave: &str) -> Option<String> {
    match campos.get(chave) {
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relogio::RelogioManual;

    const T0: i64 = 1_795_176_000_000;

    fn env_em(pasta: &Path) -> Env {
        Env::empty().with("HOME", pasta.to_string_lossy())
    }

    #[test]
    fn sem_work_root_o_ambiente_e_avulso_e_sugere_hades_na_home() {
        let casa = tempfile::tempdir().unwrap();
        let ambiente = descobrir(&env_em(casa.path()));
        assert_eq!(
            ambiente,
            AmbienteHades::Avulso(Avulso {
                pasta_sugerida: casa.path().join(".hades")
            })
        );
    }

    #[test]
    fn criar_raiz_cria_a_pasta_aponta_o_hades_core_e_o_ambiente_passa_a_ter_raiz() {
        let casa = tempfile::tempdir().unwrap();
        let env = env_em(casa.path());
        let AmbienteHades::Avulso(avulso) = descobrir(&env) else {
            panic!("esperava avulso");
        };
        let raiz = criar_raiz(&env, &avulso).unwrap();
        assert!(raiz.raiz.is_dir());
        assert_eq!(descobrir(&env), AmbienteHades::ComRaiz(raiz));
    }

    #[test]
    fn work_root_do_ambiente_que_nao_existe_e_sugerido_sem_ponteiro_novo() {
        let casa = tempfile::tempdir().unwrap();
        let alvo = casa.path().join("meu-work");
        let env = env_em(casa.path()).with("HADES_WORK_ROOT", alvo.to_string_lossy());
        let AmbienteHades::Avulso(avulso) = descobrir(&env) else {
            panic!("esperava avulso");
        };
        assert_eq!(avulso.pasta_sugerida, alvo);
        criar_raiz(&env, &avulso).unwrap();
        assert!(alvo.is_dir());
        assert!(!hades_home(&env).join(ARQUIVO_DO_PONTEIRO).exists());
    }

    #[test]
    fn work_root_existente_vale_como_esta() {
        let casa = tempfile::tempdir().unwrap();
        let alvo = casa.path().join("work");
        std::fs::create_dir(&alvo).unwrap();
        let env = env_em(casa.path()).with("HADES_WORK_ROOT", alvo.to_string_lossy());
        assert_eq!(
            descobrir(&env),
            AmbienteHades::ComRaiz(RaizDeTrabalho { raiz: alvo })
        );
    }

    fn registro_de_teste(raiz: &Path) -> RegistroDeAgentes {
        let orch = raiz.join("proj").join("orchestration");
        let work = WorkEnv {
            skill_scope: true,
            repo_top: raiz.to_path_buf(),
            main_clone: raiz.to_path_buf(),
            slug: "proj".into(),
            repo_name: "proj".into(),
            work: raiz.join("proj"),
            locks: raiz.join("proj").join("locks"),
            state: raiz.join("proj").join("state"),
            orch: orch.clone(),
            skill_orch: orch,
            reports: ".design-sync-reports".into(),
        };
        RegistroDeAgentes::de_work_env(work)
    }

    fn novo<'a>(nome: &'a str) -> NovoAgente<'a> {
        NovoAgente {
            nome,
            adaptador: "claude-code",
            diretorio: "/tmp/projeto",
        }
    }

    #[test]
    fn registrar_grava_o_agente_e_listar_o_devolve() {
        let pasta = tempfile::tempdir().unwrap();
        let registro = registro_de_teste(pasta.path());
        let relogio = RelogioManual::new(T0);
        registro.registrar(&novo("revisor-1"), &relogio).unwrap();
        let agentes = registro.listar();
        assert_eq!(agentes.len(), 1);
        assert_eq!(agentes[0].nome, "revisor-1");
        let campos = &agentes[0].campos;
        assert_eq!(
            valor_de(campos, "worktree").as_deref(),
            Some("/tmp/projeto")
        );
        assert_eq!(valor_de(campos, "name").as_deref(), Some("revisor-1"));
        assert_eq!(valor_de(campos, "adapter").as_deref(), Some("claude-code"));
        assert_eq!(valor_de(campos, "state").as_deref(), Some("working"));
        assert_eq!(
            valor_de(campos, "createdAt").as_deref(),
            Some("2026-11-20T12:00:00Z")
        );
    }

    #[test]
    fn registro_real_do_loop_e_lido_e_dispensado_sem_perder_chaves() {
        let pasta = tempfile::tempdir().unwrap();
        let registro = registro_de_teste(pasta.path());
        let pasta_agentes = registro.work_env().orch.join("agents");
        std::fs::create_dir_all(&pasta_agentes).unwrap();
        std::fs::write(
            pasta_agentes.join("nucleo.json"),
            include_str!("../tests/fixtures/agente-do-loop.json"),
        )
        .unwrap();
        let agentes = registro.listar();
        assert_eq!(agentes.len(), 1);
        let campos = &agentes[0].campos;
        assert_eq!(valor_de(campos, "name").as_deref(), Some("nucleo"));
        assert_eq!(
            valor_de(campos, "branch").as_deref(),
            Some("feat/argos-nucleo")
        );
        assert_eq!(
            valor_de(campos, "createdAt").as_deref(),
            Some("2026-11-28T17:29:53Z")
        );
        registro
            .marcar_dispensado("nucleo", &RelogioManual::new(T0))
            .unwrap();
        let campos = &registro.listar()[0].campos;
        assert_eq!(valor_de(campos, "state").as_deref(), Some("done"));
        assert_eq!(valor_de(campos, "phase").as_deref(), Some("impl"));
        assert_eq!(valor_de(campos, "pane").as_deref(), Some("wF2:p1"));
        assert!(campos.contains_key("orchestrator"));
    }

    #[test]
    fn registrar_nao_toma_o_lugar_de_agente_existente() {
        let pasta = tempfile::tempdir().unwrap();
        let registro = registro_de_teste(pasta.path());
        let relogio = RelogioManual::new(T0);
        registro.registrar(&novo("a1"), &relogio).unwrap();
        let erro = registro.registrar(&novo("a1"), &relogio).unwrap_err();
        assert_eq!(erro.codigo(), "hades.agente_ja_registrado");
    }

    #[test]
    fn nome_com_caminho_ou_ponto_inicial_e_recusado() {
        let pasta = tempfile::tempdir().unwrap();
        let registro = registro_de_teste(pasta.path());
        let relogio = RelogioManual::new(T0);
        for nome in ["../fora", "a/b", "", ".oculto", "com espaco"] {
            let erro = registro.registrar(&novo(nome), &relogio).unwrap_err();
            assert_eq!(erro.codigo(), "hades.nome_de_agente_invalido", "{nome}");
        }
        assert!(registro.listar().is_empty());
    }

    #[test]
    fn marcar_dispensado_poe_state_done_e_guarda_o_instante() {
        let pasta = tempfile::tempdir().unwrap();
        let registro = registro_de_teste(pasta.path());
        let relogio = RelogioManual::new(T0);
        registro.registrar(&novo("a1"), &relogio).unwrap();
        relogio.avancar_ms(60_000);
        registro.marcar_dispensado("a1", &relogio).unwrap();
        let campos = &registro.listar()[0].campos;
        assert_eq!(valor_de(campos, "state").as_deref(), Some("done"));
        assert_eq!(
            valor_de(campos, "dispensadoEm").as_deref(),
            Some("2026-11-20T12:01:00Z")
        );
        assert_eq!(
            valor_de(campos, "worktree").as_deref(),
            Some("/tmp/projeto")
        );
    }

    #[test]
    fn dispensar_agente_sem_registro_e_erro() {
        let pasta = tempfile::tempdir().unwrap();
        let registro = registro_de_teste(pasta.path());
        let erro = registro
            .marcar_dispensado("fantasma", &RelogioManual::new(T0))
            .unwrap_err();
        assert_eq!(erro.codigo(), "hades.agente_nao_registrado");
    }

    #[test]
    fn eventos_proprios_vao_ao_diario_do_agente_e_voltam_na_leitura() {
        let pasta = tempfile::tempdir().unwrap();
        let registro = registro_de_teste(pasta.path());
        let raiz = RaizDeTrabalho {
            raiz: pasta.path().to_path_buf(),
        };
        let relogio = RelogioManual::new(T0);
        registro.registrar(&novo("a1"), &relogio).unwrap();
        for (evento, resumo) in [
            (EventoProprio::Recrutado, "recrutado pelo Argos"),
            (EventoProprio::Respondido, "permissão: sim"),
            (EventoProprio::Dispensado, "dispensado"),
        ] {
            relogio.avancar_ms(1_000);
            registrar_evento(&raiz, "a1", evento, resumo, "/tmp/projeto", &relogio).unwrap();
        }
        let eventos = ler_eventos(&raiz, "a1", None, 0);
        let tipos: Vec<_> = eventos.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(tipos, ["recrutado", "respondido", "dispensado"]);
        assert!(
            eventos
                .iter()
                .all(|e| e.agent == "a1" && e.v.as_u64() == Some(1))
        );
        assert_eq!(eventos[0].ts, "2026-11-20T12:00:01.000Z");
        assert_eq!(eventos[1].summary, "permissão: sim");
    }

    #[test]
    fn leitura_filtra_por_instante_e_limita_aos_mais_recentes() {
        let pasta = tempfile::tempdir().unwrap();
        let registro = registro_de_teste(pasta.path());
        let raiz = RaizDeTrabalho {
            raiz: pasta.path().to_path_buf(),
        };
        let relogio = RelogioManual::new(T0);
        registro.registrar(&novo("a1"), &relogio).unwrap();
        for evento in [
            EventoProprio::Recrutado,
            EventoProprio::Respondido,
            EventoProprio::Dispensado,
        ] {
            relogio.avancar_ms(1_000);
            registrar_evento(&raiz, "a1", evento, "x", "/tmp/projeto", &relogio).unwrap();
        }
        let ultimo = ler_eventos(&raiz, "a1", None, 1);
        assert_eq!(ultimo[0].kind, "dispensado");
        let desde = ler_eventos(&raiz, "a1", Some(T0 + 2_000), 0);
        assert_eq!(desde.len(), 2);
    }

    #[test]
    fn evento_de_agente_sem_registro_e_erro_e_nada_e_gravado() {
        let pasta = tempfile::tempdir().unwrap();
        let raiz = RaizDeTrabalho {
            raiz: pasta.path().to_path_buf(),
        };
        let erro = registrar_evento(
            &raiz,
            "fantasma",
            EventoProprio::Recrutado,
            "x",
            "/tmp",
            &RelogioManual::new(T0),
        )
        .unwrap_err();
        assert_eq!(erro.codigo(), "hades.agente_nao_registrado");
        assert!(ler_eventos(&raiz, "fantasma", None, 0).is_empty());
    }

    #[test]
    fn diario_sem_linhas_le_vazio() {
        let pasta = tempfile::tempdir().unwrap();
        let raiz = RaizDeTrabalho {
            raiz: pasta.path().to_path_buf(),
        };
        assert!(ler_eventos(&raiz, "a1", None, 0).is_empty());
    }
}
