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
    a("/", "", "foca o campo do coordenador"),
    a("j", "", "próxima decisão"),
    a("k", "", "decisão anterior"),
    a("enter", "", "aceita a recomendada"),
    a("1", "", "escolhe a opção 1"),
    a("2", "", "escolhe a opção 2"),
    a("3", "", "escolhe a opção 3"),
    a("4", "", "escolhe a opção 4"),
    a("5", "", "escolhe a opção 5"),
    a("6", "", "escolhe a opção 6"),
    a("7", "", "escolhe a opção 7"),
    a("8", "", "escolhe a opção 8"),
    a("9", "", "escolhe a opção 9"),
    a("t", "", "abre o terminal do agente da decisão"),
    a("f", "", "abre o foco"),
    a("escape", "", "volta"),
    a("r", "", "recrutar"),
    a("p", "", "prompt no nó selecionado"),
    a("ctrl-]", "", "devolve o teclado do terminal"),
    a("ctrl-shift-t", "", "troca o tema"),
    a("l", "Foco", "recolhe a linha da sessão"),
    a("m", "Foco", "recolhe a pendência"),
    a("i", "Foco", "detalhes"),
    a("d", "Foco", "dispensa"),
    a("/", "Foco", "busca na saída"),
    a("o", "Adaptadores", "abre o arquivo"),
    a("t", "Adaptadores", "testa o adaptador"),
    a("s", "Squads", "paleta de squads"),
    a("f", "Squads", "dobra e desdobra"),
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
        ("Foco", "l") => Box::new(RecolherSessao),
        ("Foco", "m") => Box::new(RecolherPendencia),
        ("Foco", "i") => Box::new(Detalhes),
        ("Foco", "d") => Box::new(Dispensar),
        ("Foco", "/") => Box::new(BuscarNaSaida),
        ("Adaptadores", "o") => Box::new(AbrirArquivo),
        ("Adaptadores", "t") => Box::new(TestarAdaptador),
        ("Squads", "s") => Box::new(PaletaDeSquads),
        ("Squads", "f") => Box::new(DobrarSquad),
        _ => unreachable!("atalho sem ação: {at:?}"),
    }
}

/// Predicado de contexto de um atalho. `Ctrl+]` e a troca de tema valem até dentro do terminal.
pub fn predicado(at: &Atalho) -> String {
    if at.tecla.starts_with("ctrl-") {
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
                .unwrap_or_else(|e| panic!("contexto inválido {p}: {e}"));
            KeyBinding::load(at.tecla, acao(at), Some(Rc::new(pred)), false, None, cx)
                .unwrap_or_else(|e| panic!("atalho inválido {at:?}: {e}"))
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
