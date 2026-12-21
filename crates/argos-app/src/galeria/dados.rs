//! Dados fictícios da galeria, os mesmos do design system.

use crate::modelo::*;

pub fn no(
    id: &str,
    nome: &str,
    tipo: &str,
    estado: EstadoDoAgente,
    linhas: &[&str],
) -> NoDeAgenteVm {
    let mut n = NoDeAgenteVm::new(id, nome, tipo);
    n.estado = estado;
    n.modelo = Some("sonnet · alto".into());
    n.custo_usd = Some(0.42);
    n.contexto = Contexto::Usado(38);
    n.linhas = linhas.iter().map(|l| LinhaDeTerminal::new(*l)).collect();
    n
}

pub fn nos_por_estado() -> Vec<(&'static str, NoDeAgenteVm)> {
    let enc = no(
        "docs-ui",
        "docs-ui",
        "claude-code",
        EstadoDoAgente::new(Estado::Encerrado),
        &["PR #48 aberta"],
    );
    vec![
        (
            "Iniciando",
            no(
                "tokens-ui",
                "tokens-ui",
                "claude-code",
                EstadoDoAgente::new(Estado::Iniciando),
                &["Abrindo sessão"],
            ),
        ),
        (
            "Trabalhando",
            no(
                "canvas-gpui",
                "canvas-gpui",
                "codex",
                EstadoDoAgente::new(Estado::Trabalhando).com("12s"),
                &["$ cargo build", "  ‣ 214/388 crates"],
            ),
        ),
        (
            "Ocioso",
            no(
                "supervisor",
                "supervisor",
                "claude-code",
                EstadoDoAgente::new(Estado::Ocioso).com("4 min"),
                &["Pronto. O que faço", "em seguida?"],
            ),
        ),
        (
            "Esperando você",
            no(
                "diario-v2",
                "diario-v2",
                "opencode",
                EstadoDoAgente::new(Estado::EsperandoVoce),
                &["Pergunta: \"ts\" em", "segundos ou ms?"],
            ),
        ),
        (
            "Erro",
            no(
                "adaptadores",
                "adaptadores",
                "gemini-cli",
                EstadoDoAgente::new(Estado::Erro).com("código 1"),
                &["erro: campo \"ler_estado\"", "ausente"],
            ),
        ),
        ("Encerrado", enc),
    ]
}

pub fn lock_ttl() -> NoDeAgenteVm {
    no(
        "lock-ttl",
        "lock-ttl",
        "agy",
        EstadoDoAgente::new(Estado::Trabalhando).com("3 min"),
        &["running 18 tests"],
    )
}

const SAIDA_DE_TESTE: [&str; 3] = [
    "$ cargo test -p hades-core lock",
    "running 18 tests",
    "test lock::adquire_e_libera ... ok",
];

pub fn com_contexto(
    id: &str,
    c: Contexto,
    custo: Option<f64>,
    modelo: Option<&str>,
) -> NoDeAgenteVm {
    let mut n = no(
        id,
        if modelo.is_none() {
            "ajustes"
        } else {
            "canvas-gpui"
        },
        if modelo.is_none() { "aider" } else { "codex" },
        EstadoDoAgente::new(Estado::Trabalhando).com("12s"),
        &SAIDA_DE_TESTE,
    );
    n.contexto = c;
    n.custo_usd = custo;
    n.modelo = modelo.map(str::to_owned);
    n
}

pub fn com_linhas_novas(id: &str) -> NoDeAgenteVm {
    let mut n = no(
        id,
        "diario-v2",
        "gemini-cli",
        EstadoDoAgente::new(Estado::Trabalhando).com("12s"),
        &[
            "test diario::grava ... ok",
            "test diario::le ... ok",
            "test diario::migra ... ok",
        ],
    );
    n.linhas_novas = Some(240);
    n.custo_usd = Some(0.34);
    n.contexto = Contexto::Usado(44);
    n
}

pub fn migra_db(id: &str) -> NoDeAgenteVm {
    no(
        id,
        "migra-db",
        "claude-code",
        EstadoDoAgente::new(Estado::Ocioso).com("4 min"),
        &["> Plano pronto."],
    )
}

pub fn no_com_teclado() -> NoDeAgenteVm {
    let mut n = lock_ttl();
    n.id = "lock-teclado".into();
    n.estado = EstadoDoAgente::new(Estado::Trabalhando).com("12s");
    n.linhas = SAIDA_DE_TESTE
        .iter()
        .chain(["> █"].iter())
        .map(|l| LinhaDeTerminal::new(*l))
        .collect();
    n
}

pub fn desatualizados() -> Vec<(&'static str, NoDeAgenteVm)> {
    let mut a = lock_ttl();
    a.id = "lock-velho".into();
    a.leitura = Leitura::Desatualizado {
        hora: "14h31".into(),
    };
    let mut b = no(
        "diario-velho",
        "diario-v2",
        "opencode",
        EstadoDoAgente::new(Estado::EsperandoVoce),
        &["Pergunta: \"ts\" em", "segundos ou ms?"],
    );
    b.leitura = Leitura::Desatualizado {
        hora: "14h31".into(),
    };
    let mut c = no(
        "proposta-esq",
        "proposta",
        "claude-code",
        EstadoDoAgente::new(Estado::Iniciando),
        &[],
    );
    c.leitura = Leitura::Esqueleto;
    vec![
        ("Desatualizado · trabalhando", a),
        ("Desatualizado · esperando você", b),
        ("Esqueleto", c),
    ]
}

pub fn pergunta() -> DecisaoVm {
    DecisaoVm {
        id: "d-pergunta".into(),
        agente: "diario-v2".into(),
        tipo_agente: "opencode".into(),
        projeto: Some("Hades-Core".into()),
        idade: "2 min".into(),
        inferido: false,
        pedido: Pedido::Pergunta {
            texto: vec![
                Trecho::texto("Manter o campo "),
                Trecho::id("ts"),
                Trecho::texto(" em segundos ou passar para milissegundos?"),
            ],
            opcoes: vec![
                Opcao::new("Manter segundos").descricao("Perde a ordem no mesmo segundo."),
                Opcao::new("Milissegundos, com migração")
                    .descricao("O diário v1 continua lido.")
                    .recomendada(),
            ],
            texto_livre: true,
        },
    }
}

pub fn permissao(agente: &str, tipo: &str, projeto: &str, comando: &str) -> DecisaoVm {
    DecisaoVm {
        id: format!("d-perm-{agente}"),
        agente: agente.into(),
        tipo_agente: tipo.into(),
        projeto: Some(projeto.into()),
        idade: "40s".into(),
        inferido: false,
        pedido: Pedido::Permissao {
            ferramenta: "Bash".into(),
            comando: comando.into(),
        },
    }
}

pub fn plano() -> DecisaoVm {
    DecisaoVm {
        id: "d-plano".into(),
        agente: "icones".into(),
        tipo_agente: "codex".into(),
        projeto: Some("Hades-UI".into()),
        idade: "6 min".into(),
        inferido: false,
        pedido: Pedido::Plano {
            resumo: "extrair os ícones do Hades-UI".into(),
            passos: vec![
                PassoDoPlano {
                    texto: vec![
                        Trecho::texto("Ler "),
                        Trecho::id("src/icons/"),
                        Trecho::texto(" com a licença de cada um"),
                    ],
                    desvio: Some("Se faltar a licença, para e pergunta".into()),
                },
                PassoDoPlano {
                    texto: vec![Trecho::texto("Copiar com traço de 2 em 24")],
                    desvio: None,
                },
            ],
        },
    }
}

pub fn proposta() -> DecisaoVm {
    DecisaoVm {
        id: "d-proposta".into(),
        agente: "Coordenador".into(),
        tipo_agente: "proposta".into(),
        projeto: None,
        idade: "agora".into(),
        inferido: false,
        pedido: Pedido::Proposta {
            texto: "Recrutar 3 agentes para revisar a PR #1".into(),
            itens: vec![
                Opcao::new("revisor-claude").descricao("claude-code · sonnet · ~US$ 0,60"),
                Opcao::new("revisor-codex").descricao("codex · gpt-5 · ~US$ 0,40"),
            ],
            aceitar: "Recrutar 3".into(),
            resumo: "squad novo".into(),
        },
    }
}

pub fn atencao() -> DecisaoVm {
    DecisaoVm {
        id: "d-atencao".into(),
        agente: "bench-lock".into(),
        tipo_agente: "codex".into(),
        projeto: Some("Hades-Core".into()),
        idade: "1 min".into(),
        inferido: false,
        pedido: Pedido::Atencao {
            motivo: "Saiu com código 101 no meio do benchmark.".into(),
            ultimas_linhas: "thread 'main' panicked at benches/lock.rs:88:5\ncalled `Result::unwrap()` on an `Err` value: Timeout".into(),
        },
    }
}

pub fn inferida() -> DecisaoVm {
    let mut d = permissao(
        "docs-canvas",
        "gemini-cli",
        "Argos",
        "rm -rf docs/rascunhos",
    );
    d.id = "d-inferida".into();
    d.inferido = true;
    d
}

pub fn coluna_com_decisoes() -> ColunaVm {
    ColunaVm {
        coordenador: EstadoDoAgente::new(Estado::Ocioso).com("6 min"),
        decisoes: vec![
            pergunta(),
            permissao(
                "autor",
                "claude-code",
                "Hades-Core",
                "cargo test -p hades-core concorrencia",
            ),
            plano(),
            proposta(),
        ],
        aberta: 0,
        agentes_ativos: 11,
        ultima_resposta: None,
        erro_do_coordenador: None,
        conversa: Vec::new(),
    }
}

pub fn coluna_vazia() -> ColunaVm {
    ColunaVm {
        decisoes: Vec::new(),
        agentes_ativos: 9,
        ultima_resposta: Some("14h05".into()),
        ..coluna_com_decisoes()
    }
}

pub fn coluna_com_erro() -> ColunaVm {
    ColunaVm {
        coordenador: EstadoDoAgente::new(Estado::Erro).com("código 1"),
        decisoes: vec![proposta()],
        erro_do_coordenador: Some("O coordenador saiu com código 1.".into()),
        ..coluna_com_decisoes()
    }
}

pub fn barras() -> Vec<(&'static str, BarraDeEstadoVm)> {
    let normal = BarraDeEstadoVm {
        supervisor: Supervisor::Ligado,
        agentes: 9,
        com_coordenador: true,
        esperando: 3,
        custo_dia_usd: 4.18,
        custo_coordenador_usd: Some(0.36),
        limite_usd: Some(10.0),
        hora: "14h07".into(),
    };
    let sem = BarraDeEstadoVm {
        supervisor: Supervisor::Desligado {
            estado_de: "14h31".into(),
        },
        hora: "14h33".into(),
        ..normal.clone()
    };
    let alto = BarraDeEstadoVm {
        agentes: 14,
        com_coordenador: false,
        esperando: 4,
        custo_dia_usd: 12.40,
        ..normal.clone()
    };
    vec![
        ("Normal", normal),
        ("Sem supervisor", sem),
        ("Custo alto", alto),
    ]
}

pub fn faixas() -> Vec<(&'static str, FaixaVm)> {
    vec![
        (
            "Info · recarregado",
            FaixaVm::new(TomDaFaixa::Info, "Recarregado · 14h05.")
                .texto("Aplicado aos 3 vivos: Ler estado e Comandos.")
                .complemento("Iniciar vale para os próximos recrutas."),
        ),
        (
            "Sucesso",
            FaixaVm::new(TomDaFaixa::Sucesso, "Duplicado.")
                .texto("claude-code-2.toml aberto no seu editor."),
        ),
        (
            "Aviso",
            FaixaVm::new(TomDaFaixa::Aviso, "Escrito para o contrato 2.")
                .texto("Este Argos entende o 1: dois campos ignorados."),
        ),
        (
            "Erro, com ação",
            FaixaVm::new(TomDaFaixa::Erro, "Não carrega.")
                .texto("Os 3 vivos seguem na última versão válida, de 13h40.")
                .acao("Abrir o arquivo"),
        ),
        (
            "Texto longo",
            FaixaVm::new(TomDaFaixa::Erro, "Não consegui ler")
                .caminho("~/.config/argos/adapters/")
                .texto(": permissão negada. Os de fábrica seguem; os seus aparecem como não lidos até a pasta voltar a ser legível.")
                .acao("Tentar de novo"),
        ),
    ]
}

pub fn vazios() -> Vec<(&'static str, VazioVm, bool)> {
    vec![
        (
            "Na lista ou na coluna",
            VazioVm::Lista {
                titulo: "Ninguém espera você".into(),
                texto: "9 agentes trabalhando. A última decisão foi respondida às 14h05.".into(),
                acao: None,
            },
            false,
        ),
        (
            "No canvas · primeira vez",
            VazioVm::PrimeiraVez {
                exemplo: "recrute um claude-code para revisar a PR 12".into(),
            },
            false,
        ),
        (
            "No canvas · depois de uso",
            VazioVm::Enxuto {
                titulo: "Nenhum agente no canvas".into(),
                texto: "Os 6 dispensados hoje estão no".into(),
                link: Some("Histórico".into()),
            },
            false,
        ),
        (
            "No canvas · janela estreita",
            VazioVm::Enxuto {
                titulo: "Nenhum agente ainda".into(),
                texto: "Recrute o primeiro agente.".into(),
                link: None,
            },
            true,
        ),
        (
            "Tela de falha",
            VazioVm::Falha {
                titulo: "O supervisor não subiu".into(),
                texto: "Sem ele, o Argos não inicia terminais nem lê o estado dos agentes. Nada foi perdido: o canvas salvo abre quando ele subir.".into(),
                motivo: "o socket /run/user/1000/argos/supervisor.sock já está em uso (pid 18822)".into(),
                log: "~/.local/state/argos/supervisor.log".into(),
            },
            false,
        ),
    ]
}

pub fn sessao() -> LinhaDaSessaoVm {
    LinhaDaSessaoVm {
        modelo: Some("claude-sonnet-4-5 · alto".into()),
        custo_usd: Some(0.74),
        contexto: Some(Contexto::Usado(52)),
        branch: Some("fix/concorrencia-diario".into()),
        diretorio: Some("~/.herdr/worktrees/Hades-Core/concorrencia-autor".into()),
        squad: Some("Concorrência no hades-core".into()),
    }
}

pub fn detalhes() -> DetalhesVm {
    DetalhesVm {
        modelo: Some("claude-sonnet-4-5 · alto".into()),
        diretorio: Some("~/.herdr/worktrees/Hades-Core/concorrencia-autor".into()),
        branch: Some("fix/concorrencia-diario".into()),
        iniciado: Some("14h02 · há 38 min".into()),
        squad: Some("Concorrência no hades-core · autor".into()),
    }
}

pub fn comandos() -> Vec<Comando> {
    vec![
        Comando::new("compact", "Resume a conversa para liberar contexto")
            .argumento("instruções", false),
        Comando::new("clear", "Começa uma conversa nova, sem o histórico"),
        Comando::new("model", "Troca o modelo da sessão")
            .argumento("modelo", false)
            .valores(&["opus", "sonnet", "haiku"], Some("sonnet")),
        Comando::new("context", "Mostra o uso de contexto por parte da conversa"),
        Comando::new("cost", "Mostra o custo e os tokens da sessão"),
        Comando::new("review", "Pede uma revisão das mudanças da branch"),
        Comando::new(
            "init",
            "Escreve as instruções do projeto a partir do código",
        ),
        Comando::new("memory", "Abre os arquivos de memória do projeto"),
        Comando::new("config", "Abre as configurações do agente"),
        Comando::new("mcp", "Mostra os servidores MCP e o estado de cada um"),
        Comando::new("add-dir", "Dá ao agente acesso a mais um diretório")
            .argumento("caminho", true),
        Comando::new("spec-review", "Revisa uma spec contra o código")
            .argumento("spec", false)
            .do_projeto(),
    ]
}

pub fn listas_de_comandos() -> Vec<(&'static str, ListaDeComandosVm)> {
    let pasta = Some(".claude/commands".to_owned());
    let tudo = ListaDeComandosVm::para_texto("claude-code", comandos(), pasta.clone(), "/");
    let co = ListaDeComandosVm::para_texto("claude-code", comandos(), pasta.clone(), "/co");
    let deploy = ListaDeComandosVm::para_texto("claude-code", comandos(), pasta.clone(), "/deploy");
    let mut modelo =
        ListaDeComandosVm::para_texto("claude-code", comandos(), pasta.clone(), "/model");
    modelo.conteudo = ConteudoDaLista::Assinatura {
        comando: 2,
        escolhido: 0,
    };
    let mut compact = modelo.clone();
    compact.conteudo = ConteudoDaLista::Assinatura {
        comando: 0,
        escolhido: 0,
    };
    let mut add = modelo.clone();
    add.conteudo = ConteudoDaLista::Assinatura {
        comando: 10,
        escolhido: 0,
    };
    let mut invalido = ListaDeComandosVm::para_texto("claude-code", comandos(), pasta, "/re");
    invalido.erro_do_projeto = Some("release-notes.md sem descrição; ficou fora da lista".into());
    let shell = ListaDeComandosVm::para_texto("shell", Vec::new(), None, "/");
    vec![
        (
            "/ no começo do campo: oito itens à vista, rola por dentro",
            tudo,
        ),
        ("Filtrando: quem começa com o texto vem primeiro", co),
        ("Nenhum comando com o texto", deploy),
        ("Valores declarados pelo adaptador; o atual marcado", modelo),
        ("Texto livre opcional: só a assinatura", compact),
        ("Argumento obrigatório", add),
        (
            "Arquivo de comando do projeto inválido: o resto carrega",
            invalido,
        ),
        ("Tipo sem comandos declarados (shell)", shell),
    ]
}

pub fn adaptador(nome: &str, id: &str, vivos: u32, estado: EstadoDoAdaptador) -> ItemDeAdaptador {
    let mut i = ItemDeAdaptador::new(nome, id, estado);
    i.vivos = vivos;
    i
}

pub fn itens_de_adaptador() -> Vec<(&'static str, ItemDeAdaptador)> {
    let mut apagado = adaptador(
        "Codex no Azure",
        "codex-azure",
        2,
        EstadoDoAdaptador::ArquivoApagado,
    );
    apagado.nota = Some("2 vivos usam a última versão lida".into());
    let mut kiro = adaptador("kiro", "kiro", 0, EstadoDoAdaptador::ContratoMaisNovo);
    kiro.estado_texto = Some("contrato 2 · campos ignorados".into());
    let mut seu = adaptador("Claude Code", "claude-code", 3, EstadoDoAdaptador::Pronto);
    seu.nota = Some("seu · substitui o de fábrica".into());
    let mut coord = adaptador("Claude Code", "claude-code", 3, EstadoDoAdaptador::Pronto);
    coord.nota = Some("o coordenador usa".into());
    vec![
        (
            "Programa não encontrado",
            adaptador(
                "Gemini CLI",
                "gemini-cli",
                0,
                EstadoDoAdaptador::ProgramaNaoEncontrado,
            ),
        ),
        ("Arquivo apagado com vivos", apagado),
        ("Contrato mais novo", kiro),
        ("Seu, substitui o de fábrica", seu),
        (
            "Não lido (pasta ilegível)",
            adaptador("aider", "aider", 0, EstadoDoAdaptador::NaoLido),
        ),
        (
            "Testando",
            adaptador("Codex", "codex", 1, EstadoDoAdaptador::Testando),
        ),
        ("Coordenador usa", coord),
    ]
}

pub fn grupos_de_adaptadores() -> Vec<GrupoDeAdaptadores> {
    vec![
        GrupoDeAdaptadores {
            titulo: "De fábrica".into(),
            itens: vec![
                adaptador("Claude Code", "claude-code", 3, EstadoDoAdaptador::Pronto),
                adaptador("Codex", "codex", 1, EstadoDoAdaptador::Pronto),
                adaptador(
                    "Gemini CLI",
                    "gemini-cli",
                    0,
                    EstadoDoAdaptador::ProgramaNaoEncontrado,
                ),
                adaptador("OpenCode", "opencode", 0, EstadoDoAdaptador::Pronto),
                adaptador("agy", "agy", 0, EstadoDoAdaptador::Pronto),
                adaptador("Shell", "shell", 2, EstadoDoAdaptador::Pronto),
            ],
        },
        GrupoDeAdaptadores {
            titulo: "Seus".into(),
            itens: vec![adaptador(
                "aider",
                "aider",
                0,
                EstadoDoAdaptador::NaoCarrega,
            )],
        },
    ]
}

pub fn secoes_do_contrato() -> Vec<(&'static str, SecaoDoContratoVm)> {
    let responder = SecaoDoContratoVm::new(
        ParteDoContrato::Responder,
        vec![
            LinhaDoContrato::new("Permissão", "1 sim · 3 não · 2 sempre", false),
            LinhaDoContrato::new("Pergunta", "texto + Enter", false),
        ],
    );
    let iniciar = SecaoDoContratoVm::new(
        ParteDoContrato::Iniciar,
        vec![
            LinhaDoContrato::new(
                "Comando",
                "claude --session-id {sessao} {prompt_inicial}",
                true,
            ),
            LinhaDoContrato::new("Prazo de pronto", "120 s", true),
            LinhaDoContrato::new("Retomar", "claude --resume {sessao}", true),
        ],
    );
    let mut aplicada = responder.clone();
    aplicada.mudou = true;
    aplicada.aplicado = Some("aplicado aos 3 vivos · 14h05".into());
    let mut invalida = responder.clone();
    invalida.erro = Some("linha 14 · responder.permissao: falta a tecla de \"sempre\"".into());
    invalida.linhas[0] = LinhaDoContrato {
        valor: "1 sim · 3 não · falta \"sempre\"".into(),
        invalido: true,
        ..invalida.linhas[0].clone()
    };
    let mut ausente = SecaoDoContratoVm::new(ParteDoContrato::CustoEContexto, Vec::new());
    ausente.ausente = true;
    let mut trocar = SecaoDoContratoVm::new(ParteDoContrato::TrocarModelo, Vec::new());
    trocar.ausente = true;
    let ler = SecaoDoContratoVm::new(
        ParteDoContrato::LerEstado,
        vec![
            LinhaDoContrato {
                fonte: Some("padrão de tela · inferido".into()),
                ..LinhaDoContrato::new(
                    "Esperando você",
                    "^(?:Do you want to|Quer que eu) .{0,80}\\?\\s*$|^\\s*❯ 1\\. Yes.{0,60}$",
                    true,
                )
            },
            LinhaDoContrato {
                fonte: Some("eventos".into()),
                ..LinhaDoContrato::new("Trabalhando", "evento PreToolUse", false)
            },
        ],
    );
    vec![
        ("Normal, vale na hora", responder),
        ("Vale para os próximos", iniciar),
        ("Recarregada e aplicada aos vivos", aplicada),
        ("Campo inválido", invalida),
        ("Parte ausente", ausente),
        ("Valor com fonte e texto longo", ler),
        ("Trocar modelo ausente (parte nova, opcional)", trocar),
    ]
}

pub fn passos() -> Vec<(&'static str, PassosDoTesteVm)> {
    let nomes = [
        "Iniciou o processo",
        "Sinal de pronto",
        "Mandou o prompt de prova",
        "Leu o estado",
        "Leu custo e contexto",
    ];
    let rodando = PassosDoTesteVm {
        resultado: None,
        passos: nomes
            .iter()
            .enumerate()
            .map(|(i, n)| PassoDoTeste {
                texto: (*n).into(),
                estado: match i {
                    0 => EstadoDoPasso::Feito { tempo: None },
                    1 => EstadoDoPasso::Rodando {
                        tempo: "14 s de 120".into(),
                    },
                    _ => EstadoDoPasso::AEspera,
                },
            })
            .collect(),
    };
    let passou = PassosDoTesteVm {
        resultado: Some(ResultadoDoTeste::Passou {
            titulo: "Passou · 14h05".into(),
            medida: "38 s · US$ 0,02".into(),
        }),
        passos: nomes
            .iter()
            .map(|n| PassoDoTeste {
                texto: (*n).into(),
                estado: EstadoDoPasso::Feito { tempo: None },
            })
            .collect(),
    };
    let mut falhou = rodando.clone();
    falhou.resultado = Some(ResultadoDoTeste::Falhou {
        titulo: "Falhou no sinal de pronto".into(),
        medida: "120 s · US$ 0,00".into(),
    });
    falhou.marcar_falha(
        1,
        "Nenhum sinal de pronto em 120 s. Últimas linhas:",
        vec![
            "$ claude --session-id 7f3a…".into(),
            "Welcome to Claude Code".into(),
            "? Do you trust the files in this folder? (y/N)".into(),
        ],
    );
    if let EstadoDoPasso::Falhou { tempo, .. } = &mut falhou.passos[1].estado {
        *tempo = Some("120 s".into());
    }
    vec![("Rodando", rodando), ("Passou", passou), ("Falhou", falhou)]
}

pub fn papel(
    papel: &str,
    tipo: &str,
    modelo: &str,
    entrega: &str,
    estado: EstadoDoPapel,
) -> PapelDaPlantaVm {
    PapelDaPlantaVm {
        papel: papel.into(),
        tipo: tipo.into(),
        modelo: modelo.into(),
        entrega: entrega.into(),
        estado,
    }
}

pub fn planta() -> PlantaDoSquadVm {
    PlantaDoSquadVm {
        nome: "Concorrência no hades-core".into(),
        resumo: "proposta · 4 agentes · ~US$ 2,40".into(),
        papeis: vec![
            papel(
                "investigador",
                "claude-code",
                "opus",
                "causa.md",
                EstadoDoPapel::Proposta,
            ),
            papel(
                "autor",
                "codex",
                "gpt-5",
                "patch + teste de repro",
                EstadoDoPapel::Proposta,
            ),
            papel(
                "revisor",
                "gemini-cli",
                "2.5 pro",
                "parecer: bloqueia ou não",
                EstadoDoPapel::Mudou {
                    era: "claude-code · sonnet".into(),
                },
            ),
        ],
        cabos: vec![
            CaboDaPlanta {
                de: 0,
                para: 1,
                rotulo: "causa.md".into(),
            },
            CaboDaPlanta {
                de: 1,
                para: 2,
                rotulo: "patch".into(),
            },
        ],
    }
}

pub fn paleta() -> PaletaDeSquadsVm {
    PaletaDeSquadsVm {
        busca: String::new(),
        itens: vec![
            ItemDeSquad {
                nome: "Concorrência no hades-core".into(),
                papeis: "investigador · autor · revisor · testador".into(),
                uso: UsoDoSquad::Proposta,
            },
            ItemDeSquad {
                nome: "Revisão de PR em trio".into(),
                papeis: "revisor · revisor · revisor".into(),
                uso: UsoDoSquad::Convocado("12× · US$ 1,22 em média · última 27/11".into()),
            },
            ItemDeSquad {
                nome: "Migração de contrato".into(),
                papeis: "leitor · autor · testador".into(),
                uso: UsoDoSquad::Convocado("4× · US$ 1,85 em média · última 25/11".into()),
            },
        ],
        selecionado: Some(1),
        historico: vec![
            Convocacao {
                data: "27/11".into(),
                alvo: "PR #31 · Hades-Core".into(),
                resultado: "Pronto".into(),
                ok: true,
                custo: "US$ 1,18".into(),
            },
            Convocacao {
                data: "24/11".into(),
                alvo: "PR #28 · Minos".into(),
                resultado: "Pronto".into(),
                ok: true,
                custo: "US$ 1,30".into(),
            },
            Convocacao {
                data: "20/11".into(),
                alvo: "PR #25 · Caronte".into(),
                resultado: "Parou: revisor sem crédito".into(),
                ok: false,
                custo: "US$ 0,41".into(),
            },
        ],
        total_convocacoes: 12,
        aposentados: 1,
    }
}

pub fn itens_da_paleta() -> Vec<(&'static str, ItemDeSquad)> {
    let p = paleta();
    vec![
        ("Proposta do coordenador", p.itens[0].clone()),
        ("Normal", p.itens[1].clone()),
        (
            "Aposentado (aberto pelo rodapé)",
            ItemDeSquad {
                nome: "Caça a teste instável".into(),
                papeis: "caçador · autor".into(),
                uso: UsoDoSquad::Aposentado("aposentado em 12/11 · 7×".into()),
            },
        ),
        (
            "Manifesto inválido",
            ItemDeSquad {
                nome: "Release semanal".into(),
                papeis: String::new(),
                uso: UsoDoSquad::Invalido {
                    arquivo: "squads/release-semanal.toml".into(),
                    erro: "campo \"papeis\" ausente".into(),
                },
            },
        ),
    ]
}

fn celula(nome: &str, e: EstadoDoAgente) -> CelulaVm {
    CelulaVm {
        nome: nome.into(),
        estado: e,
    }
}

pub fn faixas_do_squad() -> Vec<(&'static str, FaixaDoSquadVm)> {
    let entregue = || EstadoDoAgente::new(Estado::Encerrado).rotulo("Entregue");
    let aguarda = |o: &str| EstadoDoAgente::new(Estado::Iniciando).rotulo(format!("Aguarda o {o}"));
    let base = FaixaDoSquadVm {
        nome: "Concorrência no hades-core".into(),
        resumo: "convocado 14h12 · US$ 1,02 de ~US$ 2,40 · repro 0 de 1000".into(),
        celulas: vec![
            celula("investigador", entregue()),
            celula(
                "autor",
                EstadoDoAgente::new(Estado::Trabalhando).com("4 min"),
            ),
            celula("revisor", aguarda("patch")),
            celula("testador", aguarda("patch")),
        ],
        pronto: false,
    };
    let mut esperando = base.clone();
    esperando.celulas[1] = celula("autor", EstadoDoAgente::new(Estado::EsperandoVoce));
    let mut erro = base.clone();
    erro.resumo = "convocado 14h12 · US$ 1,64 · parou no revisor".into();
    erro.celulas[1] = celula("autor", entregue());
    erro.celulas[2] = celula(
        "revisor",
        EstadoDoAgente::new(Estado::Erro).com("sem crédito"),
    );
    erro.celulas[3] = celula("testador", aguarda("parecer"));
    let pronto = FaixaDoSquadVm {
        resumo: "pronto 14h51 · US$ 2,31 · repro 1000 de 1000".into(),
        celulas: base
            .celulas
            .iter()
            .map(|c| celula(&c.nome, entregue()))
            .collect(),
        pronto: true,
        ..base.clone()
    };
    vec![
        ("Em andamento", base),
        ("Com alguém esperando você", esperando),
        ("Com erro", erro),
        ("Pronto", pronto),
    ]
}

pub fn baloes() -> Vec<(&'static str, BalaoDeTarefaVm, &'static str)> {
    let b = |estado| BalaoDeTarefaVm {
        squad: "Concorrência no hades-core".into(),
        membros: 4,
        worktree: "lock-dono (nova)".into(),
        custo_estimado: "~US$ 2,40".into(),
        estado,
    };
    let tarefa = "issue #212: lock não libera quando o dono morre";
    vec![
        (
            "Vazio: Convocar espera a tarefa",
            b(EstadoDoBalao::Vazio),
            "",
        ),
        ("Preenchido", b(EstadoDoBalao::Preenchido), tarefa),
        (
            "Convocando: mesma largura, rótulo invisível",
            b(EstadoDoBalao::Convocando),
            tarefa,
        ),
        (
            "Erro ao convocar",
            b(EstadoDoBalao::Erro(
                "gemini-cli não respondeu em 30 s. Os outros três não foram iniciados.".into(),
            )),
            tarefa,
        ),
    ]
}
