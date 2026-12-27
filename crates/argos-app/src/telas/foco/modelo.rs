//! O foco de um agente, sem gpui: o que a fonte entrega do agente, o que o dono lembra (linha e pendência
//! recolhidas), a busca na saída, o dispensar com 5 s para desfazer e a troca de modelo com prazo.

use argos_core::tr;
use argos_core::trf;
use std::time::{Duration, Instant};

use crate::modelo::{DecisaoVm, DetalhesVm, EstadoDoAgente, LinhaDaSessaoVm, LinhaDeTerminal};

/// O que a troca de modelo oferece para este agente (parte 8 do contrato de adaptador).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrocaOferecida {
    /// Modelos do adaptador, na ordem dele.
    pub modelos: Vec<String>,
    /// Modelo em uso ("claude-sonnet-4-5"), marcado no menu.
    pub atual: Option<String>,
    /// Prazo da confirmação, em segundos (o adaptador declara; 20 s por padrão).
    pub prazo_s: u64,
    /// O adaptador não declara a troca: o botão fica desabilitado com este motivo.
    pub motivo_sem_troca: Option<String>,
}

/// Um agente aberto no foco, como a fonte entrega.
#[derive(Clone, Debug, PartialEq)]
pub struct AgenteEmFoco {
    pub id: String,
    pub nome: String,
    pub tipo: String,
    pub projeto: Option<String>,
    pub estado: EstadoDoAgente,
    pub sessao: LinhaDaSessaoVm,
    pub detalhes: DetalhesVm,
    /// A pendência atual, encaixada no pé do terminal.
    pub pendencia: Option<DecisaoVm>,
    /// Saída do terminal (até a tela de verdade do terminal entrar).
    pub linhas: Vec<LinhaDeTerminal>,
    /// Linhas na rolagem inteira ("4 812 linhas").
    pub total_linhas: u64,
    /// A rolagem passou do limite e as primeiras foram descartadas.
    pub descartadas: Option<u64>,
    /// O coordenador também abre em foco: sem Dispensar e sem squad.
    pub coordenador: bool,
    /// Motivo e hora do fim ("dispensado pela CLI", "14h52"), com o foco aberto.
    pub encerrado: Option<(String, String)>,
    /// Erro do agente: o motivo e a última linha, no pé.
    pub erro: Option<(String, String)>,
    /// O adaptador sabe retomar a sessão ("Recrutar de novo" usa a mesma).
    pub retoma: bool,
    /// O supervisor não responde: só leitura até reconectar.
    pub reconectando: bool,
    pub troca: TrocaOferecida,
}

impl AgenteEmFoco {
    pub fn new(id: &str, nome: &str, tipo: &str, estado: EstadoDoAgente) -> Self {
        Self {
            id: id.to_owned(),
            nome: nome.to_owned(),
            tipo: tipo.to_owned(),
            projeto: None,
            estado,
            sessao: LinhaDaSessaoVm::default(),
            detalhes: DetalhesVm::default(),
            pendencia: None,
            linhas: Vec::new(),
            total_linhas: 0,
            descartadas: None,
            coordenador: false,
            encerrado: None,
            erro: None,
            retoma: false,
            reconectando: false,
            troca: TrocaOferecida::default(),
        }
    }

    /// "claude-code · Hades-Core".
    pub fn tipo_e_projeto(&self) -> String {
        match &self.projeto {
            Some(p) => format!("{} · {p}", self.tipo),
            None => self.tipo.clone(),
        }
    }

    /// Aceita digitação (prompt, terminal): vivo e com o supervisor respondendo.
    pub fn aceita_digitacao(&self) -> bool {
        self.encerrado.is_none() && !self.reconectando
    }

    /// Por que "Trocar modelo" não abre, se for o caso.
    pub fn motivo_sem_troca(&self) -> Option<String> {
        if self.encerrado.is_some() {
            Some(tr("The agent ended", "O agente encerrou").to_owned())
        } else if self.reconectando {
            Some(
                tr(
                    "The supervisor does not respond",
                    "O supervisor não responde",
                )
                .to_owned(),
            )
        } else if let Some(m) = &self.troca.motivo_sem_troca {
            Some(m.clone())
        } else if self.troca.modelos.len() < 2 {
            Some(
                tr(
                    "The adapter declares a single model",
                    "O adaptador declara um modelo só",
                )
                .to_owned(),
            )
        } else {
            None
        }
    }
}

/// "4 812", com espaço de milhar (como no terminal do desenho).
pub fn milhar(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

/// "4 812 linhas · no fim".
pub fn contagem_de_linhas(total: u64, no_fim: bool) -> String {
    let l = if total == 1 {
        tr("line", "linha")
    } else {
        tr("lines", "linhas")
    };
    if no_fim {
        trf!("{} {l} · at the end", "{} {l} · no fim", milhar(total))
    } else {
        trf!(
            "{} {l} · scrolled up",
            "{} {l} · rolado para cima",
            milhar(total)
        )
    }
}

/// Um achado da busca: linha e trecho em bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Achado {
    pub linha: usize,
    pub inicio: usize,
    pub fim: usize,
}

/// Busca na saída (`/` com o teclado fora do terminal).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Busca {
    pub consulta: String,
    pub achados: Vec<Achado>,
    /// Índice do achado atual (o que tem o fio).
    pub atual: usize,
}

impl Busca {
    /// Procura sem maiúsculas na rolagem inteira; o atual vai ao último achado (o mais perto do fim).
    pub fn procurar(&mut self, linhas: &[LinhaDeTerminal], consulta: &str) {
        self.consulta = consulta.to_owned();
        self.achados.clear();
        let q = consulta.to_lowercase();
        if !q.is_empty() {
            for (i, l) in linhas.iter().enumerate() {
                let baixa = l.texto.to_lowercase();
                // Só casa onde a minúscula tem o mesmo tamanho (ASCII e acentos comuns).
                if baixa.len() != l.texto.len() {
                    continue;
                }
                let mut de = 0;
                while let Some(p) = baixa[de..].find(&q) {
                    let inicio = de + p;
                    self.achados.push(Achado {
                        linha: i,
                        inicio,
                        fim: inicio + q.len(),
                    });
                    de = inicio + q.len().max(1);
                }
            }
        }
        self.atual = self.achados.len().saturating_sub(1);
    }

    /// `Enter`: o próximo achado para cima (de baixo para cima, dando a volta).
    pub fn proximo(&mut self) {
        let n = self.achados.len();
        if n > 0 {
            self.atual = (self.atual + n - 1) % n;
        }
    }

    /// "3 de 41"; "0 de 0" sem achado.
    pub fn contador(&self) -> String {
        if self.achados.is_empty() {
            tr("0 of 0", "0 de 0").to_owned()
        } else {
            // Conta de cima para baixo, como o dono lê.
            trf!("{} of {}", "{} de {}", self.atual + 1, self.achados.len())
        }
    }

    pub fn achado_atual(&self) -> Option<Achado> {
        self.achados.get(self.atual).copied()
    }
}

/// Dispensar com 5 s para desfazer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dispensa {
    pub agente: String,
    pub nome: String,
    pub desde: Instant,
}

impl Dispensa {
    pub const PRAZO: Duration = crate::tema::medidas::movimento::DESFAZER;

    /// Segundos inteiros que faltam, arredondados para cima ("encerra em 4 s").
    pub fn restante_s(&self, agora: Instant) -> u64 {
        let passou = agora.saturating_duration_since(self.desde);
        let falta = Self::PRAZO.saturating_sub(passou);
        falta.as_millis().div_ceil(1000) as u64
    }

    pub fn venceu(&self, agora: Instant) -> bool {
        agora.saturating_duration_since(self.desde) >= Self::PRAZO
    }

    /// "autor dispensado · encerra em 4 s".
    pub fn texto(&self, agora: Instant) -> String {
        trf!(
            "{} dismissed · ends in {} s",
            "{} dispensado · encerra em {} s",
            self.nome,
            self.restante_s(agora).max(1)
        )
    }
}

/// A troca de modelo de um agente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Troca {
    /// Menu aberto, com o realce no índice dado.
    Menu { realce: usize },
    /// Pedida; espera a confirmação até o prazo.
    Trocando {
        agente: String,
        modelo: String,
        desde: Instant,
        prazo: Duration,
    },
    /// Não confirmou no prazo: aviso, o agente segue no modelo antigo.
    NaoConfirmou {
        agente: String,
        modelo: String,
        anterior: Option<String>,
    },
}

impl Troca {
    /// Segundos que faltam do prazo de quem está trocando.
    pub fn restante_s(&self, agora: Instant) -> Option<u64> {
        match self {
            Troca::Trocando { desde, prazo, .. } => {
                let falta = prazo.saturating_sub(agora.saturating_duration_since(*desde));
                Some(falta.as_millis().div_ceil(1000) as u64)
            }
            _ => None,
        }
    }

    /// Passou do prazo sem confirmar: vira aviso.
    pub fn conferir_prazo(&mut self, agora: Instant, anterior: Option<String>) -> bool {
        if let Troca::Trocando {
            agente,
            modelo,
            desde,
            prazo,
        } = self
            && agora.saturating_duration_since(*desde) >= *prazo
        {
            *self = Troca::NaoConfirmou {
                agente: agente.clone(),
                modelo: modelo.clone(),
                anterior,
            };
            return true;
        }
        false
    }
}

/// O que o foco lembra para todos os agentes (gravado em `preferencias.json`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lembrado {
    pub sessao_recolhida: bool,
    pub pendencia_recolhida: bool,
}

impl Lembrado {
    const SESSAO: &str = "foco_sessao_recolhida";
    const PENDENCIA: &str = "foco_pendencia_recolhida";

    /// Lê das preferências; chave que falta vale `false`.
    pub fn de_json(v: &serde_json::Value) -> Self {
        let b = |k: &str| {
            v.get(k)
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
        };
        Self {
            sessao_recolhida: b(Self::SESSAO),
            pendencia_recolhida: b(Self::PENDENCIA),
        }
    }

    /// Escreve por cima das preferências, sem mexer nas outras chaves.
    pub fn no_json(self, v: &mut serde_json::Value) {
        if !v.is_object() {
            *v = serde_json::Value::Object(Default::default());
        }
        if let Some(o) = v.as_object_mut() {
            o.insert(Self::SESSAO.into(), self.sessao_recolhida.into());
            o.insert(Self::PENDENCIA.into(), self.pendencia_recolhida.into());
        }
    }
}

/// Posição do agente na fila de quem espera: "1 de 4 esperando".
pub fn posicao_na_fila(fila: &[String], agente: &str) -> Option<String> {
    let i = fila.iter().position(|a| a == agente)?;
    Some(trf!(
        "{} of {} waiting",
        "{} de {} esperando",
        i + 1,
        fila.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelo::Estado;

    #[test]
    fn milhar_com_espaco_fino() {
        assert_eq!(milhar(812), "812");
        assert_eq!(milhar(4812), "4\u{202f}812");
        assert_eq!(milhar(10_000), "10\u{202f}000");
        assert_eq!(contagem_de_linhas(1, true), "1 linha · no fim");
        assert_eq!(
            contagem_de_linhas(10_000, false),
            "10\u{202f}000 linhas · rolado para cima"
        );
    }

    fn linhas(v: &[&str]) -> Vec<LinhaDeTerminal> {
        v.iter().map(|s| LinhaDeTerminal::new(*s)).collect()
    }

    #[test]
    fn busca_acha_todos_e_anda_para_cima_dando_a_volta() {
        let l = linhas(&["test Concorrencia::a", "nada", "concorrencia concorrencia"]);
        let mut b = Busca::default();
        b.procurar(&l, "concorrencia");
        assert_eq!(b.achados.len(), 3);
        assert_eq!(b.contador(), "3 de 3");
        assert_eq!(
            b.achado_atual(),
            Some(Achado {
                linha: 2,
                inicio: 13,
                fim: 25
            })
        );
        b.proximo();
        assert_eq!(b.contador(), "2 de 3");
        b.proximo();
        b.proximo();
        assert_eq!(b.contador(), "3 de 3");
        b.procurar(&l, "zzz");
        assert_eq!(b.contador(), "0 de 0");
        assert_eq!(b.achado_atual(), None);
    }

    #[test]
    fn dispensa_conta_para_baixo_e_vence_em_5_s() {
        let t0 = Instant::now();
        let d = Dispensa {
            agente: "a".into(),
            nome: "autor".into(),
            desde: t0,
        };
        assert_eq!(d.restante_s(t0), 5);
        assert_eq!(
            d.texto(t0 + Duration::from_millis(1200)),
            "autor dispensado · encerra em 4 s"
        );
        assert!(!d.venceu(t0 + Duration::from_millis(4999)));
        assert!(d.venceu(t0 + Duration::from_secs(5)));
    }

    #[test]
    fn troca_que_nao_confirma_no_prazo_vira_aviso() {
        let t0 = Instant::now();
        let mut t = Troca::Trocando {
            agente: "a".into(),
            modelo: "opus".into(),
            desde: t0,
            prazo: Duration::from_secs(20),
        };
        assert_eq!(t.restante_s(t0 + Duration::from_secs(8)), Some(12));
        assert!(!t.conferir_prazo(t0 + Duration::from_secs(19), None));
        assert!(t.conferir_prazo(t0 + Duration::from_secs(20), Some("sonnet".into())));
        assert_eq!(
            t,
            Troca::NaoConfirmou {
                agente: "a".into(),
                modelo: "opus".into(),
                anterior: Some("sonnet".into())
            }
        );
    }

    #[test]
    fn trocar_modelo_desabilita_com_o_motivo() {
        let mut a = AgenteEmFoco::new(
            "a",
            "autor",
            "claude-code",
            EstadoDoAgente::new(Estado::Trabalhando),
        );
        a.troca.motivo_sem_troca = Some("O adaptador não declara como trocar o modelo".into());
        assert_eq!(
            a.motivo_sem_troca().as_deref(),
            Some("O adaptador não declara como trocar o modelo")
        );
        a.troca.motivo_sem_troca = None;
        a.troca.modelos = vec!["sonnet".into(), "opus".into()];
        assert_eq!(a.motivo_sem_troca(), None);
        a.encerrado = Some(("dispensado".into(), "14h52".into()));
        assert_eq!(a.motivo_sem_troca().as_deref(), Some("O agente encerrou"));
        assert!(!a.aceita_digitacao());
    }

    #[test]
    fn lembrado_preserva_as_outras_chaves() {
        let mut v = serde_json::json!({"tema": "claro"});
        let l = Lembrado {
            sessao_recolhida: true,
            pendencia_recolhida: false,
        };
        l.no_json(&mut v);
        assert_eq!(v["tema"], "claro");
        assert_eq!(Lembrado::de_json(&v), l);
        assert_eq!(
            Lembrado::de_json(&serde_json::json!(null)),
            Lembrado::default()
        );
    }

    #[test]
    fn posicao_na_fila_conta_do_um() {
        let f = vec!["autor".to_owned(), "diario-v2".to_owned()];
        assert_eq!(
            posicao_na_fila(&f, "diario-v2").as_deref(),
            Some("2 de 2 esperando")
        );
        assert_eq!(posicao_na_fila(&f, "x"), None);
    }

    #[test]
    fn tipo_e_projeto() {
        let mut a = AgenteEmFoco::new(
            "a",
            "autor",
            "claude-code",
            EstadoDoAgente::new(Estado::Ocioso),
        );
        assert_eq!(a.tipo_e_projeto(), "claude-code");
        a.projeto = Some("Hades-Core".into());
        assert_eq!(a.tipo_e_projeto(), "claude-code · Hades-Core");
    }
}
