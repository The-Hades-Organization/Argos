//! View-models da linha da sessão (foco) e do painel de detalhes.

use super::agente::Contexto;
use argos_core::tr;

/// O mínimo da sessão sob o cabeçalho do foco. Campo que o adaptador não declara fica `None` e some.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinhaDaSessaoVm {
    /// "claude-sonnet-4-5 · alto".
    pub modelo: Option<String>,
    pub custo_usd: Option<f64>,
    /// `None` quando o adaptador não declara contexto (o item some).
    pub contexto: Option<Contexto>,
    pub branch: Option<String>,
    pub diretorio: Option<String>,
    /// Nome do squad; o botão abre o brief.
    pub squad: Option<String>,
}

/// Forma da linha: inteira ou curta (área do foco abaixo de 900 px).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FormaDaLinha {
    #[default]
    Inteira,
    /// Guarda modelo, custo e contexto; o resto vai para "Detalhes I".
    Curta,
}

impl FormaDaLinha {
    pub fn para_largura(largura: f32) -> Self {
        if largura < crate::tema::medida::FOCO_ESTREITO {
            FormaDaLinha::Curta
        } else {
            FormaDaLinha::Inteira
        }
    }
}

/// Balão de detalhes: cinco linhas, a que falta some.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DetalhesVm {
    pub modelo: Option<String>,
    pub diretorio: Option<String>,
    pub branch: Option<String>,
    /// "hoje às 13h40".
    pub iniciado: Option<String>,
    pub squad: Option<String>,
}

impl DetalhesVm {
    /// Linhas presentes, na ordem fixa: (rótulo, valor, é mono, ação).
    pub fn linhas(&self) -> Vec<(&'static str, &str, bool, Option<&'static str>)> {
        let mut v = Vec::new();
        if let Some(m) = &self.modelo {
            v.push((tr("Model", "Modelo"), m.as_str(), true, None));
        }
        if let Some(d) = &self.diretorio {
            v.push((
                tr("Directory", "Diretório"),
                d.as_str(),
                true,
                Some(tr("Copy", "Copiar")),
            ));
        }
        if let Some(b) = &self.branch {
            v.push(("Branch", b.as_str(), true, None));
        }
        if let Some(i) = &self.iniciado {
            v.push((tr("Started", "Iniciado"), i.as_str(), false, None));
        }
        if let Some(s) = &self.squad {
            v.push((
                "Squad",
                s.as_str(),
                false,
                Some(tr("Open brief", "Abrir brief")),
            ));
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forma_curta_abaixo_de_900() {
        assert_eq!(FormaDaLinha::para_largura(899.0), FormaDaLinha::Curta);
        assert_eq!(FormaDaLinha::para_largura(900.0), FormaDaLinha::Inteira);
    }

    #[test]
    fn detalhes_sem_campo_some_e_mantem_a_ordem() {
        let d = DetalhesVm {
            diretorio: Some("~/projetos/hades-core".into()),
            iniciado: Some("hoje às 13h40".into()),
            ..Default::default()
        };
        let l = d.linhas();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].0, "Diretório");
        assert_eq!(l[1].0, "Iniciado");
    }
}
