//! Tipos do contrato de adaptador, versão [`CONTRATO_ATUAL`].
//!
//! O contrato tem oito partes; só Identidade e Iniciar são obrigatórias. Cresce só com campo opcional, e um arquivo
//! com `contrato` maior que o atual carrega ignorando o que este Argos não conhece.

use crate::lang::tr;
use crate::trf;
use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Deserializer};

use super::molde::{Molde, Padrao, Teclas};
use crate::estado::TipoPendencia;

/// Versão do contrato que este Argos entende por inteiro.
pub const CONTRATO_ATUAL: u32 = 1;

/// Um adaptador carregado e validado.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Adaptador {
    /// Versão do formato (`contrato = 1`).
    pub contrato: u32,
    pub identidade: Identidade,
    pub iniciar: Iniciar,
    #[serde(default)]
    pub mandar_prompt: Option<MandarPrompt>,
    #[serde(default)]
    pub comandos: Option<Comandos>,
    #[serde(default)]
    pub ler_estado: LerEstado,
    #[serde(default)]
    pub responder: Option<Responder>,
    #[serde(default)]
    pub custo_contexto: Option<CustoContexto>,
    #[serde(default)]
    pub trocar_modelo: Option<TrocarModelo>,
}

impl Adaptador {
    /// Id do tipo de agente.
    pub fn id(&self) -> &str {
        &self.identidade.id.0
    }

    /// Modelos oferecidos para troca (os da parte 8 ou, vazios, os de Iniciar).
    pub fn modelos_troca(&self) -> &[String] {
        match &self.trocar_modelo {
            Some(t) if !t.modelos.is_empty() => &t.modelos,
            _ => &self.iniciar.modelos,
        }
    }

    /// Motivo pelo qual "Trocar modelo" fica desabilitado, ou `None` quando o adaptador declara a troca.
    pub fn motivo_sem_troca(&self) -> Option<&'static str> {
        if self.trocar_modelo.is_none() {
            Some(tr(
                "The adapter does not declare how to switch the model",
                "O adaptador não declara como trocar o modelo",
            ))
        } else {
            None
        }
    }
}

/// As oito partes do contrato, na ordem da tela Adaptadores.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Parte {
    Identidade,
    Iniciar,
    MandarPrompt,
    Comandos,
    LerEstado,
    Responder,
    CustoContexto,
    TrocarModelo,
}

impl Parte {
    /// Todas, na ordem do contrato.
    pub const TODAS: [Parte; 8] = [
        Parte::Identidade,
        Parte::Iniciar,
        Parte::MandarPrompt,
        Parte::Comandos,
        Parte::LerEstado,
        Parte::Responder,
        Parte::CustoContexto,
        Parte::TrocarModelo,
    ];

    /// Nome mostrado.
    pub fn nome(self) -> &'static str {
        match self {
            Parte::Identidade => tr("Identity", "Identidade"),
            Parte::Iniciar => tr("Start", "Iniciar"),
            Parte::MandarPrompt => tr("Send prompt", "Mandar prompt"),
            Parte::Comandos => tr("Commands", "Comandos"),
            Parte::LerEstado => tr("Read state", "Ler estado"),
            Parte::Responder => tr("Answer", "Responder"),
            Parte::CustoContexto => tr("Cost and context", "Custo e contexto"),
            Parte::TrocarModelo => tr("Switch model", "Trocar modelo"),
        }
    }

    /// `true`: a mudança vale na hora para os agentes vivos; `false`: só para os próximos recrutas (muda como o
    /// processo nasce).
    pub fn vale_na_hora(self) -> bool {
        !matches!(
            self,
            Parte::Identidade | Parte::Iniciar | Parte::MandarPrompt
        )
    }
}

/// Id de adaptador: `[a-z0-9-]`, 1 a 40 caracteres.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IdAdaptador(pub String);

impl IdAdaptador {
    /// Confere o formato.
    pub fn validar(s: &str) -> Result<IdAdaptador, String> {
        let ok = (1..=40).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && !s.starts_with('-');
        if ok {
            Ok(IdAdaptador(s.to_owned()))
        } else {
            Err(trf!(
                "invalid id `{s}`: use lowercase letters, digits and `-` (up to 40)",
                "id `{s}` inválido: use letras minúsculas, dígitos e `-` (até 40)"
            ))
        }
    }
}

impl fmt::Display for IdAdaptador {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for IdAdaptador {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        IdAdaptador::validar(&s).map_err(serde::de::Error::custom)
    }
}

/// Parte 1: Identidade.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Identidade {
    pub id: IdAdaptador,
    pub nome: String,
    /// Nome do ícone do Hades-UI.
    #[serde(default)]
    pub icone: Option<String>,
    #[serde(default)]
    pub descricao: Option<String>,
}

/// Parte 2: Iniciar.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Iniciar {
    /// Programa procurado no PATH (ou caminho absoluto).
    pub programa: String,
    /// Argumentos fixos.
    #[serde(default)]
    pub argumentos: Vec<Molde>,
    /// Diretório de trabalho; padrão `{dir}`.
    #[serde(default = "dir_padrao")]
    pub diretorio: Molde,
    /// Variáveis de ambiente, sempre por referência a uma variável do Argos (ou valor fixo que não é segredo).
    #[serde(default)]
    pub env: BTreeMap<String, RefEnv>,
    /// Como o prompt inicial chega ao agente.
    #[serde(default)]
    pub prompt_inicial: Option<PromptInicial>,
    /// Argumentos acrescentados quando o recruta escolhe modelo (`["--model", "{modelo}"]`).
    #[serde(default)]
    pub argumentos_modelo: Vec<Molde>,
    /// Argumentos acrescentados quando o recruta escolhe esforço.
    #[serde(default)]
    pub argumentos_esforco: Vec<Molde>,
    /// Modelos que o lançador oferece (o primeiro é o padrão).
    #[serde(default)]
    pub modelos: Vec<String>,
    /// Níveis de esforço que o lançador oferece.
    #[serde(default)]
    pub esforcos: Vec<String>,
    /// Sessão do agente: como fixar o id ao nascer e como retomar.
    #[serde(default)]
    pub sessao: Option<SessaoAgente>,
    /// Prazo, em segundos, para o primeiro sinal de pronto; passado, o agente vai a erro.
    #[serde(default = "prazo_pronto_padrao")]
    pub prazo_pronto_s: u64,
}

fn dir_padrao() -> Molde {
    Molde::novo("{dir}").expect("fixed template")
}

fn prazo_pronto_padrao() -> u64 {
    120
}

/// Uma variável de ambiente do agente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefEnv {
    /// `{ de = "VAR" }`: copia a variável do ambiente do Argos, se existir.
    De(String),
    /// `{ fixo = "valor" }`: valor que não é segredo (nome com KEY, TOKEN, SECRET ou PASSWORD é recusado na carga).
    Fixo(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RefEnvBruto {
    de: Option<String>,
    fixo: Option<String>,
}

impl<'de> Deserialize<'de> for RefEnv {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let b = RefEnvBruto::deserialize(d)?;
        match (b.de, b.fixo) {
            (Some(de), None) if !de.is_empty() => Ok(RefEnv::De(de)),
            (None, Some(fixo)) => Ok(RefEnv::Fixo(fixo)),
            _ => Err(serde::de::Error::custom(tr(
                "environment variable: use `{ de = \"VAR\" }` or `{ fixo = \"value\" }`",
                "variável de ambiente: use `{ de = \"VAR\" }` ou `{ fixo = \"valor\" }`",
            ))),
        }
    }
}

/// Nome de variável que parece segredo e não pode ter valor fixo no arquivo.
pub fn parece_segredo(nome: &str) -> bool {
    let n = nome.to_ascii_uppercase();
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "SENHA", "CREDENTIAL"]
        .iter()
        .any(|s| n.contains(s))
}

/// Como o prompt inicial chega.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "modo", rename_all = "snake_case", deny_unknown_fields)]
pub enum PromptInicial {
    /// Na linha de comando (`argumentos = ["{prompt_inicial}"]`).
    Argumento { argumentos: Vec<Molde> },
    /// Depois do primeiro sinal de pronto, pelo caminho de "Mandar prompt".
    Colar,
}

/// Sessão do agente (a conversa que ele sabe retomar).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SessaoAgente {
    /// Argumentos que fixam o id da sessão ao nascer (`["--session-id", "{sessao}"]`); o Argos gera o id. Vazio: o
    /// agente escolhe o id e o Argos não o conhece de antemão.
    #[serde(default)]
    pub fixar: Vec<Molde>,
    /// Argumentos que retomam a sessão `{sessao}`.
    #[serde(default)]
    pub retomar: Vec<Molde>,
}

/// Parte 3: Mandar prompt.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "modo", rename_all = "snake_case", deny_unknown_fields)]
pub enum MandarPrompt {
    /// Cola entre marcadores de colagem (bracketed paste) e manda `enviar`.
    Colar {
        #[serde(default = "enter")]
        enviar: Teclas,
    },
    /// Digita o texto como está (sem marcadores de colagem) e manda `enviar`. Para shells.
    Digitar {
        #[serde(default = "enter")]
        enviar: Teclas,
    },
    /// Grava o texto num arquivo e digita `aviso` (com `{arquivo}`).
    Arquivo {
        caminho: Molde,
        aviso: Molde,
        #[serde(default = "enter")]
        enviar: Teclas,
    },
    /// Recria o processo com o texto num argumento; só serve a agentes de uma pergunta.
    Argumento { argumentos: Vec<Molde> },
}

fn enter() -> Teclas {
    Teclas::novas("<enter>").expect("fixed key")
}

/// Parte 4: Comandos (slash commands).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Comandos {
    #[serde(default)]
    pub nativos: Vec<Comando>,
    /// Comandos do projeto (pasta relativa ao diretório do agente).
    #[serde(default)]
    pub projeto: Option<ComandosProjeto>,
}

/// Um comando nativo do agente.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Comando {
    pub nome: NomeComando,
    pub descricao: String,
    #[serde(default)]
    pub argumento: Option<ArgumentoComando>,
}

/// Nome de comando sem a barra: letras, dígitos, `-`, `_`, `:`, `.`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NomeComando(pub String);

impl NomeComando {
    /// Confere o formato.
    pub fn validar(s: &str) -> Result<NomeComando, String> {
        let ok = (1..=64).contains(&s.chars().count())
            && s.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'));
        if ok {
            Ok(NomeComando(s.to_owned()))
        } else {
            Err(trf!(
                "invalid command name `{s}`: no slash and no space",
                "nome de comando `{s}` inválido: sem barra e sem espaço"
            ))
        }
    }
}

impl<'de> Deserialize<'de> for NomeComando {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        NomeComando::validar(&s).map_err(serde::de::Error::custom)
    }
}

/// Argumento de um comando.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ArgumentoComando {
    /// Nome mostrado na assinatura (`[instruções]`).
    pub nome: String,
    #[serde(default)]
    pub obrigatorio: bool,
    /// Valores fixos, quando há (os modelos de `/model`).
    #[serde(default)]
    pub valores: Vec<String>,
}

/// Onde moram os comandos do projeto e em que formato.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ComandosProjeto {
    /// Pasta relativa ao diretório do agente (`.claude/commands`).
    pub pasta: String,
    pub formato: FormatoComando,
    /// Separador entre subpasta e nome (`git/commit` vira `git:commit`); sem ele, subpastas são ignoradas.
    #[serde(default)]
    pub separador: Option<String>,
}

/// Formato do arquivo de comando de projeto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatoComando {
    /// `.md` com frontmatter opcional (`description`, `argument-hint`).
    Markdown,
    /// `.toml` com `prompt` obrigatório e `description` opcional.
    Toml,
}

/// Parte 5: Ler estado.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LerEstado {
    /// O que conta como primeiro sinal de pronto.
    #[serde(default)]
    pub pronto_por: ProntoPor,
    /// Trabalhando enquanto houve saída de tela nos últimos N segundos (sinal universal).
    #[serde(default = "saida_padrao")]
    pub saida_trabalhando_s: u64,
    /// Fonte 1: eventos estruturados no diário do Hades-Core.
    #[serde(default)]
    pub eventos: Option<EventosDiario>,
    /// Fonte 2: arquivo de sessão.
    #[serde(default)]
    pub sessao: Option<ArquivoSessao>,
    /// Fonte 3: padrões aplicados às últimas linhas da tela (estado inferido).
    #[serde(default)]
    pub tela: Vec<PadraoTela>,
}

impl Default for LerEstado {
    fn default() -> Self {
        LerEstado {
            pronto_por: ProntoPor::default(),
            saida_trabalhando_s: saida_padrao(),
            eventos: None,
            sessao: None,
            tela: Vec::new(),
        }
    }
}

fn saida_padrao() -> u64 {
    3
}

/// Primeiro sinal de pronto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProntoPor {
    /// A primeira saída do processo.
    #[default]
    PrimeiraSaida,
    /// Um sinal de fonte declarada (evento, sessão ou padrão de tela `pronto`/`ocioso`).
    Sinal,
}

/// `kind`s do diário e o que cada um quer dizer.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct EventosDiario {
    #[serde(default)]
    pub trabalhando: Vec<String>,
    #[serde(default)]
    pub ocioso: Vec<String>,
    #[serde(default)]
    pub permissao: Vec<String>,
    #[serde(default)]
    pub pergunta: Vec<String>,
    #[serde(default)]
    pub plano: Vec<String>,
    #[serde(default)]
    pub erro: Vec<String>,
}

/// Arquivo de sessão e o leitor que o entende.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ArquivoSessao {
    /// Caminho, com `{casa}`, `{dir_slug}`, `{sessao}`; `*` num trecho casa o arquivo mais novo desde o início do
    /// agente.
    pub arquivo: Molde,
    pub leitor: Leitor,
}

/// Leitores de arquivo de sessão embutidos no Argos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Leitor {
    /// Transcript JSONL do Claude Code.
    ClaudeJsonl,
    /// Rollout JSONL do Codex.
    CodexJsonl,
}

/// Um padrão de tela.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PadraoTela {
    pub estado: EstadoTela,
    /// Tipo da pendência quando `estado = "esperando"`.
    #[serde(default)]
    pub pendencia: Option<TipoPendencia>,
    /// The request shows the line where it matches. With a group `resumo`, it shows what the group caught, and the
    /// options are looked for only after it. If then there are none, or their numbers are out of order, the screen is no
    /// request, and the patterns that follow are not tried.
    pub regex: Padrao,
    /// Extracts the options of the request: group `rotulo`, and optional `n` (the number the agent shows; without it, the
    /// options are numbered in screen order, from 1) and `marca` (the option under the cursor).
    #[serde(default)]
    pub opcoes: Option<Padrao>,
    /// The options are a cursor menu: choosing is walking with the arrows from the marked option to the chosen one and
    /// confirming (`responder.pergunta.menu`), never typing the number nor a blind Enter. The request takes no text.
    #[serde(default)]
    pub menu: bool,
    /// Label of the option recommended to the owner, when it is not the one under the cursor (the trust dialog of Claude
    /// Code leaves the cursor on "No, exit"). Without it, the recommended one is the marked one.
    #[serde(default)]
    pub recomendada: Option<Padrao>,
    /// Quantas últimas linhas olhar.
    #[serde(default = "linhas_padrao")]
    pub linhas: usize,
}

fn linhas_padrao() -> usize {
    30
}

/// Estado que um padrão de tela indica.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoTela {
    Pronto,
    Trabalhando,
    Ocioso,
    Esperando,
    Erro,
}

/// Parte 6: Responder.
#[derive(Clone, Debug, PartialEq, Default, Deserialize)]
pub struct Responder {
    #[serde(default)]
    pub permissao: Option<RespostaPermissao>,
    #[serde(default)]
    pub pergunta: Option<RespostaPergunta>,
    #[serde(default)]
    pub plano: Option<RespostaPlano>,
}

/// Teclas de cada resposta de permissão.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RespostaPermissao {
    pub permitir: Teclas,
    #[serde(default)]
    pub sempre: Option<Teclas>,
    pub negar: Teclas,
}

/// Como responder pergunta.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RespostaPergunta {
    /// Escolher a opção `{n}` (1 a 9).
    #[serde(default)]
    pub opcao: Option<Teclas>,
    /// Texto livre: vai pelo caminho de Mandar prompt.
    #[serde(default = "verdadeiro")]
    pub texto: bool,
    /// Keys of a cursor menu (screen pattern with `menu = true`).
    #[serde(default)]
    pub menu: Option<MenuCursor>,
}

/// Keys to choose in a cursor menu: `abaixo`/`acima` as many times as options separate the marked one from the chosen
/// one, then `confirmar`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MenuCursor {
    #[serde(default = "seta_acima")]
    pub acima: Teclas,
    #[serde(default = "seta_abaixo")]
    pub abaixo: Teclas,
    #[serde(default = "enter")]
    pub confirmar: Teclas,
}

fn seta_acima() -> Teclas {
    Teclas::novas("<cima>").expect("fixed key")
}

fn seta_abaixo() -> Teclas {
    Teclas::novas("<baixo>").expect("fixed key")
}

fn verdadeiro() -> bool {
    true
}

/// Teclas de cada resposta de plano.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RespostaPlano {
    pub aprovar: Teclas,
    pub recusar: Teclas,
    /// Teclas antes do texto de "Pedir mudança"; o texto vai depois pelo caminho de Mandar prompt.
    #[serde(default)]
    pub mudar: Option<Teclas>,
}

/// Parte 7: Custo e contexto.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CustoContexto {
    /// Leitor; o arquivo é o de `ler_estado.sessao`, ou `arquivo` aqui.
    pub leitor: Leitor,
    #[serde(default)]
    pub arquivo: Option<Molde>,
    /// US$ por milhão de tokens, por prefixo de nome de modelo (o mais longo vence).
    #[serde(default)]
    pub precos: BTreeMap<String, Preco>,
    /// Janela de contexto padrão, em tokens.
    #[serde(default)]
    pub janela: Option<u64>,
    /// Janela por prefixo de modelo (o mais longo vence).
    #[serde(default)]
    pub janelas: BTreeMap<String, u64>,
}

/// Preço por milhão de tokens.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Preco {
    pub entrada: f64,
    pub saida: f64,
    #[serde(default)]
    pub leitura_cache: Option<f64>,
    #[serde(default)]
    pub escrita_cache: Option<f64>,
}

/// Parte 8 (opcional): Trocar modelo no meio do trabalho.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TrocarModelo {
    pub pedir: PedirTroca,
    pub confirmar: ConfirmarTroca,
    /// Prazo para confirmar; passado, a troca vira aviso.
    #[serde(default = "prazo_troca_padrao")]
    pub prazo_s: u64,
    /// Modelos oferecidos; vazio, vale `iniciar.modelos`.
    #[serde(default)]
    pub modelos: Vec<String>,
}

fn prazo_troca_padrao() -> u64 {
    20
}

/// Como pedir a troca.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "modo", rename_all = "snake_case", deny_unknown_fields)]
pub enum PedirTroca {
    /// Um comando na sessão, mandado pelo caminho de Mandar prompt (`/model {modelo}`).
    Comando { comando: Molde },
    /// Teclas diretas no PTY.
    Teclas { teclas: Teclas },
    /// Encerra e recruta de novo retomando a sessão, com `iniciar.argumentos_modelo`.
    Retomar,
}

/// Como confirmar que a troca pegou.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "por", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConfirmarTroca {
    /// O leitor de sessão informa o modelo novo.
    Sessao,
    /// Um padrão de tela; o grupo `modelo`, se houver, precisa conter o pedido.
    Tela { regex: Padrao },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partes_que_valem_na_hora() {
        let na_hora: Vec<_> = Parte::TODAS
            .into_iter()
            .filter(|p| p.vale_na_hora())
            .collect();
        assert_eq!(
            na_hora,
            vec![
                Parte::Comandos,
                Parte::LerEstado,
                Parte::Responder,
                Parte::CustoContexto,
                Parte::TrocarModelo
            ]
        );
    }

    #[test]
    fn id_e_nome_de_comando() {
        assert!(IdAdaptador::validar("claude-code").is_ok());
        assert!(IdAdaptador::validar("Claude").is_err());
        assert!(IdAdaptador::validar("-x").is_err());
        assert!(NomeComando::validar("git:commit").is_ok());
        assert!(NomeComando::validar("/model").is_err());
        assert!(NomeComando::validar("a b").is_err());
    }

    #[test]
    fn segredo_pelo_nome() {
        assert!(parece_segredo("ANTHROPIC_API_KEY"));
        assert!(parece_segredo("gh_token"));
        assert!(!parece_segredo("TERM"));
    }
}
