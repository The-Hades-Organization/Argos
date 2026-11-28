//! O contrato de adaptador v1: as sete partes e a leitura do TOML.
//!
//! Só Identidade e Iniciar são obrigatórias. O contrato só cresce: num arquivo de versão maior que a conhecida, campo
//! desconhecido é tolerado; num arquivo da versão conhecida, é erro (um erro de digitação não vira padrão em silêncio).
//! Campo conhecido com valor inválido impede a carga em qualquer versão.

use regex::{Regex, RegexBuilder};
use toml_edit::ImDocument;

use super::erro::{CodigoDeCarga, ErroDeCarga};
use super::leitor::{Fonte, Lido, Tabela};
use crate::maquina::{ConfigDaMaquina, JANELA_DE_SAIDA_PADRAO_MS};
use crate::pendencia::TipoPendencia;

/// A versão do contrato que este leitor conhece.
pub const VERSAO_DO_CONTRATO: u32 = 1;

pub const MARCADOR_PROMPT_INICIAL: &str = "prompt_inicial";
pub const MARCADOR_DIR: &str = "dir";
pub const MARCADOR_SESSAO: &str = "sessao";
pub const MARCADOR_NUMERO: &str = "numero";
pub const MARCADOR_TEXTO: &str = "texto";

/// Tamanho máximo do padrão de tela e do arquivo: entrada de fora tem teto antes de qualquer algoritmo.
pub const TAMANHO_MAXIMO_DO_PADRAO: usize = 512;
pub const TAMANHO_MAXIMO_DO_ARQUIVO: usize = 256 * 1024;
/// Teto da memória que o autômato de um padrão pode usar (compilado e na execução).
pub const LIMITE_DE_MEMORIA_DO_PADRAO: usize = 1 << 20;
pub const LINHAS_DE_TELA_PADRAO: usize = 30;
pub const LINHAS_DE_TELA_MAXIMO: usize = 200;
const PRAZO_PRONTO_MAXIMO_S: i64 = 3_600;
const PADROES_MAXIMOS: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identidade {
    pub id: String,
    pub nome: String,
    pub icone: Option<String>,
    pub contrato: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Iniciar {
    pub comando: String,
    pub argumentos: Vec<String>,
    /// Nomes das variáveis de ambiente que o agente precisa; o valor nunca mora no arquivo.
    pub ambiente: Vec<String>,
    pub diretorio: Option<String>,
    /// Argumentos extras para retomar uma sessão (`{sessao}`); `None` quando o agente não sabe retomar.
    pub retomar: Option<Vec<String>>,
    pub prazo_pronto_s: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModoDePrompt {
    /// Cola o texto no PTY (entre os marcadores de colagem, se `marcadores_de_colagem`) e manda `enviar`.
    Colar {
        marcadores_de_colagem: bool,
        enviar: String,
    },
    /// O texto vai como valor deste argumento de linha de comando.
    Argumento { argumento: String },
    /// O texto vai para este arquivo (`{dir}` vale).
    Arquivo { arquivo: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MandarPrompt {
    pub modo: ModoDePrompt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgumentoDeComando {
    Nenhum,
    Opcional,
    Obrigatorio,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comando {
    /// Sem a barra inicial.
    pub nome: String,
    pub descricao: String,
    pub argumento: ArgumentoDeComando,
    /// Como o argumento aparece na lista (`[instruções]`).
    pub dica: Option<String>,
    /// Valores fixos do argumento, quando o agente só aceita esses.
    pub valores: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comandos {
    /// Pasta de comandos do projeto, relativa ao diretório do agente (`.claude/commands`).
    pub pasta_do_projeto: Option<String>,
    pub lista: Vec<Comando>,
}

/// Mapeamento de eventos estruturados que o núcleo sabe ler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FonteDeEventos {
    /// Os hooks `Notification`, `PreToolUse`, `PostToolUse` e `Stop` do Claude Code.
    ClaudeCode,
}

impl FonteDeEventos {
    pub const NOMES: &'static [&'static str] = &["claude-code"];

    fn do_nome(nome: &str) -> Option<Self> {
        match nome {
            "claude-code" => Some(FonteDeEventos::ClaudeCode),
            _ => None,
        }
    }
}

/// Leitor de arquivo de sessão que o núcleo sabe ler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeitorDeSessao {
    ClaudeCode,
}

impl LeitorDeSessao {
    pub const NOMES: &'static [&'static str] = &["claude-code"];

    fn do_nome(nome: &str) -> Option<Self> {
        match nome {
            "claude-code" => Some(LeitorDeSessao::ClaudeCode),
            _ => None,
        }
    }
}

/// O que uma linha de tela que casa com o padrão afirma.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultadoDeTela {
    Trabalhando,
    Ocioso,
    Erro,
    EsperandoVoce(TipoPendencia),
}

#[derive(Clone, Debug)]
pub struct PadraoDeTela {
    pub texto: String,
    pub regex: Regex,
    pub resultado: ResultadoDeTela,
}

impl PartialEq for PadraoDeTela {
    fn eq(&self, outro: &Self) -> bool {
        self.texto == outro.texto && self.resultado == outro.resultado
    }
}

impl Eq for PadraoDeTela {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LerEstado {
    pub eventos: Option<FonteDeEventos>,
    pub arquivo_sessao: Option<LeitorDeSessao>,
    /// Em ordem de prioridade: o primeiro que casa vale.
    pub tela: Vec<PadraoDeTela>,
    pub linhas_de_tela: usize,
    pub janela_de_saida_s: Option<u32>,
    /// Saída de tela já prova que o agente está pronto (o caso do adaptador genérico).
    pub saida_prova_pronto: bool,
    /// Os padrões de tela foram conferidos contra o agente real. `false` é o que o arquivo diz quando só se inferiu.
    pub padroes_verificados: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrecoPorModelo {
    /// O preço vale para o modelo cujo nome começa com isto.
    pub modelo_prefixo: String,
    /// US$ por milhão de tokens.
    pub entrada: f64,
    pub saida: f64,
    pub cache_leitura: f64,
    pub cache_escrita: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Custo {
    pub leitor: LeitorDeSessao,
    /// Tamanho da janela de contexto, para a porcentagem de uso; sem ele só se informa o uso absoluto.
    pub janela_de_contexto: Option<u64>,
    pub precos: Vec<PrecoPorModelo>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RespostaDePermissao {
    pub sim: String,
    pub nao: String,
    pub sempre: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RespostaDePergunta {
    /// Teclas para escolher a opção; `{numero}` vale o número de 1 em diante. `None` quando só se responde com texto.
    pub opcao: Option<String>,
    /// Teclas para texto livre; `{texto}` vale o texto.
    pub texto: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RespostaDePlano {
    pub aprovar: String,
    pub recusar: String,
    pub mudar: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Responder {
    pub permissao: Option<RespostaDePermissao>,
    pub pergunta: Option<RespostaDePergunta>,
    pub plano: Option<RespostaDePlano>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Adaptador {
    pub identidade: Identidade,
    pub iniciar: Iniciar,
    pub prompt: Option<MandarPrompt>,
    pub comandos: Option<Comandos>,
    pub estado: Option<LerEstado>,
    pub responder: Option<Responder>,
    pub custo: Option<Custo>,
}

impl Adaptador {
    /// Lê e valida o texto de um arquivo de adaptador. `arquivo` é o nome do arquivo (`codex.toml`); o `id` tem de ser
    /// o nome sem a extensão.
    pub fn carregar(arquivo: &str, texto: &str) -> Result<Adaptador, ErroDeCarga> {
        let fonte = Fonte { arquivo, texto };
        if texto.len() > TAMANHO_MAXIMO_DO_ARQUIVO {
            return Err(fonte.erro(
                None,
                CodigoDeCarga::ValorInvalido,
                format!("arquivo maior que {} bytes", TAMANHO_MAXIMO_DO_ARQUIVO),
            ));
        }
        let documento = ImDocument::parse(texto).map_err(|e| {
            let motivo = e.message().to_owned();
            fonte.erro(e.span(), CodigoDeCarga::Sintaxe, format!("TOML inválido: {motivo}"))
        })?;
        let contrato = ler_versao(&fonte, &documento)?;
        let estrito = contrato <= VERSAO_DO_CONTRATO;
        let mut raiz = Tabela::raiz(&fonte, documento.as_table(), estrito);

        let identidade = ler_identidade(&mut raiz, contrato, arquivo)?;
        let iniciar = ler_iniciar(&mut raiz)?;
        let prompt = raiz.tabela_opc("prompt")?.map(ler_prompt).transpose()?;
        let comandos = raiz.tabela_opc("comandos")?.map(ler_comandos).transpose()?;
        let estado = raiz.tabela_opc("estado")?.map(ler_estado).transpose()?;
        let responder = raiz.tabela_opc("responder")?.map(ler_responder).transpose()?;
        let custo = raiz.tabela_opc("custo")?.map(ler_custo).transpose()?;
        raiz.fechar()?;
        Ok(Adaptador {
            identidade,
            iniciar,
            prompt,
            comandos,
            estado,
            responder,
            custo,
        })
    }

    /// A configuração da máquina de estados que este adaptador pede.
    pub fn config_da_maquina(&self) -> ConfigDaMaquina {
        let estado = self.estado.as_ref();
        ConfigDaMaquina {
            janela_de_saida_ms: estado
                .and_then(|e| e.janela_de_saida_s)
                .map_or(JANELA_DE_SAIDA_PADRAO_MS, |s| i64::from(s) * 1000),
            prazo_de_pronto_ms: self.iniciar.prazo_pronto_s.map(|s| i64::from(s) * 1000),
            saida_prova_pronto: estado.is_some_and(|e| e.saida_prova_pronto),
        }
    }
}

fn ler_versao(fonte: &Fonte<'_>, documento: &ImDocument<&str>) -> Result<u32, ErroDeCarga> {
    let item = documento
        .get("identidade")
        .and_then(|i| i.as_table_like())
        .and_then(|t| t.get("contrato"));
    let Some(item) = item else {
        return Err(fonte.erro(
            None,
            CodigoDeCarga::VersaoInvalida,
            "falta `identidade.contrato` (a versão do contrato, hoje 1)".to_owned(),
        ));
    };
    match item.as_integer() {
        Some(n) if n >= 1 && n <= i64::from(u32::MAX) => Ok(n as u32),
        _ => Err(fonte.erro(
            item.span(),
            CodigoDeCarga::VersaoInvalida,
            "`identidade.contrato` deve ser um inteiro a partir de 1".to_owned(),
        )),
    }
}

fn valor_invalido(t: &Tabela<'_>, lido: &Lido<String>, detalhe: String) -> ErroDeCarga {
    t.erro(lido.trecho.clone(), CodigoDeCarga::ValorInvalido, detalhe)
}

fn id_valido(id: &str) -> bool {
    let mut chars = id.chars();
    let primeiro_ok = chars.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    primeiro_ok
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn ler_identidade(raiz: &mut Tabela<'_>, contrato: u32, arquivo: &str) -> Result<Identidade, ErroDeCarga> {
    let mut t = raiz.tabela("identidade")?;
    let id = t.texto("id")?;
    if !id_valido(&id.valor) {
        return Err(valor_invalido(
            &t,
            &id,
            format!(
                "`identidade.id` \"{}\" deve ter letras minúsculas, dígitos, `-` ou `_` e até 64 caracteres",
                id.valor
            ),
        ));
    }
    let esperado = arquivo.strip_suffix(".toml").unwrap_or(arquivo);
    let esperado = esperado.rsplit_once(':').map_or(esperado, |(_, nome)| nome);
    if id.valor != esperado {
        return Err(t.erro(
            id.trecho.clone(),
            CodigoDeCarga::IdDiferenteDoArquivo,
            format!(
                "`identidade.id` é \"{}\" e o arquivo se chama \"{esperado}\": os dois têm de ser iguais",
                id.valor
            ),
        ));
    }
    let nome = t.texto("nome")?;
    if nome.valor.trim().is_empty() || nome.valor.chars().any(char::is_control) {
        return Err(valor_invalido(&t, &nome, "`identidade.nome` vazio ou com caractere de controle".to_owned()));
    }
    let icone = t.texto_opc("icone")?.map(|l| l.valor);
    t.inteiro_opc("contrato")?;
    t.fechar()?;
    Ok(Identidade {
        id: id.valor,
        nome: nome.valor,
        icone,
        contrato,
    })
}

/// Confere os `{marcadores}` de um texto contra os permitidos. `{{` e `}}` são chaves literais.
fn conferir_marcadores(texto: &str, permitidos: &[&str]) -> Result<(), String> {
    let mut resto = texto;
    while let Some(posicao) = resto.find(['{', '}']) {
        let (antes, depois) = resto.split_at(posicao);
        let _ = antes;
        if let Some(r) = depois.strip_prefix("{{").or_else(|| depois.strip_prefix("}}")) {
            resto = r;
            continue;
        }
        let Some(aberto) = depois.strip_prefix('{') else {
            return Err("`}` solta (para chave literal escreva `}}`)".to_owned());
        };
        let Some(fim) = aberto.find('}') else {
            return Err("`{` sem o `}` que fecha (para chave literal escreva `{{`)".to_owned());
        };
        let nome = &aberto[..fim];
        if !permitidos.contains(&nome) {
            return Err(format!(
                "marcador `{{{nome}}}` desconhecido; aqui valem: {}",
                permitidos
                    .iter()
                    .map(|p| format!("{{{p}}}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        resto = &aberto[fim + 1..];
    }
    Ok(())
}

fn texto_com_marcadores(
    t: &Tabela<'_>,
    lido: Lido<String>,
    campo: &str,
    permitidos: &[&str],
) -> Result<String, ErroDeCarga> {
    conferir_marcadores(&lido.valor, permitidos)
        .map_err(|motivo| t.erro(lido.trecho.clone(), CodigoDeCarga::MarcadorDesconhecido, format!("`{campo}`: {motivo}")))?;
    Ok(lido.valor)
}

fn lista_com_marcadores(
    t: &Tabela<'_>,
    lista: Vec<Lido<String>>,
    campo: &str,
    permitidos: &[&str],
) -> Result<Vec<String>, ErroDeCarga> {
    lista
        .into_iter()
        .map(|l| texto_com_marcadores(t, l, campo, permitidos))
        .collect()
}

fn nome_de_variavel_valido(nome: &str) -> bool {
    let mut chars = nome.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn ler_iniciar(raiz: &mut Tabela<'_>) -> Result<Iniciar, ErroDeCarga> {
    let mut t = raiz.tabela("iniciar")?;
    let basicos = [MARCADOR_PROMPT_INICIAL, MARCADOR_DIR];
    let comando = t.texto("comando")?;
    if comando.valor.trim().is_empty() {
        return Err(valor_invalido(&t, &comando, "`iniciar.comando` vazio".to_owned()));
    }
    let comando = texto_com_marcadores(&t, comando, "iniciar.comando", &basicos)?;
    let argumentos = match t.lista_de_textos_opc("argumentos")? {
        Some(l) => lista_com_marcadores(&t, l, "iniciar.argumentos", &basicos)?,
        None => Vec::new(),
    };
    let mut ambiente = Vec::new();
    for nome in t.lista_de_textos_opc("ambiente")?.unwrap_or_default() {
        if !nome_de_variavel_valido(&nome.valor) {
            return Err(valor_invalido(
                &t,
                &nome,
                "`iniciar.ambiente` guarda o nome da variável, nunca o valor".to_owned(),
            ));
        }
        ambiente.push(nome.valor);
    }
    let diretorio = match t.texto_opc("diretorio")? {
        Some(l) => Some(texto_com_marcadores(&t, l, "iniciar.diretorio", &[MARCADOR_DIR])?),
        None => None,
    };
    let com_sessao = [MARCADOR_PROMPT_INICIAL, MARCADOR_DIR, MARCADOR_SESSAO];
    let retomar = match t.lista_de_textos_opc("retomar")? {
        Some(l) => Some(lista_com_marcadores(&t, l, "iniciar.retomar", &com_sessao)?),
        None => None,
    };
    let prazo_pronto_s = match t.inteiro_opc("prazo_pronto_s")? {
        Some(l) if (1..=PRAZO_PRONTO_MAXIMO_S).contains(&l.valor) => Some(l.valor as u32),
        Some(l) => {
            return Err(t.erro(
                l.trecho,
                CodigoDeCarga::ValorInvalido,
                format!("`iniciar.prazo_pronto_s` deve ficar entre 1 e {PRAZO_PRONTO_MAXIMO_S}"),
            ));
        }
        None => None,
    };
    t.fechar()?;
    Ok(Iniciar {
        comando,
        argumentos,
        ambiente,
        diretorio,
        retomar,
        prazo_pronto_s,
    })
}

fn ler_prompt(mut t: Tabela<'_>) -> Result<MandarPrompt, ErroDeCarga> {
    let modo = t.texto("modo")?;
    let modo = match modo.valor.as_str() {
        "colar" => {
            let marcadores_de_colagem = t.booleano_opc("marcadores_de_colagem")?.unwrap_or(true);
            let enviar = t.texto_opc("enviar")?.map_or_else(|| "\r".to_owned(), |l| l.valor);
            ModoDePrompt::Colar {
                marcadores_de_colagem,
                enviar,
            }
        }
        "argumento" => ModoDePrompt::Argumento {
            argumento: t.texto("argumento")?.valor,
        },
        "arquivo" => {
            let arquivo = t.texto("arquivo")?;
            ModoDePrompt::Arquivo {
                arquivo: texto_com_marcadores(&t, arquivo, "prompt.arquivo", &[MARCADOR_DIR])?,
            }
        }
        outro => {
            return Err(valor_invalido(
                &t,
                &modo,
                format!("`prompt.modo` \"{outro}\" desconhecido; vale colar, argumento ou arquivo"),
            ));
        }
    };
    t.fechar()?;
    Ok(MandarPrompt { modo })
}

fn nome_de_comando_valido(nome: &str) -> bool {
    !nome.is_empty()
        && nome.len() <= 64
        && nome
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))
}

fn ler_comandos(mut t: Tabela<'_>) -> Result<Comandos, ErroDeCarga> {
    let pasta_do_projeto = t.texto_opc("pasta")?.map(|l| l.valor);
    let mut lista: Vec<Comando> = Vec::new();
    for mut c in t.lista_de_tabelas("lista")? {
        let nome = c.texto("nome")?;
        if !nome_de_comando_valido(&nome.valor) {
            return Err(valor_invalido(
                &c,
                &nome,
                format!("`comandos.lista.nome` \"{}\" deve vir sem a barra, só com letras, dígitos, `-`, `_`, `:` e `.`", nome.valor),
            ));
        }
        if lista.iter().any(|existente| existente.nome == nome.valor) {
            return Err(valor_invalido(&c, &nome, format!("comando \"{}\" repetido", nome.valor)));
        }
        let descricao = c.texto("descricao")?.valor;
        let argumento = match c.texto_opc("argumento")? {
            None => ArgumentoDeComando::Nenhum,
            Some(l) => match l.valor.as_str() {
                "nenhum" => ArgumentoDeComando::Nenhum,
                "opcional" => ArgumentoDeComando::Opcional,
                "obrigatorio" => ArgumentoDeComando::Obrigatorio,
                outro => {
                    return Err(valor_invalido(
                        &c,
                        &l,
                        format!("`argumento` \"{outro}\" desconhecido; vale nenhum, opcional ou obrigatorio"),
                    ));
                }
            },
        };
        let dica = c.texto_opc("dica")?.map(|l| l.valor);
        let valores: Vec<String> = c
            .lista_de_textos_opc("valores")?
            .unwrap_or_default()
            .into_iter()
            .map(|l| l.valor)
            .collect();
        if !valores.is_empty() && argumento == ArgumentoDeComando::Nenhum {
            return Err(c.erro(
                None,
                CodigoDeCarga::ValorInvalido,
                format!("comando \"{}\" declara `valores` mas não aceita argumento", nome.valor),
            ));
        }
        c.fechar()?;
        lista.push(Comando {
            nome: nome.valor,
            descricao,
            argumento,
            dica,
            valores,
        });
    }
    t.fechar()?;
    Ok(Comandos {
        pasta_do_projeto,
        lista,
    })
}

fn compilar_padrao(t: &Tabela<'_>, lido: &Lido<String>) -> Result<Regex, ErroDeCarga> {
    let erro = |detalhe: String| t.erro(lido.trecho.clone(), CodigoDeCarga::PadraoInvalido, detalhe);
    if lido.valor.is_empty() {
        return Err(erro("`padrao` vazio".to_owned()));
    }
    if lido.valor.len() > TAMANHO_MAXIMO_DO_PADRAO {
        return Err(erro(format!(
            "`padrao` passa de {TAMANHO_MAXIMO_DO_PADRAO} caracteres"
        )));
    }
    RegexBuilder::new(&lido.valor)
        .size_limit(LIMITE_DE_MEMORIA_DO_PADRAO)
        .dfa_size_limit(LIMITE_DE_MEMORIA_DO_PADRAO)
        .build()
        .map_err(|e| erro(format!("expressão regular inválida: {e}")))
}

fn ler_padrao(mut p: Tabela<'_>) -> Result<PadraoDeTela, ErroDeCarga> {
    let texto = p.texto("padrao")?;
    let regex = compilar_padrao(&p, &texto)?;
    let resultado = p.texto("resultado")?;
    let resultado_lido = match resultado.valor.as_str() {
        "trabalhando" => ResultadoDeTela::Trabalhando,
        "ocioso" => ResultadoDeTela::Ocioso,
        "erro" => ResultadoDeTela::Erro,
        "permissao" => ResultadoDeTela::EsperandoVoce(TipoPendencia::Permissao),
        "pergunta" => ResultadoDeTela::EsperandoVoce(TipoPendencia::Pergunta),
        "plano" => ResultadoDeTela::EsperandoVoce(TipoPendencia::Plano),
        outro => {
            return Err(valor_invalido(
                &p,
                &resultado,
                format!(
                    "`resultado` \"{outro}\" desconhecido; vale trabalhando, ocioso, erro, permissao, pergunta ou plano"
                ),
            ));
        }
    };
    p.fechar()?;
    Ok(PadraoDeTela {
        texto: texto.valor,
        regex,
        resultado: resultado_lido,
    })
}

fn ler_estado(mut t: Tabela<'_>) -> Result<LerEstado, ErroDeCarga> {
    let eventos = match t.texto_opc("eventos")? {
        None => None,
        Some(l) => Some(FonteDeEventos::do_nome(&l.valor).ok_or_else(|| {
            valor_invalido(
                &t,
                &l,
                format!(
                    "`estado.eventos` \"{}\" desconhecido; valem: {}",
                    l.valor,
                    FonteDeEventos::NOMES.join(", ")
                ),
            )
        })?),
    };
    let arquivo_sessao = match t.texto_opc("arquivo_sessao")? {
        None => None,
        Some(l) => Some(LeitorDeSessao::do_nome(&l.valor).ok_or_else(|| {
            valor_invalido(
                &t,
                &l,
                format!(
                    "`estado.arquivo_sessao` \"{}\" desconhecido; valem: {}",
                    l.valor,
                    LeitorDeSessao::NOMES.join(", ")
                ),
            )
        })?),
    };
    let linhas_de_tela = match t.inteiro_opc("linhas_de_tela")? {
        None => LINHAS_DE_TELA_PADRAO,
        Some(l) if (1..=LINHAS_DE_TELA_MAXIMO as i64).contains(&l.valor) => l.valor as usize,
        Some(l) => {
            return Err(t.erro(
                l.trecho,
                CodigoDeCarga::ValorInvalido,
                format!("`estado.linhas_de_tela` deve ficar entre 1 e {LINHAS_DE_TELA_MAXIMO}"),
            ));
        }
    };
    let janela_de_saida_s = match t.inteiro_opc("janela_de_saida_s")? {
        None => None,
        Some(l) if (1..=3_600).contains(&l.valor) => Some(l.valor as u32),
        Some(l) => {
            return Err(t.erro(
                l.trecho,
                CodigoDeCarga::ValorInvalido,
                "`estado.janela_de_saida_s` deve ficar entre 1 e 3600".to_owned(),
            ));
        }
    };
    let saida_prova_pronto = t.booleano_opc("saida_prova_pronto")?.unwrap_or(false);
    let padroes_verificados = t.booleano_opc("padroes_verificados")?.unwrap_or(false);
    let mut tela = Vec::new();
    for p in t.lista_de_tabelas("tela")? {
        if tela.len() == PADROES_MAXIMOS {
            return Err(p.erro(
                None,
                CodigoDeCarga::ValorInvalido,
                format!("mais de {PADROES_MAXIMOS} padrões de tela"),
            ));
        }
        tela.push(ler_padrao(p)?);
    }
    t.fechar()?;
    Ok(LerEstado {
        eventos,
        arquivo_sessao,
        tela,
        linhas_de_tela,
        janela_de_saida_s,
        saida_prova_pronto,
        padroes_verificados,
    })
}

fn ler_responder(mut t: Tabela<'_>) -> Result<Responder, ErroDeCarga> {
    let permissao = match t.tabela_opc("permissao")? {
        None => None,
        Some(mut p) => {
            let sim = p.texto("sim")?.valor;
            let nao = p.texto("nao")?.valor;
            let sempre = p.texto_opc("sempre")?.map(|l| l.valor);
            p.fechar()?;
            Some(RespostaDePermissao { sim, nao, sempre })
        }
    };
    let pergunta = match t.tabela_opc("pergunta")? {
        None => None,
        Some(mut p) => {
            let opcao = match p.texto_opc("opcao")? {
                Some(l) => Some(texto_com_marcadores(&p, l, "responder.pergunta.opcao", &[MARCADOR_NUMERO])?),
                None => None,
            };
            let texto = p.texto("texto")?;
            let texto = texto_com_marcadores(&p, texto, "responder.pergunta.texto", &[MARCADOR_TEXTO])?;
            p.fechar()?;
            Some(RespostaDePergunta { opcao, texto })
        }
    };
    let plano = match t.tabela_opc("plano")? {
        None => None,
        Some(mut p) => {
            let aprovar = p.texto("aprovar")?.valor;
            let recusar = p.texto("recusar")?.valor;
            let mudar = p.texto("mudar")?;
            let mudar = texto_com_marcadores(&p, mudar, "responder.plano.mudar", &[MARCADOR_TEXTO])?;
            p.fechar()?;
            Some(RespostaDePlano {
                aprovar,
                recusar,
                mudar,
            })
        }
    };
    t.fechar()?;
    Ok(Responder {
        permissao,
        pergunta,
        plano,
    })
}

fn preco_nao_negativo(t: &Tabela<'_>, campo: &str, valor: Option<Lido<f64>>) -> Result<f64, ErroDeCarga> {
    match valor {
        None => Ok(0.0),
        Some(l) if l.valor.is_finite() && l.valor >= 0.0 => Ok(l.valor),
        Some(l) => Err(t.erro(
            l.trecho,
            CodigoDeCarga::ValorInvalido,
            format!("`{campo}` deve ser um número maior ou igual a zero"),
        )),
    }
}

fn ler_custo(mut t: Tabela<'_>) -> Result<Custo, ErroDeCarga> {
    let leitor = t.texto("leitor")?;
    let leitor = LeitorDeSessao::do_nome(&leitor.valor).ok_or_else(|| {
        valor_invalido(
            &t,
            &leitor,
            format!(
                "`custo.leitor` \"{}\" desconhecido; valem: {}",
                leitor.valor,
                LeitorDeSessao::NOMES.join(", ")
            ),
        )
    })?;
    let janela_de_contexto = match t.inteiro_opc("janela_de_contexto")? {
        None => None,
        Some(l) if l.valor > 0 => Some(l.valor as u64),
        Some(l) => {
            return Err(t.erro(
                l.trecho,
                CodigoDeCarga::ValorInvalido,
                "`custo.janela_de_contexto` deve ser maior que zero".to_owned(),
            ));
        }
    };
    let mut precos = Vec::new();
    for mut p in t.lista_de_tabelas("precos")? {
        let modelo_prefixo = p.texto("modelo")?.valor;
        let entrada = p.decimal_opc("entrada")?;
        let saida = p.decimal_opc("saida")?;
        let cache_leitura = p.decimal_opc("cache_leitura")?;
        let cache_escrita = p.decimal_opc("cache_escrita")?;
        let preco = PrecoPorModelo {
            modelo_prefixo,
            entrada: preco_nao_negativo(&p, "entrada", entrada)?,
            saida: preco_nao_negativo(&p, "saida", saida)?,
            cache_leitura: preco_nao_negativo(&p, "cache_leitura", cache_leitura)?,
            cache_escrita: preco_nao_negativo(&p, "cache_escrita", cache_escrita)?,
        };
        p.fechar()?;
        precos.push(preco);
    }
    t.fechar()?;
    Ok(Custo {
        leitor,
        janela_de_contexto,
        precos,
    })
}
