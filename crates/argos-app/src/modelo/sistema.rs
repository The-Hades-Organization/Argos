//! View-models do que vale para o app: barra de estado, faixa, vazio e trilho.

use super::decisao::Trecho;
use super::formato;
use argos_core::tr;
use argos_core::trf;

/// Supervisor visto pela barra.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Supervisor {
    Ligado,
    /// Não responde: "Supervisor desligado · reconectando", com a hora do último estado lido.
    Desligado {
        estado_de: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct BarraDeEstadoVm {
    pub supervisor: Supervisor,
    pub agentes: u32,
    /// O coordenador vivo, contado à parte ("11 agentes + coordenador").
    pub com_coordenador: bool,
    pub esperando: u32,
    pub custo_dia_usd: f64,
    pub custo_coordenador_usd: Option<f64>,
    /// Limite do custo do dia; acima dele o custo vai em `warn` com "acima de US$ 10,00".
    pub limite_usd: Option<f64>,
    /// "14h07".
    pub hora: String,
}

impl BarraDeEstadoVm {
    /// "11 agentes + coordenador · 4 esperando você".
    pub fn contagem(&self) -> String {
        let agentes = match self.agentes {
            1 => tr("1 agent", "1 agente").to_owned(),
            n => trf!("{n} agents", "{n} agentes"),
        };
        let mut s = if self.com_coordenador {
            trf!("{agentes} + coordinator", "{agentes} + coordenador")
        } else {
            agentes
        };
        if self.esperando > 0 {
            s.push_str(&trf!(
                " · {} waiting for you",
                " · {} esperando você",
                self.esperando
            ));
        }
        s
    }

    pub fn custo_alto(&self) -> bool {
        self.limite_usd.is_some_and(|l| self.custo_dia_usd > l)
    }

    /// "US$ 4,18 hoje · coordenador US$ 0,36" ou "US$ 12,40 hoje · acima de US$ 10,00".
    pub fn custo(&self) -> String {
        let mut s = trf!("{} today", "{} hoje", formato::custo(self.custo_dia_usd));
        match (
            self.custo_alto(),
            self.limite_usd,
            self.custo_coordenador_usd,
        ) {
            (true, Some(l), _) => {
                s.push_str(&trf!(" · above {}", " · acima de {}", formato::custo(l)))
            }
            (false, _, Some(c)) => s.push_str(&trf!(
                " · coordinator {}",
                " · coordenador {}",
                formato::custo(c)
            )),
            _ => {}
        }
        s
    }
}

/// Tom da faixa: info (recarga), sucesso (voltou), aviso (pela metade), erro (parou).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TomDaFaixa {
    Info,
    Sucesso,
    Aviso,
    Erro,
}

impl TomDaFaixa {
    /// Gravidade: a faixa mais grave ganha o lugar (uma por área).
    pub fn gravidade(self) -> u8 {
        match self {
            TomDaFaixa::Erro => 3,
            TomDaFaixa::Aviso => 2,
            TomDaFaixa::Info => 1,
            TomDaFaixa::Sucesso => 0,
        }
    }
}

/// Aviso de largura inteira no topo de uma área.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaixaVm {
    pub tom: TomDaFaixa,
    /// Primeira frase, em 600 ("Não carrega.").
    pub titulo: String,
    /// O resto: texto e caminhos (`Trecho::Id` vira `mono`).
    pub texto: Vec<Trecho>,
    /// Complemento em `text-muted`.
    pub complemento: Option<String>,
    /// Ação que resolve ("Abrir o arquivo na linha 14"); `Enter` com a faixa em foco faz.
    pub acao: Option<String>,
}

impl FaixaVm {
    pub fn new(tom: TomDaFaixa, titulo: impl Into<String>) -> Self {
        Self {
            tom,
            titulo: titulo.into(),
            texto: Vec::new(),
            complemento: None,
            acao: None,
        }
    }

    pub fn texto(mut self, texto: impl Into<String>) -> Self {
        self.texto.push(Trecho::Texto(texto.into()));
        self
    }

    pub fn caminho(mut self, caminho: impl Into<String>) -> Self {
        self.texto.push(Trecho::Id(caminho.into()));
        self
    }

    pub fn complemento(mut self, c: impl Into<String>) -> Self {
        self.complemento = Some(c.into());
        self
    }

    pub fn acao(mut self, a: impl Into<String>) -> Self {
        self.acao = Some(a.into());
        self
    }
}

/// Das faixas pendentes de uma área, a mais grave (a primeira em caso de empate).
pub fn faixa_da_area(faixas: &[FaixaVm]) -> Option<&FaixaVm> {
    faixas.iter().rev().max_by_key(|f| f.tom.gravidade())
}

/// Variante do Vazio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VazioVm {
    /// Na lista ou na coluna: tracejado, à esquerda, ação fantasma opcional.
    Lista {
        titulo: String,
        texto: String,
        acao: Option<String>,
    },
    /// Canvas, primeira vez: título de exibição, Recrutar e um exemplo de pedido ao coordenador.
    PrimeiraVez { exemplo: String },
    /// Canvas depois de uso ou janela estreita: título, uma frase e Recrutar.
    Enxuto {
        titulo: String,
        texto: String,
        /// Liga a frase ao Histórico ("Histórico").
        link: Option<String>,
    },
    /// Tela de falha: motivo, log com Copiar e Tentar de novo.
    Falha {
        titulo: String,
        texto: String,
        motivo: String,
        log: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn barra() -> BarraDeEstadoVm {
        BarraDeEstadoVm {
            supervisor: Supervisor::Ligado,
            agentes: 11,
            com_coordenador: true,
            esperando: 4,
            custo_dia_usd: 4.18,
            custo_coordenador_usd: Some(0.36),
            limite_usd: Some(10.0),
            hora: "14h07".into(),
        }
    }

    #[test]
    fn contagem_e_custo_da_barra() {
        let b = barra();
        assert_eq!(b.contagem(), "11 agentes + coordenador · 4 esperando você");
        assert_eq!(b.custo(), "US$ 4,18 hoje · coordenador US$ 0,36");
        assert!(!b.custo_alto());
    }

    #[test]
    fn custo_alto_mostra_o_limite() {
        let mut b = barra();
        b.custo_dia_usd = 12.4;
        assert!(b.custo_alto());
        assert_eq!(b.custo(), "US$ 12,40 hoje · acima de US$ 10,00");
    }

    #[test]
    fn faixa_mais_grave_ganha_o_lugar() {
        let f = vec![
            FaixaVm::new(TomDaFaixa::Info, "Recarregado."),
            FaixaVm::new(TomDaFaixa::Erro, "Não carrega."),
            FaixaVm::new(TomDaFaixa::Aviso, "Escrito para o contrato 2."),
        ];
        assert_eq!(faixa_da_area(&f).unwrap().titulo, "Não carrega.");
        assert!(faixa_da_area(&[]).is_none());
    }
}
