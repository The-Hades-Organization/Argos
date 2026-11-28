//! Leitura tipada do TOML com a linha de cada campo. O `toml_edit` guarda a posição de cada chave e valor; o leitor a
//! carrega para o erro dizer a linha, e lembra quais chaves foram lidas para achar as desconhecidas.

use std::ops::Range;

use toml_edit::{Item, Key, TableLike, Value};

use super::erro::{CodigoDeCarga, ErroDeCarga};

/// O texto lido e o nome pelo qual o erro o cita.
pub(crate) struct Fonte<'a> {
    pub arquivo: &'a str,
    pub texto: &'a str,
}

impl Fonte<'_> {
    pub fn linha(&self, trecho: Option<Range<usize>>) -> Option<usize> {
        let inicio = trecho?.start.min(self.texto.len());
        let quebras = self.texto.as_bytes()[..inicio]
            .iter()
            .filter(|b| **b == b'\n')
            .count();
        Some(quebras + 1)
    }

    pub fn erro(
        &self,
        trecho: Option<Range<usize>>,
        codigo: CodigoDeCarga,
        detalhe: String,
    ) -> ErroDeCarga {
        ErroDeCarga {
            arquivo: self.arquivo.to_owned(),
            linha: self.linha(trecho),
            codigo,
            detalhe,
        }
    }
}

/// Um valor lido com o trecho do texto onde ele está.
#[derive(Clone, Debug)]
pub(crate) struct Lido<T> {
    pub valor: T,
    pub trecho: Option<Range<usize>>,
}

pub(crate) struct Tabela<'a> {
    fonte: &'a Fonte<'a>,
    tabela: &'a dyn TableLike,
    caminho: String,
    trecho: Option<Range<usize>>,
    estrito: bool,
    lidas: Vec<String>,
}

fn nome_do_tipo(item: &Item) -> &'static str {
    match item {
        Item::None => "nada",
        Item::Value(Value::String(_)) => "texto",
        Item::Value(Value::Integer(_)) => "inteiro",
        Item::Value(Value::Float(_)) => "decimal",
        Item::Value(Value::Boolean(_)) => "booleano",
        Item::Value(Value::Datetime(_)) => "data",
        Item::Value(Value::Array(_)) => "lista",
        Item::Value(Value::InlineTable(_)) | Item::Table(_) => "tabela",
        Item::ArrayOfTables(_) => "lista de tabelas",
    }
}

fn como_tabela(item: &Item) -> Option<&dyn TableLike> {
    item.as_table_like()
}

impl<'a> Tabela<'a> {
    pub fn raiz(fonte: &'a Fonte<'a>, tabela: &'a dyn TableLike, estrito: bool) -> Self {
        Self {
            fonte,
            tabela,
            caminho: String::new(),
            trecho: None,
            estrito,
            lidas: Vec::new(),
        }
    }

    fn caminho_de(&self, chave: &str) -> String {
        if self.caminho.is_empty() {
            chave.to_owned()
        } else {
            format!("{}.{}", self.caminho, chave)
        }
    }

    pub fn erro(&self, trecho: Option<Range<usize>>, codigo: CodigoDeCarga, detalhe: String) -> ErroDeCarga {
        self.fonte.erro(trecho.or_else(|| self.trecho.clone()), codigo, detalhe)
    }

    fn achar(&mut self, chave: &str) -> Option<(&'a Key, &'a Item)> {
        self.lidas.push(chave.to_owned());
        self.tabela.get_key_value(chave)
    }

    fn tipo_errado(&self, chave: &str, item: &Item, esperado: &str) -> ErroDeCarga {
        self.erro(
            item.span(),
            CodigoDeCarga::TipoInvalido,
            format!(
                "`{}` deve ser {esperado}, e veio {}",
                self.caminho_de(chave),
                nome_do_tipo(item)
            ),
        )
    }

    pub fn ausente(&self, chave: &str) -> ErroDeCarga {
        self.erro(
            None,
            CodigoDeCarga::CampoAusente,
            format!("falta o campo obrigatório `{}`", self.caminho_de(chave)),
        )
    }

    pub fn texto_opc(&mut self, chave: &str) -> Result<Option<Lido<String>>, ErroDeCarga> {
        let Some((_, item)) = self.achar(chave) else {
            return Ok(None);
        };
        match item.as_str() {
            Some(s) => Ok(Some(Lido {
                valor: s.to_owned(),
                trecho: item.span(),
            })),
            None => Err(self.tipo_errado(chave, item, "texto")),
        }
    }

    pub fn texto(&mut self, chave: &str) -> Result<Lido<String>, ErroDeCarga> {
        self.texto_opc(chave)?.ok_or_else(|| self.ausente(chave))
    }

    pub fn inteiro_opc(&mut self, chave: &str) -> Result<Option<Lido<i64>>, ErroDeCarga> {
        let Some((_, item)) = self.achar(chave) else {
            return Ok(None);
        };
        match item.as_integer() {
            Some(n) => Ok(Some(Lido {
                valor: n,
                trecho: item.span(),
            })),
            None => Err(self.tipo_errado(chave, item, "inteiro")),
        }
    }

    /// Aceita decimal ou inteiro.
    pub fn decimal_opc(&mut self, chave: &str) -> Result<Option<Lido<f64>>, ErroDeCarga> {
        let Some((_, item)) = self.achar(chave) else {
            return Ok(None);
        };
        let valor = item.as_float().or_else(|| item.as_integer().map(|n| n as f64));
        match valor {
            Some(n) => Ok(Some(Lido {
                valor: n,
                trecho: item.span(),
            })),
            None => Err(self.tipo_errado(chave, item, "número")),
        }
    }

    pub fn booleano_opc(&mut self, chave: &str) -> Result<Option<bool>, ErroDeCarga> {
        let Some((_, item)) = self.achar(chave) else {
            return Ok(None);
        };
        match item.as_bool() {
            Some(b) => Ok(Some(b)),
            None => Err(self.tipo_errado(chave, item, "verdadeiro ou falso")),
        }
    }

    pub fn lista_de_textos_opc(&mut self, chave: &str) -> Result<Option<Vec<Lido<String>>>, ErroDeCarga> {
        let Some((_, item)) = self.achar(chave) else {
            return Ok(None);
        };
        let Some(lista) = item.as_array() else {
            return Err(self.tipo_errado(chave, item, "lista de textos"));
        };
        let mut saida = Vec::with_capacity(lista.len());
        for valor in lista {
            match valor.as_str() {
                Some(s) => saida.push(Lido {
                    valor: s.to_owned(),
                    trecho: valor.span(),
                }),
                None => {
                    return Err(self.erro(
                        valor.span(),
                        CodigoDeCarga::TipoInvalido,
                        format!("`{}` só aceita textos na lista", self.caminho_de(chave)),
                    ));
                }
            }
        }
        Ok(Some(saida))
    }

    fn filha(&self, chave: &str, item: &'a Item, tabela: &'a dyn TableLike) -> Tabela<'a> {
        Tabela {
            fonte: self.fonte,
            tabela,
            caminho: self.caminho_de(chave),
            trecho: item.span(),
            estrito: self.estrito,
            lidas: Vec::new(),
        }
    }

    pub fn tabela_opc(&mut self, chave: &str) -> Result<Option<Tabela<'a>>, ErroDeCarga> {
        let Some((_, item)) = self.achar(chave) else {
            return Ok(None);
        };
        match como_tabela(item) {
            Some(t) => Ok(Some(self.filha(chave, item, t))),
            None => Err(self.tipo_errado(chave, item, "tabela")),
        }
    }

    pub fn tabela(&mut self, chave: &str) -> Result<Tabela<'a>, ErroDeCarga> {
        self.tabela_opc(chave)?.ok_or_else(|| self.ausente(chave))
    }

    /// Lista de tabelas (`[[chave]]`); ausente é lista vazia.
    pub fn lista_de_tabelas(&mut self, chave: &str) -> Result<Vec<Tabela<'a>>, ErroDeCarga> {
        let Some((_, item)) = self.achar(chave) else {
            return Ok(Vec::new());
        };
        let mut saida = Vec::new();
        match item {
            Item::ArrayOfTables(lista) => {
                for t in lista.iter() {
                    saida.push(Tabela {
                        fonte: self.fonte,
                        tabela: t,
                        caminho: self.caminho_de(chave),
                        trecho: t.span(),
                        estrito: self.estrito,
                        lidas: Vec::new(),
                    });
                }
            }
            Item::Value(Value::Array(lista)) => {
                for valor in lista {
                    let Some(t) = valor.as_inline_table() else {
                        return Err(self.tipo_errado(chave, item, "lista de tabelas"));
                    };
                    saida.push(Tabela {
                        fonte: self.fonte,
                        tabela: t,
                        caminho: self.caminho_de(chave),
                        trecho: valor.span(),
                        estrito: self.estrito,
                        lidas: Vec::new(),
                    });
                }
            }
            _ => return Err(self.tipo_errado(chave, item, "lista de tabelas")),
        }
        Ok(saida)
    }

    /// Acaba a leitura da tabela: no contrato que este leitor conhece, chave não lida é erro; num contrato mais novo
    /// é campo que só a versão nova entende, e passa.
    pub fn fechar(self) -> Result<(), ErroDeCarga> {
        if !self.estrito {
            return Ok(());
        }
        for (chave, item) in self.tabela.iter() {
            if !self.lidas.iter().any(|l| l == chave) {
                let trecho = self.tabela.get_key_value(chave).and_then(|(k, _)| k.span()).or_else(|| item.span());
                return Err(self.erro(
                    trecho,
                    CodigoDeCarga::CampoDesconhecido,
                    format!(
                        "campo desconhecido `{}` no contrato desta versão",
                        self.caminho_de(chave)
                    ),
                ));
            }
        }
        Ok(())
    }
}
