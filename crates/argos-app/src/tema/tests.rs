use super::contraste::{AA_GRANDE, AA_TEXTO, razao};
use super::*;

const TOKENS: &str = include_str!("../../../../design/design-system/project/tokens.json");

fn de_hex(s: &str) -> Rgba {
    let s = s.trim_start_matches('#');
    let n = |i: usize| f32::from(u8::from_str_radix(&s[i..i + 2], 16).expect("hex")) / 255.0;
    Rgba {
        r: n(0),
        g: n(2),
        b: n(4),
        a: if s.len() == 8 { n(6) } else { 1.0 },
    }
}

fn perto(a: Rgba, b: Rgba) -> bool {
    let tol = 1.5 / 255.0;
    (a.r - b.r).abs() < tol
        && (a.g - b.g).abs() < tol
        && (a.b - b.b).abs() < tol
        && (a.a - b.a).abs() < tol
}

#[test]
fn tokens_batem_com_o_design_system() {
    let json: serde_json::Value = serde_json::from_str(TOKENS).expect("tokens.json");
    let tokens = json["color"]["tokens"].as_array().expect("lista de tokens");
    for (escuro, chave) in [(true, "dark"), (false, "light")] {
        let t = Tema::do_modo(escuro);
        let papeis = t.papeis();
        assert_eq!(papeis.len(), tokens.len(), "todo token tem papel");
        for tok in tokens {
            let nome = tok["name"].as_str().expect("nome");
            let esperado = de_hex(tok["value"][chave].as_str().expect("valor"));
            let (_, cor) = papeis
                .iter()
                .find(|(n, _)| *n == nome)
                .unwrap_or_else(|| panic!("token {nome} sem papel"));
            let atual = rgba(*cor);
            assert!(
                perto(atual, esperado),
                "{nome} ({chave}): {atual:?} != {esperado:?}"
            );
        }
    }
}

#[test]
fn rosa_so_para_esperando_voce() {
    for t in [Tema::escuro(), Tema::claro()] {
        let rosa = rgba(t.agent_waiting);
        for (nome, cor) in t.papeis() {
            if nome.starts_with("agent-waiting") {
                continue;
            }
            assert!(
                !perto(rgba(cor), rosa),
                "{nome} usa o rosa de esperando você"
            );
        }
        assert_ne!(t.primary, t.agent_waiting);
        assert_ne!(t.select_mark, t.agent_waiting);
        assert_ne!(t.focus, t.agent_waiting);
        // Seleção neutra, nunca cor de estado.
        assert_ne!(t.select_mark, t.agent_error);
    }
}

/// Pares de texto do design system que precisam de AA (4,5:1) nos dois temas. O fundo translúcido é composto
/// sobre o chão em que ele aparece.
#[test]
fn pares_de_texto_passam_aa() {
    for t in [Tema::escuro(), Tema::claro()] {
        let pares: [(&str, Hsla, Hsla, Hsla); 26] = [
            ("text/canvas", t.text, t.canvas, t.canvas),
            ("text/surface", t.text, t.surface, t.canvas),
            ("text/fill-1", t.text, t.fill_1, t.canvas),
            ("text/node-header", t.text, t.node_header, t.canvas),
            ("text/tint-selected", t.text, t.tint_selected, t.surface),
            ("text/tint-pressed", t.text, t.tint_pressed, t.fill_1),
            ("text-muted/canvas", t.text_muted, t.canvas, t.canvas),
            ("text-muted/surface", t.text_muted, t.surface, t.canvas),
            ("text-muted/fill-1", t.text_muted, t.fill_1, t.canvas),
            (
                "text-muted/node-header",
                t.text_muted,
                t.node_header,
                t.canvas,
            ),
            (
                "text-placeholder/fill-1",
                t.text_placeholder,
                t.fill_1,
                t.canvas,
            ),
            ("on-rail/rail", t.on_rail, t.rail, t.canvas),
            ("on-primary/primary", t.on_primary, t.primary, t.canvas),
            (
                "on-primary/primary-hover",
                t.on_primary,
                t.primary_hover,
                t.canvas,
            ),
            (
                "on-primary/primary-pressed",
                t.on_primary,
                t.primary_pressed,
                t.canvas,
            ),
            (
                "on-agent-waiting/agent-waiting",
                t.on_agent_waiting,
                t.agent_waiting,
                t.canvas,
            ),
            (
                "agent-waiting/waiting-bg",
                t.agent_waiting,
                t.agent_waiting_bg,
                t.surface,
            ),
            ("text/waiting-bg", t.text, t.agent_waiting_bg, t.canvas),
            (
                "text-muted/waiting-bg",
                t.text_muted,
                t.agent_waiting_bg,
                t.canvas,
            ),
            ("agent-error/surface", t.agent_error, t.surface, t.canvas),
            ("danger/danger-bg", t.danger, t.danger_bg, t.canvas),
            ("warn/surface", t.warn, t.surface, t.canvas),
            ("info/info-bg", t.info, t.info_bg, t.canvas),
            ("success/surface", t.success, t.surface, t.canvas),
            ("term-fg/term-bg", t.term_fg, t.term_bg, t.term_bg),
            ("term-muted/term-bg", t.term_muted, t.term_bg, t.term_bg),
        ];
        for (nome, texto, fundo, chao) in pares {
            let r = razao(texto, fundo, chao);
            assert!(
                r >= AA_TEXTO,
                "{nome} ({}): {r:.2}:1 < 4,5:1",
                if t.escuro { "escuro" } else { "claro" }
            );
        }
    }
}

/// Peças gráficas (anel de foco, forma de estado, colchete) precisam de 3:1 contra o chão.
#[test]
fn pecas_graficas_passam_3_para_1() {
    for t in [Tema::escuro(), Tema::claro()] {
        for (nome, cor, fundo) in [
            ("focus/canvas", t.focus, t.canvas),
            ("focus/surface", t.focus, t.surface),
            ("select-mark/canvas", t.select_mark, t.canvas),
            ("agent-working/surface", t.agent_working, t.node_header),
            ("agent-idle/surface", t.agent_idle, t.node_header),
            ("agent-starting/surface", t.agent_starting, t.node_header),
            ("agent-waiting/surface", t.agent_waiting, t.surface),
            ("agent-error/surface", t.agent_error, t.node_header),
        ] {
            let r = razao(cor, fundo, t.canvas);
            assert!(r >= AA_GRANDE, "{nome}: {r:.2}:1 < 3:1");
        }
    }
}

#[test]
fn modo_sistema_segue_a_aparencia_e_cai_no_escuro() {
    assert!(ModoTema::Sistema.resolve_escuro(None));
    assert!(ModoTema::Sistema.resolve_escuro(Some(true)));
    assert!(!ModoTema::Sistema.resolve_escuro(Some(false)));
    assert!(ModoTema::Escuro.resolve_escuro(Some(false)));
    assert!(!ModoTema::Claro.resolve_escuro(Some(true)));
    assert_eq!(ModoTema::de_nome("claro"), Some(ModoTema::Claro));
    assert_eq!(ModoTema::de_nome("roxo"), None);
}

#[test]
fn rail_e_terminal_sao_escuros_nos_dois_temas() {
    for t in [Tema::escuro(), Tema::claro()] {
        assert!(t.rail.l < 0.25, "rail");
        assert!(t.term_bg.l < 0.25, "term-bg");
    }
}

#[test]
fn pulso_vai_de_3_a_6_px_e_volta() {
    let (r0, o0) = movimento::halo_do_pulso(0.0);
    let (r1, o1) = movimento::halo_do_pulso(0.5);
    assert!((r0 - 3.0).abs() < 1e-3 && (o0 - 1.0).abs() < 1e-3);
    assert!((r1 - 6.0).abs() < 1e-3 && o1.abs() < 1e-3);
}
