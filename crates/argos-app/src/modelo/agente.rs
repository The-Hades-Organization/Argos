//! View-models do agente: estado, contexto e o nó do canvas.

use super::formato;
use crate::tema::medida::CONTEXTO_QUASE_CHEIO;
use argos_core::tr;
use argos_core::trf;

/// Os seis estados do agente.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Estado {
    Iniciando,
    Trabalhando,
    Ocioso,
    EsperandoVoce,
    Erro,
    Encerrado,
}

impl Estado {
    pub const TODOS: [Estado; 6] = [
        Estado::Iniciando,
        Estado::Trabalhando,
        Estado::Ocioso,
        Estado::EsperandoVoce,
        Estado::Erro,
        Estado::Encerrado,
    ];

    /// A palavra do estado.
    pub fn palavra(self) -> &'static str {
        match self {
            Estado::Iniciando => tr("Starting", "Iniciando"),
            Estado::Trabalhando => tr("Working", "Trabalhando"),
            Estado::Ocioso => tr("Idle", "Ocioso"),
            Estado::EsperandoVoce => tr("Waiting for you", "Esperando você"),
            Estado::Erro => tr("Error", "Erro"),
            Estado::Encerrado => tr("Ended", "Encerrado"),
        }
    }

    /// Só "esperando você" e "erro" vão em 600 e na cor do estado; os outros, em `text-muted`.
    pub fn enfatizado(self) -> bool {
        matches!(self, Estado::EsperandoVoce | Estado::Erro)
    }

    /// Só quem espera você pulsa.
    pub fn pulsa(self) -> bool {
        self == Estado::EsperandoVoce
    }
}

/// Estado com o complemento ("12s", "permissão", "saiu com código 1") e se veio só da tela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EstadoDoAgente {
    pub estado: Estado,
    pub complemento: Option<String>,
    /// Estado sustentado só por padrão de tela: leva "(inferido)".
    pub inferido: bool,
    /// Palavra no lugar da do estado, com a mesma forma ("Entregue", "Aguarda o patch", "A recrutar", "Lendo").
    pub rotulo: Option<String>,
}

impl EstadoDoAgente {
    pub fn new(estado: Estado) -> Self {
        Self {
            estado,
            complemento: None,
            inferido: false,
            rotulo: None,
        }
    }

    /// Troca a palavra do estado mantendo a forma.
    pub fn rotulo(mut self, rotulo: impl Into<String>) -> Self {
        self.rotulo = Some(rotulo.into());
        self
    }

    /// A palavra mostrada.
    pub fn palavra(&self) -> &str {
        self.rotulo.as_deref().unwrap_or(self.estado.palavra())
    }

    pub fn com(mut self, complemento: impl Into<String>) -> Self {
        self.complemento = Some(complemento.into());
        self
    }

    pub fn inferido(mut self) -> Self {
        self.inferido = true;
        self
    }

    /// "Trabalhando · 12s".
    pub fn texto(&self) -> String {
        match &self.complemento {
            Some(c) => format!("{} · {c}", self.palavra()),
            None => self.palavra().to_owned(),
        }
    }

    /// O que o leitor de tela anuncia: o texto e, se for o caso, "(inferido)".
    pub fn texto_acessivel(&self) -> String {
        if self.inferido {
            trf!("{} (inferred)", "{} (inferido)", self.texto())
        } else {
            self.texto()
        }
    }
}

/// Uso de contexto. Adaptador que não declara mostra "contexto não informado", nunca zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Contexto {
    #[default]
    NaoInformado,
    Usado(u8),
}

impl Contexto {
    pub fn porcentagem(self) -> Option<u8> {
        match self {
            Contexto::Usado(p) => Some(p.min(100)),
            Contexto::NaoInformado => None,
        }
    }

    /// De 90% em diante.
    pub fn quase_cheio(self) -> bool {
        self.porcentagem()
            .is_some_and(|p| p >= CONTEXTO_QUASE_CHEIO)
    }

    /// "38%", "93% quase cheio" ou "contexto não informado".
    pub fn texto(self) -> String {
        match self.porcentagem() {
            Some(p) if self.quase_cheio() => {
                trf!("{} almost full", "{} quase cheio", formato::porcentagem(p))
            }
            Some(p) => formato::porcentagem(p),
            None => tr("context not reported", "contexto não informado").to_owned(),
        }
    }

    /// Fração da barra de 2 px (0..=1).
    pub fn fracao(self) -> f32 {
        self.porcentagem().map_or(0.0, |p| f32::from(p) / 100.0)
    }
}

/// Uma linha de terminal falso (galeria e esqueleto). `apagada` usa `term-muted`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDeTerminal {
    pub texto: String,
    pub apagada: bool,
}

impl LinhaDeTerminal {
    pub fn new(texto: impl Into<String>) -> Self {
        Self {
            texto: texto.into(),
            apagada: false,
        }
    }

    pub fn apagada(texto: impl Into<String>) -> Self {
        Self {
            texto: texto.into(),
            apagada: true,
        }
    }
}

/// Como o nó está sendo lido.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Leitura {
    /// Estado vivo.
    #[default]
    AoVivo,
    /// O supervisor não responde: último estado lido, sem pulso, com a hora ("14h31").
    Desatualizado { hora: String },
    /// Abrindo um canvas que passa de 1 s: nome e tipo, "Lendo" e barras.
    Esqueleto,
}

/// Dados de um nó de agente. O que é interação (selecionado, foco, rodapé) fica no componente.
#[derive(Clone, Debug, PartialEq)]
pub struct NoDeAgenteVm {
    pub id: String,
    pub nome: String,
    /// Tipo de agente (`claude-code`, `codex`).
    pub tipo: String,
    pub estado: EstadoDoAgente,
    /// "sonnet · alto"; `None` mostra "modelo não informado".
    pub modelo: Option<String>,
    pub custo_usd: Option<f64>,
    pub contexto: Contexto,
    /// Saída que chegou com o terminal rolado para cima.
    pub linhas_novas: Option<u32>,
    pub leitura: Leitura,
    /// Linhas do terminal quando o chamador não passa o terminal de verdade.
    pub linhas: Vec<LinhaDeTerminal>,
}

impl NoDeAgenteVm {
    pub fn new(id: impl Into<String>, nome: impl Into<String>, tipo: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            nome: nome.into(),
            tipo: tipo.into(),
            estado: EstadoDoAgente::new(Estado::Ocioso),
            modelo: None,
            custo_usd: None,
            contexto: Contexto::NaoInformado,
            linhas_novas: None,
            leitura: Leitura::AoVivo,
            linhas: Vec::new(),
        }
    }

    /// Rodapé, lado esquerdo.
    pub fn rodape_modelo(&self) -> String {
        self.modelo
            .clone()
            .unwrap_or_else(|| tr("model not reported", "modelo não informado").to_owned())
    }

    /// Rodapé, lado direito: "US$ 0,42 · 38%"; erro troca o custo por "Ver as últimas linhas" (o componente decide).
    pub fn rodape_custo(&self) -> Option<String> {
        self.custo_usd.map(formato::custo)
    }

    /// Nome acessível do nó: nome, tipo e estado.
    pub fn nome_acessivel(&self) -> String {
        format!(
            "{}, {}, {}",
            self.nome,
            self.tipo,
            self.estado.texto_acessivel()
        )
    }

    /// Nó encerrado não abre o campo de prompt; desatualizado e esqueleto também não aceitam digitação.
    pub fn aceita_prompt(&self) -> bool {
        self.estado.estado != Estado::Encerrado && self.leitura == Leitura::AoVivo
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texto_do_estado_tem_palavra_e_complemento() {
        let e = EstadoDoAgente::new(Estado::Trabalhando).com("12s");
        assert_eq!(e.texto(), "Trabalhando · 12s");
        assert_eq!(e.texto_acessivel(), "Trabalhando · 12s");
        let i = EstadoDoAgente::new(Estado::Ocioso).com("4 min").inferido();
        assert_eq!(i.texto_acessivel(), "Ocioso · 4 min (inferido)");
    }

    #[test]
    fn so_esperando_pulsa_e_so_esperando_e_erro_enfatizam() {
        for e in Estado::TODOS {
            assert_eq!(e.pulsa(), e == Estado::EsperandoVoce);
            assert_eq!(
                e.enfatizado(),
                matches!(e, Estado::EsperandoVoce | Estado::Erro)
            );
        }
    }

    #[test]
    fn contexto_quase_cheio_a_partir_de_90() {
        assert!(!Contexto::Usado(89).quase_cheio());
        assert!(Contexto::Usado(90).quase_cheio());
        assert_eq!(Contexto::Usado(93).texto(), "93% quase cheio");
        assert_eq!(Contexto::Usado(38).texto(), "38%");
        assert_eq!(Contexto::NaoInformado.texto(), "contexto não informado");
        assert!(!Contexto::NaoInformado.quase_cheio());
        assert_eq!(Contexto::NaoInformado.fracao(), 0.0);
        assert!((Contexto::Usado(50).fracao() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn encerrado_e_desatualizado_nao_aceitam_prompt() {
        let mut no = NoDeAgenteVm::new("a", "lock-ttl", "agy");
        assert!(no.aceita_prompt());
        no.estado = EstadoDoAgente::new(Estado::Encerrado);
        assert!(!no.aceita_prompt());
        no.estado = EstadoDoAgente::new(Estado::Trabalhando);
        no.leitura = Leitura::Desatualizado {
            hora: "14h31".into(),
        };
        assert!(!no.aceita_prompt());
    }

    #[test]
    fn rodape_sem_modelo_diz_que_nao_foi_informado() {
        let no = NoDeAgenteVm::new("a", "ajustes", "aider");
        assert_eq!(no.rodape_modelo(), "modelo não informado");
        assert_eq!(no.rodape_custo(), None);
    }
}
