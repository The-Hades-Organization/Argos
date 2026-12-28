//! Canvas selection, pure: click selects, Shift/Ctrl+click adds or removes, rectangle, Ctrl+A, Esc. The selection
//! holds node ids (agent and note); `selecionado` is still the main agent (the one of `P`, `F` and the brackets of an
//! open decision) and, when there is one, it is always in the selection.

use std::collections::BTreeSet;

use argos_core::canvas::TipoNo;

use super::EstadoDoCanvas;

impl EstadoDoCanvas {
    /// Node id of a session.
    pub fn id_da_sessao(&self, sessao: &str) -> Option<String> {
        self.canvas.no_da_sessao(sessao).map(|n| n.id.clone())
    }

    /// Session of the node, if it is an agent's.
    pub fn sessao_do_no(&self, id: &str) -> Option<String> {
        self.canvas
            .no(id)
            .and_then(|n| n.agente())
            .map(|a| a.sessao.clone())
    }

    pub fn eh_nota(&self, id: &str) -> bool {
        self.canvas
            .no(id)
            .is_some_and(|n| matches!(n.tipo, TipoNo::Nota { .. }))
    }

    /// Reconciles the selection with the rest of the state: what left the canvas goes; whoever changed `selecionado`
    /// from outside (an open decision, recruited, click on the strip) becomes the whole selection.
    pub fn normalizar_selecao(&mut self) {
        let existentes: BTreeSet<String> = self.canvas.nos.iter().map(|n| n.id.clone()).collect();
        self.selecao.retain(|id| existentes.contains(id));
        match self.selecionado.clone() {
            Some(s) if s.starts_with("conv:") => self.selecao.clear(),
            Some(s) => match self.id_da_sessao(&s) {
                Some(id) if !self.selecao.contains(&id) => self.selecao = BTreeSet::from([id]),
                _ => {}
            },
            None => {}
        }
    }

    /// The main agent after the selection changes: the only selected agent, if the selection is just it.
    fn principal_pela_selecao(&mut self) {
        self.selecionado = match self.selecao.iter().collect::<Vec<_>>().as_slice() {
            [um] => self.sessao_do_no(um),
            _ => None,
        };
    }

    /// Click without a modifier: only this node.
    pub fn selecionar_so(&mut self, id: &str) {
        self.selecao = BTreeSet::from([id.to_owned()]);
        self.selecionado = self.sessao_do_no(id);
    }

    /// Shift/Ctrl+click: adds the node to the selection or removes it.
    pub fn alternar_na_selecao(&mut self, id: &str) {
        self.normalizar_selecao();
        if self.selecao.remove(id) {
            if self
                .selecionado
                .as_deref()
                .and_then(|s| self.id_da_sessao(s))
                .as_deref()
                == Some(id)
            {
                self.selecionado = None;
            }
            if self.selecao.len() == 1 {
                self.principal_pela_selecao();
            }
        } else {
            self.selecao.insert(id.to_owned());
            // The last clicked agent becomes the main one.
            if let Some(s) = self.sessao_do_no(id) {
                self.selecionado = Some(s);
            }
        }
    }

    /// Esc or a click on the background.
    pub fn limpar_selecao(&mut self) {
        self.selecao.clear();
        self.selecionado = None;
        self.ligando = None;
    }

    /// Ctrl+A: every node on screen (those of a folded squad stay in its strip).
    pub fn selecionar_todos(&mut self) {
        self.selecao = self.exibicao().nos.into_iter().map(|n| n.id).collect();
        self.principal_pela_selecao();
    }

    /// End of the rectangle: the previous selection (with Shift or Ctrl) plus what it touches.
    pub fn aplicar_retangulo(&mut self, base: &BTreeSet<String>, tocados: Vec<String>) {
        let mut s = base.clone();
        s.extend(tocados);
        self.selecao = s;
        self.principal_pela_selecao();
    }

    /// The node is selected (by the selection or by being the main agent).
    pub fn esta_selecionado(&self, id: &str) -> bool {
        self.selecao.contains(id)
            || self
                .selecionado
                .as_deref()
                .and_then(|s| self.canvas.no_da_sessao(s))
                .is_some_and(|n| n.id == id)
    }

    /// The selected ids, with the main agent.
    pub fn ids_selecionados(&self) -> Vec<String> {
        let mut v: BTreeSet<String> = self.selecao.clone();
        if let Some(id) = self
            .selecionado
            .as_deref()
            .and_then(|s| self.id_da_sessao(s))
        {
            v.insert(id);
        }
        v.into_iter().collect()
    }

    /// The selection is a single note: `Enter` edits, `L` links.
    pub fn nota_unica(&self) -> Option<String> {
        match self.ids_selecionados().as_slice() {
            [um] if self.eh_nota(um) => Some(um.clone()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use argos_core::canvas::{NoAgente, Ponto};

    use super::*;

    fn estado() -> EstadoDoCanvas {
        let mut e = EstadoDoCanvas {
            movimento: false,
            ..Default::default()
        };
        for (i, s) in ["s-a", "s-b"].iter().enumerate() {
            e.canvas.adicionar_recrutado(
                format!("no-{i}"),
                NoAgente {
                    sessao: (*s).into(),
                    nome: (*s).into(),
                    adaptador: "shell".into(),
                    projeto: None,
                    convocacao: None,
                    encerrado_em_ms: None,
                    fica_ate_decidir: false,
                },
            );
        }
        e.canvas
            .adicionar_nota("nota-1", Ponto { x: 0.0, y: 900.0 }, "oi");
        e
    }

    #[test]
    fn a_click_selects_one_and_the_agent_becomes_main() {
        let mut e = estado();
        e.selecionar_so("no-0");
        assert_eq!(e.selecionado.as_deref(), Some("s-a"));
        e.selecionar_so("nota-1");
        assert_eq!(e.selecionado, None);
        assert_eq!(e.nota_unica().as_deref(), Some("nota-1"));
    }

    #[test]
    fn shift_adds_and_removes() {
        let mut e = estado();
        e.selecionar_so("no-0");
        e.alternar_na_selecao("nota-1");
        e.alternar_na_selecao("no-1");
        assert_eq!(e.ids_selecionados(), vec!["no-0", "no-1", "nota-1"]);
        assert_eq!(
            e.selecionado.as_deref(),
            Some("s-b"),
            "the last agent is the main one"
        );
        e.alternar_na_selecao("no-1");
        assert_eq!(e.ids_selecionados(), vec!["no-0", "nota-1"]);
        assert_eq!(e.selecionado, None);
        e.alternar_na_selecao("nota-1");
        assert_eq!(
            e.selecionado.as_deref(),
            Some("s-a"),
            "one agent left: it is the main one"
        );
    }

    #[test]
    fn an_outside_selection_becomes_the_selection_and_esc_clears() {
        let mut e = estado();
        e.selecionar_todos();
        assert_eq!(e.selecao.len(), 3);
        assert_eq!(e.selecionado, None);
        e.selecionado = Some("s-b".into());
        e.normalizar_selecao();
        assert!(
            e.selecao.contains("no-1"),
            "a node already in the selection keeps it"
        );
        e.selecionar_so("nota-1");
        e.selecionado = Some("s-a".into());
        e.normalizar_selecao();
        assert_eq!(e.ids_selecionados(), vec!["no-0"]);
        e.limpar_selecao();
        assert!(e.ids_selecionados().is_empty());
    }

    #[test]
    fn the_rectangle_adds_to_the_base_and_drops_what_left_the_canvas() {
        let mut e = estado();
        let base = BTreeSet::from(["nota-1".to_owned()]);
        e.aplicar_retangulo(&base, vec!["no-0".into()]);
        assert_eq!(e.ids_selecionados(), vec!["no-0", "nota-1"]);
        e.canvas.remover("nota-1");
        e.normalizar_selecao();
        assert_eq!(e.ids_selecionados(), vec!["no-0"]);
    }
}
