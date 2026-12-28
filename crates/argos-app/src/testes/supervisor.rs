//! Ponta a ponta: a janela inteira sobre o supervisor de verdade (`argos serve`, o binário do argos-cli em
//! `target/<perfil>/argos`), com PTYs reais, o adaptador shell e um agente falso. Tudo em pastas temporárias e com o
//! ambiente do supervisor montado à mão (nada do `~/.config/argos`, do `~/.local/state/argos` nem do Hades real);
//! nada de `claude` nem de rede. O supervisor é subido e derrubado pelo teste, não pelo app.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use argos_core::Env;
use argos_core::caminhos::Caminhos;
use argos_core::estado::Estado;
use argos_core::proposta::PedidoRecrutar;
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};

use super::{abrir_com, andar};
use crate::app::Argos;
use crate::estado::{Area, Teclado};
use crate::fonte::{Comando, EstadoSupervisor, Fonte, FonteSupervisor, OpcoesFonte};
use crate::telas::canvas::camera;

const FALSO_SH: &str = r#"#!/bin/sh
SESSAO="$2"
echo "falso pronto"
while IFS= read -r cmd; do
  case "$cmd" in
    muito)
      i=0
      while [ $i -lt 120 ]; do echo "linha $i"; i=$((i+1)); done
      echo "fim"
      ;;
    pergunta)
      printf '\033[2J\033[H'
      echo "Qual cor?"
      echo "  1. azul"
      echo "  2. verde"
      IFS= read -r r
      printf '\033[2J\033[H'
      echo "escolheu $r"
      ;;
    alt)
      printf '\033[?1049h\033[2J\033[H'
      echo "quadro final do falso"
      ;;
    sair)
      printf '\033[?1049l'
      exit 0
      ;;
    falhar)
      echo "algo deu errado"
      exit 3
      ;;
  esac
done
"#;

fn falso_toml(script: &Path) -> String {
    format!(
        r#"contrato = 1

[identidade]
id = "falso"
nome = "Agente falso"

[iniciar]
programa = "{}"
prazo_pronto_s = 20

[iniciar.sessao]
fixar = ["--sessao", "{{sessao}}"]

[mandar_prompt]
modo = "digitar"
enviar = "<enter>"

[ler_estado]
pronto_por = "primeira_saida"
saida_trabalhando_s = 2

[[ler_estado.tela]]
estado = "esperando"
pendencia = "pergunta"
regex = "Qual cor\\?"
opcoes = '''^\s*(?P<n>\d)\.\s+(?P<rotulo>.+?)\s*$'''
linhas = 10

[responder.pergunta]
opcao = "{{n}}<enter>"
texto = true
"#,
        script.display()
    )
}

/// O binário `argos` ao lado do executável do teste (`target/<perfil>/deps/..`).
fn binario_argos() -> PathBuf {
    let exe = std::env::current_exe().expect("executável do teste");
    let perfil = exe
        .parent()
        .and_then(Path::parent)
        .expect("target/<perfil>");
    let p = perfil.join("argos");
    assert!(
        p.exists(),
        "o teste ponta a ponta precisa do binário {} (cargo build -p argos-cli; o cargo test --workspace já faz)",
        p.display()
    );
    p
}

struct Ambiente {
    _tmp: tempfile::TempDir,
    raiz: PathBuf,
    caminhos: Caminhos,
    proj: PathBuf,
    bin: PathBuf,
}

impl Ambiente {
    fn novo() -> Ambiente {
        let tmp = tempfile::tempdir().unwrap();
        let raiz = tmp.path().to_path_buf();
        let caminhos = Caminhos::em(raiz.join("c"), raiz.join("e"));
        caminhos.garantir().unwrap();
        let proj = raiz.join("p");
        for d in [&proj, &raiz.join("w"), &raiz.join("h")] {
            std::fs::create_dir_all(d).unwrap();
        }
        let script = raiz.join("falso.sh");
        std::fs::write(&script, FALSO_SH).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::create_dir_all(caminhos.adaptadores()).unwrap();
        std::fs::write(
            caminhos.adaptadores().join("falso.toml"),
            falso_toml(&script),
        )
        .unwrap();
        Ambiente {
            _tmp: tmp,
            raiz,
            caminhos,
            proj,
            bin: binario_argos(),
        }
    }

    fn vars(&self) -> Vec<(&'static str, String)> {
        let s = |p: &Path| p.to_string_lossy().into_owned();
        vec![
            ("HOME", s(&self.raiz.join("h"))),
            ("ARGOS_CONFIG_DIR", s(&self.caminhos.config)),
            ("ARGOS_STATE_DIR", s(&self.caminhos.estado)),
            ("ARGOS_LANG", "pt-BR".into()),
            ("HADES_WORK_ROOT", s(&self.raiz.join("w"))),
            ("SHELL", "/bin/sh".into()),
            ("XDG_CONFIG_HOME", s(&self.raiz.join("h/.config"))),
            ("XDG_STATE_HOME", s(&self.raiz.join("h/.state"))),
        ]
    }

    fn argos(&self, args: &[&str]) -> std::process::Output {
        let mut c = Command::new(&self.bin);
        c.args(args);
        for (k, v) in self.vars() {
            c.env(k, v);
        }
        for k in [
            "HADES_NOW",
            "CLAUDECODE",
            "ARGOS_SESSAO",
            "ARGOS_PAPEL",
            "ARGOS_BIN",
        ] {
            c.env_remove(k);
        }
        c.output().unwrap()
    }

    fn subir(&self) {
        let o = self.argos(&["serve"]);
        assert!(
            o.status.success(),
            "argos serve: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    }

    fn pid(&self) -> Option<u32> {
        match argos_sessao::vida(&self.caminhos) {
            argos_sessao::Vida::Vivo { pid } => pid,
            _ => None,
        }
    }

    fn matar(&self) {
        let p = self.pid().expect("supervisor vivo");
        let _ = Command::new("kill").args(["-9", &p.to_string()]).status();
        let fim = Instant::now() + Duration::from_secs(10);
        while self.pid().is_some() && Instant::now() < fim {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn opcoes(&self) -> OpcoesFonte {
        let mut env = Env::empty();
        for (k, v) in self.vars() {
            env = env.with(k, v);
        }
        OpcoesFonte {
            env,
            caminhos: self.caminhos.clone(),
            subir: None,
            intervalo: Duration::from_millis(300),
            dir_inicial: self.proj.clone(),
            coordenador: "shell".into(),
        }
    }
}

impl Drop for Ambiente {
    fn drop(&mut self) {
        let _ = self.argos(&["parar"]);
        if let Some(p) = self.pid() {
            let _ = Command::new("kill").args(["-9", &p.to_string()]).status();
        }
    }
}

/// A fonte do supervisor sem o despertador: no teste, quem anda é o relógio da janela, e um acordar vindo da
/// thread do alimentador quebraria o agendador determinístico do gpui.
struct SemAcordar(FonteSupervisor);

impl Fonte for SemAcordar {
    fn modelo(&self) -> &crate::fonte::ModeloDoApp {
        self.0.modelo()
    }
    fn tela(&self, sessao: &str) -> Option<crate::fonte::TelaDoTerminal> {
        self.0.tela(sessao)
    }
    fn enviar(&mut self, c: Comando) {
        self.0.enviar(c)
    }
    fn passo(&mut self, agora_ms: i64) -> crate::fonte::Passo {
        self.0.passo(agora_ms)
    }
}

fn abrir_app<'a>(
    cx: &'a mut TestAppContext,
    amb: &Ambiente,
) -> (Entity<Argos>, &'a mut VisualTestContext) {
    let f = FonteSupervisor::abrir(amb.opcoes(), chrono::Utc::now().timestamp_millis());
    abrir_com(cx, Box::new(SemAcordar(f)))
}

/// Anda o relógio da janela e o de verdade (o supervisor e as threads da fonte vivem no tempo real) até `pred`.
fn esperar(
    cx: &mut VisualTestContext,
    a: &Entity<Argos>,
    o_que: &str,
    pred: impl Fn(&Argos) -> bool,
) {
    let fim = Instant::now() + Duration::from_secs(25);
    while Instant::now() < fim {
        andar(cx, 33);
        if a.read_with(&*cx, |a, _| pred(a)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let resumo = a.read_with(&*cx, |a, _| {
        let m = a.fonte.modelo();
        format!(
            "supervisor {:?}; agentes {:?}; faixas {:?}",
            m.supervisor,
            m.agentes
                .iter()
                .map(|x| (x.id().to_owned(), x.estado().estado.clone()))
                .collect::<Vec<_>>(),
            a.estado
                .faixas
                .iter()
                .map(|f| f.titulo.clone())
                .collect::<Vec<_>>()
        )
    });
    panic!("esperava {o_que}; {resumo}");
}

fn recrutar(cx: &mut VisualTestContext, a: &Entity<Argos>, adaptador: &str, dir: &Path) {
    cx.update(|_, cx| {
        a.update(cx, |a, _| {
            a.fonte.enviar(Comando::Recrutar(PedidoRecrutar {
                adaptador: adaptador.into(),
                dir: dir.to_string_lossy().into_owned(),
                ..Default::default()
            }))
        })
    });
}

fn vivo_no_canvas(a: &Argos) -> Option<String> {
    a.fonte
        .modelo()
        .vivos()
        .find(|x| a.estado.canvas.caixa_do_agente(x.id()).is_some())
        .map(|x| x.id().to_owned())
}

fn texto_da_tela(a: &Argos, s: &str) -> String {
    a.fonte
        .tela(s)
        .map(|t| t.ultimas_linhas(24).join("\n"))
        .unwrap_or_default()
}

#[gpui::test]
fn recrutar_responder_pela_caixa_dispensar_e_desfazer(cx: &mut TestAppContext) {
    let amb = Ambiente::novo();
    amb.subir();
    let (a, cx) = abrir_app(cx, &amb);
    esperar(cx, &a, "conectar", |a| {
        a.fonte.modelo().supervisor == EstadoSupervisor::Conectado
    });
    recrutar(cx, &a, "falso", &amb.proj);
    esperar(cx, &a, "o nó do falso no canvas", |a| {
        vivo_no_canvas(a).is_some()
    });
    let s = a.read_with(&*cx, |a, _| vivo_no_canvas(a).unwrap());
    esperar(cx, &a, "a tela do falso", |a| {
        texto_da_tela(a, &s).contains("falso pronto")
    });

    // Clicar no terminal do nó dá o teclado a ele; o texto vai pelo PTY.
    let p = a.read_with(&*cx, |a, _| {
        let c = &a.estado.canvas;
        let r = c.caixa_do_agente(&s).unwrap();
        let (x, y) = camera::para_tela(
            &c.camera,
            c.area,
            argos_core::canvas::Ponto {
                x: r.x + r.w / 2.0,
                y: r.y + r.h / 2.0,
            },
        );
        gpui::point(gpui::px(x + c.origem.0), gpui::px(y + c.origem.1))
    });
    cx.simulate_click(p, Modifiers::default());
    andar(cx, 66);
    assert_eq!(
        a.read_with(&*cx, |a, _| a.estado.teclado.clone()),
        Teclado::Terminal { agente: s.clone() }
    );
    cx.simulate_input("pergunta");
    cx.simulate_keystrokes("enter ctrl-]");
    andar(cx, 66);

    // Esperando você: a decisão chega à caixa; `2` responde pela caixa.
    esperar(cx, &a, "a pergunta na caixa de decisões", |a| {
        !a.estado.coluna.decisoes.is_empty()
    });
    cx.simulate_keystrokes("2");
    esperar(cx, &a, "a resposta chegar ao agente", |a| {
        texto_da_tela(a, &s).contains("escolheu 2")
    });
    esperar(cx, &a, "a caixa esvaziar", |a| {
        a.estado.coluna.decisoes.is_empty()
    });

    // Foco e dispensa; desfazer antes dos 5 s deixa o agente vivo.
    cx.update(|_, cx| {
        a.update(cx, |a, cx| {
            a.estado.canvas.selecionado = Some(s.clone());
            cx.notify();
        })
    });
    andar(cx, 66);
    cx.simulate_keystrokes("f");
    andar(cx, 66);
    assert_eq!(a.read_with(&*cx, |a, _| a.estado.area), Area::Foco);
    cx.simulate_keystrokes("d");
    andar(cx, 66);
    assert!(
        a.read_with(&*cx, |a, _| a.estado.foco.dispensa.is_some()),
        "D começa a dispensa"
    );
    cx.update(|_, cx| a.update(cx, crate::telas::foco::desfazer));
    andar(cx, 66);
    std::thread::sleep(Duration::from_secs(6));
    andar(cx, 300);
    let estado = a.read_with(&*cx, |a, _| {
        a.fonte
            .modelo()
            .agente(&s)
            .map(|x| x.estado().estado.clone())
    });
    assert!(
        estado.as_ref().is_some_and(|e| !e.terminal()),
        "desfeito, o agente segue vivo: {estado:?}"
    );

    // Agora dispensa de verdade: depois dos 5 s, a sessão encerra.
    cx.simulate_keystrokes("d");
    let fim = Instant::now() + Duration::from_secs(20);
    loop {
        andar(cx, 250);
        let acabou = a.read_with(&*cx, |a, _| {
            a.fonte
                .modelo()
                .agente(&s)
                .is_none_or(|x| x.estado().estado.terminal())
        });
        if acabou {
            break;
        }
        assert!(Instant::now() < fim, "a dispensa não encerrou o agente");
        std::thread::sleep(Duration::from_millis(100));
    }
    // Dismissed by the owner: it leaves for the History at once, it does not wait the 10 minutes.
    esperar(cx, &a, "the dismissed agent to leave the canvas", |a| {
        a.estado.canvas.caixa_do_agente(&s).is_none()
            && a.fonte.modelo().historico.iter().any(|h| h.sessao == s)
    });
}

fn escrever(cx: &mut VisualTestContext, a: &Entity<Argos>, s: &str, texto: &str) {
    cx.update(|_, cx| {
        a.update(cx, |a, _| {
            a.fonte.enviar(Comando::Escrever {
                sessao: s.to_owned(),
                bytes: texto.as_bytes().to_vec(),
            })
        })
    });
}

/// An agent that ends on its own stays on the canvas, readable: the last frame of the alternate screen (or the last
/// lines), never a black terminal. Delete takes it off at once, to the History.
#[gpui::test]
fn an_agent_that_ends_on_its_own_stays_readable_and_delete_takes_it_off(cx: &mut TestAppContext) {
    let amb = Ambiente::novo();
    amb.subir();
    let (a, cx) = abrir_app(cx, &amb);
    esperar(cx, &a, "conectar", |a| {
        a.fonte.modelo().supervisor == EstadoSupervisor::Conectado
    });
    for (comandos, esperado) in [
        ("alt\nsair\n", "quadro final do falso"),
        ("falhar\n", "algo deu errado"),
    ] {
        recrutar(cx, &a, "falso", &amb.proj);
        esperar(cx, &a, "the fake agent on the canvas", |a| {
            vivo_no_canvas(a).is_some()
        });
        let s = a.read_with(&*cx, |a, _| vivo_no_canvas(a).unwrap());
        esperar(cx, &a, "the fake agent's screen", |a| {
            texto_da_tela(a, &s).contains("falso pronto")
        });
        escrever(cx, &a, &s, comandos);
        esperar(cx, &a, "the agent to end on its own", |a| {
            a.fonte
                .modelo()
                .agente(&s)
                .is_some_and(|x| x.estado().estado.terminal())
        });
        andar(cx, 300);
        let (no_canvas, quadro) = a.read_with(&*cx, |a, _| {
            (
                a.estado.canvas.caixa_do_agente(&s).is_some(),
                a.fonte
                    .tela(&s)
                    .map(|t| t.quadro_final(10).join("\n"))
                    .unwrap_or_default(),
            )
        });
        assert!(no_canvas, "ended on its own: it stays on the canvas");
        assert!(quadro.contains(esperado), "{comandos:?}: {quadro:?}");

        // Delete, with the node selected, takes it off now: nothing to dismiss, it goes to the History.
        cx.update(|window, cx| {
            a.update(cx, |a, cx| {
                a.estado.canvas.selecionado = Some(s.clone());
                window.focus(&gpui::Focusable::focus_handle(a, cx), cx);
                cx.notify();
            })
        });
        andar(cx, 66);
        cx.simulate_keystrokes("delete");
        esperar(cx, &a, "Delete to take the ended agent off", |a| {
            a.estado.canvas.caixa_do_agente(&s).is_none()
                && a.fonte.modelo().historico.iter().any(|h| h.sessao == s)
        });
    }
}

#[gpui::test]
fn supervisor_morto_mostra_a_faixa_e_o_novo_reconecta(cx: &mut TestAppContext) {
    let amb = Ambiente::novo();
    amb.subir();
    let (a, cx) = abrir_app(cx, &amb);
    esperar(cx, &a, "conectar", |a| {
        a.fonte.modelo().supervisor == EstadoSupervisor::Conectado
    });
    recrutar(cx, &a, "shell", &amb.proj);
    esperar(cx, &a, "o shell no canvas", |a| vivo_no_canvas(a).is_some());
    let s = a.read_with(&*cx, |a, _| vivo_no_canvas(a).unwrap());
    amb.matar();
    esperar(cx, &a, "o app perceber a queda", |a| {
        a.fonte.modelo().supervisor != EstadoSupervisor::Conectado
    });
    amb.subir();
    esperar(cx, &a, "a faixa de supervisor que parou", |a| {
        matches!(a.fonte.modelo().supervisor, EstadoSupervisor::Morreu { .. })
            && a.estado
                .faixas
                .iter()
                .any(|f| f.titulo.contains("O supervisor parou"))
    });
    let encerrado = a.read_with(&*cx, |a, _| {
        a.fonte
            .modelo()
            .agente(&s)
            .map(|x| x.estado().estado.terminal())
    });
    assert_eq!(
        encerrado,
        Some(true),
        "o agente do supervisor morto fica encerrado no canvas"
    );
    assert!(
        a.read_with(&*cx, |a, _| a.estado.canvas.caixa_do_agente(&s).is_some()),
        "e continua no canvas até o dono decidir"
    );
}

/// Steps the source, in real time, until `done`.
fn step_until(f: &mut FonteSupervisor, what: &str, done: impl Fn(&FonteSupervisor) -> bool) {
    let end = Instant::now() + Duration::from_secs(25);
    while Instant::now() < end {
        f.passo(chrono::Utc::now().timestamp_millis());
        if done(f) {
            return;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    panic!("waited for {what}; agents {:?}", f.modelo().agentes);
}

/// An agent that fails while the app is closed is an ended agent when the app opens: it asks for no decision, so
/// nothing offers to dismiss it, which the supervisor would refuse.
#[test]
fn an_agent_that_failed_with_the_app_closed_comes_back_ended() {
    let env = Ambiente::novo();
    env.subir();
    let open = || FonteSupervisor::abrir(env.opcoes(), chrono::Utc::now().timestamp_millis());
    let on_canvas = |f: &FonteSupervisor| f.modelo().canvas.nos.len() == 1;
    let mut f = open();
    step_until(&mut f, "the connection", |f| {
        f.modelo().supervisor == EstadoSupervisor::Conectado
    });
    f.enviar(Comando::Recrutar(PedidoRecrutar {
        adaptador: "shell".into(),
        dir: env.proj.to_string_lossy().into_owned(),
        ..Default::default()
    }));
    step_until(&mut f, "the node", on_canvas);
    let session = f.modelo().agentes[0].id().to_owned();
    let end = Instant::now() + Duration::from_secs(10);
    while !std::fs::read_to_string(env.caminhos.canvas()).is_ok_and(|c| c.contains(&session)) {
        assert!(Instant::now() < end, "the canvas was not saved");
        f.passo(chrono::Utc::now().timestamp_millis());
        std::thread::sleep(Duration::from_millis(30));
    }
    drop(f);

    let sent = env.argos(&["prompt", &session, "exit 3"]);
    assert!(
        sent.status.success(),
        "{}",
        String::from_utf8_lossy(&sent.stderr)
    );
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let o = env.argos(&["list", "--json"]);
        if String::from_utf8_lossy(&o.stdout).contains("exit_code") {
            break;
        }
        assert!(Instant::now() < end, "the agent did not end");
        std::thread::sleep(Duration::from_millis(100));
    }
    let refused = env.argos(&["dismiss", &session]);
    assert!(!refused.status.success(), "nobody is left to dismiss");

    let mut f = open();
    step_until(&mut f, "the ended agent", |f| {
        on_canvas(f) && !f.modelo().agentes.is_empty()
    });
    let m = f.modelo();
    let state = &m.agente(&session).unwrap().estado().estado;
    assert!(
        matches!(state, Estado::Encerrado { motivo } if motivo.contains('3')),
        "{state:?}"
    );
    assert!(m.esperas().is_empty());
    let node = m.canvas.no_da_sessao(&session).unwrap().agente().unwrap();
    assert!(node.encerrado_em_ms.is_some(), "it leaves for the History");
}

#[gpui::test]
fn reabrir_o_app_encontra_os_agentes_vivos(cx: &mut TestAppContext) {
    let amb = Ambiente::novo();
    amb.subir();
    let s;
    {
        let (a, vcx) = abrir_app(cx, &amb);
        esperar(vcx, &a, "conectar", |a| {
            a.fonte.modelo().supervisor == EstadoSupervisor::Conectado
        });
        recrutar(vcx, &a, "falso", &amb.proj);
        esperar(vcx, &a, "o falso no canvas", |a| {
            vivo_no_canvas(a).is_some()
        });
        s = a.read_with(&*vcx, |a, _| vivo_no_canvas(a).unwrap());
        esperar(vcx, &a, "a tela do falso", |a| {
            texto_da_tela(a, &s).contains("falso pronto")
        });
        vcx.update(|_, cx| {
            a.update(cx, |a, _| {
                a.fonte.enviar(Comando::MandarPrompt {
                    sessao: s.clone(),
                    texto: "muito".into(),
                })
            })
        });
        esperar(vcx, &a, "the long output", |a| {
            texto_da_tela(a, &s).contains("fim")
        });
        vcx.update(|window, _| window.remove_window());
        vcx.run_until_parked();
    }
    std::thread::sleep(Duration::from_millis(500));
    let (b, vcx) = abrir_app(cx, &amb);
    esperar(
        vcx,
        &b,
        "o mesmo agente vivo, no canvas, depois de reabrir",
        |b| {
            b.fonte
                .modelo()
                .agente(&s)
                .is_some_and(|x| !matches!(x.estado().estado, Estado::Encerrado { .. }))
                && b.estado.canvas.caixa_do_agente(&s).is_some()
        },
    );
    esperar(vcx, &b, "the screen repainted from the section", |b| {
        texto_da_tela(b, &s).contains("fim")
    });
    // What had scrolled out before the app closed is above the screen, up to the first line.
    let top = b.read_with(&*vcx, |b, _| {
        let grid = b.fonte.tela(&s).unwrap();
        grid.rolar(isize::MAX / 2);
        let text = grid.com(|t| t.contents());
        grid.ir_ao_fim();
        text
    });
    assert!(top.contains("falso pronto"), "{top}");
    assert!(top.contains("linha 0"), "{top}");
}

/// Fake coordinator: opens with the trust dialog of Claude Code (a blind Enter exits), skips the lines of the brief up
/// to the first request and writes the conversation to a transcript in the Claude Code format.
const COORD_SH: &str = r#"#!/bin/sh
SESSAO="$2"
SLUG=$(printf '%s' "$PWD" | tr '/.' '--')
T="$HOME/.claude/projects/$SLUG/$SESSAO.jsonl"
mkdir -p "$(dirname "$T")"
echo " Trust this folder?"
echo " ❯ No, exit"
echo "   Yes, I trust this folder"
IFS= read -r r
case "$r" in *'[B'*) ;; *) exit 1 ;; esac
printf '\033[2J\033[H'
echo "confiou"
fala() {
  printf '{"type":"user","message":{"role":"user","content":"%s"}}\n' "$1" >> "$T"
  printf '{"type":"assistant","message":{"id":"m%s","model":"falso","stop_reason":"end_turn","content":[{"type":"text","text":"%s"}]}}\n' "$(date +%s%N)" "$2" >> "$T"
}
lendo_brief=1
while IFS= read -r linha; do
  case "$linha" in
    "Primeiro pedido do dono: "*|"First request of the owner: "*)
      p="${linha#*: }"
      lendo_brief=0
      fala "$p" "Proponho 1 agente shell para: $p"
      ;;
    *)
      [ "$lendo_brief" = 1 ] && continue
      fala "$linha" "eco: $linha"
      ;;
  esac
done
"#;

fn coord_toml(script: &Path) -> String {
    format!(
        r#"contrato = 1

[identidade]
id = "coord"
nome = "Coordenador falso"

[iniciar]
programa = "{}"
prazo_pronto_s = 20

[iniciar.prompt_inicial]
modo = "colar"

[iniciar.sessao]
fixar = ["--sessao", "{{sessao}}"]

[mandar_prompt]
modo = "digitar"
enviar = "<enter>"

[ler_estado]
pronto_por = "primeira_saida"
saida_trabalhando_s = 1

[ler_estado.sessao]
arquivo = "{{casa}}/.claude/projects/{{dir_slug}}/{{sessao}}.jsonl"
leitor = "claude-jsonl"

[[ler_estado.tela]]
estado = "esperando"
pendencia = "pergunta"
regex = "Trust this folder\\?"
opcoes = '''^\s*(?P<marca>❯)?\s*(?P<rotulo>(?:Yes|No)\b.*?)\s*$'''
menu = true
recomendada = "^Yes"

[responder.pergunta]
texto = false

[responder.pergunta.menu]
"#,
        script.display()
    )
}

fn pedir_ao_time(cx: &mut VisualTestContext, a: &Entity<Argos>, texto: &str) {
    cx.update(|_, cx| {
        a.update(cx, |a, _| {
            a.fonte.enviar(Comando::PedirAoTime {
                texto: texto.into(),
            })
        })
    });
}

fn conversa(a: &Argos) -> Vec<String> {
    a.estado.coluna.conversa.clone()
}

#[gpui::test]
fn the_coordinator_behind_a_start_dialog_answers_in_the_conversation(cx: &mut TestAppContext) {
    let amb = Ambiente::novo();
    let script = amb.raiz.join("coord.sh");
    std::fs::write(&script, COORD_SH).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        amb.caminhos.adaptadores().join("coord.toml"),
        coord_toml(&script),
    )
    .unwrap();
    amb.subir();
    let f = FonteSupervisor::abrir(
        OpcoesFonte {
            coordenador: "coord".into(),
            ..amb.opcoes()
        },
        chrono::Utc::now().timestamp_millis(),
    );
    let (a, cx) = abrir_com(cx, Box::new(SemAcordar(f)));
    esperar(cx, &a, "conectar e o coordenador disponível", |a| {
        let m = a.fonte.modelo();
        m.supervisor == EstadoSupervisor::Conectado
            && m.coordenador.indisponivel.is_none()
            && m.registro.entrada("coord").is_some()
    });

    // The request starts the coordinator in its own folder; the trust dialog becomes a decision and the conversation says it waits.
    pedir_ao_time(cx, &a, "revise a PR 1");
    esperar(cx, &a, "a confiança na caixa de decisões", |a| {
        !a.estado.coluna.decisoes.is_empty()
    });
    esperar(cx, &a, "a conversa dizer que ele espera você", |a| {
        conversa(a)
            .last()
            .is_some_and(|l| l.contains("Esperando você nas decisões: Trust this folder?"))
    });
    let (sessao, dir) = a.read_with(&*cx, |a, _| {
        let m = a.fonte.modelo();
        let s = m.coordenador.sessao.clone().expect("coordenador recrutado");
        (s.clone(), m.agente(&s).unwrap().resumo.dir.clone())
    });
    assert_eq!(
        dir,
        amb.caminhos.estado.join("coordenador").to_string_lossy(),
        "o coordenador trabalha na pasta própria, não na de onde o app abriu"
    );

    // Enter in the inbox takes the recommended option ("Yes, I trust this folder"): arrow and Enter, then the request arrives.
    cx.update(|_, cx| {
        a.update(cx, |a, cx| {
            a.estado.teclado = Teclado::Argos;
            cx.notify();
        })
    });
    andar(cx, 66);
    cx.simulate_keystrokes("enter");
    esperar(cx, &a, "a resposta do coordenador na conversa", |a| {
        conversa(a)
            .iter()
            .any(|l| l.contains("Proponho 1 agente shell para: revise a PR 1"))
    });
    let c = a.read_with(&*cx, |a, _| conversa(a));
    let voce: Vec<&String> = c.iter().filter(|l| l.starts_with("Você")).collect();
    assert_eq!(voce.len(), 1, "o pedido aparece uma vez só: {c:?}");
    assert!(voce[0].ends_with("revise a PR 1"), "{c:?}");
    assert!(
        c.iter().all(|l| !l.contains("Você é o coordenador")),
        "o brief não entra na conversa: {c:?}"
    );

    // The second request goes to the live coordinator and the answer comes back.
    pedir_ao_time(cx, &a, "e os testes?");
    esperar(cx, &a, "a segunda resposta", |a| {
        conversa(a).iter().any(|l| l.contains("eco: e os testes?"))
    });
    let c = a.read_with(&*cx, |a, _| conversa(a));
    assert_eq!(
        c.iter().filter(|l| l.starts_with("Você")).count(),
        2,
        "{c:?}"
    );
    assert!(
        a.read_with(&*cx, |a, _| a.fonte.modelo().agente(&sessao).is_some()),
        "o coordenador segue vivo"
    );
}
