//! The factory Claude Code adapter against real screens of Claude Code 2.1.356 (trust dialog rechecked on 2.1.358), copied
//! from `argos screen` with the real agent in a PTY (new folder, new config, `default` permission mode and
//! `--dangerously-skip-permissions`). Whoever changes the patterns checks here: the right pending, the right options
//! and the right keys.

use argos_core::adaptador::{Adaptador, FABRICA, carregar};
use argos_core::estado::{
    Escolha, Estado, MaquinaEstado, Pendencia, Sinal, TipoPendencia, casar_tela,
};
use argos_core::responder::{Envio, QuemResponde, responder};

fn claude() -> Adaptador {
    carregar(
        FABRICA
            .iter()
            .find(|(i, _)| *i == "claude-code")
            .expect("claude-code de fábrica")
            .1,
    )
    .unwrap()
}

const CONFIANCA: &str = "\
────────────────────────────────────────────────────────────────────────────────
 Trust this folder?

 /tmp/argos/proj2

 Files here can run code without asking. Learn more

 ❯ No, exit
   Yes, I trust this folder

 enter to confirm · esc to cancel
";

const CONFIANCA_CASA: &str = "\
 Trust this folder?

 /home/dono

 This is your home folder, so Yes lasts for this session only.
 Files here can run code without asking. Learn more: https://code.claude.com/docs/en/permissions

 ❯ No, exit
   Yes, I trust this folder

 enter to confirm · esc to cancel
";

const SEM_PERMISSOES: &str = "\
────────────────────────────────────────────────────────────────────────────────
  WARNING: Claude Code running in Bypass Permissions mode

  In Bypass Permissions mode, Claude Code will not ask for your approval before running potentially dangerous
  commands.
  This mode should only be used in a sandboxed container/VM that has restricted internet access and can easily be
  restored if damaged.

  By proceeding, you accept all responsibility for actions taken while running in Bypass Permissions mode.

  https://code.claude.com/docs/en/security

  ❯ No, exit
    Yes, I accept

  enter to confirm · esc to cancel
";

const TEMA: &str = "\
 Let's get started.

 Choose the text style that looks best with your terminal
 To change this later, run /theme

 ❯ ✔ Auto (match terminal)
     Dark mode
     Light mode
     Dark mode (colorblind-friendly)
     Light mode (colorblind-friendly)
     Dark mode (ANSI colors only)
     Light mode (ANSI colors only)

 ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌
  1  function greet() {
  2 -  console.log(\"Hello, World!\");
  2 +  console.log(\"Hello, Claude!\");
  3  }
 ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌

 ↑/↓ to navigate · enter to continue · ctrl+t to disable highlighting
";

const LOGIN: &str = "\
 Claude Code can be used with your Claude subscription or billed based on API usage through your Console account.

 Select login method:

 ❯ 1. Claude account with subscription · Individual, Team, or Enterprise

   2. Anthropic Console account · API usage billing

   3. 3rd-party platform · Bedrock, Microsoft Foundry, Google Vertex AI
";

const PERMISSAO: &str = "\
❯ Use a ferramenta Bash para rodar exatamente: touch arquivo.txt

● Creating empty file arquivo.txt in the working directory
  ⎿  $ touch arquivo.txt
────────────────────────────────────────────────────────────────────────────────
 Bash command

 Create empty file arquivo.txt in the working directory
╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌
 touch arquivo.txt
╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌

 Do you want to proceed?
 ❯ 1. Yes
   2. Yes, and always allow access to /tmp/argos/proj2 from this project
   3. Yes, and switch to auto mode · auto mode handles these prompts for you
   4. No

 tab to amend · ctrl+x r to report unwanted prompt · esc to cancel
";

const PRONTO: &str = "\
❯ Responda só: oi

● Oi

✻ Baked for 1s · done 17:17
────────────────────────────────────────────────────────────────────────────────
❯
────────────────────────────────────────────────────────────────────────────────
  ⏵⏵ auto mode on (shift+tab to cycle)
";

/// The pending the state machine reads from the screen.
fn pendencia(tela: &str) -> Pendencia {
    let mut m = MaquinaEstado::nova(&claude(), 0);
    m.aplicar(Sinal::Saida, 1);
    m.aplicar(Sinal::Tela(tela.into()), 2);
    match &m.estado().estado {
        Estado::EsperandoVoce { pendencia } => pendencia.clone(),
        outro => panic!("esperava pendência, veio {outro:?}"),
    }
}

fn rotulos(p: &Pendencia) -> Vec<&str> {
    p.opcoes.iter().map(|o| o.rotulo.as_str()).collect()
}

fn teclas(p: &Pendencia, e: Escolha) -> Vec<u8> {
    let r = responder(
        &claude(),
        p,
        &e,
        &QuemResponde::default(),
        &Default::default(),
    )
    .unwrap();
    r.envios
        .into_iter()
        .flat_map(|e| match e {
            Envio::Bytes(b) => b,
            _ => Vec::new(),
        })
        .collect()
}

#[test]
fn trust_dialog_becomes_a_question_with_yes_recommended_and_arrows() {
    for tela in [CONFIANCA, CONFIANCA_CASA] {
        let p = pendencia(tela);
        assert_eq!(p.tipo, TipoPendencia::Pergunta);
        assert_eq!(p.resumo, "Trust this folder?");
        assert_eq!(rotulos(&p), ["No, exit", "Yes, I trust this folder"]);
        // the cursor is on "No, exit"; trusting is recommended to the owner (the owner picked the folder)
        assert_eq!(p.cursor, Some(1));
        assert_eq!(p.recomendada, Some(1));
        assert!(!p.aceita_texto, "a cursor menu takes no text");
        // trust: one arrow down and Enter; never "2" nor a blind Enter
        assert_eq!(teclas(&p, Escolha::Opcao(2)), b"\x1b[B\r");
        assert_eq!(teclas(&p, Escolha::Opcao(1)), b"\r");
    }
}

#[test]
fn free_text_in_a_menu_is_refused() {
    let p = pendencia(CONFIANCA);
    let r = responder(
        &claude(),
        &p,
        &Escolha::Texto("sim".into()),
        &QuemResponde::default(),
        &Default::default(),
    );
    assert!(r.is_err());
}

#[test]
fn bypass_warning_recommends_the_marked_option() {
    let p = pendencia(SEM_PERMISSOES);
    assert_eq!(rotulos(&p), ["No, exit", "Yes, I accept"]);
    assert_eq!(p.recomendada, Some(0));
    assert_eq!(teclas(&p, Escolha::Opcao(2)), b"\x1b[B\r");
}

#[test]
fn first_run_theme_and_login() {
    let p = pendencia(TEMA);
    assert_eq!(p.opcoes.len(), 7);
    assert_eq!(p.opcoes[0].rotulo, "Auto (match terminal)");
    assert_eq!(p.recomendada, Some(0));
    assert_eq!(teclas(&p, Escolha::Opcao(3)), b"\x1b[B\x1b[B\r");

    let p = pendencia(LOGIN);
    assert_eq!(p.resumo, "Select login method:");
    assert_eq!(p.opcoes.len(), 3);
    assert!(p.opcoes[1].rotulo.starts_with("Anthropic Console account"));
    assert_eq!(p.cursor, Some(1));
    assert_eq!(teclas(&p, Escolha::Opcao(2)), b"\x1b[B\r");
}

#[test]
fn cursor_moved_in_the_terminal_is_read_again() {
    let mut m = MaquinaEstado::nova(&claude(), 0);
    m.aplicar(Sinal::Tela(CONFIANCA.into()), 1);
    let antes = match &m.estado().estado {
        Estado::EsperandoVoce { pendencia } => pendencia.clone(),
        _ => unreachable!(),
    };
    let andou = CONFIANCA
        .replace(" ❯ No, exit", "   No, exit")
        .replace("   Yes, I trust", " ❯ Yes, I trust");
    m.aplicar(Sinal::Tela(andou), 2);
    let Estado::EsperandoVoce { pendencia: p } = &m.estado().estado else {
        unreachable!()
    };
    assert_eq!(p.id, antes.id, "a mesma pendência");
    assert_eq!(p.cursor, Some(2));
    assert_eq!(teclas(p, Escolha::Opcao(2)), b"\r");
    assert_eq!(teclas(p, Escolha::Opcao(1)), b"\x1b[A\r");
}

#[test]
fn tool_permission_of_current_claude() {
    let p = pendencia(PERMISSAO);
    assert_eq!(p.tipo, TipoPendencia::Permissao);
    assert_eq!(p.resumo, "Do you want to proceed?");
    assert_eq!(teclas(&p, Escolha::Permitir), b"1");
    assert_eq!(teclas(&p, Escolha::Sempre), b"2");
    assert_eq!(teclas(&p, Escolha::Negar), b"\x1b");
}

#[test]
fn ready_screen_matches_no_pattern() {
    assert!(casar_tela(&claude().ler_estado.tela, PRONTO).is_none());
}
