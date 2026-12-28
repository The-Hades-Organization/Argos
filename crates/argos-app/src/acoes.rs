//! Ações e atalhos globais. Os atalhos vêm de `docs/proposta/uso.md`. Letras soltas não valem dentro de um
//! campo de texto nem do terminal (`!Input && !Terminal`); `Ctrl+]` vale sempre, para devolver o teclado.

use std::rc::Rc;

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, actions};

actions!(
    argos,
    [
        /// `/`: foca o campo do coordenador.
        FocarCoordenador,
        /// `J`: próxima decisão.
        ProximaDecisao,
        /// `K`: decisão anterior.
        DecisaoAnterior,
        /// `Enter`: aceita a recomendada.
        AceitarRecomendada,
        Opcao1,
        Opcao2,
        Opcao3,
        Opcao4,
        Opcao5,
        Opcao6,
        Opcao7,
        Opcao8,
        Opcao9,
        /// `T`: abre o terminal do agente da decisão.
        AbrirTerminalDaDecisao,
        /// `F`: abre o foco do nó selecionado.
        AbrirFoco,
        /// `Esc`: volta (do foco ao canvas, fecha balões).
        Voltar,
        /// `R`: lançador de recrutar.
        Recrutar,
        /// `P`: prompt no nó selecionado.
        PromptNoNo,
        /// `Ctrl+]`: devolve o teclado do terminal ao canvas.
        DevolverTeclado,
        /// Foco: `L` recolhe a linha da sessão.
        RecolherSessao,
        /// Foco: `M` recolhe a pendência.
        RecolherPendencia,
        /// Foco: `I` detalhes.
        Detalhes,
        /// Foco: `D` dispensa (5 s para desfazer).
        Dispensar,
        /// Foco: `/` busca na saída.
        BuscarNaSaida,
        /// Adaptadores: `O` abre o arquivo.
        AbrirArquivo,
        /// Adaptadores: `T` testa.
        TestarAdaptador,
        /// Squads: `S` paleta.
        PaletaDeSquads,
        /// Squads: `F` dobra e desdobra.
        DobrarSquad,
        /// Troca entre escuro e claro.
        AlternarTema,
        /// `[`: collapses or expands the coordinator's column.
        AlternarColuna,
        /// Canvas: `Delete`/`Backspace` dismisses the selected agents and deletes the selected notes (5 s to undo).
        ApagarSelecao,
        /// Canvas: `Ctrl+A` selects every node.
        SelecionarTudo,
        /// Canvas: `N` creates a note under the mouse.
        NovaNota,
        /// Canvas: `L` links the selected note to the agent of the next click.
        LigarA,
        /// Canvas: `V` goes back to the select tool.
        FerramentaSelecionar,
        /// Canvas: `H` takes the hand tool (dragging pans).
        FerramentaMao,
        /// Canvas: `Ctrl+Z` undoes the dismissal or deleted note of the notice.
        DesfazerAviso,
        /// `Ctrl+Q`: quits Argos (only in its own window; the supervisor and the agents stay alive).
        Sair,
    ]
);

/// Contexto do app inteiro, na raiz da janela.
pub const CONTEXTO: &str = "Argos";
/// Contexto do terminal; o componente do terminal põe este nome no seu `key_context`.
pub const CONTEXTO_TERMINAL: &str = "Terminal";

/// Predicado das letras soltas numa área ("" = app inteiro).
fn sem_texto(area: &str) -> String {
    if area.is_empty() {
        format!("{CONTEXTO} && !Input && !{CONTEXTO_TERMINAL}")
    } else {
        format!("{CONTEXTO} && {area} && !Input && !{CONTEXTO_TERMINAL}")
    }
}

/// Um atalho: tecla (sintaxe do gpui), área (vazio = app inteiro) e o que faz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Atalho {
    pub tecla: &'static str,
    pub area: &'static str,
    pub descricao: &'static str,
}

const fn a(tecla: &'static str, area: &'static str, descricao: &'static str) -> Atalho {
    Atalho {
        tecla,
        area,
        descricao,
    }
}

/// Todos os atalhos, na ordem de registro (os de área depois, para valerem sobre os globais).
pub const ATALHOS: &[Atalho] = &[
    a("/", "", "focus the coordinator's field"),
    a("j", "", "next decision"),
    a("k", "", "previous decision"),
    a("enter", "", "accept the recommended option"),
    a("1", "", "choose option 1"),
    a("2", "", "choose option 2"),
    a("3", "", "choose option 3"),
    a("4", "", "choose option 4"),
    a("5", "", "choose option 5"),
    a("6", "", "choose option 6"),
    a("7", "", "choose option 7"),
    a("8", "", "choose option 8"),
    a("9", "", "choose option 9"),
    a("t", "", "open the terminal of the agent of the decision"),
    a("f", "", "open the focus"),
    a("escape", "", "go back"),
    a("r", "", "recruit"),
    a("p", "", "prompt the selected node"),
    a("ctrl-]", "", "give the keyboard back from the terminal"),
    a("ctrl-shift-t", "", "switch the theme"),
    a("ctrl-q", "", "quit Argos"),
    a("[", "", "collapse or expand the coordinator's column"),
    a("l", "Foco", "collapse the session line"),
    a("m", "Foco", "collapse the pending request"),
    a("i", "Foco", "details"),
    a("d", "Foco", "dismiss"),
    a("/", "Foco", "search the output"),
    a("o", "Adaptadores", "open the file"),
    a("t", "Adaptadores", "test the adapter"),
    a("s", "Squads", "squad palette"),
    a("f", "Squads", "fold and unfold"),
    a("delete", "Canvas", "dismiss and delete the selection"),
    a("backspace", "Canvas", "dismiss and delete the selection"),
    a("ctrl-a", "Canvas", "select all"),
    a("n", "Canvas", "new note"),
    a("l", "Canvas", "link the note to an agent"),
    a("v", "Canvas", "select tool"),
    a("h", "Canvas", "hand tool"),
    a("ctrl-z", "Canvas", "undo the notice"),
];

fn acao(at: &Atalho) -> Box<dyn Action> {
    match (at.area, at.tecla) {
        ("", "/") => Box::new(FocarCoordenador),
        ("", "j") => Box::new(ProximaDecisao),
        ("", "k") => Box::new(DecisaoAnterior),
        ("", "enter") => Box::new(AceitarRecomendada),
        ("", "1") => Box::new(Opcao1),
        ("", "2") => Box::new(Opcao2),
        ("", "3") => Box::new(Opcao3),
        ("", "4") => Box::new(Opcao4),
        ("", "5") => Box::new(Opcao5),
        ("", "6") => Box::new(Opcao6),
        ("", "7") => Box::new(Opcao7),
        ("", "8") => Box::new(Opcao8),
        ("", "9") => Box::new(Opcao9),
        ("", "t") => Box::new(AbrirTerminalDaDecisao),
        ("", "f") => Box::new(AbrirFoco),
        ("", "escape") => Box::new(Voltar),
        ("", "r") => Box::new(Recrutar),
        ("", "p") => Box::new(PromptNoNo),
        ("", "ctrl-]") => Box::new(DevolverTeclado),
        ("", "ctrl-shift-t") => Box::new(AlternarTema),
        ("", "ctrl-q") => Box::new(Sair),
        ("", "[") => Box::new(AlternarColuna),
        ("Canvas", "delete") | ("Canvas", "backspace") => Box::new(ApagarSelecao),
        ("Canvas", "ctrl-a") => Box::new(SelecionarTudo),
        ("Canvas", "n") => Box::new(NovaNota),
        ("Canvas", "l") => Box::new(LigarA),
        ("Canvas", "v") => Box::new(FerramentaSelecionar),
        ("Canvas", "h") => Box::new(FerramentaMao),
        ("Canvas", "ctrl-z") => Box::new(DesfazerAviso),
        ("Foco", "l") => Box::new(RecolherSessao),
        ("Foco", "m") => Box::new(RecolherPendencia),
        ("Foco", "i") => Box::new(Detalhes),
        ("Foco", "d") => Box::new(Dispensar),
        ("Foco", "/") => Box::new(BuscarNaSaida),
        ("Adaptadores", "o") => Box::new(AbrirArquivo),
        ("Adaptadores", "t") => Box::new(TestarAdaptador),
        ("Squads", "s") => Box::new(PaletaDeSquads),
        ("Squads", "f") => Box::new(DobrarSquad),
        _ => unreachable!("shortcut without an action: {at:?}"),
    }
}

/// Keys that work even inside the terminal and the fields: give the keyboard back, switch the theme and quit.
pub const VALEM_SEMPRE: &[&str] = &["ctrl-]", "ctrl-shift-t", "ctrl-q"];

/// Context predicate of a shortcut. Those in [`VALEM_SEMPRE`] work even inside the terminal; other `Ctrl` keys stay
/// with the terminal and the fields while they have the keyboard.
pub fn predicado(at: &Atalho) -> String {
    if VALEM_SEMPRE.contains(&at.tecla) {
        CONTEXTO.to_owned()
    } else {
        sem_texto(at.area)
    }
}

/// Registra o mapa de teclas global.
pub fn registrar_teclas(cx: &mut App) {
    let ligacoes: Vec<KeyBinding> = ATALHOS
        .iter()
        .map(|at| {
            let p = predicado(at);
            let pred = KeyBindingContextPredicate::parse(&p)
                .unwrap_or_else(|e| panic!("invalid context {p}: {e}"));
            KeyBinding::load(at.tecla, acao(at), Some(Rc::new(pred)), false, None, cx)
                .unwrap_or_else(|e| panic!("invalid shortcut {at:?}: {e}"))
        })
        .collect();
    cx.bind_keys(ligacoes);
}

/// Número da opção (1–9) de uma ação, para os atalhos numéricos.
pub fn numero_da_opcao(a: &dyn Action) -> Option<usize> {
    let tipos: [&dyn Action; 9] = [
        &Opcao1, &Opcao2, &Opcao3, &Opcao4, &Opcao5, &Opcao6, &Opcao7, &Opcao8, &Opcao9,
    ];
    tipos.iter().position(|t| t.partial_eq(a)).map(|i| i + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn nenhuma_tecla_repete_na_mesma_area() {
        let mut vistos = HashSet::new();
        for at in ATALHOS {
            assert!(vistos.insert((at.tecla, at.area)), "repetido: {at:?}");
        }
    }

    #[test]
    fn todo_atalho_tem_acao() {
        for at in ATALHOS {
            let _ = acao(at);
        }
    }

    #[test]
    fn letras_nao_valem_digitando_e_ctrl_colchete_vale_sempre() {
        let j = ATALHOS.iter().find(|a| a.tecla == "j").unwrap();
        assert!(predicado(j).contains("!Input"));
        assert!(predicado(j).contains("!Terminal"));
        let c = ATALHOS.iter().find(|a| a.tecla == "ctrl-]").unwrap();
        assert_eq!(predicado(c), CONTEXTO);
    }

    #[test]
    fn delete_and_ctrl_a_do_not_fire_in_the_terminal_or_a_field() {
        for tecla in ["delete", "backspace", "ctrl-a", "ctrl-z", "n"] {
            let at = ATALHOS.iter().find(|a| a.tecla == tecla).unwrap();
            let p = predicado(at);
            assert!(
                p.contains("!Input") && p.contains("!Terminal") && p.contains("Canvas"),
                "{p}"
            );
        }
        let q = ATALHOS.iter().find(|a| a.tecla == "ctrl-q").unwrap();
        assert_eq!(predicado(q), CONTEXTO);
    }

    #[test]
    fn atalhos_de_area_vem_depois_dos_globais() {
        let primeiro_de_area = ATALHOS.iter().position(|a| !a.area.is_empty()).unwrap();
        assert!(
            ATALHOS[primeiro_de_area..]
                .iter()
                .all(|a| !a.area.is_empty())
        );
    }

    #[test]
    fn numero_da_opcao_reconhece_1_a_9() {
        assert_eq!(numero_da_opcao(&Opcao1), Some(1));
        assert_eq!(numero_da_opcao(&Opcao9), Some(9));
        assert_eq!(numero_da_opcao(&Voltar), None);
    }
}
