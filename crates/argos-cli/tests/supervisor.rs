//! Integração de verdade: o binário `argos`, o supervisor desacoplado, PTYs reais, o adaptador shell e um agente
//! falso (script que pede permissão pelo diário do Hades-Core e faz pergunta pela tela). Tudo em pastas temporárias;
//! nada de `claude` nem de rede.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use argos_core::caminhos::Caminhos;
use argos_core::estado::{Estado, TipoPendencia};
use argos_core::protocolo::{
    CorpoPedido, CorpoServidor, ResumoConvocacao, ResumoSessao, TipoCliente,
};
use argos_sessao::{Cliente, Conexao, EventoCliente, OpcoesCliente, Vida};

const BIN: &str = env!("CARGO_BIN_EXE_argos");

const FALSO_SH: &str = r#"#!/bin/sh
# Agente falso: $1 = --sessao, $2 = id da sessão do agente.
SESSAO="$2"
J="$HADES_WORK_ROOT/_maquina/journal/_sessions/$SESSAO.jsonl"
mkdir -p "$(dirname "$J")"
ev() {
  printf '{"v":1,"ts":"%s","agent":"","session":"%s","source":"guard","kind":"%s","tool":"Bash","summary":"%s","cwd":"%s"}\n' \
    "$(date -u +%Y-%m-%dT%H:%M:%S.000Z)" "$SESSAO" "$1" "$2" "$PWD" >> "$J"
}
echo "falso pronto"
while IFS= read -r cmd; do
  case "$cmd" in
    permissao)
      ev tool_pre "ls"
      ev permission "rodar ls"
      echo "Permitir rodar ls? (s/n)"
      IFS= read -r r
      echo "resposta: $r"
      ev tool_post "ls"
      ;;
    pergunta)
      printf '\033[2J\033[H'
      echo "Qual cor?"
      echo "  1. azul"
      echo "  2. verde"
      IFS= read -r r
      printf '\033[2J\033[H'
      echo "escolheu $r"
      ev stop "fim"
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
argumentos_modelo = ["--modelo", "{{modelo}}"]

[iniciar.prompt_inicial]
modo = "colar"

[iniciar.sessao]
fixar = ["--sessao", "{{sessao}}"]

[mandar_prompt]
modo = "digitar"
enviar = "<enter>"

[ler_estado]
pronto_por = "primeira_saida"
saida_trabalhando_s = 2

[ler_estado.eventos]
trabalhando = ["tool_pre", "tool_post"]
ocioso = ["stop"]
permissao = ["permission"]

[[ler_estado.tela]]
estado = "esperando"
pendencia = "pergunta"
regex = "Qual cor\\?"
opcoes = '''^\s*(?P<n>\d)\.\s+(?P<rotulo>.+?)\s*$'''
linhas = 10

[responder.permissao]
permitir = "s<enter>"
negar = "n<enter>"

[responder.pergunta]
opcao = "{{n}}<enter>"
texto = true
"#,
        script.display()
    )
}

/// Fake agent that opens with the trust dialog of Claude Code (a cursor menu with "No, exit" marked): a blind Enter
/// exits with code 1; arrow down and Enter trusts. Then it echoes each line and writes the conversation to a transcript
/// in the Claude Code format. The line `fail` leaves an API error on the screen until the next line.
const CONFIANCA_SH: &str = r#"#!/bin/sh
SESSAO="$2"
SLUG=$(printf '%s' "$PWD" | tr '/.' '--')
T="$HOME/.claude/projects/$SLUG/$SESSAO.jsonl"
mkdir -p "$(dirname "$T")"
printf '\033[2J\033[H'
echo " Trust this folder?"
echo ""
echo " $PWD"
echo ""
echo " ❯ No, exit"
echo "   Yes, I trust this folder"
echo ""
echo " enter to confirm · esc to cancel"
IFS= read -r r
case "$r" in
  *'[B'*) ;;
  *) echo "nao confiou"; exit 1 ;;
esac
printf '\033[2J\033[H'
echo "confiou"
while IFS= read -r linha; do
  if [ "$linha" = fail ]; then
    printf '\033[2J\033[H'
    echo "API Error: overloaded"
    erro=1
    continue
  fi
  if [ -n "$erro" ]; then printf '\033[2J\033[H'; erro=; fi
  printf '{"type":"user","message":{"role":"user","content":"%s"}}\n' "$linha" >> "$T"
  printf '{"type":"assistant","message":{"id":"m%s","model":"falso","stop_reason":"end_turn","content":[{"type":"text","text":"eco: %s"}]}}\n' "$(date +%s%N)" "$linha" >> "$T"
  echo "recebi: $linha"
done
"#;

fn confianca_toml(script: &Path) -> String {
    format!(
        r#"contrato = 1

[identidade]
id = "confianca"
nome = "Agente com diálogo"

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

[[ler_estado.tela]]
estado = "erro"
regex = "API Error: .*"

[responder.pergunta]
texto = false

[responder.pergunta.menu]
"#,
        script.display()
    )
}

/// Pastas temporárias e o ambiente que os processos do teste recebem.
struct Ambiente {
    _tmp: tempfile::TempDir,
    raiz: PathBuf,
    caminhos: Caminhos,
    work: PathBuf,
    proj: PathBuf,
}

impl Ambiente {
    fn novo() -> Ambiente {
        let tmp = tempfile::tempdir().unwrap();
        // caminho curto: o socket Unix tem limite de ~100 bytes
        let raiz = tmp.path().to_path_buf();
        let caminhos = Caminhos::em(raiz.join("c"), raiz.join("e"));
        caminhos.garantir().unwrap();
        let work = raiz.join("w");
        let proj = raiz.join("p");
        for d in [&work, &proj, &raiz.join("h")] {
            std::fs::create_dir_all(d).unwrap();
        }
        Ambiente {
            _tmp: tmp,
            raiz,
            caminhos,
            work,
            proj,
        }
    }

    fn com_falso(self) -> Ambiente {
        let script = self.raiz.join("falso.sh");
        std::fs::write(&script, FALSO_SH).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::create_dir_all(self.caminhos.adaptadores()).unwrap();
        std::fs::write(
            self.caminhos.adaptadores().join("falso.toml"),
            falso_toml(&script),
        )
        .unwrap();
        self
    }

    fn com_confianca(self) -> Ambiente {
        let script = self.raiz.join("confianca.sh");
        std::fs::write(&script, CONFIANCA_SH).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::create_dir_all(self.caminhos.adaptadores()).unwrap();
        std::fs::write(
            self.caminhos.adaptadores().join("confianca.toml"),
            confianca_toml(&script),
        )
        .unwrap();
        self
    }

    /// Waits until the screen of the agent satisfies `pred`.
    fn esperar_tela(&self, id: &str, o_que: &str, pred: impl Fn(&str) -> bool) -> String {
        let fim = Instant::now() + Duration::from_secs(20);
        loop {
            let t = self.ok(&["tela", id]);
            if pred(&t) {
                return t;
            }
            assert!(Instant::now() < fim, "esperava {o_que}; tela:\n{t}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn vars(&self) -> Vec<(&'static str, String)> {
        let s = |p: &Path| p.to_string_lossy().into_owned();
        vec![
            ("HOME", s(&self.raiz.join("h"))),
            ("ARGOS_CONFIG_DIR", s(&self.caminhos.config)),
            ("ARGOS_STATE_DIR", s(&self.caminhos.estado)),
            ("HADES_WORK_ROOT", s(&self.work)),
            // What these tests read is in Portuguese; `english_is_the_default` covers the other language.
            ("ARGOS_LANG", "pt-BR".into()),
            ("SHELL", "/bin/sh".into()),
            ("XDG_CONFIG_HOME", s(&self.raiz.join("h/.config"))),
            ("XDG_STATE_HOME", s(&self.raiz.join("h/.state"))),
        ]
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(BIN);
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
        c
    }

    fn argos(&self, args: &[&str]) -> Output {
        self.cmd(args).output().unwrap()
    }

    /// Roda e exige sucesso; devolve a saída padrão.
    fn ok(&self, args: &[&str]) -> String {
        let o = self.argos(args);
        assert!(
            o.status.success(),
            "argos {args:?} saiu com {}:\n{}\n{}",
            o.status,
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).trim().to_owned()
    }

    fn conexao(&self) -> Conexao {
        Conexao::conectar(
            &self.caminhos,
            TipoCliente::Cli,
            Some("teste"),
            Duration::from_secs(5),
        )
        .unwrap()
    }

    fn sessoes(&self) -> Vec<ResumoSessao> {
        match self.conexao().pedir(CorpoPedido::ListarSessoes).unwrap() {
            CorpoServidor::Sessoes { sessoes } => sessoes,
            o => panic!("{o:?}"),
        }
    }

    fn sessao(&self, id: &str) -> ResumoSessao {
        self.sessoes().into_iter().find(|s| s.sessao == id).unwrap()
    }

    /// Espera o agente chegar a um estado que satisfaz `pred`.
    fn esperar(&self, id: &str, o_que: &str, pred: impl Fn(&ResumoSessao) -> bool) -> ResumoSessao {
        let fim = Instant::now() + Duration::from_secs(20);
        let mut ultimo = None;
        while Instant::now() < fim {
            let s = self.sessao(id);
            if pred(&s) {
                return s;
            }
            ultimo = Some(s);
            std::thread::sleep(Duration::from_millis(100));
        }
        let tela = self.argos(&["tela", id]);
        panic!(
            "esperava {o_que}; último: {:?}\ntela:\n{}",
            ultimo.map(|s| s.estado),
            String::from_utf8_lossy(&tela.stdout)
        );
    }

    fn pid_supervisor(&self) -> u32 {
        match argos_sessao::vida(&self.caminhos) {
            Vida::Vivo { pid: Some(p) } => p,
            v => panic!("supervisor não está vivo: {v:?}"),
        }
    }

    fn diario(&self, sessao_agente: &str) -> String {
        std::fs::read_to_string(
            self.work
                .join("_maquina/journal/_sessions")
                .join(format!("{sessao_agente}.jsonl")),
        )
        .unwrap_or_default()
    }
}

impl Drop for Ambiente {
    fn drop(&mut self) {
        let _ = self.argos(&["parar"]);
        if let Vida::Vivo { pid: Some(p) } = argos_sessao::vida(&self.caminhos) {
            let _ = Command::new("kill").args(["-9", &p.to_string()]).status();
        }
    }
}

fn trabalhando(s: &ResumoSessao) -> bool {
    matches!(s.estado.estado, Estado::Trabalhando)
}

fn esperando(tipo: TipoPendencia) -> impl Fn(&ResumoSessao) -> bool {
    move |s| matches!(&s.estado.estado, Estado::EsperandoVoce { pendencia } if pendencia.tipo == tipo)
}

/// The same commands without the variable of the tests: `ARGOS_LANG=en`, and then the choice kept by Settings.
#[test]
fn the_texts_follow_the_variable_and_then_the_preferences() {
    let a = Ambiente::novo();
    let run = |lang: Option<&str>| {
        let mut c = a.cmd(&["list"]);
        c.env_remove("ARGOS_LANG");
        if let Some(l) = lang {
            c.env("ARGOS_LANG", l);
        }
        String::from_utf8_lossy(&c.output().unwrap().stdout).into_owned()
    };
    let (english, portuguese) = (
        "the supervisor is not running",
        "supervisor não está rodando",
    );
    assert!(run(Some("en")).contains(english));
    assert!(run(Some("pt-BR")).contains(portuguese));
    let prefs = a.caminhos.preferencias();
    std::fs::create_dir_all(prefs.parent().unwrap()).unwrap();
    std::fs::write(&prefs, r#"{"language": "en"}"#).unwrap();
    assert!(run(None).contains(english));
    assert!(run(Some("pt-BR")).contains(portuguese), "the variable wins");
}

#[test]
fn fluxo_completo_com_o_agente_falso() {
    let a = Ambiente::novo().com_falso();
    let proj = a.proj.to_string_lossy().into_owned();
    let id = a.ok(&["recrutar", "falso", "--dir", &proj, "--quieto"]);
    assert_eq!(id.len(), 8, "id da sessão: {id}");
    let s = a.esperar(&id, "trabalhando", trabalhando);
    let sa = s
        .sessao_agente
        .clone()
        .expect("o adaptador fixa a sessão do agente");

    // permissão pelo diário (fonte 1, não inferida)
    a.ok(&["prompt", &id, "permissao"]);
    let s = a.esperar(
        &id,
        "esperando permissão",
        esperando(TipoPendencia::Permissao),
    );
    assert!(!s.estado.inferido);
    let est = a.ok(&["estado", &id]);
    assert!(est.contains("Permitir uma vez (recomendada)"), "{est}");
    a.ok(&["responder", &id, "permitir"]);
    a.esperar(&id, "trabalhando depois de responder", trabalhando);
    assert!(a.ok(&["tela", &id]).contains("resposta: s"));

    // pergunta pela tela (fonte 3, inferida, com opções)
    a.ok(&["prompt", &id, "pergunta"]);
    let s = a.esperar(
        &id,
        "esperando pergunta",
        esperando(TipoPendencia::Pergunta),
    );
    assert!(s.estado.inferido);
    let Estado::EsperandoVoce { pendencia } = &s.estado.estado else {
        unreachable!()
    };
    let rotulos: Vec<&str> = pendencia.opcoes.iter().map(|o| o.rotulo.as_str()).collect();
    assert_eq!(rotulos, vec!["azul", "verde"]);
    // responder fora da pendência é erro de uso
    let o = a.argos(&["responder", &id, "talvez"]);
    assert_eq!(o.status.code(), Some(2));
    a.ok(&["responder", &id, "2"]);
    a.esperar(&id, "ocioso pelo evento stop", |s| {
        matches!(s.estado.estado, Estado::Ocioso)
    });
    assert!(a.ok(&["tela", &id, "--linhas", "1"]).contains("escolheu 2"));

    // dispensar, desfazer, dispensar
    let saida = a.ok(&["dispensar", &id]);
    assert!(saida.contains("argos undo"), "{saida}");
    assert!(a.sessao(&id).dispensando_ate_ms.is_some());
    a.ok(&["desfazer"]);
    assert!(a.sessao(&id).dispensando_ate_ms.is_none());
    std::thread::sleep(Duration::from_millis(5_500));
    assert!(
        !a.sessao(&id).estado.estado.terminal(),
        "desfeito não encerra"
    );
    a.ok(&["dispensar", &id]);
    let s = a.esperar(&id, "encerrado", |s| s.estado.estado.terminal());
    assert_eq!(
        s.estado.estado,
        Estado::Encerrado {
            motivo: "Dispensado".into()
        }
    );
    // desfazer depois da janela é recusado
    assert_eq!(a.argos(&["desfazer"]).status.code(), Some(5));

    // o diário registrou o que o Argos fez
    let d = a.diario(&sa);
    for k in ["argos.recrutado", "argos.respondido", "argos.dispensado"] {
        let fim = Instant::now() + Duration::from_secs(5);
        while !a.diario(&sa).contains(k) && Instant::now() < fim {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(a.diario(&sa).contains(k), "falta {k} no diário:\n{d}");
    }
}

#[test]
fn a_start_dialog_becomes_a_decision_and_holds_the_prompts() {
    let a = Ambiente::novo().com_confianca();
    let proj = a.proj.to_string_lossy().into_owned();
    let id = a.ok(&[
        "recrutar",
        "confianca",
        "--dir",
        &proj,
        "--quieto",
        "--prompt",
        "primeiro",
    ]);
    let s = a.esperar(
        &id,
        "esperando a confiança",
        esperando(TipoPendencia::Pergunta),
    );
    let Estado::EsperandoVoce { pendencia: p } = &s.estado.estado else {
        unreachable!()
    };
    let rotulos: Vec<&str> = p.opcoes.iter().map(|o| o.rotulo.as_str()).collect();
    assert_eq!(rotulos, ["No, exit", "Yes, I trust this folder"]);
    assert_eq!(p.recomendada, Some(1), "confiar é a recomendada");
    assert_eq!(p.cursor, Some(1), "the cursor is on No, exit");
    assert!(!p.aceita_texto);

    // stopped at the dialog: still waiting for you (never idle), and the initial prompt was not sent (its Enter would pick "No")
    std::thread::sleep(Duration::from_millis(1_500));
    let s = a.sessao(&id);
    assert!(
        matches!(s.estado.estado, Estado::EsperandoVoce { .. }),
        "{:?}",
        s.estado.estado
    );
    let t = a.ok(&["tela", &id]);
    assert!(!t.contains("primeiro") && !t.contains("nao confiou"), "{t}");
    let est = a.ok(&["estado", &id]);
    assert!(
        est.contains("Yes, I trust this folder (recomendada)"),
        "{est}"
    );

    // a request too early goes to the queue, behind the initial one
    let saida = a.ok(&["prompt", &id, "segundo"]);
    assert!(saida.contains("Na fila (2º)"), "{saida}");
    assert!(saida.contains("Trust this folder?"), "{saida}");

    // free text in a menu is refused; the recommended option moves with the arrow and confirms
    assert_ne!(
        a.argos(&["responder", &id, "--texto", "sim"]).status.code(),
        Some(0)
    );
    a.ok(&["responder", &id, "recomendada"]);
    let t = a.esperar_tela(&id, "os dois prompts, na ordem", |t| {
        t.contains("recebi: segundo")
    });
    let i1 = t.find("recebi: primeiro").expect("o inicial chegou");
    let i2 = t.find("recebi: segundo").unwrap();
    assert!(t.contains("confiou") && i1 < i2, "{t}");

    // the conversation comes from the transcript: what arrived and what the agent answered
    let fim = Instant::now() + Duration::from_secs(10);
    let conversa = loop {
        let c = a.ok(&["conversa", &id, "--json"]);
        if c.contains("eco: segundo") {
            break c;
        }
        assert!(Instant::now() < fim, "conversa: {c}");
        std::thread::sleep(Duration::from_millis(200));
    };
    let v: serde_json::Value = serde_json::from_str(&conversa).unwrap();
    let falas: Vec<(&str, &str)> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["quem"].as_str().unwrap(), f["texto"].as_str().unwrap()))
        .collect();
    assert_eq!(
        falas,
        [
            ("dono", "primeiro"),
            ("agente", "eco: primeiro"),
            ("dono", "segundo"),
            ("agente", "eco: segundo"),
        ]
    );
}

#[test]
fn a_prompt_reaches_an_agent_in_error_while_it_lives() {
    // An error on the screen does not clear by itself; another prompt is how the agent leaves it, so it is not held.
    let a = Ambiente::novo().com_confianca();
    let proj = a.proj.to_string_lossy().into_owned();
    let id = a.ok(&["recrutar", "confianca", "--dir", &proj, "--quieto"]);
    a.esperar(&id, "esperando", esperando(TipoPendencia::Pergunta));
    a.ok(&["responder", &id, "recomendada"]);
    a.esperar_tela(&id, "trusted", |t| t.contains("confiou"));
    a.ok(&["prompt", &id, "fail"]);
    a.esperar(
        &id,
        "in error",
        |s| matches!(&s.estado.estado, Estado::Erro { motivo } if motivo.contains("overloaded")),
    );
    // Past the moment the error was drawn, nothing but the error could hold the prompt.
    std::thread::sleep(Duration::from_millis(1_000));
    assert!(
        matches!(a.sessao(&id).estado.estado, Estado::Erro { .. }),
        "still in error"
    );
    let saida = a.ok(&["prompt", &id, "again"]);
    assert!(!saida.contains("Na fila"), "{saida}");
    a.esperar_tela(&id, "the prompt in error", |t| t.contains("recebi: again"));
    a.esperar(&id, "out of the error", |s| {
        !matches!(s.estado.estado, Estado::Erro { .. })
    });
}

#[test]
fn no_exit_picked_by_the_owner_ends_the_agent() {
    // picking option 1 ("No, exit") moves zero places and confirms: the agent exits, as in Claude Code
    let a = Ambiente::novo().com_confianca();
    let proj = a.proj.to_string_lossy().into_owned();
    let id = a.ok(&[
        "recrutar",
        "confianca",
        "--dir",
        &proj,
        "--quieto",
        "--prompt",
        "oi",
    ]);
    a.esperar(&id, "esperando", esperando(TipoPendencia::Pergunta));
    a.ok(&["responder", &id, "1"]);
    let s = a.esperar(&id, "saiu", |s| {
        matches!(s.estado.estado, Estado::Erro { .. }) || s.estado.estado.terminal()
    });
    assert!(
        matches!(&s.estado.estado, Estado::Erro { motivo } if motivo.contains("1")),
        "{:?}",
        s.estado.estado
    );
}

#[test]
fn shell_supervisor_sobrevive_ao_cliente_e_erros_tem_codigo() {
    let a = Ambiente::novo();
    // sem supervisor: listar diz que não há; estado sai com 3
    assert!(a.ok(&["listar"]).contains("supervisor não está rodando"));
    assert_eq!(a.argos(&["estado", "x"]).status.code(), Some(3));

    let proj = a.proj.to_string_lossy().into_owned();
    let id = a.ok(&[
        "recrutar",
        "shell",
        "--dir",
        &proj,
        "--quieto",
        "--prompt",
        "echo inicio-$((40+2))",
    ]);
    let pid = a.pid_supervisor();
    // o cliente (o processo da CLI) já saiu; o supervisor e o agente seguem
    let s = a.esperar(&id, "pronto", |s| {
        !matches!(s.estado.estado, Estado::Iniciando)
    });
    assert!(s.pid.is_some());
    let fim = Instant::now() + Duration::from_secs(10);
    while !a.ok(&["tela", &id]).contains("inicio-42") {
        assert!(
            Instant::now() < fim,
            "o prompt inicial não chegou:\n{}",
            a.ok(&["tela", &id])
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    a.ok(&["prompt", &id, "echo ola-$((1+1))"]);
    let fim = Instant::now() + Duration::from_secs(10);
    while !a.ok(&["tela", &id]).contains("ola-2") {
        assert!(
            Instant::now() < fim,
            "o prompt não chegou:\n{}",
            a.ok(&["tela", &id])
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(a.pid_supervisor(), pid);
    assert_eq!(a.ok(&["serve"]), "", "segundo serve só avisa");
    assert_eq!(a.pid_supervisor(), pid, "um supervisor só por usuário");

    // listar e --json
    let t = a.ok(&["listar"]);
    assert!(t.starts_with("SESSÃO") && t.contains(&id), "{t}");
    let j: serde_json::Value = serde_json::from_str(&a.ok(&["listar", "--json"])).unwrap();
    assert_eq!(j[0]["sessao"], serde_json::json!(id));
    // The codes do not follow the language, unlike the texts next to them.
    for lang in ["en", "pt-BR"] {
        let json = |args: &[&str]| -> serde_json::Value {
            let o = a.cmd(args).env("ARGOS_LANG", lang).output().unwrap();
            serde_json::from_slice(&o.stdout).unwrap()
        };
        let state = &json(&["list", "--json"])[0]["estado"];
        assert!(
            ["working", "idle"].contains(&state["state"].as_str().unwrap()),
            "{state}"
        );
        assert_eq!(state["source"], "output");
        let adapters = json(&["adapters", "list", "--json"]);
        let shell = adapters
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == "shell")
            .unwrap();
        assert_eq!(shell["source"], "built_in");
        assert_eq!(shell["state"], "ready");
    }

    // erros com código: agente inexistente (4), adaptador inexistente (5), troca sem declarar (5)
    assert_eq!(a.argos(&["estado", "nao-existe"]).status.code(), Some(4));
    assert_eq!(
        a.argos(&["recrutar", "nao-existe", "--dir", &proj])
            .status
            .code(),
        Some(5)
    );
    let o = a.argos(&["trocar-modelo", &id, "opus"]);
    assert_eq!(o.status.code(), Some(5));
    assert!(String::from_utf8_lossy(&o.stderr).contains("não declara como trocar o modelo"));
    // o socket é só do dono
    let modo = std::fs::metadata(a.caminhos.socket())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(modo & 0o777, 0o600);

    // adaptadores: listar e testar o shell (sobe um agente de prova e o dispensa)
    let l = a.ok(&["adaptadores", "listar"]);
    assert!(l.contains("shell") && l.contains("de fábrica"), "{l}");
    let t = a.ok(&["adaptadores", "testar", "shell", "--dir", &proj]);
    assert!(
        t.contains("ok  Iniciar") && t.contains("Trocar modelo: O adaptador não declara"),
        "{t}"
    );

    // parar encerra os agentes com o motivo
    a.ok(&["parar"]);
    assert_eq!(argos_sessao::vida(&a.caminhos), Vida::Morto);
    assert!(!a.caminhos.socket().exists());
}

#[test]
fn coordenador_propoe_e_so_executa_depois_de_aceitar() {
    let a = Ambiente::novo();
    let proj = a.proj.to_string_lossy().into_owned();
    // without --dir: the coordinator's own folder in the Argos state, never the folder it was called from
    let saida = a.ok(&["coordenador", "--adaptador", "shell", "--sem-brief"]);
    let coord = saida.trim_start_matches("Coordenador: ").to_owned();
    a.esperar(&coord, "coordenador pronto", |s| {
        !matches!(s.estado.estado, Estado::Iniciando)
    });
    assert!(a.sessao(&coord).coordenador);
    let pasta = a.caminhos.estado.join("coordenador");
    assert!(pasta.is_dir());
    assert_eq!(a.sessao(&coord).dir, pasta.to_string_lossy());
    // um só coordenador vivo
    assert_eq!(
        a.ok(&[
            "coordenador",
            "--adaptador",
            "shell",
            "--sem-brief",
            "--dir",
            &proj
        ]),
        format!("Coordenador: {coord}")
    );
    // o coordenador roda a CLI no terminal dele: vira proposta
    a.ok(&[
        "prompt",
        &coord,
        &format!("argos recrutar shell --dir {proj} --nome via-coordenador; argos trocar-modelo Coordenador opus; echo fim-$?"),
    ]);
    let fim = Instant::now() + Duration::from_secs(15);
    let propostas = loop {
        let mut c = a.conexao();
        if let CorpoServidor::Propostas { propostas } =
            c.pedir(CorpoPedido::ListarPropostas).unwrap()
            && !propostas.is_empty()
        {
            break propostas;
        }
        assert!(
            Instant::now() < fim,
            "a proposta não chegou:\n{}",
            a.ok(&["tela", &coord])
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(propostas.len(), 1);
    assert_eq!(propostas[0].autor.as_deref(), Some(coord.as_str()));
    assert_eq!(propostas[0].pendencia.tipo, TipoPendencia::Proposta);
    assert!(
        a.sessoes().iter().all(|s| s.nome != "via-coordenador"),
        "nada antes de aceitar"
    );
    // o que é só do dono é recusado ao coordenador (código 5)
    let fim = Instant::now() + Duration::from_secs(10);
    while !a.ok(&["tela", &coord]).contains("fim-5") {
        assert!(Instant::now() < fim, "{}", a.ok(&["tela", &coord]));
        std::thread::sleep(Duration::from_millis(100));
    }
    let tela = a.ok(&["tela", &coord]);
    assert!(tela.contains("Só o dono pode"), "{tela}");
    assert!(
        a.ok(&["proposta", "listar"])
            .contains("Recrutar 1 agente (shell)")
    );
    let r = a.ok(&["proposta", "decidir", &propostas[0].id, "aceitar"]);
    assert!(r.starts_with("Recrutou 1 agente"), "{r}");
    assert!(a.sessoes().iter().any(|s| s.nome == "via-coordenador"));
    assert_eq!(
        a.argos(&["proposta", "decidir", &propostas[0].id, "aceitar"])
            .status
            .code(),
        Some(4),
        "decidida não volta"
    );
}

impl Ambiente {
    /// Types a command in the terminal of an agent, and waits until `file` has the exit code of what it ran.
    fn run_inside(&self, session: &str, command: &str, file: &str) -> (i32, String) {
        let out = self.raiz.join(file);
        self.ok(&[
            "prompt",
            session,
            &command.replace("OUT", &out.to_string_lossy()),
        ]);
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let text = std::fs::read_to_string(&out).unwrap_or_default();
            if let Some((said, code)) = text.trim_end().rsplit_once("exit=")
                && let Ok(code) = code.parse()
            {
                return (code, said.to_owned());
            }
            assert!(
                Instant::now() < end,
                "`{command}` did not end: {text}\n{}",
                self.ok(&["screen", session])
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn proposals(&self) -> Vec<argos_core::protocolo::PropostaAberta> {
        match self.conexao().pedir(CorpoPedido::ListarPropostas).unwrap() {
            CorpoServidor::Propostas { propostas } => propostas,
            o => panic!("{o:?}"),
        }
    }
}

/// What runs inside an agent proposes, whichever agent it is and however it was started.
#[test]
fn what_runs_inside_an_agent_only_proposes() {
    let a = Ambiente::novo();
    let coordinator = a
        .ok(&["coordinator", "--adapter", "shell", "--no-brief"])
        .rsplit(' ')
        .next()
        .unwrap()
        .to_owned();
    let shell = a.ok(&["recruit", "shell", "--name", "terminal", "--quiet"]);
    let before = a.sessoes().len();

    let (code, said) = a.run_inside(
        &shell,
        "argos recruit shell --name one > OUT 2>&1; echo exit=$? >> OUT",
        "one",
    );
    assert_eq!(code, 0, "{said}");
    let p = a.proposals().remove(0);
    assert_eq!(p.autor.as_deref(), Some(shell.as_str()));

    // Started apart from the terminal, in the ways a shell has.
    for (i, session, line) in [
        (0, &coordinator, "setsid -f sh -c 'CMD'"),
        (1, &shell, "setsid -f sh -c 'CMD'"),
        (
            2,
            &coordinator,
            "(nohup sh -c 'sleep 0.3; CMD' > /dev/null 2>&1 &)",
        ),
        (3, &coordinator, "(setsid sh -c '(sleep 0.3; CMD) &' &)"),
        (
            4,
            &coordinator,
            "setsid -f env -i PATH=\"$PATH\" HOME=\"$HOME\" ARGOS_STATE_DIR=\"$ARGOS_STATE_DIR\" sh -c 'sleep 0.3; CMD'",
        ),
    ] {
        let line = line.replace(
            "CMD",
            &format!(
                "argos proposal decide {} accept > OUT 2>&1; echo exit=$? >> OUT",
                p.id
            ),
        );
        let (code, said) = a.run_inside(session, &line, &format!("apart{i}"));
        assert_eq!(code, 5, "{line}: {said}");
    }
    assert_eq!(a.proposals().len(), 1);
    assert_eq!(a.sessoes().len(), before);

    // What the command does on its own, without a request, follows the same rule.
    for (i, command) in ["stop", "squad retire none"].iter().enumerate() {
        let (code, said) = a.run_inside(
            &shell,
            &format!("env -u ARGOS_SESSAO argos {command} > OUT 2>&1; echo exit=$? >> OUT"),
            &format!("alone{i}"),
        );
        assert_eq!(code, 5, "{command}: {said}");
    }

    // What an agent left behind is still not the owner, and is of no agent.
    let late = a.raiz.join("late");
    a.ok(&[
        "prompt",
        &shell,
        &format!(
            "setsid -f sh -c 'sleep 2; argos recruit shell --name late; echo done > {}'; exit 0",
            late.display()
        ),
    ]);
    let end = Instant::now() + Duration::from_secs(20);
    while !late.exists() {
        assert!(Instant::now() < end, "the late command did not run");
        std::thread::sleep(Duration::from_millis(100));
    }
    let p = a.proposals();
    assert_eq!(p.len(), 2);
    assert_eq!(p[1].autor, None);
    assert_eq!(a.sessao(&shell).pid, None, "it ended");

    // The owner decides from outside.
    a.ok(&["proposal", "decide", &p[1].id, "accept"]);
    a.wait_for_agent("late");
}

/// A prompt ends with the key that sends it, which would answer what the agent is asking the owner.
#[test]
fn an_agent_does_not_write_to_one_that_waits_for_the_owner() {
    let a = Ambiente::novo().com_falso();
    let shell = a.ok(&["recruit", "shell", "--quiet"]);
    let asks = a.ok(&["recruit", "falso", "--quiet"]);
    a.esperar(&asks, "ready", |s| {
        !matches!(s.estado.estado, Estado::Iniciando)
    });
    a.ok(&["prompt", &asks, "permissao"]);
    a.esperar(&asks, "permission", esperando(TipoPendencia::Permissao));
    let (code, said) = a.run_inside(
        &shell,
        &format!("argos prompt {asks} s > OUT 2>&1; echo exit=$? >> OUT"),
        "prompt",
    );
    assert_eq!(code, 5, "{said}");
    assert!(esperando(TipoPendencia::Permissao)(&a.sessao(&asks)));
}

/// The orphans of the agents belong to the supervisor: it collects those that end, and stops with nobody left.
#[test]
fn orphans_are_collected_and_end_with_the_supervisor() {
    let a = Ambiente::novo();
    let shell = a.ok(&["recruit", "shell", "--quiet"]);
    let pid = a.raiz.join("pid");
    a.ok(&[
        "prompt",
        &shell,
        &format!(
            "for i in 1 2 3; do setsid -f true; done; setsid -f nohup sh -c 'trap \"\" HUP TERM; echo $$ > {}; while :; do sleep 1; done'",
            pid.display()
        ),
    ]);
    let end = Instant::now() + Duration::from_secs(20);
    let left = loop {
        if let Ok(p) = std::fs::read_to_string(&pid)
            .unwrap_or_default()
            .trim()
            .parse::<u32>()
        {
            break p;
        }
        assert!(Instant::now() < end, "the orphan did not start");
        std::thread::sleep(Duration::from_millis(100));
    };
    let supervisor = a.pid_supervisor();
    let ended_children = || {
        std::fs::read_dir("/proc")
            .unwrap()
            .flatten()
            .filter_map(|e| std::fs::read_to_string(e.path().join("stat")).ok())
            .filter(|s| {
                let mut f = s[s.rfind(')').unwrap() + 1..].split_whitespace();
                f.next() == Some("Z") && f.next() == Some(&supervisor.to_string())
            })
            .count()
    };
    std::thread::sleep(Duration::from_secs(5));
    let end = Instant::now() + Duration::from_secs(10);
    while ended_children() > 0 {
        assert!(Instant::now() < end, "{} not collected", ended_children());
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(Path::new(&format!("/proc/{left}")).exists());
    a.ok(&["stop"]);
    // It ended; who collects it now is the system, in its own time.
    let state = std::fs::read_to_string(format!("/proc/{left}/stat")).unwrap_or_default();
    assert!(
        state.is_empty() || state[state.rfind(')').unwrap()..].starts_with(") Z"),
        "{state}"
    );
}

fn proximo(
    rx: &Receiver<EventoCliente>,
    o_que: &str,
    pred: impl Fn(&EventoCliente) -> bool,
) -> EventoCliente {
    let fim = Instant::now() + Duration::from_secs(20);
    let mut vistos = Vec::new();
    while Instant::now() < fim {
        if let Ok(e) = rx.recv_timeout(Duration::from_millis(100)) {
            if pred(&e) {
                return e;
            }
            vistos.push(e);
        }
    }
    panic!("esperava {o_que}; vieram {vistos:?}");
}

#[test]
fn cliente_sobe_reconecta_e_percebe_supervisor_morto() {
    let a = Ambiente::novo();
    // o app sobe o supervisor com o próprio ambiente: um invólucro passa o do teste
    let inv = a.raiz.join("argos-inv.sh");
    let mut t = String::from("#!/bin/sh\n");
    for (k, v) in a.vars() {
        t.push_str(&format!("export {k}='{v}'\n"));
    }
    t.push_str(&format!("exec '{BIN}' \"$@\"\n"));
    std::fs::write(&inv, t).unwrap();
    std::fs::set_permissions(&inv, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut o = OpcoesCliente::novas(a.caminhos.clone(), "teste");
    o.subir = Some(inv);
    o.intervalo = Duration::from_millis(300);
    o.prazo = Duration::from_millis(800);
    let (cliente, rx) = Cliente::iniciar(o);

    proximo(&rx, "sem supervisor", |e| {
        matches!(e, EventoCliente::SupervisorMorreu { pid_anterior: None })
    });
    let EventoCliente::Conectado { pid, novo, .. } = proximo(&rx, "conectado", |e| {
        matches!(e, EventoCliente::Conectado { .. })
    }) else {
        unreachable!()
    };
    assert!(!novo);
    assert_eq!(a.pid_supervisor(), pid);
    let id = cliente.pedir(CorpoPedido::ListarSessoes);
    proximo(
        &rx,
        "resposta",
        |e| matches!(e, EventoCliente::Resposta { id: i, corpo: CorpoServidor::Sessoes { .. } } if *i == id),
    );

    // parado (SIGSTOP): vivo, mas não responde
    let p = pid.to_string();
    Command::new("kill").args(["-STOP", &p]).status().unwrap();
    proximo(
        &rx,
        "não responde",
        |e| matches!(e, EventoCliente::NaoResponde { pid: Some(x), .. } if *x == pid),
    );
    assert!(!cliente.conectado());
    Command::new("kill").args(["-CONT", &p]).status().unwrap();
    let EventoCliente::Conectado { pid: p2, novo, .. } = proximo(&rx, "reconectado", |e| {
        matches!(e, EventoCliente::Conectado { .. })
    }) else {
        unreachable!()
    };
    assert_eq!((p2, novo), (pid, false));

    // morto (SIGKILL): percebe pelo pidfile e sobe outro
    Command::new("kill").args(["-KILL", &p]).status().unwrap();
    proximo(
        &rx,
        "morreu",
        |e| matches!(e, EventoCliente::SupervisorMorreu { pid_anterior: Some(x) } if *x == pid),
    );
    proximo(&rx, "subindo", |e| matches!(e, EventoCliente::Subindo));
    let EventoCliente::Conectado { pid: p3, novo, .. } = proximo(&rx, "outro supervisor", |e| {
        matches!(e, EventoCliente::Conectado { .. })
    }) else {
        unreachable!()
    };
    assert!(novo && p3 != pid);
    cliente.encerrar();
}

/// Próximo evento empurrado que satisfaz `pred`, numa conexão síncrona.
fn evento(c: &mut Conexao, o_que: &str, pred: impl Fn(&CorpoServidor) -> bool) -> CorpoServidor {
    let fim = Instant::now() + Duration::from_secs(15);
    let mut vistos = Vec::new();
    while Instant::now() < fim {
        if let Some(e) = c.proximo_evento().unwrap() {
            if pred(&e) {
                return e;
            }
            vistos.push(format!("{e:?}").chars().take(120).collect::<String>());
        }
    }
    panic!("esperava {o_que}; vieram {vistos:?}");
}

/// The highest N of the `nN` in a text.
fn highest(text: &str) -> u64 {
    text.split('n')
        .skip(1)
        .filter_map(|t| {
            let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .max()
        .unwrap_or(0)
}

/// A client drops the output that arrives before the snapshot it asked for, so none of it may be newer.
#[test]
fn no_output_newer_than_the_snapshot_arrives_before_it() {
    use argos_core::protocolo::{MensagemServidor, Pedido, escrever, ler};
    let a = Ambiente::novo();
    let proj = a.proj.to_string_lossy().into_owned();
    let id = a.ok(&["recrutar", "shell", "--dir", &proj, "--quieto"]);
    let mut writer = std::os::unix::net::UnixStream::connect(a.caminhos.socket()).unwrap();
    writer
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let mut reader = std::io::BufReader::new(writer.try_clone().unwrap());
    let subscribe = CorpoPedido::Assinar {
        sessao: id.clone(),
        saida: true,
        estado: false,
    };
    escrever(&mut writer, &Pedido::novo(1, subscribe)).unwrap();
    a.ok(&["prompt", &id, "seq -f n%.0f 200000"]);
    let mut arrived: u64 = 0;
    let deadline = Instant::now() + Duration::from_secs(15);
    // At least 28 snapshots, and until the shell has printed something.
    let mut i = 1;
    while i < 30 || arrived == 0 {
        assert!(Instant::now() < deadline, "no output arrived");
        i += 1;
        let section = CorpoPedido::Trecho {
            sessao: id.clone(),
            rolagem: 0,
            historico: 200,
        };
        escrever(&mut writer, &Pedido::novo(i, section)).unwrap();
        let mut seen: u64 = 0;
        loop {
            let m: MensagemServidor = ler(&mut reader).unwrap().unwrap();
            match m.corpo {
                CorpoServidor::Saida { bytes, .. } => {
                    seen = seen.max(highest(&String::from_utf8_lossy(&bytes.0)));
                }
                CorpoServidor::Trecho { trecho } if m.id == Some(i) => {
                    let text: String = trecho
                        .historico
                        .iter()
                        .chain(&trecho.linhas)
                        .flat_map(|l| l.iter().map(|p| p.texto.as_str()).chain(["\n"]))
                        .collect();
                    let last = highest(&text);
                    assert!(seen <= last, "n{seen} came before a snapshot of n{last}");
                    break;
                }
                _ => {}
            }
        }
        arrived = arrived.max(seen);
    }
}

#[test]
fn saida_por_assinatura_e_recarga_de_adaptador() {
    let a = Ambiente::novo().com_falso();
    let proj = a.proj.to_string_lossy().into_owned();
    let id = a.ok(&["recrutar", "falso", "--dir", &proj, "--quieto"]);
    a.esperar(&id, "pronto", |s| {
        !matches!(s.estado.estado, Estado::Iniciando)
    });
    let mut c = Conexao::conectar(
        &a.caminhos,
        TipoCliente::App,
        Some("teste"),
        Duration::from_millis(300),
    )
    .unwrap();
    c.pedir(CorpoPedido::Assinar {
        sessao: id.clone(),
        saida: true,
        estado: true,
    })
    .unwrap();
    // cada cliente tem o seu tamanho; o PTY fica com o do último que pediu
    c.pedir(CorpoPedido::Redimensionar {
        sessao: id.clone(),
        colunas: 40,
        linhas: 5,
    })
    .unwrap();
    let CorpoServidor::Trecho { trecho } = c
        .pedir(CorpoPedido::Trecho {
            sessao: id.clone(),
            rolagem: 0,
            historico: 0,
        })
        .unwrap()
    else {
        panic!()
    };
    assert_eq!((trecho.colunas, trecho.linhas.len()), (40, 5));

    // saída chega empurrada, sem pedir
    a.ok(&["prompt", &id, "ola"]);
    evento(
        &mut c,
        "saída",
        |e| matches!(e, CorpoServidor::Saida { sessao, bytes } if *sessao == id && String::from_utf8_lossy(&bytes.0).contains("ola")),
    );

    // recarga: Ler estado vale na hora para o vivo; Iniciar, para os próximos
    let arq = a.caminhos.adaptadores().join("falso.toml");
    let texto = std::fs::read_to_string(&arq).unwrap();
    let novo = texto
        .replace("prazo_pronto_s = 20", "prazo_pronto_s = 25")
        .replace("saida_trabalhando_s = 2", "saida_trabalhando_s = 1");
    std::fs::write(&arq, novo).unwrap();
    let CorpoServidor::AdaptadorRecarregado {
        adaptador: aid,
        mensagem,
        erro,
    } = evento(&mut c, "recarga", |e| {
        matches!(e, CorpoServidor::AdaptadorRecarregado { .. })
    })
    else {
        unreachable!()
    };
    assert_eq!((aid.as_str(), erro), ("falso", None));
    assert!(
        mensagem.contains("Ler estado vale agora para 1 agente vivo"),
        "{mensagem}"
    );
    assert!(
        mensagem.contains("Iniciar vale para os próximos recrutas"),
        "{mensagem}"
    );

    // versão que não carrega: os vivos seguem, o erro vem junto
    std::fs::write(&arq, "contrato = 1\n[identidade]\nid = \"falso\"\n").unwrap();
    let CorpoServidor::AdaptadorRecarregado { mensagem, erro, .. } =
        evento(&mut c, "erro de carga", |e| {
            matches!(e, CorpoServidor::AdaptadorRecarregado { .. })
        })
    else {
        unreachable!()
    };
    assert!(erro.is_some());
    assert!(mensagem.contains("última versão válida"), "{mensagem}");
    assert!(!a.sessao(&id).estado.estado.terminal());
}

const BRIEF: &str = "# Brief\n\n## Objetivo\nResolver {tarefa} em {dir}.\n\n## O que lê\nO código.\n\n## O que entrega\nArquivo em {entrega:autor}.\n\n## Pronto quando\nTeste passa.\n\n## Limites\nNão toca a main.\n";

const MANIFESTO: &str = r#"contrato = 1
id = "dupla"
nome = "Dupla"
especialidade = "Teste de convocação"
estado = "ativo"
revisao = 1
pronto_quando = "As duas entregas existem"

[entrada]
tarefa = "A tarefa"
dir = "Raiz do repositório"

[[membros]]
papel = "autor"
adaptador = "falso"
modelo = "m1"
brief = "membros/autor.md"
le = ["o código"]
entrega = { descricao = "Mudança", arquivo = "autor.md" }

[[membros]]
papel = "revisor"
adaptador = "falso"
modelo = "m2"
brief = "membros/revisor.md"
le = ["{entrega:autor}"]
entrega = { descricao = "Revisão", arquivo = "revisao.md" }
depende_de = ["autor"]
"#;

#[test]
fn squad_salvar_listar_convocar_e_aposentar() {
    let a = Ambiente::novo().com_falso();
    let proj = a.proj.to_string_lossy().into_owned();
    let pasta = a.raiz.join("squad-dupla");
    std::fs::create_dir_all(pasta.join("membros")).unwrap();
    std::fs::write(pasta.join("squad.toml"), MANIFESTO).unwrap();
    for papel in ["autor", "revisor"] {
        std::fs::write(pasta.join(format!("membros/{papel}.md")), BRIEF).unwrap();
    }
    let p = pasta.to_string_lossy().into_owned();
    assert!(a.ok(&["squad", "salvar", &p]).contains("Squad dupla salvo"));
    // salvar de novo sem a revisão base é conflito
    assert_eq!(a.argos(&["squad", "salvar", &p]).status.code(), Some(5));
    let l = a.ok(&["squad", "listar", "--dir", &proj]);
    assert!(l.contains("dupla") && l.contains("ativo"), "{l}");
    assert!(
        a.ok(&["squad", "mostrar", "dupla", "--dir", &proj])
            .contains("revisor · falso m2")
    );

    let r = a.ok(&[
        "squad", "convocar", "dupla", "--tarefa", "issue 7", "--dir", &proj,
    ]);
    assert!(r.starts_with("Convocou o squad dupla"), "{r}");
    assert!(r.contains("1 esperam entregas"), "{r}");
    let membros = |a: &Ambiente| -> Vec<ResumoSessao> {
        a.sessoes()
            .into_iter()
            .filter(|s| s.convocacao.is_some())
            .collect()
    };
    // o revisor depende do autor: só nasce quando a entrega do autor existe
    let m = membros(&a);
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].nome, "dupla · autor");
    let conv = m[0].convocacao.clone().unwrap();
    let CorpoServidor::Convocacoes { convocacoes } =
        a.conexao().pedir(CorpoPedido::ListarConvocacoes).unwrap()
    else {
        panic!()
    };
    assert_eq!(convocacoes.len(), 1);
    let rev = &convocacoes[0].membros[1];
    assert_eq!((rev.papel.as_str(), rev.sessao.as_ref()), ("revisor", None));
    assert_eq!(rev.aguarda, vec!["autor".to_string()]);
    std::thread::sleep(Duration::from_millis(1_500));
    assert_eq!(membros(&a).len(), 1, "sem entrega, o revisor não nasce");
    std::fs::write(&convocacoes[0].membros[0].entrega, "feito\n").unwrap();
    let fim = Instant::now() + Duration::from_secs(10);
    while membros(&a).len() < 2 && Instant::now() < fim {
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut nomes: Vec<String> = membros(&a).into_iter().map(|s| s.nome).collect();
    nomes.sort();
    assert_eq!(nomes, vec!["dupla · autor", "dupla · revisor"]);
    assert!(
        a.proj
            .join(".argos/convocacoes")
            .join(&conv)
            .join("convocacao.json")
            .is_file()
    );

    assert!(
        a.ok(&["squad", "aposentar", "dupla", "--dir", &proj])
            .contains("aposentado")
    );
    let o = a.argos(&[
        "squad", "convocar", "dupla", "--tarefa", "x", "--dir", &proj,
    ]);
    assert_eq!(o.status.code(), Some(5));
    assert!(String::from_utf8_lossy(&o.stderr).contains("aposentado"));
}

impl Ambiente {
    /// Saves the `dupla` squad and summons it; returns the summons.
    fn summon_pair(&self) -> ResumoConvocacao {
        let folder = self.raiz.join("squad-dupla");
        std::fs::create_dir_all(folder.join("membros")).unwrap();
        std::fs::write(folder.join("squad.toml"), MANIFESTO).unwrap();
        for role in ["autor", "revisor"] {
            std::fs::write(folder.join(format!("membros/{role}.md")), BRIEF).unwrap();
        }
        self.ok(&["squad", "salvar", &folder.to_string_lossy()]);
        let dir = self.proj.to_string_lossy().into_owned();
        self.ok(&[
            "squad", "convocar", "dupla", "--tarefa", "issue 7", "--dir", &dir,
        ]);
        self.summons().remove(0)
    }

    fn summons(&self) -> Vec<ResumoConvocacao> {
        match self.conexao().pedir(CorpoPedido::ListarConvocacoes) {
            Ok(CorpoServidor::Convocacoes { convocacoes }) => convocacoes,
            o => panic!("{o:?}"),
        }
    }

    /// Kills the supervisor with no goodbye and starts another.
    fn crash_and_restart(&self) {
        self.crash();
        self.ok(&["serve"]);
    }

    fn crash(&self) {
        let pid = self.pid_supervisor().to_string();
        Command::new("kill").args(["-KILL", &pid]).status().unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        while argos_sessao::vida(&self.caminhos) != Vida::Morto {
            assert!(Instant::now() < end, "the supervisor did not die");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn wait_for_agent(&self, name: &str) -> ResumoSessao {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(s) = self.sessoes().into_iter().find(|s| s.nome == name) {
                return s;
            }
            assert!(Instant::now() < end, "{name} was not born");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

#[test]
fn a_wait_survives_a_supervisor_crash() {
    let a = Ambiente::novo().com_falso();
    let before = a.summon_pair();
    a.crash_and_restart();

    // The reviewer still waits, and says what the owner has to do; it is not blocked for good.
    std::thread::sleep(Duration::from_millis(1_500));
    let s = a.summons().remove(0);
    assert_eq!(s.convocacao, before.convocacao);
    assert_eq!(s.membros[1].sessao, None);
    let reason = s.membros[1].bloqueio.clone().unwrap();
    assert!(reason.contains("recrute de novo"), "{reason}");
    assert!(a.sessoes().is_empty(), "nobody is recruited on their own");

    // The app's "Recrutar de novo": same summons, same name. The new agent takes the role.
    let CorpoServidor::Recrutado { sessao } = a
        .conexao()
        .pedir(CorpoPedido::Recrutar {
            pedido: argos_core::proposta::PedidoRecrutar {
                adaptador: "falso".into(),
                dir: a.proj.to_string_lossy().into_owned(),
                nome: Some("dupla · autor".into()),
                convocacao: Some(before.convocacao.clone()),
                ..Default::default()
            },
        })
        .unwrap()
    else {
        panic!()
    };
    let s = a.summons().remove(0);
    assert_eq!(s.membros[0].sessao.as_deref(), Some(sessao.as_str()));
    assert_eq!(s.membros[1].bloqueio, None);

    std::fs::write(&s.membros[0].entrega, "done\n").unwrap();
    let r = a.wait_for_agent("dupla · revisor");
    assert_eq!(r.convocacao.as_deref(), Some(before.convocacao.as_str()));
}

/// The state a fall leaves between writing that a member is being born and opening it.
#[test]
fn a_member_registered_but_not_opened_is_not_lost() {
    let a = Ambiente::novo().com_falso();
    let before = a.summon_pair();
    let first = before.membros[0].sessao.clone().unwrap();
    let edit = |a: &Ambiente| {
        let text = std::fs::read_to_string(a.caminhos.waits()).unwrap();
        let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
        v["convocacoes"][0]["sessoes"]["autor"] = "".into();
        std::fs::write(a.caminhos.waits(), v.to_string()).unwrap();
    };
    a.crash();
    edit(&a);
    a.ok(&["serve"]);
    let author = a.wait_for_agent("dupla · autor");
    assert_ne!(author.sessao, first);
    assert_eq!(author.convocacao, Some(before.convocacao.clone()));

    // At the same point a second time: nobody is recruited on their own, and the summons is still there, with the way
    // out in sight.
    a.crash();
    edit(&a);
    a.ok(&["serve"]);
    std::thread::sleep(Duration::from_millis(1_500));
    assert!(a.sessoes().is_empty());
    let m = a.summons().remove(0).membros.remove(0);
    assert_eq!(m.sessao, None);
    assert!(m.bloqueio.unwrap().contains("dupla · autor"));
}

#[test]
fn a_deliverable_made_while_the_supervisor_was_down_releases_the_wait() {
    let a = Ambiente::novo().com_falso();
    let before = a.summon_pair();
    std::fs::write(&before.membros[0].entrega, "done\n").unwrap();
    a.crash_and_restart();
    a.wait_for_agent("dupla · revisor");
}

#[test]
fn argos_parar_drops_the_waits() {
    let a = Ambiente::novo().com_falso();
    let before = a.summon_pair();
    assert!(a.caminhos.waits().is_file());
    a.ok(&["parar"]);
    assert!(!a.caminhos.waits().exists());
    std::fs::write(&before.membros[0].entrega, "done\n").unwrap();
    a.ok(&["serve"]);
    std::thread::sleep(Duration::from_millis(1_500));
    assert!(a.summons().is_empty() && a.sessoes().is_empty());
}

/// What an open app does: a new supervisor as soon as the socket is gone, before `argos parar` has returned.
#[test]
fn argos_parar_drops_the_waits_even_if_another_supervisor_starts_at_once() {
    let a = Ambiente::novo().com_falso();
    let before = a.summon_pair();
    std::thread::scope(|s| {
        s.spawn(|| {
            while argos_sessao::vida(&a.caminhos) != Vida::Morto {
                std::thread::sleep(Duration::from_millis(1));
            }
            a.ok(&["serve"]);
        });
        a.ok(&["parar"]);
    });
    std::fs::write(&before.membros[0].entrega, "done\n").unwrap();
    std::thread::sleep(Duration::from_millis(1_500));
    assert!(a.summons().is_empty() && a.sessoes().is_empty());
    assert!(!a.caminhos.waits().exists() && !a.caminhos.waits_cancelled().exists());
}

#[test]
fn argos_recrutar_brings_an_interrupted_role_back_by_its_name() {
    let a = Ambiente::novo().com_falso();
    a.summon_pair();
    let first = std::fs::read_to_string(a.caminhos.waits()).unwrap();
    assert!(!first.contains("interrupted"));
    a.crash_and_restart();
    // The time of the fall is on disk before the supervisor answers. The socket exists a moment earlier, so ask first.
    a.summons();
    let saved = std::fs::read_to_string(a.caminhos.waits()).unwrap();
    assert!(saved.contains("interrupted"), "{saved}");

    a.ok(&["recrutar", "falso", "--nome", "dupla · autor"]);
    let author = a.wait_for_agent("dupla · autor");
    assert_eq!(author.dir, a.proj.to_string_lossy());
    let s = a.summons().remove(0);
    assert_eq!(s.membros[0].sessao, Some(author.sessao));
    assert_eq!(s.membros[1].bloqueio, None);

    // `--dir` wins over the folder of the summons, also when it is relative to where the command runs.
    a.crash_and_restart();
    let other = a.raiz.join("other");
    std::fs::create_dir_all(&other).unwrap();
    let o = a
        .cmd(&[
            "recruit",
            "falso",
            "--name",
            "dupla · autor",
            "--dir",
            "other",
        ])
        .current_dir(&a.raiz)
        .output()
        .unwrap();
    assert!(o.status.success(), "{o:?}");
    let author = a.wait_for_agent("dupla · autor");
    assert_eq!(author.dir, other.to_string_lossy());
    assert_eq!(a.summons()[0].membros[0].sessao, Some(author.sessao));
}

/// The supervisor of the tests runs with `ARGOS_LANG=pt-BR`; that is not a choice for what the agents run.
#[test]
fn agents_do_not_inherit_the_language_of_the_supervisor() {
    let a = Ambiente::novo();
    let id = a.ok(&["recruit", "shell", "--quiet"]);
    a.ok(&["prompt", &id, "echo \"lang=[${ARGOS_LANG-unset}]\""]);
    let end = Instant::now() + Duration::from_secs(10);
    while !a.ok(&["screen", &id]).contains("lang=[unset]") {
        assert!(
            Instant::now() < end,
            "the agent saw a language: {}",
            a.ok(&["screen", &id])
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn testar_adaptador_pelo_supervisor_com_passos_e_fim() {
    let a = Ambiente::novo();
    a.ok(&["serve"]);
    let mut c = Conexao::conectar(
        &a.caminhos,
        TipoCliente::App,
        Some("teste"),
        Duration::from_millis(300),
    )
    .unwrap();
    let CorpoServidor::TesteIniciado { teste, sessao } = c
        .pedir(CorpoPedido::TestarAdaptador {
            adaptador: "shell".into(),
            dir: None,
        })
        .unwrap()
    else {
        panic!()
    };
    assert!(a.sessao(&sessao).teste, "o agente de prova vem marcado");
    let mut passos = std::collections::BTreeMap::new();
    let fim = loop {
        match evento(&mut c, "passo ou fim", |e| {
            matches!(
                e,
                CorpoServidor::PassoDoTeste { .. } | CorpoServidor::FimDoTeste { .. }
            )
        }) {
            CorpoServidor::PassoDoTeste { teste: t, passo } if t == teste => {
                passos.insert(passo.indice, passo);
            }
            CorpoServidor::FimDoTeste {
                teste: t,
                ok,
                mensagem,
                ..
            } if t == teste => {
                break (ok, mensagem);
            }
            _ => {}
        }
    };
    use argos_core::protocolo::SituacaoPasso as S;
    let situacoes: Vec<S> = (0..5).map(|i| passos[&i].situacao).collect();
    assert_eq!(
        situacoes,
        vec![S::Feito, S::Feito, S::Feito, S::Feito, S::NaoTestado],
        "{passos:?}"
    );
    assert!(fim.0, "{fim:?}");
    a.esperar(&sessao, "agente de prova encerrado", |s| {
        s.estado.estado.terminal()
    });

    // parar no meio: o passo em curso falha com o motivo
    let CorpoServidor::TesteIniciado { teste, .. } = c
        .pedir(CorpoPedido::TestarAdaptador {
            adaptador: "shell".into(),
            dir: None,
        })
        .unwrap()
    else {
        panic!()
    };
    c.pedir(CorpoPedido::PararTeste {
        teste: teste.clone(),
    })
    .unwrap();
    let CorpoServidor::FimDoTeste { ok, mensagem, .. } = evento(
        &mut c,
        "fim parado",
        |e| matches!(e, CorpoServidor::FimDoTeste { teste: t, .. } if *t == teste),
    ) else {
        unreachable!()
    };
    assert!(!ok);
    assert_eq!(mensagem, "Parado");
}

/// Writes a Codex rollout when told to, and says which conversation it was told to resume.
const ROLLOUT_SH: &str = r#"#!/bin/sh
echo "ready $1 $2"
while IFS= read -r cmd; do
  case "$cmd" in
    talk)
      D="$HOME/.codex/sessions/2026/12/27"
      mkdir -p "$D"
      ID=$(cat /proc/sys/kernel/random/uuid)
      F="$D/rollout-$ID.jsonl"
      printf '{"type":"session_meta","payload":{"id":"%s","cwd":"%s","timestamp":"%s","source":"cli"}}\n' \
        "$ID" "$PWD" "$(date -u +%Y-%m-%dT%H:%M:%S.%3NZ)" > "$F"
      echo "wrote $ID"
      ;;
    bye)
      printf '{"type":"event_msg","payload":{"type":"task_complete","last_agent_message":"All\\ndone."}}\n' >> "$F"
      exit 3
      ;;
  esac
done
"#;

const ROLLOUT_TOML: &str = r#"contrato = 1
[identidade]
id = "rollout"
nome = "Rollout"
[iniciar]
programa = "PROGRAM"
[iniciar.sessao]
retomar = ["resume", "{sessao}"]
[mandar_prompt]
modo = "digitar"
enviar = "<enter>"
[ler_estado.sessao]
arquivo = "{casa}/.codex/sessions/*/*/*/rollout-*.jsonl"
leitor = "codex-jsonl"
"#;

#[test]
fn the_conversation_of_a_codex_agent_is_read_and_can_be_resumed() {
    let a = Ambiente::novo();
    let script = a.raiz.join("rollout.sh");
    std::fs::write(&script, ROLLOUT_SH).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::create_dir_all(a.caminhos.adaptadores()).unwrap();
    std::fs::write(
        a.caminhos.adaptadores().join("rollout.toml"),
        ROLLOUT_TOML.replace("PROGRAM", &script.to_string_lossy()),
    )
    .unwrap();
    let proj = a.proj.to_string_lossy().into_owned();
    let recruit = || {
        let id = a.ok(&["recruit", "rollout", "--dir", &proj, "--quiet"]);
        a.esperar(&id, "ready", |s| s.estado.estado != Estado::Iniciando);
        id
    };
    let known = |s: &ResumoSessao| s.sessao_agente.is_some();

    let first = recruit();
    assert_eq!(a.sessao(&first).sessao_agente, None);
    a.ok(&["prompt", &first, "talk"]);
    let conversation = a
        .esperar(&first, "the conversation", known)
        .sessao_agente
        .unwrap();
    assert!(a.ok(&["screen", &first]).contains(&conversation));
    // What it writes just before it ends is read too.
    a.ok(&["prompt", &first, "bye"]);
    let ended = a.esperar(&first, "the end", |s| s.pid.is_none());
    assert_eq!(ended.sessao_agente.as_ref(), Some(&conversation));
    assert_eq!(ended.estado.ultima_resposta.as_deref(), Some("All done."));

    // What "Recruit again" asks for.
    let asked = a
        .conexao()
        .pedir(CorpoPedido::Recrutar {
            pedido: argos_core::proposta::PedidoRecrutar {
                adaptador: "rollout".into(),
                dir: proj.clone(),
                retomar_sessao: Some(conversation.clone()),
                ..Default::default()
            },
        })
        .unwrap();
    let CorpoServidor::Recrutado { sessao: again } = asked else {
        panic!("{asked:?}")
    };
    a.esperar(&again, "ready", |s| s.estado.estado != Estado::Iniciando);
    assert!(
        a.ok(&["screen", &again])
            .contains(&format!("ready resume {conversation}"))
    );
    a.ok(&["prompt", &again, "bye"]);
    a.esperar(&again, "the end", |s| s.pid.is_none());

    // Two in the same folder at the same time: nobody can say whose conversation it is.
    let one = recruit();
    a.ok(&["prompt", &one, "talk"]);
    a.esperar(&one, "the conversation", known);
    let two = recruit();
    assert_eq!(a.sessao(&one).sessao_agente, None);
    a.ok(&["prompt", &two, "talk"]);
    a.ok(&["prompt", &two, "bye"]);
    let ended = a.esperar(&two, "the end", |s| s.pid.is_none());
    assert_eq!(ended.sessao_agente, None);
    assert_eq!(ended.estado.ultima_resposta, None);
}
