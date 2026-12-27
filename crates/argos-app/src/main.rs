//! `argos-app [--tema escuro|claro|sistema] [--demo [cenario]] [--galeria [componente]] [--tamanho LxA] [--rolar px]`

use argos_app::estado::EstadoDoApp;
use argos_app::fonte::{self, Cenario};
use argos_app::telas::settings::SettingsState;
use argos_app::tema::{self, ModoTema};
use argos_app::{acoes, galeria};

struct Opcoes {
    tema: Option<ModoTema>,
    galeria: Option<Option<String>>,
    demo: Option<Cenario>,
    tamanho: Option<(f32, f32)>,
    rolar: f32,
}

fn ler_opcoes() -> Result<Opcoes, String> {
    let mut o = Opcoes {
        tema: None,
        galeria: None,
        demo: None,
        tamanho: None,
        rolar: 0.0,
    };
    let mut args = std::env::args().skip(1).peekable();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--tema" => {
                let v = args.next().ok_or("--tema pede escuro, claro ou sistema")?;
                o.tema = Some(ModoTema::de_nome(&v).ok_or_else(|| {
                    format!("Tema \"{v}\" não existe: use escuro, claro ou sistema")
                })?);
            }
            "--galeria" => {
                let nome = match args.peek() {
                    Some(p) if !p.starts_with("--") => args.next(),
                    _ => None,
                };
                o.galeria = Some(nome);
            }
            "--demo" => {
                let nome = match args.peek() {
                    Some(p) if !p.starts_with("--") => args.next(),
                    _ => None,
                };
                o.demo = Some(match nome {
                    None => Cenario::Padrao,
                    Some(n) => Cenario::de_nome(&n).ok_or_else(|| {
                        let todos: Vec<&str> = Cenario::TODOS.iter().map(|c| c.nome()).collect();
                        format!("Cenário \"{n}\" não existe: use {}", todos.join(", "))
                    })?,
                });
            }
            "--tamanho" => {
                let v = args.next().ok_or("--tamanho pede LxA, como 1440x900")?;
                let (l, a) = v
                    .split_once('x')
                    .and_then(|(l, a)| Some((l.parse().ok()?, a.parse().ok()?)))
                    .ok_or_else(|| format!("Tamanho \"{v}\" inválido: use LxA, como 1440x900"))?;
                o.tamanho = Some((l, a));
            }
            "--rolar" => {
                let v = args.next().ok_or("--rolar pede os pixels, como 900")?;
                o.rolar = v
                    .parse()
                    .map_err(|_| format!("Rolagem \"{v}\" inválida: use pixels, como 900"))?;
            }
            "--help" | "-h" => {
                return Err(
                    "Uso: argos-app [--tema escuro|claro|sistema] [--demo [cenario]] [--galeria [componente]] [--tamanho LxA] [--rolar px]"
                        .into(),
                );
            }
            outro => return Err(format!("Opção desconhecida: {outro}")),
        }
    }
    Ok(o)
}

fn main() {
    let opcoes = match ler_opcoes() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let componentes = match &opcoes.galeria {
        Some(filtro) => match galeria::escolher(filtro.as_deref()) {
            Ok(c) => Some(c),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(2);
            }
        },
        None => None,
    };
    // The option of this run wins over the saved theme, and does not change it.
    let env = argos_core::Env::from_process();
    let settings = SettingsState::open(&env, opcoes.demo.is_none());
    let modo = opcoes.tema.or(settings.theme()).unwrap_or_default();
    gpui_platform::application().run(move |cx| {
        tema::instalar(cx, modo);
        acoes::registrar_teclas(cx);
        match componentes {
            Some(c) => galeria::abrir_galeria(cx, c, opcoes.tamanho, opcoes.rolar),
            None => {
                // Sem `--demo`, o supervisor de verdade (sobe um se não há).
                let agora = argos_core::agora_ms(&env).unwrap_or(0);
                let f = fonte::abrir(opcoes.demo, agora);
                let estado = EstadoDoApp {
                    settings,
                    ..Default::default()
                };
                argos_app::abrir_janela(cx, estado, f, opcoes.tamanho)
            }
        }
    });
}
