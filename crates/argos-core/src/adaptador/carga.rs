//! Carga estrita do arquivo de adaptador: todo erro sai com linha e coluna, e nada cai num padrão em silêncio.

use crate::lang::tr;
use crate::trf;
use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use toml::de::{DeTable, DeValue};

use super::contrato::{Adaptador, CONTRATO_ATUAL, ConfirmarTroca, RefEnv, parece_segredo};
use crate::estado::TipoPendencia;

/// Por que um arquivo de adaptador não carregou.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErroCarga {
    /// Arquivo, quando veio de um.
    pub arquivo: Option<PathBuf>,
    /// Linha (1 em diante), quando dá para apontar.
    pub linha: Option<usize>,
    /// Coluna (1 em diante, em caracteres).
    pub coluna: Option<usize>,
    /// O que está errado, em pt-BR.
    pub mensagem: String,
}

impl ErroCarga {
    fn novo(mensagem: impl Into<String>, texto: &str, span: Option<Range<usize>>) -> ErroCarga {
        let (linha, coluna) = match span {
            Some(r) => {
                let (l, c) = linha_coluna(texto, r.start);
                (Some(l), Some(c))
            }
            None => (None, None),
        };
        ErroCarga {
            arquivo: None,
            linha,
            coluna,
            mensagem: mensagem.into(),
        }
    }

    /// O mesmo erro, apontando o arquivo.
    pub fn no_arquivo(mut self, arquivo: &Path) -> ErroCarga {
        self.arquivo = Some(arquivo.to_path_buf());
        self
    }
}

impl fmt::Display for ErroCarga {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(a) = &self.arquivo {
            write!(f, "{}:", a.display())?;
        }
        if let (Some(l), Some(c)) = (self.linha, self.coluna) {
            write!(f, "{l}:{c}: ")?;
        } else if self.arquivo.is_some() {
            f.write_str(" ")?;
        }
        f.write_str(&self.mensagem)
    }
}

impl std::error::Error for ErroCarga {}

/// Linha e coluna (1 em diante) de um deslocamento em bytes.
pub fn linha_coluna(texto: &str, byte: usize) -> (usize, usize) {
    let byte = byte.min(texto.len());
    let antes = &texto[..texto.floor_char_boundary(byte)];
    let linha = antes.matches('\n').count() + 1;
    let inicio = antes.rfind('\n').map_or(0, |i| i + 1);
    (linha, antes[inicio..].chars().count() + 1)
}

/// Um trecho do caminho até um campo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trecho {
    Chave(String),
    Indice(usize),
}

fn caminho_texto(c: &[Trecho]) -> String {
    let mut s = String::new();
    for t in c {
        match t {
            Trecho::Chave(k) => {
                if !s.is_empty() {
                    s.push('.');
                }
                s.push_str(k);
            }
            Trecho::Indice(i) => s.push_str(&format!("[{i}]")),
        }
    }
    s
}

fn caminho_de(p: &serde_ignored::Path<'_>, out: &mut Vec<Trecho>) {
    use serde_ignored::Path as P;
    match p {
        P::Root => {}
        P::Seq { parent, index } => {
            caminho_de(parent, out);
            out.push(Trecho::Indice(*index));
        }
        P::Map { parent, key } => {
            caminho_de(parent, out);
            out.push(Trecho::Chave(key.clone()));
        }
        P::Some { parent } | P::NewtypeStruct { parent } | P::NewtypeVariant { parent } => {
            caminho_de(parent, out)
        }
    }
}

/// Posição de um campo no documento: a chave quando é o último trecho, senão o valor.
pub fn posicao(texto: &str, caminho: &[Trecho]) -> Option<Range<usize>> {
    let doc = DeTable::parse(texto).ok()?;
    let mut tabela: &DeTable<'_> = doc.get_ref();
    let mut valor: Option<&toml::Spanned<DeValue<'_>>> = None;
    let mut ultimo = None;
    for (i, t) in caminho.iter().enumerate() {
        if let Some(v) = valor {
            match (v.get_ref(), t) {
                (DeValue::Table(tb), Trecho::Chave(_)) => tabela = tb,
                (DeValue::Array(arr), Trecho::Indice(n)) => {
                    let item = arr.get(*n)?;
                    valor = Some(item);
                    ultimo = Some(item.span());
                    continue;
                }
                _ => return ultimo,
            }
        }
        let Trecho::Chave(k) = t else {
            return ultimo;
        };
        let (chave, v) = tabela
            .iter()
            .find(|(chave, _)| chave.get_ref().as_ref() == k)?;
        ultimo = Some(if i + 1 == caminho.len() {
            chave.span()
        } else {
            v.span()
        });
        valor = Some(v);
    }
    ultimo
}

fn traduzir(msg: &str) -> String {
    let msg = msg.trim();
    if let Some(r) = msg.strip_prefix("missing field ") {
        return trf!("the field {r} is missing", "falta o campo {r}");
    }
    if let Some(r) = msg.strip_prefix("unknown variant ") {
        let r = r.replacen(", expected one of ", tr("; accepted: ", "; aceitos: "), 1);
        let r = r.replacen(", expected ", tr("; accepted: ", "; aceito: "), 1);
        return trf!("value not accepted: {r}", "valor não aceito: {r}");
    }
    if let Some(r) = msg.strip_prefix("unknown field ") {
        let r = r.split(", expected").next().unwrap_or(r);
        return trf!("unknown field {r}", "campo desconhecido {r}");
    }
    if let Some(r) = msg.strip_prefix("invalid type: ") {
        let r = r.replacen(", expected ", tr("; expected ", "; esperava "), 1);
        return trf!("invalid type: {r}", "tipo inválido: {r}");
    }
    if let Some(r) = msg.strip_prefix("invalid value: ") {
        let r = r.replacen(", expected ", tr("; expected ", "; esperava "), 1);
        return trf!("invalid value: {r}", "valor inválido: {r}");
    }
    msg.to_owned()
}

fn erro_toml(e: &toml::de::Error, texto: &str) -> ErroCarga {
    ErroCarga::novo(traduzir(e.message()), texto, e.span())
}

#[derive(Deserialize)]
struct SoContrato {
    contrato: Option<toml::Value>,
}

/// Carrega um adaptador a partir do texto TOML.
///
/// Regras: `contrato` obrigatório e inteiro positivo; campo desconhecido é erro quando `contrato` não passa do
/// atual (versão maior é tolerada e o que não se conhece é ignorado); valores conferidos (moldes, teclas, regex,
/// ids, referências de ambiente) e regras entre campos.
pub fn carregar(texto: &str) -> Result<Adaptador, ErroCarga> {
    let adaptador: Adaptador = toml_estrito(texto, CONTRATO_ATUAL)?;
    validar(&adaptador, texto)?;
    Ok(adaptador)
}

/// Lê TOML com o campo `contrato` na raiz, do jeito estrito do Argos: `contrato` inteiro a partir de 1; campo
/// desconhecido é erro enquanto `contrato <= atual` e ignorado em versão maior; erros com posição. Serve ao
/// adaptador e ao manifesto de squad.
pub fn toml_estrito<T: serde::de::DeserializeOwned>(
    texto: &str,
    atual: u32,
) -> Result<T, ErroCarga> {
    let cabeca: SoContrato = toml::from_str(texto).map_err(|e| erro_toml(&e, texto))?;
    let versao = match cabeca.contrato {
        None => {
            return Err(ErroCarga::novo(
                tr(
                    "the field `contrato` is missing",
                    "falta o campo `contrato`",
                ),
                texto,
                None,
            ));
        }
        Some(toml::Value::Integer(n)) if n >= 1 => n as u64,
        Some(_) => {
            return Err(ErroCarga::novo(
                tr(
                    "`contrato` has to be an integer from 1 on",
                    "`contrato` precisa ser um inteiro a partir de 1",
                ),
                texto,
                posicao(texto, &[Trecho::Chave("contrato".into())]),
            ));
        }
    };
    let mut ignorados: Vec<Vec<Trecho>> = Vec::new();
    let de = toml::de::Deserializer::parse(texto).map_err(|e| erro_toml(&e, texto))?;
    let valor: T = serde_ignored::deserialize(de, |p| {
        let mut c = Vec::new();
        caminho_de(&p, &mut c);
        ignorados.push(c);
    })
    .map_err(|e| erro_toml(&e, texto))?;
    if versao <= u64::from(atual)
        && let Some(c) = ignorados.first()
    {
        return Err(ErroCarga::novo(
            trf!(
                "unknown field `{}`",
                "campo desconhecido `{}`",
                caminho_texto(c)
            ),
            texto,
            posicao(texto, c),
        ));
    }
    Ok(valor)
}

/// Erro com a posição de um campo (ou sem posição, se o campo não aparece no texto).
pub fn erro_em(texto: &str, caminho: &[Trecho], mensagem: impl Into<String>) -> ErroCarga {
    ErroCarga::novo(mensagem, texto, posicao(texto, caminho))
}

/// Carrega do arquivo; o erro aponta o arquivo.
pub fn carregar_arquivo(caminho: &Path) -> Result<Adaptador, ErroCarga> {
    let texto = std::fs::read_to_string(caminho).map_err(|e| ErroCarga {
        arquivo: Some(caminho.to_path_buf()),
        linha: None,
        coluna: None,
        mensagem: trf!(
            "could not read the file: {e}",
            "não deu para ler o arquivo: {e}"
        ),
    })?;
    carregar(&texto).map_err(|e| e.no_arquivo(caminho))
}

fn chave(caminho: &[&str]) -> Vec<Trecho> {
    caminho.iter().map(|k| Trecho::Chave((*k).into())).collect()
}

fn validar(a: &Adaptador, texto: &str) -> Result<(), ErroCarga> {
    let erro = |msg: String, c: Vec<Trecho>| ErroCarga::novo(msg, texto, posicao(texto, &c));
    if a.identidade.nome.trim().is_empty() {
        return Err(erro(
            tr("`identidade.nome` is empty", "`identidade.nome` vazio").into(),
            chave(&["identidade", "nome"]),
        ));
    }
    if a.iniciar.programa.trim().is_empty() {
        return Err(erro(
            tr("`iniciar.programa` is empty", "`iniciar.programa` vazio").into(),
            chave(&["iniciar", "programa"]),
        ));
    }
    if a.iniciar.prazo_pronto_s == 0 {
        return Err(erro(
            tr(
                "`iniciar.prazo_pronto_s` has to be greater than zero",
                "`iniciar.prazo_pronto_s` precisa ser maior que zero",
            )
            .into(),
            chave(&["iniciar", "prazo_pronto_s"]),
        ));
    }
    for (nome, r) in &a.iniciar.env {
        if let RefEnv::Fixo(_) = r
            && parece_segredo(nome)
        {
            return Err(erro(
                trf!(
                    "`{nome}` looks like a secret: use `{{ de = \"{nome}\" }}`, never the value in the file",
                    "`{nome}` parece segredo: use `{{ de = \"{nome}\" }}`, nunca o valor no arquivo"
                ),
                chave(&["iniciar", "env", nome]),
            ));
        }
    }
    if let Some(c) = &a.comandos {
        let mut vistos = std::collections::BTreeSet::new();
        for (i, cmd) in c.nativos.iter().enumerate() {
            if !vistos.insert(cmd.nome.0.as_str()) {
                return Err(ErroCarga::novo(
                    trf!(
                        "the command `/{}` is repeated",
                        "comando `/{}` repetido",
                        cmd.nome.0
                    ),
                    texto,
                    posicao(
                        texto,
                        &[
                            Trecho::Chave("comandos".into()),
                            Trecho::Chave("nativos".into()),
                            Trecho::Indice(i),
                            Trecho::Chave("nome".into()),
                        ],
                    ),
                ));
            }
        }
    }
    for (i, p) in a.ler_estado.tela.iter().enumerate() {
        let lugar = |campo: &str| {
            vec![
                Trecho::Chave("ler_estado".into()),
                Trecho::Chave("tela".into()),
                Trecho::Indice(i),
                Trecho::Chave(campo.into()),
            ]
        };
        let esperando = p.estado == super::contrato::EstadoTela::Esperando;
        if esperando != p.pendencia.is_some() {
            return Err(erro(
                tr(
                    "`pendencia` goes with `estado = \"esperando\"`, and only with it",
                    "`pendencia` vai junto com `estado = \"esperando\"`, e só com ele",
                )
                .into(),
                lugar("estado"),
            ));
        }
        let nomes: Vec<&str> = p
            .opcoes
            .as_ref()
            .map(|o| o.0.capture_names().flatten().collect())
            .unwrap_or_default();
        if p.opcoes.is_some() && !nomes.contains(&"rotulo") {
            return Err(erro(
                tr(
                    "`opcoes` needs the group `(?P<rotulo>…)` (and, optional, `n` and `marca`)",
                    "`opcoes` precisa do grupo `(?P<rotulo>…)` (e, opcionais, `n` e `marca`)",
                )
                .into(),
                lugar("opcoes"),
            ));
        }
        if p.menu {
            if p.pendencia != Some(TipoPendencia::Pergunta) || !nomes.contains(&"marca") {
                return Err(erro(
                    tr(
                        "`menu = true` is for `pendencia = \"pergunta\"` with `opcoes` that has the group \
                         `(?P<marca>…)` (the option under the cursor)",
                        "`menu = true` vale para `pendencia = \"pergunta\"` com `opcoes` que tenha o grupo \
                         `(?P<marca>…)` (a opção sob o cursor)",
                    )
                    .into(),
                    lugar("menu"),
                ));
            }
            let declarado = a
                .responder
                .as_ref()
                .and_then(|r| r.pergunta.as_ref())
                .is_some_and(|q| q.menu.is_some());
            if !declarado {
                return Err(erro(
                    tr(
                        "`menu = true` needs `[responder.pergunta.menu]` (the cursor keys)",
                        "`menu = true` precisa de `[responder.pergunta.menu]` (as teclas do cursor)",
                    )
                    .into(),
                    lugar("menu"),
                ));
            }
        }
        if p.recomendada.is_some() && p.opcoes.is_none() {
            return Err(erro(
                tr(
                    "`recomendada` picks among the `opcoes`; declare `opcoes` too",
                    "`recomendada` escolhe entre as `opcoes`; declare `opcoes` também",
                )
                .into(),
                lugar("recomendada"),
            ));
        }
        if p.linhas == 0 {
            return Err(erro(
                tr(
                    "`linhas` has to be greater than zero",
                    "`linhas` precisa ser maior que zero",
                )
                .into(),
                lugar("linhas"),
            ));
        }
    }
    if let Some(t) = &a.trocar_modelo {
        if t.prazo_s == 0 {
            return Err(erro(
                tr(
                    "`trocar_modelo.prazo_s` has to be greater than zero",
                    "`trocar_modelo.prazo_s` precisa ser maior que zero",
                )
                .into(),
                chave(&["trocar_modelo", "prazo_s"]),
            ));
        }
        let tem_leitor = a.ler_estado.sessao.is_some() || a.custo_contexto.is_some();
        if t.confirmar == ConfirmarTroca::Sessao && !tem_leitor {
            return Err(erro(
                tr("`confirmar.por = \"sessao\"` needs a session file (`ler_estado.sessao` or `custo_contexto`)", "`confirmar.por = \"sessao\"` pede um arquivo de sessão (`ler_estado.sessao` ou `custo_contexto`)")
                    .into(),
                chave(&["trocar_modelo", "confirmar"]),
            ));
        }
        if matches!(t.pedir, super::contrato::PedirTroca::Retomar)
            && (a.iniciar.argumentos_modelo.is_empty()
                || a.iniciar
                    .sessao
                    .as_ref()
                    .is_none_or(|s| s.retomar.is_empty()))
        {
            return Err(erro(
                tr("`pedir.modo = \"retomar\"` needs `iniciar.argumentos_modelo` and `iniciar.sessao.retomar`", "`pedir.modo = \"retomar\"` pede `iniciar.argumentos_modelo` e `iniciar.sessao.retomar`").into(),
                chave(&["trocar_modelo", "pedir"]),
            ));
        }
        if a.modelos_troca().is_empty() {
            return Err(erro(
                tr(
                    "`trocar_modelo` has no models: declare `modelos` here or in `iniciar`",
                    "`trocar_modelo` sem modelos: declare `modelos` aqui ou em `iniciar`",
                )
                .into(),
                chave(&["trocar_modelo"]),
            ));
        }
    }
    if let Some(c) = &a.custo_contexto
        && c.arquivo.is_none()
        && a.ler_estado.sessao.is_none()
    {
        return Err(erro(
            tr(
                "`custo_contexto` has no file: declare `arquivo` or `ler_estado.sessao`",
                "`custo_contexto` sem arquivo: declare `arquivo` ou `ler_estado.sessao`",
            )
            .into(),
            chave(&["custo_contexto"]),
        ));
    }
    if let (Some(c), Some(s)) = (&a.custo_contexto, &a.ler_estado.sessao)
        && c.arquivo.is_none()
        && c.leitor != s.leitor
    {
        return Err(erro(
            tr("`custo_contexto.leitor` differs from `ler_estado.sessao.leitor`: declare `arquivo`", "`custo_contexto.leitor` difere de `ler_estado.sessao.leitor`: declare `arquivo`")
                .into(),
            chave(&["custo_contexto", "leitor"]),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMO: &str = r#"contrato = 1

[identidade]
id = "teste"
nome = "Teste"

[iniciar]
programa = "sh"
"#;

    #[test]
    fn minimo_carrega_com_padroes() {
        let a = carregar(MINIMO).unwrap();
        assert_eq!(a.id(), "teste");
        assert_eq!(a.iniciar.prazo_pronto_s, 120);
        assert_eq!(a.ler_estado.saida_trabalhando_s, 3);
        assert!(a.trocar_modelo.is_none());
        assert_eq!(
            a.motivo_sem_troca(),
            Some("O adaptador não declara como trocar o modelo")
        );
    }

    #[test]
    fn falta_contrato_ou_identidade() {
        let e = carregar("[identidade]\nid='x'\nnome='X'\n[iniciar]\nprograma='sh'\n").unwrap_err();
        assert!(e.mensagem.contains("contrato"), "{e}");
        let e = carregar("contrato = 1\n[iniciar]\nprograma='sh'\n").unwrap_err();
        assert!(e.mensagem.contains("identidade"), "{e}");
        let e = carregar("contrato = 0\n").unwrap_err();
        assert_eq!(e.linha, Some(1));
    }

    #[test]
    fn campo_desconhecido_aponta_linha_e_coluna() {
        let t = format!("{MINIMO}argumentoz = [\"x\"]\n");
        let e = carregar(&t).unwrap_err();
        assert_eq!(e.mensagem, "campo desconhecido `iniciar.argumentoz`");
        assert_eq!((e.linha, e.coluna), (Some(9), Some(1)));
    }

    #[test]
    fn versao_maior_tolera_campo_novo() {
        let t = format!("{MINIMO}argumentoz = [\"x\"]\n").replace("contrato = 1", "contrato = 2");
        assert!(carregar(&t).is_ok());
    }

    #[test]
    fn valor_invalido_aponta_o_valor() {
        let t = format!("{MINIMO}argumentos = [\"--x\", \"{{nada}}\"]\n");
        let e = carregar(&t).unwrap_err();
        assert!(e.mensagem.contains("{nada}"), "{e}");
        assert_eq!(e.linha, Some(9));
        let t = format!("{MINIMO}\n[[ler_estado.tela]]\nestado = \"ocioso\"\nregex = \"(\"\n");
        let e = carregar(&t).unwrap_err();
        assert!(e.mensagem.contains("expressão regular"), "{e}");
        assert_eq!(e.linha, Some(12));
    }

    #[test]
    fn variante_desconhecida_traduz() {
        let t = format!("{MINIMO}\n[mandar_prompt]\nmodo = \"telepatia\"\n");
        let e = carregar(&t).unwrap_err();
        assert!(e.mensagem.starts_with("valor não aceito"), "{e}");
        assert!(e.linha.is_some());
    }

    #[test]
    fn campo_desconhecido_dentro_de_parte_com_modo() {
        let t = format!("{MINIMO}\n[mandar_prompt]\nmodo = \"colar\"\nenviarr = \"x\"\n");
        let e = carregar(&t).unwrap_err();
        assert!(e.mensagem.contains("enviarr"), "{e}");
        assert!(e.linha.is_some());
    }

    #[test]
    fn segredo_fixo_e_recusado() {
        let t = format!("{MINIMO}\n[iniciar.env]\nOPENAI_API_KEY = {{ fixo = \"sk-1\" }}\n");
        let e = carregar(&t).unwrap_err();
        assert!(e.mensagem.contains("parece segredo"), "{e}");
        assert_eq!(e.linha, Some(11));
        let t =
            format!("{MINIMO}\n[iniciar.env]\nOPENAI_API_KEY = {{ de = \"OPENAI_API_KEY\" }}\n");
        assert!(carregar(&t).is_ok());
    }

    #[test]
    fn comando_repetido_e_pendencia_sem_esperando() {
        let t = format!(
            "{MINIMO}\n[[comandos.nativos]]\nnome = \"a\"\ndescricao = \"x\"\n[[comandos.nativos]]\nnome = \"a\"\ndescricao = \"y\"\n"
        );
        let e = carregar(&t).unwrap_err();
        assert!(e.mensagem.contains("repetido"), "{e}");
        assert_eq!(e.linha, Some(14));
        let t = format!(
            "{MINIMO}\n[[ler_estado.tela]]\nestado = \"ocioso\"\npendencia = \"permissao\"\nregex = \"x\"\n"
        );
        assert!(carregar(&t).is_err());
    }

    #[test]
    fn troca_por_sessao_pede_leitor() {
        let t = format!(
            "{MINIMO}modelos = [\"a\"]\n\n[trocar_modelo]\npedir = {{ modo = \"comando\", comando = \"/model {{modelo}}\" }}\nconfirmar = {{ por = \"sessao\" }}\n"
        );
        let e = carregar(&t).unwrap_err();
        assert!(e.mensagem.contains("arquivo de sessão"), "{e}");
        let t = t.replace("por = \\\"sessao\\\"", "").replace(
            "confirmar = { por = \"sessao\" }",
            "confirmar = { por = \"tela\", regex = \"Set model to\" }",
        );
        let a = carregar(&t).unwrap();
        assert!(a.motivo_sem_troca().is_none());
        assert_eq!(a.modelos_troca(), ["a".to_string()]);
    }

    #[test]
    fn display_com_arquivo() {
        let e = carregar("contrato = 1\nx = ")
            .unwrap_err()
            .no_arquivo(Path::new("/a/b.toml"));
        assert!(e.to_string().starts_with("/a/b.toml:"), "{e}");
    }

    #[test]
    fn linha_coluna_conta_caracteres() {
        assert_eq!(linha_coluna("ab\ncé d", 7), (2, 4));
    }
}
