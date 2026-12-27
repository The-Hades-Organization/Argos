//! View-model da lista de comandos (slash commands do agente) e o filtro dela.

use argos_core::trf;

/// Argumento de um comando.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Argumento {
    /// Nome sem colchetes ("modelo").
    pub nome: String,
    pub obrigatorio: bool,
    /// Valores declarados pelo adaptador (os modelos de `/model`).
    pub valores: Vec<String>,
    /// Valor atual, marcado "atual".
    pub atual: Option<String>,
}

impl Argumento {
    /// `[opcional]` ou `<obrigatório>`.
    pub fn assinatura(&self) -> String {
        if self.obrigatorio {
            format!("<{}>", self.nome)
        } else {
            format!("[{}]", self.nome)
        }
    }
}

/// Um comando declarado pelo adaptador ou pela pasta de comandos do projeto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comando {
    /// Nome sem a barra ("compact").
    pub nome: String,
    pub descricao: String,
    pub argumento: Option<Argumento>,
    /// Veio da pasta de comandos do projeto (grupo à parte).
    pub do_projeto: bool,
}

impl Comando {
    pub fn new(nome: impl Into<String>, descricao: impl Into<String>) -> Self {
        Self {
            nome: nome.into(),
            descricao: descricao.into(),
            argumento: None,
            do_projeto: false,
        }
    }

    pub fn argumento(mut self, nome: &str, obrigatorio: bool) -> Self {
        self.argumento = Some(Argumento {
            nome: nome.to_owned(),
            obrigatorio,
            valores: Vec::new(),
            atual: None,
        });
        self
    }

    pub fn valores(mut self, valores: &[&str], atual: Option<&str>) -> Self {
        if let Some(a) = &mut self.argumento {
            a.valores = valores.iter().map(|v| (*v).to_owned()).collect();
            a.atual = atual.map(str::to_owned);
        }
        self
    }

    pub fn do_projeto(mut self) -> Self {
        self.do_projeto = true;
        self
    }
}

/// Filtra pelo nome (a descrição não filtra): quem começa com o texto vem primeiro, na ordem do adaptador; depois
/// quem o contém no meio. Devolve índices em `comandos`. Sem diferença de maiúsculas.
pub fn filtrar(comandos: &[Comando], consulta: &str) -> Vec<usize> {
    let q = consulta.trim_start_matches('/').to_lowercase();
    if q.is_empty() {
        return (0..comandos.len()).collect();
    }
    let nomes: Vec<String> = comandos.iter().map(|c| c.nome.to_lowercase()).collect();
    let mut v: Vec<usize> = (0..comandos.len())
        .filter(|&i| nomes[i].starts_with(&q))
        .collect();
    v.extend((0..comandos.len()).filter(|&i| !nomes[i].starts_with(&q) && nomes[i].contains(&q)));
    v
}

/// A lista abre só quando o campo começa com `/` e ainda não tem espaço depois do nome.
pub fn abre_lista(texto_do_campo: &str) -> bool {
    texto_do_campo.starts_with('/') && !texto_do_campo.contains(char::is_whitespace)
}

/// O que a lista mostra.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConteudoDaLista {
    /// Itens filtrados (índices em `comandos`), com o escolhido.
    Itens {
        visiveis: Vec<usize>,
        escolhido: usize,
    },
    /// Comando completado que leva argumento: a assinatura e, se houver, os valores (com o escolhido).
    Assinatura { comando: usize, escolhido: usize },
    /// Nenhum comando com o texto.
    SemResultado { consulta: String },
    /// Tipo que não declara comandos.
    SemComandos,
}

/// Lista de comandos de um tipo de agente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListaDeComandosVm {
    /// "claude-code".
    pub tipo: String,
    pub comandos: Vec<Comando>,
    /// Pasta dos comandos do projeto (".claude/commands").
    pub pasta_do_projeto: Option<String>,
    /// Arquivo de comando do projeto inválido ("release-notes.md sem descrição; ficou fora da lista").
    pub erro_do_projeto: Option<String>,
    pub conteudo: ConteudoDaLista,
}

impl ListaDeComandosVm {
    /// "4 de 20".
    pub fn contagem(&self) -> String {
        let n = match &self.conteudo {
            ConteudoDaLista::Itens { visiveis, .. } => visiveis.len(),
            ConteudoDaLista::SemResultado { .. } => 0,
            _ => self.comandos.len(),
        };
        trf!("{n} of {}", "{n} de {}", self.comandos.len())
    }

    /// Monta a lista para o texto do campo.
    pub fn para_texto(
        tipo: &str,
        comandos: Vec<Comando>,
        pasta_do_projeto: Option<String>,
        texto: &str,
    ) -> Self {
        let conteudo = if comandos.is_empty() {
            ConteudoDaLista::SemComandos
        } else {
            let v = filtrar(&comandos, texto);
            if v.is_empty() {
                ConteudoDaLista::SemResultado {
                    consulta: texto.to_owned(),
                }
            } else {
                ConteudoDaLista::Itens {
                    visiveis: v,
                    escolhido: 0,
                }
            }
        };
        Self {
            tipo: tipo.to_owned(),
            comandos,
            pasta_do_projeto,
            erro_do_projeto: None,
            conteudo,
        }
    }
}

/// Quantos itens ficam à vista antes de rolar por dentro.
pub const ITENS_A_VISTA: usize = 8;

#[cfg(test)]
mod tests {
    use super::*;

    fn lista() -> Vec<Comando> {
        [
            "compact", "clear", "model", "context", "cost", "config", "review", "mcp",
        ]
        .iter()
        .map(|n| Comando::new(*n, "x"))
        .collect()
    }

    #[test]
    fn quem_comeca_vem_primeiro_e_depois_quem_contem() {
        let c = lista();
        let nomes: Vec<&str> = filtrar(&c, "/co")
            .iter()
            .map(|&i| c[i].nome.as_str())
            .collect();
        assert_eq!(nomes, ["compact", "context", "cost", "config"]);
        let nomes: Vec<&str> = filtrar(&c, "/e")
            .iter()
            .map(|&i| c[i].nome.as_str())
            .collect();
        assert_eq!(nomes[0], "clear");
        assert!(nomes.contains(&"review"));
    }

    #[test]
    fn descricao_nao_filtra() {
        let c = vec![Comando::new("clear", "começa uma conversa")];
        assert!(filtrar(&c, "conversa").is_empty());
    }

    #[test]
    fn barra_sozinha_mostra_tudo_e_lista_abre_so_no_comeco() {
        assert_eq!(filtrar(&lista(), "/").len(), 8);
        assert!(abre_lista("/co"));
        assert!(!abre_lista("texto /co"));
        assert!(!abre_lista("/model sonnet"));
    }

    #[test]
    fn contagem_e_estados_da_lista() {
        let l = ListaDeComandosVm::para_texto("claude-code", lista(), None, "/co");
        assert_eq!(l.contagem(), "4 de 8");
        let l = ListaDeComandosVm::para_texto("claude-code", lista(), None, "/deploy");
        assert!(matches!(l.conteudo, ConteudoDaLista::SemResultado { .. }));
        assert_eq!(l.contagem(), "0 de 8");
        let l = ListaDeComandosVm::para_texto("shell", vec![], None, "/");
        assert_eq!(l.conteudo, ConteudoDaLista::SemComandos);
    }

    #[test]
    fn assinatura_do_argumento() {
        let c = Comando::new("model", "Troca o modelo").argumento("modelo", false);
        assert_eq!(c.argumento.unwrap().assinatura(), "[modelo]");
        let c = Comando::new("add-dir", "x").argumento("caminho", true);
        assert_eq!(c.argumento.unwrap().assinatura(), "<caminho>");
    }
}
