//! Canvas and column interaction: collapsing the column, resizing, selecting (click, Shift, rectangle, Ctrl+A,
//! Esc), moving the selection, deleting with Delete and undoing, and notes (create, edit, link).

use argos_core::canvas::{Retangulo, TipoNo};
use gpui::{Modifiers, MouseButton, MouseDownEvent, TestAppContext, point, px};

use super::{Janela, abrir, andar};
use crate::estado::Teclado;
use crate::fonte::{Cenario, Comando};
use crate::telas::canvas::Ferramenta;
use crate::tema::medida;

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Default::default()
    }
}

impl Janela<'_> {
    /// A point of the session node's header (where one drags and clicks to select).
    fn cabecalho(&mut self, sessao: &str) -> gpui::Point<gpui::Pixels> {
        let r = self.caixa_do_no(sessao);
        self.na_janela(r.x + 60.0, r.y + 10.0)
    }

    fn clicar(&mut self, p: gpui::Point<gpui::Pixels>, mods: Modifiers) {
        self.cx.simulate_mouse_down(p, MouseButton::Left, mods);
        self.cx.simulate_mouse_up(p, MouseButton::Left, mods);
        andar(self.cx, 66);
    }

    fn duas_sessoes(&mut self) -> (String, String) {
        self.ler(|a| {
            let v: Vec<String> = a
                .fonte
                .modelo()
                .vivos()
                .filter(|x| a.estado.canvas.caixa_do_agente(x.id()).is_some())
                .map(|x| x.id().to_owned())
                .take(2)
                .collect();
            (v[0].clone(), v[1].clone())
        })
    }

    fn selecao(&mut self) -> Vec<String> {
        self.ler(|a| a.estado.canvas.ids_selecionados())
    }

    fn id_de(&mut self, sessao: &str) -> String {
        self.ler(|a| a.estado.canvas.id_da_sessao(sessao).unwrap())
    }

    fn gravados(&self) -> Vec<argos_core::canvas::Canvas> {
        self.enviados()
            .into_iter()
            .filter_map(|c| match c {
                Comando::GravarCanvas(c) => Some(*c),
                _ => None,
            })
            .collect()
    }

    /// Creates a note with `N` on an empty spot, writes it and saves with Esc. Returns the id.
    fn nota_com(&mut self, texto: &str) -> String {
        let p = self.ponto_vazio();
        self.cx.simulate_mouse_move(p, None, Modifiers::default());
        andar(self.cx, 66);
        self.teclas("n");
        let id = self
            .ler(|a| a.estado.canvas.editando.clone())
            .expect("N opens the note for editing");
        self.cx.simulate_input(texto);
        andar(self.cx, 66);
        self.teclas("escape");
        id
    }

    fn texto_da_nota(&mut self, id: &str) -> Option<String> {
        self.ler(|a| {
            a.estado.canvas.canvas.no(id).and_then(|n| match &n.tipo {
                TipoNo::Nota { texto } => Some(texto.clone()),
                _ => None,
            })
        })
    }
}

#[gpui::test]
fn bracket_collapses_the_column_and_the_pink_keeps_counting(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::Padrao);
    let esperando = j.ler(|a| a.estado.coluna.decisoes.len());
    assert!(esperando > 0);
    let x0 = j.ler(|a| a.estado.canvas.origem.0);
    j.teclas("[");
    andar(j.cx, 100);
    assert!(j.ler(|a| a.estado.coluna_recolhida));
    let x1 = j.ler(|a| a.estado.canvas.origem.0);
    assert!(
        (x0 - x1 - (medida::COLUNA - 44.0)).abs() < 1.0,
        "the canvas gains the column's width: {x0} → {x1}"
    );
    // The decision box does not vanish: J brings the column back and opens the next one.
    j.teclas("j");
    assert!(!j.ler(|a| a.estado.coluna_recolhida), "J shows the column");
    j.teclas("[");
    let aberta = j.ler(|a| a.estado.coluna.aberta);
    j.limpar();
    j.teclas("enter");
    assert!(
        !j.ler(|a| a.estado.coluna_recolhida),
        "Enter with the column collapsed shows the decision"
    );
    assert!(
        !j.enviados().iter().any(|c| matches!(
            c,
            Comando::Responder { .. } | Comando::DecidirProposta { .. }
        )),
        "and does not answer blind"
    );
    assert_eq!(j.ler(|a| a.estado.coluna.aberta), aberta);
    j.teclas("[");
    j.teclas("[");
    assert!(!j.ler(|a| a.estado.coluna_recolhida), "[ expands it back");
}

#[gpui::test]
fn dragging_an_edge_resizes_and_the_pty_changes_only_on_release(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let s = j.primeira_sessao();
    let id = j.id_de(&s);
    let r = j.caixa_do_no(&s);
    let tam0 = j.ler(|a| a.estado.canvas.canvas.no(&id).unwrap().tam);
    let zoom = j.ler(|a| a.estado.canvas.camera.zoom);
    let de = j.na_janela(r.direita(), r.baixo());
    let para = point(de.x + px(80.0), de.y + px(60.0));
    j.limpar();
    j.cx.simulate_mouse_down(de, MouseButton::Left, Modifiers::default());
    andar(j.cx, 33);
    for i in 1..=6 {
        let f = i as f32 / 6.0;
        j.cx.simulate_event(gpui::MouseMoveEvent {
            position: point(de.x + px(80.0 * f), de.y + px(60.0 * f)),
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::default(),
        });
        andar(j.cx, 33);
    }
    assert!(
        !j.enviados()
            .iter()
            .any(|c| matches!(c, Comando::Redimensionar { sessao, .. } if *sessao == s)),
        "while dragging, the PTY does not change"
    );
    j.cx.simulate_mouse_up(para, MouseButton::Left, Modifiers::default());
    andar(j.cx, 200);
    let tam1 = j.ler(|a| a.estado.canvas.canvas.no(&id).unwrap().tam);
    assert!(
        (tam1.w - tam0.w - 80.0 / zoom).abs() < 2.0 && (tam1.h - tam0.h - 60.0 / zoom).abs() < 2.0,
        "{tam0:?} → {tam1:?}"
    );
    let pedidos = j
        .enviados()
        .iter()
        .filter(|c| matches!(c, Comando::Redimensionar { sessao, .. } if *sessao == s))
        .count();
    assert_eq!(pedidos, 1, "on release, a single size request");
    let gravado = j.gravados().pop().expect("releasing saves the canvas");
    assert_eq!(gravado.no(&id).unwrap().tam, tam1);

    // It does not go below the readable minimum.
    let r = j.caixa_do_no(&s);
    let de = j.na_janela(r.direita(), r.baixo());
    j.arrastar(de, point(de.x - px(900.0), de.y - px(900.0)));
    let t = j.ler(|a| a.estado.canvas.canvas.no(&id).unwrap().tam);
    assert_eq!((t.w, t.h), (360.0, 220.0));
}

#[gpui::test]
fn dragging_the_background_draws_a_rectangle_and_the_hand_pans(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let s = j.primeira_sessao();
    let id = j.id_de(&s);
    let r = j.caixa_do_no(&s);
    let cam = j.ler(|a| a.estado.canvas.camera);
    // From outside the top-left corner to the middle of the node: the rectangle touches it.
    let de = j.na_janela(r.x - 40.0, r.y - 50.0);
    let para = j.na_janela(r.x + 30.0, r.y + 30.0);
    j.arrastar(de, para);
    assert_eq!(
        j.ler(|a| a.estado.canvas.camera),
        cam,
        "the background no longer pans"
    );
    assert!(
        j.selecao().contains(&id),
        "the rectangle selects: {:?}",
        j.selecao()
    );
    assert!(j.ler(|a| a.estado.canvas.arrasto.is_none()));
    // Esc clears.
    j.teclas("escape");
    assert!(j.selecao().is_empty());
    // H takes the hand: now dragging the background pans.
    j.teclas("h");
    assert_eq!(j.ler(|a| a.estado.canvas.ferramenta), Ferramenta::Mao);
    let v = j.ponto_vazio();
    j.arrastar(v, point(v.x + px(100.0), v.y));
    assert_ne!(
        j.ler(|a| a.estado.canvas.camera),
        cam,
        "with the hand, dragging pans"
    );
    j.teclas("v");
    assert_eq!(
        j.ler(|a| a.estado.canvas.ferramenta),
        Ferramenta::Selecionar
    );
}

#[gpui::test]
fn shift_adds_ctrl_a_takes_all_and_dragging_moves_the_selection(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let (a, b) = j.duas_sessoes();
    let (ia, ib) = (j.id_de(&a), j.id_de(&b));
    let pa = j.cabecalho(&a);
    j.clicar(pa, Modifiers::default());
    assert_eq!(j.selecao(), vec![ia.clone()]);
    let pb = j.cabecalho(&b);
    j.clicar(pb, shift());
    let mut esperado = vec![ia.clone(), ib.clone()];
    esperado.sort();
    assert_eq!(j.selecao(), esperado, "Shift+click adds");

    // Dragging the header of one moves both.
    let pos = |j: &mut Janela, id: &str| j.ler(|x| x.estado.canvas.canvas.no(id).unwrap().pos);
    let (a0, b0) = (pos(&mut j, &ia), pos(&mut j, &ib));
    let zoom = j.ler(|x| x.estado.canvas.camera.zoom);
    let de = j.cabecalho(&a);
    j.limpar();
    j.arrastar(de, point(de.x + px(50.0), de.y + px(40.0)));
    let (a1, b1) = (pos(&mut j, &ia), pos(&mut j, &ib));
    assert!((a1.x - a0.x - 50.0 / zoom).abs() < 2.0, "{a0:?} → {a1:?}");
    assert!(
        (b1.x - b0.x - (a1.x - a0.x)).abs() < 0.5 && (b1.y - b0.y - (a1.y - a0.y)).abs() < 0.5,
        "the other one moves along: {b0:?} → {b1:?}"
    );
    assert_eq!(j.gravados().len(), 1, "releasing saves once");

    // Shift+click again removes.
    let pb = j.cabecalho(&b);
    j.clicar(pb, shift());
    assert_eq!(j.selecao(), vec![ia.clone()]);

    j.teclas("ctrl-a");
    let todos = j.ler(|x| x.estado.canvas.exibicao().nos.len());
    assert_eq!(j.selecao().len(), todos, "Ctrl+A takes all");
    j.teclas("escape");
    assert!(j.selecao().is_empty(), "Esc clears");
}

#[gpui::test]
fn delete_dismisses_several_with_a_single_undo(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let nota = j.nota_com("lembrar do lock");
    let (a, b) = j.duas_sessoes();
    let pa = j.cabecalho(&a);
    j.clicar(pa, Modifiers::default());
    let pb = j.cabecalho(&b);
    j.clicar(pb, shift());
    let r = j.ler(|x| {
        x.estado
            .canvas
            .exibicao()
            .no(&nota)
            .map(|n| n.caixa)
            .unwrap()
    });
    let pn = j.na_janela(r.x + r.w / 2.0, r.y + r.h / 2.0);
    j.clicar(pn, shift());
    assert_eq!(j.selecao().len(), 3);
    j.limpar();
    j.teclas("delete");
    let dispensados: Vec<String> = j
        .enviados()
        .into_iter()
        .filter_map(|c| match c {
            Comando::Dispensar { sessao } => Some(sessao),
            _ => None,
        })
        .collect();
    assert_eq!(dispensados.len(), 2, "no confirmation: {dispensados:?}");
    assert!(dispensados.contains(&a) && dispensados.contains(&b));
    assert!(j.texto_da_nota(&nota).is_none(), "the note left the canvas");
    andar(j.cx, 100);
    let aviso = j
        .ler(|x| x.estado.canvas.toast.clone())
        .expect("notice with Undo");
    assert_eq!(aviso.agentes.len(), 2);
    assert_eq!(aviso.notas.len(), 1);
    assert!(
        aviso.agentes.iter().all(|d| d.token.is_some()),
        "the tokens arrived"
    );
    j.limpar();
    j.teclas("ctrl-z");
    let desfeitos = j
        .enviados()
        .iter()
        .filter(|c| matches!(c, Comando::Desfazer { .. }))
        .count();
    assert_eq!(desfeitos, 2, "one undo for both");
    assert_eq!(j.texto_da_nota(&nota).as_deref(), Some("lembrar do lock"));
    andar(j.cx, 200);
    assert!(j.ler(|x| x.estado.canvas.toast.is_none()));
    assert!(
        j.ler(|x| x.fonte.modelo().dispensa(&a).is_none()),
        "the agent came back"
    );
}

#[gpui::test]
fn backspace_in_the_terminal_goes_to_the_agent_and_does_not_dismiss(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let s = j.primeira_sessao();
    let r = j.caixa_do_no(&s);
    let p = j.na_janela(r.x + r.w / 2.0, r.y + r.h / 2.0);
    j.cx.simulate_click(p, Modifiers::default());
    andar(j.cx, 100);
    assert_eq!(
        j.ler(|a| a.estado.teclado.clone()),
        Teclado::Terminal { agente: s.clone() }
    );
    j.limpar();
    j.teclas("backspace delete ctrl-a");
    assert!(
        !j.enviados()
            .iter()
            .any(|c| matches!(c, Comando::Dispensar { .. })),
        "in the terminal, Delete belongs to the agent"
    );
    assert!(
        j.enviados()
            .iter()
            .any(|c| matches!(c, Comando::Escrever { sessao, .. } if *sessao == s)),
        "the keys went to the terminal"
    );
}

#[gpui::test]
fn delete_on_a_button_reached_by_tab_does_not_dismiss(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let s = j.primeira_sessao();
    let cab = j.cabecalho(&s);
    j.clicar(cab, Modifiers::default());
    assert!(!j.selecao().is_empty(), "the node is selected");
    j.limpar();
    j.teclas("tab");
    assert!(
        !super::root_has_the_keyboard(&mut j),
        "Tab reaches a button"
    );
    j.teclas("delete backspace");
    assert!(
        !j.enviados()
            .iter()
            .any(|c| matches!(c, Comando::Dispensar { .. })),
        "a focused button keeps Delete and Backspace: {:?}",
        j.enviados()
    );
}

#[gpui::test]
fn a_note_is_born_at_the_mouse_edited_saved_and_resized(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let p = j.ponto_vazio();
    j.cx.simulate_mouse_move(p, None, Modifiers::default());
    andar(j.cx, 66);
    j.limpar();
    j.teclas("n");
    let id = j
        .ler(|a| a.estado.canvas.editando.clone())
        .expect("N edita");
    assert_eq!(
        j.ler(|a| a.estado.teclado.clone()),
        Teclado::Nota { id: id.clone() }
    );
    // It is born at the mouse.
    let caixa = j.ler(|a| a.estado.canvas.canvas.no(&id).unwrap().retangulo());
    let no_mouse = j.na_janela(caixa.centro().x, caixa.centro().y);
    assert!((no_mouse.x - p.x).abs() < px(30.0) && (no_mouse.y - p.y).abs() < px(30.0));
    // Multiline; Delete inside the field does not delete the note.
    j.cx.simulate_input("linha um");
    j.teclas("enter");
    j.cx.simulate_input("linha dois");
    j.teclas("backspace");
    andar(j.cx, 66);
    assert!(
        j.texto_da_nota(&id).is_some(),
        "Backspace in the field edits the text"
    );
    j.teclas("escape");
    assert_eq!(j.ler(|a| a.estado.canvas.editando.clone()), None);
    assert_eq!(j.texto_da_nota(&id).as_deref(), Some("linha um\nlinha doi"));
    let gravado = j.gravados().pop().expect("saving writes");
    assert!(
        matches!(&gravado.no(&id).unwrap().tipo, TipoNo::Nota { texto } if texto == "linha um\nlinha doi")
    );

    // Enter with the note selected edits again; clicking outside saves.
    assert_eq!(j.selecao(), vec![id.clone()]);
    j.teclas("enter");
    assert_eq!(
        j.ler(|a| a.estado.canvas.editando.clone()),
        Some(id.clone())
    );
    j.cx.simulate_input("!");
    andar(j.cx, 66);
    let fora = j.ponto_vazio();
    j.clicar(fora, Modifiers::default());
    assert_eq!(
        j.ler(|a| a.estado.canvas.editando.clone()),
        None,
        "clicking outside saves"
    );
    assert_eq!(
        j.texto_da_nota(&id).as_deref(),
        Some("linha um\nlinha doi!")
    );

    // Double-click edits.
    let r = j.ler(|a| a.estado.canvas.exibicao().no(&id).unwrap().caixa);
    let meio = j.na_janela(r.x + r.w / 2.0, r.y + r.h / 2.0);
    j.cx.simulate_event(MouseDownEvent {
        position: meio,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    });
    j.cx.simulate_mouse_up(meio, MouseButton::Left, Modifiers::default());
    andar(j.cx, 66);
    assert_eq!(
        j.ler(|a| a.estado.canvas.editando.clone()),
        Some(id.clone())
    );
    j.teclas("escape");

    // Resizes by the corner and moves by the body.
    let r = j.ler(|a| a.estado.canvas.exibicao().no(&id).unwrap().caixa);
    let canto = j.na_janela(r.direita(), r.baixo());
    j.arrastar(canto, point(canto.x + px(60.0), canto.y + px(40.0)));
    let r2 = j.ler(|a| a.estado.canvas.canvas.no(&id).unwrap().retangulo());
    assert!(r2.w > r.w + 20.0 && r2.h > r.h + 10.0, "{r:?} → {r2:?}");
    // By the middle: the floating controls of the area cover the corner near the top.
    let e2 = j.ler(|a| a.estado.canvas.exibicao().no(&id).unwrap().caixa);
    let meio = j.na_janela(e2.x + e2.w / 2.0, e2.y + e2.h / 2.0);
    j.arrastar(meio, point(meio.x + px(40.0), meio.y));
    let r3 = j.ler(|a| a.estado.canvas.canvas.no(&id).unwrap().retangulo());
    assert!(
        r3.x > r2.x + 10.0,
        "dragging the note moves it: {r2:?} → {r3:?}"
    );

    // A new note left empty goes away without a notice.
    j.teclas("escape");
    let antes = j.ler(|a| a.estado.canvas.canvas.nos.len());
    j.teclas("n");
    j.teclas("escape");
    assert_eq!(j.ler(|a| a.estado.canvas.canvas.nos.len()), antes);
    assert!(j.ler(|a| a.estado.canvas.toast.is_none()));
}

#[gpui::test]
fn a_note_links_to_an_agent_by_the_handle_and_by_l(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let (a, b) = j.duas_sessoes();
    let nota = j.nota_com("revisar isto");
    assert_eq!(j.selecao(), vec![nota.clone()]);

    // L, then a click on the agent.
    j.teclas("l");
    assert_eq!(
        j.ler(|x| x.estado.canvas.ligando.clone()),
        Some(nota.clone())
    );
    let alvo = j.caixa_do_no(&a);
    let p = j.na_janela(alvo.x + alvo.w / 2.0, alvo.y + alvo.h / 2.0);
    j.clicar(p, Modifiers::default());
    let ia = j.id_de(&a);
    let tem = |j: &mut Janela, para: &str| {
        j.ler(|x| {
            x.estado
                .canvas
                .canvas
                .cabos
                .iter()
                .any(|c| c.de == nota && c.para == para)
        })
    };
    assert!(tem(&mut j, &ia), "L and a click link");
    assert!(j.ler(|x| x.estado.canvas.ligando.is_none()));
    assert!(
        j.gravados()
            .last()
            .is_some_and(|c| c.cabos.iter().any(|c| c.para == ia)),
        "the cable was saved"
    );

    // By the handle: from the note's right edge to the other agent.
    let r: Retangulo = j.ler(|x| x.estado.canvas.exibicao().no(&nota).unwrap().caixa);
    let zoom = j.ler(|x| x.estado.canvas.camera.zoom);
    let alca = j.na_janela(r.direita(), r.y + r.h / 2.0);
    let alca = point(alca.x + px(16.0), alca.y);
    let _ = zoom;
    let alvo = j.caixa_do_no(&b);
    let p = j.na_janela(alvo.x + alvo.w / 2.0, alvo.y + 40.0);
    j.arrastar(alca, p);
    let ib = j.id_de(&b);
    assert!(tem(&mut j, &ib), "dragging the handle to the agent links");
}
