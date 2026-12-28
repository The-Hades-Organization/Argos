//! A janela do Argos: trilho | coluna do coordenador | área trocável (com a camada de faixas no topo e a camada
//! flutuante), e a barra de estado no pé.
//!
//! O [`Argos`] segura a [`Fonte`] e um relógio de ~30 quadros por segundo: a cada tique drena a fonte
//! ([`Fonte::passo`], sem IO), refaz os view-models quando o retrato muda, anda a câmera e avisa os terminais que
//! a tela deles mudou. Os gestos viram [`Comando`] para a fonte.

use argos_core::tr;
use argos_core::trf;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use argos_core::canvas::{Detalhe, Ponto, detalhe};
use argos_core::estado::Escolha;
use argos_core::proposta::{PedidoRecrutar, Proposta};
use gpui::{
    App, AppContext, Bounds, ClickEvent, Context, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyContext, KeyDownEvent, KeyUpEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, PinchEvent, Pixels, Render,
    ScrollEvent, Styled, Subscription, Task, Window, div, px,
};

use crate::acoes::{self, *};
use crate::componentes::{
    BarraDeEstado, Campo, CampoDePrompt, ColunaDoCoordenador, ColunaRecolhida, Decisao, Destino,
    Entrada, EventoDoPrompt, Faixa, ListaDeComandos, Trilho,
};
use crate::estado::{Area, EstadoDoApp, Teclado};
use crate::fonte::mapear::{self, AcaoDaFaixa, AcaoDaResposta, FaixaDoSistema, TextoPedido};
use crate::fonte::{Comando, Espera, Evento, Fonte};
use crate::modelo::comandos::{Comando as ComandoDaLista, ConteudoDaLista, ListaDeComandosVm};
use crate::modelo::{FaixaVm, Pedido, TomDaFaixa};
use crate::telas;
use crate::telas::canvas::{Arrasto, Proposto, Toast, camera, gestos, layout};
use crate::tema::{self, fonte, medida, tema, tipo};
use crate::terminal::{EventoDoTerminal, Terminal};

/// Intervalo do relógio da janela.
const QUADRO: Duration = Duration::from_millis(33);
/// Quanto dura uma faixa verde (o supervisor voltou, a pasta foi criada).
const FAIXA_VERDE_MS: i64 = 5_000;
/// Quanto dura o aviso de um erro de um pedido.
const FAIXA_DE_ERRO_MS: i64 = 8_000;
/// Abaixo desta largura de janela a coluna estreita.
const JANELA_ESTREITA: f32 = 1200.0;
/// Altura da coluna tomada pelo pedido ao time, pela decisão aberta e pelos pés.
const ALTURA_SEM_RECOLHIDAS: f32 = 580.0;
const ALTURA_DA_RECOLHIDA: f32 = 44.0;
const COLUNA_ESTREITA: f32 = 320.0;

pub struct Argos {
    pub estado: EstadoDoApp,
    /// De onde vêm os dados (supervisor ou demo).
    pub fonte: Box<dyn Fonte>,
    pub(crate) campo_do_coordenador: Entity<CampoDePrompt>,
    campo_livre: Entity<CampoDePrompt>,
    campo_do_no: Entity<CampoDePrompt>,
    /// Text of the note being edited.
    campo_da_nota: Entity<CampoDePrompt>,
    /// Lista de comandos do campo do nó (`/`).
    lista_do_no: Option<ListaDeComandosVm>,
    /// Terminal de cada sessão.
    pub terminais: HashMap<String, Entity<Terminal>>,
    /// (geração, linhas novas) vistas de cada terminal, para só redesenhar o que mudou.
    vistos: HashMap<String, (u64, u32)>,
    /// Área do canvas na janela, medida no desenho.
    pub medida_area: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Altura da faixa no topo da área, medida no desenho (os controles flutuantes do canvas descem abaixo dela).
    pub altura_da_faixa: Rc<Cell<f32>>,
    altura_da_faixa_vista: f32,
    /// Height of the banner when the canvas was last framed on its own.
    altura_enquadrada: f32,
    enquadrou_no_inicio: bool,
    /// A câmera que a abertura escolheu; se ainda é a atual, ninguém mexeu nela.
    camera_da_abertura: Option<argos_core::canvas::Camera>,
    /// "Argos · 3 a recrutar", enquanto há proposta de recrutar aberta.
    rotulo_da_proposta: Option<String>,
    /// As esperas na ordem da caixa (a mesma de `estado.coluna.decisoes`).
    esperas: Vec<Espera>,
    /// Id da decisão aberta, para ela não pular quando a fila muda.
    aberta_id: Option<String>,
    texto_da_decisao: Option<(String, TextoPedido)>,
    faixas_do_sistema: Vec<FaixaDoSistema>,
    /// Faixa passageira (verde de 5 s, aviso de erro de um pedido) e até quando.
    faixa_passageira: Option<(FaixaVm, i64)>,
    versao_vista: u64,
    /// Versão do retrato já levada às telas (foco, Recrutar, Adaptadores, squads, Histórico).
    pub(crate) versao_das_telas: u64,
    /// O terminal devolveu o teclado: o próximo desenho foca a raiz.
    pedir_foco_raiz: bool,
    /// Inside another window ([`crate::embed`]): no rail nor status bar, the theme stays the host's, and an `Esc`
    /// with nothing to go back from goes on to the host.
    pub(crate) embedded: bool,
    relogio: (Instant, i64),
    /// Opened by its own window ([`abrir_janela`]): only then do `Ctrl+Q` and closing end the process. Embedded in
    /// another app, that app owns the process.
    pub janela_propria: bool,
    foco: FocusHandle,
    _assinaturas: Vec<Subscription>,
    _tique: Task<()>,
}

fn team_placeholder() -> &'static str {
    tr(
        "Ask the team: recruit, frame, dismiss",
        "Peça ao time: recrutar, enquadrar, dispensar",
    )
}

fn answer_placeholder() -> &'static str {
    tr("Or answer with text", "Ou responda com texto")
}

fn note_placeholder() -> &'static str {
    tr("Write the note; Esc saves", "Escreva a nota; Esc salva")
}

fn node_placeholder() -> &'static str {
    tr(
        "Send a prompt; / lists the commands",
        "Mande um prompt; / lista os comandos",
    )
}

impl Argos {
    pub fn new(
        estado: EstadoDoApp,
        fonte: Box<dyn Fonte>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let campo = cx
            .new(|cx| CampoDePrompt::new(team_placeholder(), 6, window, cx).com_enter_que_envia());
        let campo_livre = cx.new(|cx| CampoDePrompt::new(answer_placeholder(), 1, window, cx));
        let campo_do_no = cx.new(|cx| CampoDePrompt::new(node_placeholder(), 4, window, cx));
        let campo_da_nota = cx.new(|cx| CampoDePrompt::new(note_placeholder(), 12, window, cx));
        let mut assinaturas = Vec::new();
        assinaturas.push(cx.subscribe_in(
            &campo_da_nota,
            window,
            |this, _, ev: &EventoDoPrompt, window, cx| {
                match ev {
                    EventoDoPrompt::Fechar => this.devolver_ao_canvas(window, cx),
                    EventoDoPrompt::Enviar(texto) => {
                        this.salvar_nota(Some(texto.clone()));
                        this.devolver_ao_canvas(window, cx);
                    }
                    _ => {}
                }
                cx.notify();
            },
        ));
        assinaturas.push(cx.subscribe_in(
            &campo,
            window,
            |this, _, ev: &EventoDoPrompt, window, cx| {
                match ev {
                    EventoDoPrompt::Fechar => this.devolver_ao_canvas(window, cx),
                    EventoDoPrompt::Enviar(texto) => {
                        // "Mudar" na proposta da conversa: o texto vai como a mudança pedida.
                        let mudar = match (
                            &this.texto_da_decisao,
                            this.fonte.modelo().proposta_na_conversa(),
                        ) {
                            (Some((id, TextoPedido::Mudar)), Some(p))
                                if *id == Espera::Proposta(p.clone()).id() =>
                            {
                                Some(Espera::Proposta(p.clone()))
                            }
                            _ => None,
                        };
                        match mudar {
                            Some(e) => this.mandar_escolha(&e, Escolha::Mudar(texto.clone())),
                            None => this.fonte.enviar(Comando::PedirAoTime {
                                texto: texto.clone(),
                            }),
                        }
                    }
                    _ => {}
                }
                cx.notify();
            },
        ));
        assinaturas.push(cx.subscribe_in(
            &campo_livre,
            window,
            |this, _, ev: &EventoDoPrompt, window, cx| {
                match ev {
                    EventoDoPrompt::Fechar => {
                        this.texto_da_decisao = None;
                        this.devolver_ao_canvas(window, cx);
                    }
                    EventoDoPrompt::Enviar(texto) => this.responder_com_texto(texto, window, cx),
                    _ => {}
                }
                cx.notify();
            },
        ));
        assinaturas.push(cx.subscribe_in(
            &campo_do_no,
            window,
            |this, _, ev: &EventoDoPrompt, window, cx| {
                this.evento_do_campo_do_no(ev, window, cx);
                cx.notify();
            },
        ));
        let foco = cx.focus_handle();
        window.focus(&foco, cx);
        // The focused button left the screen, or a click took the keyboard from whoever had it.
        assinaturas.push(cx.on_focus_lost(window, |this, window, cx| {
            window.focus(&this.foco, cx);
        }));
        telas::iniciar(cx);

        // As threads da fonte acordam a interface quando algo chega, sem esperar o próximo quadro.
        let mut fonte = fonte;
        let (tx_acordar, mut rx_acordar) = futures::channel::mpsc::unbounded::<()>();
        fonte.ao_acordar(std::sync::Arc::new(move || {
            let _ = tx_acordar.unbounded_send(());
        }));
        cx.spawn(async move |this, cx| {
            use futures::StreamExt;
            while rx_acordar.next().await.is_some() {
                while rx_acordar.try_recv().is_ok() {}
                if this.update(cx, |a, cx| a.tique(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        let agora_inicial = fonte.modelo().agora_ms;
        let mut estado = estado;
        // The column stays as the owner left it.
        estado.coluna_recolhida = estado.settings.prefs.column_collapsed.unwrap_or(false);
        {
            let m = fonte.modelo();
            estado.canvas.canvas = m.canvas.clone();
            estado.canvas.camera = m.canvas.camera;
            estado.canvas.detalhe = detalhe(m.canvas.camera.zoom);
        }
        if let Some(on) = estado.settings.prefs.motion {
            tema::movimento::set(on);
            estado.canvas.movimento = tema::movimento::on();
        }
        let tique = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(QUADRO).await;
                if this.update(cx, |a, cx| a.tique(cx)).is_err() {
                    break;
                }
            }
        });
        let mut a = Self {
            estado,
            fonte,
            campo_do_coordenador: campo,
            campo_livre,
            campo_do_no,
            campo_da_nota,
            lista_do_no: None,
            terminais: HashMap::new(),
            vistos: HashMap::new(),
            medida_area: Rc::new(Cell::new(None)),
            altura_da_faixa: Rc::new(Cell::new(0.0)),
            altura_da_faixa_vista: 0.0,
            altura_enquadrada: 0.0,
            enquadrou_no_inicio: false,
            camera_da_abertura: None,
            rotulo_da_proposta: None,
            esperas: Vec::new(),
            aberta_id: None,
            texto_da_decisao: None,
            faixas_do_sistema: Vec::new(),
            faixa_passageira: None,
            versao_vista: u64::MAX,
            versao_das_telas: u64::MAX,
            pedir_foco_raiz: false,
            embedded: false,
            relogio: (Instant::now(), agora_inicial),
            janela_propria: false,
            foco,
            _assinaturas: assinaturas,
            _tique: tique,
        };
        a.sincronizar(cx);
        a
    }

    /// Relógio da janela: o instante da fonte no começo mais o tempo que passou.
    fn agora(&self) -> i64 {
        self.relogio.1 + self.relogio.0.elapsed().as_millis() as i64
    }

    /// The language changed: what was built from the texts is built again.
    pub(crate) fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::telas::{adaptadores, foco, historico, squads};
        self.versao_vista = u64::MAX;
        self.versao_das_telas = u64::MAX;
        for (field, text) in [
            (&self.campo_do_coordenador, team_placeholder()),
            (&self.campo_livre, answer_placeholder()),
            (&self.campo_do_no, node_placeholder()),
        ] {
            field.update(cx, |f, cx| f.set_placeholder(text, window, cx));
        }
        let e = &mut self.estado;
        if let Some(x) = &e.foco.entradas {
            x.prompt.update(cx, |f, cx| {
                f.set_placeholder(foco::prompt_placeholder(), window, cx)
            });
        }
        for (input, text) in [
            (
                e.foco.entradas.as_ref().map(|x| &x.busca),
                foco::search_placeholder(),
            ),
            (
                e.historico.entrada_busca.as_ref(),
                historico::search_placeholder(),
            ),
            (
                e.squads.entrada_busca.as_ref(),
                squads::search_placeholder(),
            ),
            (e.squads.entrada_tarefa.as_ref(), squads::task_placeholder()),
            (
                e.adaptadores.entrada_do_filtro.as_ref(),
                adaptadores::filter_placeholder(),
            ),
        ] {
            if let Some(input) = input {
                input.update(cx, |s, cx| s.set_placeholder(text, window, cx));
            }
        }
        e.adaptadores.atualizar();
        e.squads.atualizar();
        cx.notify();
    }

    // ── Relógio e sincronização ─────────────────────────────────────────────────────────────────────────────

    fn tique(&mut self, cx: &mut Context<Self>) {
        let agora = self.agora();
        let passo = self.fonte.passo(agora);
        let mut redesenhar = false;
        if passo.mudou || self.fonte.modelo().versao != self.versao_vista {
            self.sincronizar(cx);
            redesenhar = true;
        }
        for ev in passo.eventos {
            self.evento(ev, cx);
            redesenhar = true;
        }
        // The banner covers the top of the canvas. A passing one does not move the camera.
        let altura = self.altura_da_faixa.get();
        if (altura - self.altura_da_faixa_vista).abs() > 0.5 {
            self.altura_da_faixa_vista = altura;
            self.estado.canvas.coberto_no_topo = altura;
            redesenhar = true;
        }
        let faixa_mudou =
            self.faixa_passageira.is_none() && (altura - self.altura_enquadrada).abs() > 0.5;
        // A área mudou de tamanho.
        if let Some(b) = self.medida_area.get() {
            let area = argos_core::canvas::Tamanho {
                w: f32::from(b.size.width),
                h: f32::from(b.size.height),
            };
            let c = &mut self.estado.canvas;
            let mudou = (area.w - c.area.w).abs() > 0.5 || (area.h - c.area.h).abs() > 0.5;
            if mudou {
                c.area = area;
                redesenhar = true;
            }
            c.origem = (f32::from(b.origin.x), f32::from(b.origin.y));
            // Enquadra na abertura e, enquanto ninguém mexeu na câmera, de novo quando a janela muda de tamanho
            // (a primeira medida pode vir antes do tamanho final da janela).
            let intocada = self.camera_da_abertura == Some(self.estado.canvas.camera);
            if area.w > 0.0
                && area.h > 0.0
                && (!self.enquadrou_no_inicio || ((mudou || faixa_mudou) && intocada))
            {
                let escolhido = self
                    .enquadrou_no_inicio
                    .then(|| self.estado.canvas.selecionado.clone());
                self.enquadrou_no_inicio = true;
                self.altura_enquadrada = altura;
                self.enquadrar_no_inicio();
                // Framing again does not take the selection you made.
                if let Some(s) = escolhido {
                    self.estado.canvas.selecionado = s;
                }
                self.camera_da_abertura = Some(self.estado.canvas.camera);
                redesenhar = true;
            }
        }
        let m_agora = self.fonte.modelo().agora_ms;
        if self.estado.canvas.animar(m_agora.max(agora)) {
            redesenhar = true;
        }
        // Faixa passageira e toast vencidos.
        if let Some((_, ate)) = &self.faixa_passageira
            && agora >= *ate
        {
            self.faixa_passageira = None;
            self.montar_faixas();
            redesenhar = true;
        }
        if let Some(t) = &self.estado.canvas.toast {
            // A notes-only notice expires by the clock (there is no dismissal in the source to follow).
            if t.agentes.is_empty() && m_agora >= t.ate_ms {
                self.estado.canvas.toast = None;
            }
            redesenhar = true;
        }
        // Terminais que mudaram.
        for (sessao, term) in &self.terminais {
            let tela = term.read(cx).tela();
            let agora_visto = (tela.geracao(), tela.linhas_novas());
            let visto = self.vistos.entry(sessao.clone()).or_insert((u64::MAX, 0));
            if *visto != agora_visto {
                if visto.1 != agora_visto.1 {
                    redesenhar = true;
                }
                *visto = agora_visto;
                term.update(cx, |_, cx| cx.notify());
            }
        }
        if redesenhar {
            cx.notify();
        }
    }

    /// Refaz o que vem do retrato da fonte.
    fn sincronizar(&mut self, cx: &mut Context<Self>) {
        let m = self.fonte.modelo();
        let m_agora = m.agora_ms;
        self.versao_vista = m.versao;
        let agentes = m
            .agentes
            .iter()
            .map(|a| mapear::no_de_agente(a, m))
            .collect();
        // Canvas: the local copy follows the source, except the nodes a gesture is changing (position and size).
        let em_uso: Vec<(String, Ponto, argos_core::canvas::Tamanho)> = self
            .estado
            .canvas
            .arrasto
            .as_ref()
            .map(Arrasto::nos_em_uso)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|id| {
                let n = self.estado.canvas.canvas.no(&id)?;
                Some((id, n.pos, n.tam))
            })
            .collect();
        let mut canvas = m.canvas.clone();
        for (id, pos, tam) in em_uso {
            if let Some(n) = canvas.nos.iter_mut().find(|n| n.id == id) {
                n.pos = pos;
                n.tam = tam;
            }
        }
        // Os nós tracejados das propostas de recrutar abertas.
        let mut propostos = Vec::new();
        let mut rotulo_da_proposta = None;
        for p in &m.propostas {
            if let Proposta::Recrutar { agentes, .. } = &p.proposta {
                for ((_, caixa), pedido) in layout::posicoes_da_proposta(&canvas, agentes)
                    .into_iter()
                    .zip(agentes)
                {
                    let tipo = [
                        Some(pedido.adaptador.clone()),
                        pedido.modelo.clone(),
                        pedido.esforco.clone(),
                    ]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" · ");
                    propostos.push(Proposto {
                        nome: pedido
                            .nome
                            .clone()
                            .unwrap_or_else(|| pedido.adaptador.clone()),
                        tipo,
                        pasta: mapear::encurtar_casa(&pedido.dir),
                        projeto: pedido.projeto.clone(),
                        caixa,
                    });
                }
                let n = agentes.len();
                let onde = agentes
                    .first()
                    .and_then(|a| a.projeto.clone())
                    .unwrap_or_else(|| tr("proposal", "proposta").into());
                rotulo_da_proposta =
                    Some(trf!("{onde} · {n} to recruit", "{onde} · {n} a recrutar"));
            }
        }
        // Coluna e caixa de decisões, mantendo a aberta pela identidade.
        let esperas = m.esperas();
        let aberta = self
            .aberta_id
            .as_ref()
            .and_then(|id| esperas.iter().position(|e| &e.id() == id))
            .unwrap_or(0);
        let fonte = &self.fonte;
        let ultimas = |s: &str| -> Vec<String> {
            fonte
                .tela(s)
                .map(|t| t.ultimas_linhas(8))
                .unwrap_or_default()
        };
        let coluna = mapear::coluna(m, &esperas, aberta, &ultimas);
        let mut barra = mapear::barra(m, mapear::esperando(&esperas));
        barra.limite_usd = barra
            .limite_usd
            .or(self.estado.settings.prefs.daily_limit_usd);
        self.faixas_do_sistema = mapear::faixas_com_acao(m);
        // The notice keeps whoever is still being dismissed (or whose token is on its way) and the notes within the
        // deadline.
        let toast = self.estado.canvas.toast.clone().and_then(|mut t| {
            t.agentes
                .retain(|d| d.token.is_none() || m.dispensa(&d.sessao).is_some());
            if t.agentes.is_empty() && m_agora >= t.ate_ms {
                t.notas.clear();
            }
            (!t.vazio()).then_some(t)
        });
        let sessoes: Vec<String> = m.agentes.iter().map(|a| a.id().to_owned()).collect();
        let ja_usado = m.ja_usado || !m.agentes.is_empty();
        let dispensados = m.dispensados_hoje;

        self.aberta_id = esperas.get(coluna.aberta).map(Espera::id);
        self.esperas = esperas;
        let convocacoes: Vec<String> = m.convocacoes.iter().map(|c| c.id.clone()).collect();
        let e = &mut self.estado;
        // Squads convocados nascem dobrados em faixa.
        for c in convocacoes {
            if e.canvas.conhecidas.insert(c.clone()) {
                e.canvas.dobradas.insert(c);
            }
        }
        e.canvas.agentes = agentes;
        e.canvas.canvas = canvas;
        let novos_propostos = e.canvas.propostos.is_empty() && !propostos.is_empty();
        e.canvas.propostos = propostos;
        if novos_propostos
            && self.enquadrou_no_inicio
            && let Some(r) = rotulo_da_proposta.clone()
        {
            e.canvas.enquadrar_propostos(r, m_agora);
        }
        self.rotulo_da_proposta = rotulo_da_proposta;
        e.canvas.ja_usado = ja_usado;
        e.canvas.dispensados_hoje = dispensados;
        e.canvas.toast = toast;
        e.coluna = coluna;
        e.barra = barra;
        if let Some(s) = &e.canvas.selecionado
            && !s.starts_with("conv:")
            && !sessoes.contains(s)
        {
            e.canvas.selecionado = None;
        }
        if let Some((id, _)) = &self.texto_da_decisao
            && !self.esperas.iter().any(|x| &x.id() == id)
        {
            self.texto_da_decisao = None;
        }
        self.montar_faixas();
        self.sincronizar_terminais(&sessoes, cx);
    }

    fn montar_faixas(&mut self) {
        let mut v: Vec<FaixaVm> = self
            .faixas_do_sistema
            .iter()
            .map(|f| f.vm.clone())
            .collect();
        if let Some((f, _)) = &self.faixa_passageira {
            v.push(f.clone());
        }
        self.estado.faixas = v;
    }

    /// Um terminal por sessão viva; os de quem saiu vão embora.
    fn sincronizar_terminais(&mut self, sessoes: &[String], cx: &mut Context<Self>) {
        self.terminais.retain(|s, _| sessoes.contains(s));
        self.vistos.retain(|s, _| sessoes.contains(s));
        for s in sessoes {
            if self.terminais.contains_key(s) {
                continue;
            }
            let Some(tela) = self.fonte.tela(s) else {
                continue;
            };
            let term = cx.new(|cx| Terminal::new(tela, cx));
            let sessao = s.clone();
            let assinatura =
                cx.subscribe(&term, move |a: &mut Argos, _, ev: &EventoDoTerminal, cx| {
                    a.evento_do_terminal(&sessao, ev, cx);
                });
            self._assinaturas.push(assinatura);
            self.terminais.insert(s.clone(), term);
        }
    }

    fn evento(&mut self, ev: Evento, cx: &mut Context<Self>) {
        let agora = self.agora();
        match ev {
            Evento::Recrutado { sessao } => {
                // O nó nasce ao lado do projeto; se ficou fora do quadro, a câmera vai até ele.
                self.estado.canvas.selecionado = Some(sessao.clone());
                let c = &self.estado.canvas;
                let fora = c
                    .caixa_do_agente(&sessao)
                    .is_some_and(|r| !camera::inteiro(&c.camera, c.area, &r));
                if fora {
                    let rotulo = self.rotulo_do_agente(&sessao);
                    let m_agora = self.fonte.modelo().agora_ms;
                    self.estado
                        .canvas
                        .enquadrar_agente(&sessao, rotulo, m_agora);
                }
            }
            Evento::Dispensando {
                sessao,
                token,
                ate_ms,
            } => {
                if self.estado.canvas.desfazer_ao_chegar.remove(&sessao) {
                    // The owner undid it before the token arrived.
                    self.fonte.enviar(Comando::Desfazer { token });
                } else if let Some(d) = self.estado.canvas.toast.as_mut().and_then(|t| {
                    t.ate_ms = t.ate_ms.max(ate_ms);
                    t.agentes.iter_mut().find(|d| d.sessao == sessao)
                }) {
                    d.token = Some(token);
                } else {
                    let nome = self
                        .fonte
                        .modelo()
                        .agente(&sessao)
                        .map(|a| a.resumo.nome.clone())
                        .unwrap_or_else(|| sessao.clone());
                    self.estado.canvas.toast = Some(Toast::de_um(sessao, nome, token, ate_ms));
                }
            }
            Evento::Desfeito { sessao } => {
                if let Some(t) = &mut self.estado.canvas.toast {
                    t.agentes.retain(|d| d.sessao != sessao);
                    if t.vazio() {
                        self.estado.canvas.toast = None;
                    }
                }
            }
            Evento::SupervisorVoltou => {
                self.faixa_passageira = Some((
                    FaixaVm::new(
                        TomDaFaixa::Sucesso,
                        tr("The supervisor is back.", "O supervisor voltou."),
                    )
                    .texto(tr(
                        "The agents go on from where they were.",
                        "Os agentes seguem de onde estavam.",
                    )),
                    agora + FAIXA_VERDE_MS,
                ));
            }
            Evento::WorkRootCriado { caminho } => {
                self.faixa_passageira = Some((
                    FaixaVm::new(
                        TomDaFaixa::Sucesso,
                        trf!(
                            "Hades-Core created in {}.",
                            "Hades-Core criado em {}.",
                            mapear::encurtar_casa(&caminho)
                        ),
                    ),
                    agora + FAIXA_VERDE_MS,
                ));
            }
            Evento::Erro { mensagem, .. } => {
                self.faixa_passageira = Some((
                    FaixaVm::new(
                        TomDaFaixa::Aviso,
                        tr("The request was not sent.", "O pedido não foi."),
                    )
                    .texto(mensagem),
                    agora + FAIXA_DE_ERRO_MS,
                ));
            }
            Evento::Enquadrar(alvo) => {
                let m_agora = self.fonte.modelo().agora_ms;
                let rotulo = match &alvo {
                    argos_core::proposta::AlvoEnquadrar::Agente(s) => self.rotulo_do_agente(s),
                    argos_core::proposta::AlvoEnquadrar::Projeto(p) => p.clone(),
                    argos_core::proposta::AlvoEnquadrar::Convocacao(v) => v.clone(),
                };
                let c = &mut self.estado.canvas;
                if let Some(caixa) = c.canvas.caixa(&alvo) {
                    let para = c.camera_para(caixa);
                    c.ir_para(para, m_agora);
                    c.enquadrado = Some(rotulo);
                }
            }
            Evento::Respondido { .. } | Evento::Encerrado { .. } | Evento::CanvasGravado { .. } => {
            }
            outro => telas::ponte::evento(self, outro, cx),
        }
        self.montar_faixas();
    }

    fn evento_do_terminal(&mut self, sessao: &str, ev: &EventoDoTerminal, cx: &mut Context<Self>) {
        match ev {
            EventoDoTerminal::Bytes(b) => self.fonte.enviar(Comando::Escrever {
                sessao: sessao.to_owned(),
                bytes: b.clone(),
            }),
            EventoDoTerminal::Redimensionar { colunas, linhas } => {
                self.fonte.enviar(Comando::Redimensionar {
                    sessao: sessao.to_owned(),
                    colunas: *colunas,
                    linhas: *linhas,
                })
            }
            EventoDoTerminal::PegouTeclado => {
                self.estado.canvas.selecionado = Some(sessao.to_owned());
                self.estado.teclado = Teclado::Terminal {
                    agente: sessao.to_owned(),
                };
                self.estado.canvas.prompt = None;
                self.estado.decisao_em_foco = false;
            }
            EventoDoTerminal::Devolver => {
                self.estado.devolver_teclado();
                self.estado.decisao_em_foco = true;
                self.pedir_foco_raiz = true;
            }
        }
        cx.notify();
    }

    // ── Teclado e foco ──────────────────────────────────────────────────────────────────────────────────────

    fn devolver_ao_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.estado.canvas.editando.is_some() {
            let texto = self.campo_da_nota.read(cx).texto(cx);
            self.salvar_nota(Some(texto));
        }
        self.estado.teclado = Teclado::Argos;
        self.estado.canvas.prompt = None;
        self.lista_do_no = None;
        self.estado.decisao_em_foco = true;
        window.focus(&self.foco, cx);
    }

    /// O teclado com quem a tela diz; quem perdeu o foco (clicou fora) devolve.
    fn conferir_teclado(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.pedir_foco_raiz) {
            window.focus(&self.foco, cx);
        }
        match self.estado.teclado.clone() {
            Teclado::Terminal { agente } => {
                let focado = self
                    .terminais
                    .get(&agente)
                    .is_some_and(|t| t.read(cx).focado(window));
                if !focado {
                    self.estado.teclado = Teclado::Argos;
                    self.estado.decisao_em_foco = true;
                }
            }
            Teclado::Prompt { .. } => {
                let f = self.campo_do_no.focus_handle(cx);
                if !f.contains_focused(window, cx) && !f.is_focused(window) {
                    self.estado.teclado = Teclado::Argos;
                }
            }
            // A click in a box of the column (the request to the team, the free text of a decision) gives it the
            // keyboard, as `/` does.
            Teclado::Argos => {
                let na_coluna = [&self.campo_do_coordenador, &self.campo_livre]
                    .iter()
                    .any(|c| c.focus_handle(cx).is_focused(window));
                if na_coluna {
                    self.estado.teclado = Teclado::CampoDoCoordenador;
                }
            }
            Teclado::Nota { .. } => {
                // Clicked outside the note: it is saved.
                let f = self.campo_da_nota.focus_handle(cx);
                if !f.contains_focused(window, cx) && !f.is_focused(window) {
                    let texto = self.campo_da_nota.read(cx).texto(cx);
                    self.salvar_nota(Some(texto));
                    self.estado.teclado = Teclado::Argos;
                }
            }
            _ => {}
        }
    }

    fn focar_terminal(&mut self, sessao: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(t) = self.terminais.get(sessao).cloned() {
            if self.fonte.modelo().supervisor.ligado() {
                let h = t.read(cx).focus_handle(cx);
                window.focus(&h, cx);
                self.estado.teclado = Teclado::Terminal {
                    agente: sessao.to_owned(),
                };
                self.estado.decisao_em_foco = false;
            }
            self.estado.canvas.selecionado = Some(sessao.to_owned());
        }
    }

    fn rotulo_do_agente(&self, sessao: &str) -> String {
        let m = self.fonte.modelo();
        match m.agente(sessao) {
            Some(a) => match a
                .resumo
                .convocacao
                .as_ref()
                .and_then(|c| m.convocacoes.iter().find(|v| &v.id == c))
            {
                Some(conv) => format!("{} · {}", a.resumo.nome, conv.titulo),
                None => match &a.resumo.projeto {
                    Some(p) => format!("{} · {p}", a.resumo.nome),
                    None => a.resumo.nome.clone(),
                },
            },
            None => sessao.to_owned(),
        }
    }

    // ── Decisões ────────────────────────────────────────────────────────────────────────────────────────────

    /// Na abertura, com a área já medida: enquadra o agente da decisão aberta (sem roubar o
    /// foco do teclado) ou, sem decisão de agente, mostra todos os grupos.
    fn enquadrar_no_inicio(&mut self) {
        let agora = self.fonte.modelo().agora_ms;
        let sessao = self
            .esperas
            .get(self.estado.coluna.aberta)
            .and_then(|e| e.sessao())
            .map(str::to_owned);
        let rotulo = sessao
            .as_deref()
            .map(|s| self.rotulo_do_agente(s))
            .unwrap_or_default();
        let proposta = self.rotulo_da_proposta.clone();
        let c = &mut self.estado.canvas;
        let movimento = std::mem::replace(&mut c.movimento, false);
        if let Some(s) = &sessao {
            c.selecionado = Some(s.clone());
        }
        match proposta {
            // A proposta na conversa vem antes: os nós tracejados é que precisam de você.
            Some(r) if !c.propostos.is_empty() => {
                c.selecionado = None;
                c.enquadrar_propostos(r, agora);
            }
            _ => c.enquadrar_na_abertura(sessao.as_deref(), rotulo, agora),
        }
        // Inside the Hades panel the area is narrower: rather than open on the summaries, frame who waits for you or
        // the newest agent, with its terminal legible.
        if self.embedded && detalhe(self.estado.canvas.camera.zoom) == Detalhe::Resumo {
            let m = self.fonte.modelo();
            let alvo = sessao.clone().or_else(|| {
                m.agentes
                    .iter()
                    .filter(|a| {
                        self.estado
                            .canvas
                            .caixa_do_agente(&a.resumo.sessao)
                            .is_some()
                    })
                    .max_by_key(|a| a.resumo.inicio_ms)
                    .map(|a| a.resumo.sessao.clone())
            });
            if let Some(s) = alvo {
                let rotulo = self.rotulo_do_agente(&s);
                self.estado.canvas.enquadrar_agente(&s, rotulo, agora);
            }
        }
        let c = &mut self.estado.canvas;
        c.detalhe = argos_core::canvas::detalhe(c.camera.zoom);
        c.movimento = movimento;
    }

    /// `J`/`K` e clique: abre a decisão `i` e enquadra o agente dela.
    fn abrir_decisao(&mut self, i: usize) {
        if i >= self.esperas.len() {
            return;
        }
        self.estado.coluna.aberta = i;
        self.estado.decisao_em_foco = true;
        self.aberta_id = Some(self.esperas[i].id());
        self.texto_da_decisao = None;
        if let Some(s) = self.esperas[i].sessao().map(str::to_owned) {
            let rotulo = self.rotulo_do_agente(&s);
            let agora = self.fonte.modelo().agora_ms;
            self.estado.canvas.selecionado = Some(s.clone());
            self.estado.canvas.enquadrar_agente(&s, rotulo, agora);
        }
    }

    fn mandar_escolha(&mut self, e: &Espera, escolha: Escolha) {
        match e {
            Espera::Pendencia { sessao, pendencia } => self.fonte.enviar(Comando::Responder {
                sessao: sessao.clone(),
                pendencia: pendencia.id.clone(),
                escolha,
            }),
            Espera::Proposta(p) => self.fonte.enviar(Comando::DecidirProposta {
                proposta: p.id.clone(),
                escolha,
            }),
            Espera::Atencao { .. } => {}
        }
        self.texto_da_decisao = None;
    }

    /// Enter na caixa: a proposta da conversa (o que o dono acabou de pedir) vence; senão a recomendada da
    /// decisão aberta. Pergunta inferida sem o terminal aberto pede para olhar antes.
    fn aceitar_recomendada(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Faixa de erro com ação: Enter faz a ação.
        if let Some(f) = self.faixa_com_acao_em_destaque() {
            self.agir_na_faixa(f, cx);
            return;
        }
        if let Some(p) = self.fonte.modelo().proposta_na_conversa().cloned() {
            self.mandar_escolha(&Espera::Proposta(p), Escolha::Aceitar);
            return;
        }
        let Some(e) = self.esperas.get(self.estado.coluna.aberta).cloned() else {
            return;
        };
        if let Espera::Atencao { sessao, .. } = &e {
            self.recrutar_de_novo(sessao, cx);
            return;
        }
        match mapear::escolha_recomendada(&e) {
            Some(escolha) => self.mandar_escolha(&e, escolha),
            None => {
                // Sem recomendada (pergunta sem opções): o texto livre recebe o teclado.
                self.texto_da_decisao = Some((e.id(), TextoPedido::Livre));
                focar_campo(&self.campo_livre, window, cx);
            }
        }
    }

    /// Faz o que um botão ou número da decisão `i` pede.
    fn fazer(
        &mut self,
        i: usize,
        acao: AcaoDaResposta,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(e) = self.esperas.get(i).cloned() else {
            return;
        };
        let sessao = e.sessao().map(str::to_owned);
        match acao {
            AcaoDaResposta::Escolher(esc) => self.mandar_escolha(&e, esc),
            AcaoDaResposta::PedirTexto(t) => {
                self.texto_da_decisao = Some((e.id(), t));
                self.estado.teclado = Teclado::CampoDoCoordenador;
                focar_campo(&self.campo_livre, window, cx);
            }
            AcaoDaResposta::RecrutarDeNovo => {
                if let Some(s) = sessao {
                    self.recrutar_de_novo(&s, cx);
                }
            }
            AcaoDaResposta::VerUltimas => {
                if let Some(s) = sessao {
                    self.estado.canvas.selecionado = Some(s);
                    self.estado.abrir_foco();
                }
            }
            AcaoDaResposta::Dispensar => {
                if let Some(s) = sessao {
                    self.dispensar(&s, cx);
                }
            }
        }
        cx.notify();
    }

    /// Botão de resposta `r` da decisão `i`.
    fn responder(&mut self, i: usize, r: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(e), Some(d)) = (self.esperas.get(i), self.estado.coluna.decisoes.get(i)) else {
            return;
        };
        if let Some(a) = mapear::acao_da_resposta(e, &d.pedido, r) {
            self.fazer(i, a, window, cx);
        }
    }

    /// Número 1–9: opção da pergunta (na ordem mostrada) ou botão numerado.
    fn escolher_opcao(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        // See `AceitarRecomendada`: no answers from the keyboard in Settings.
        if self.estado.area == Area::Settings {
            return;
        }
        let i = self.estado.coluna.aberta;
        let (Some(e), Some(d)) = (self.esperas.get(i), self.estado.coluna.decisoes.get(i)) else {
            return;
        };
        if let Some(a) = mapear::acao_do_numero(e, &d.pedido, n) {
            self.fazer(i, a, window, cx);
        }
    }

    fn responder_com_texto(&mut self, texto: &str, window: &mut Window, cx: &mut Context<Self>) {
        let i = self.estado.coluna.aberta;
        let Some(e) = self.esperas.get(i).cloned() else {
            return;
        };
        let modo = match &self.texto_da_decisao {
            Some((id, m)) if *id == e.id() => *m,
            _ => TextoPedido::Livre,
        };
        self.mandar_escolha(&e, modo.escolha(texto));
        self.devolver_ao_canvas(window, cx);
    }

    /// `T`: o terminal do agente da decisão aberta recebe o teclado.
    fn abrir_terminal_da_decisao(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self
            .esperas
            .get(self.estado.coluna.aberta)
            .and_then(|e| e.sessao())
            .map(str::to_owned)
        else {
            return;
        };
        let rotulo = self.rotulo_do_agente(&s);
        let agora = self.fonte.modelo().agora_ms;
        self.estado.canvas.dobradas.retain(|c| {
            self.fonte
                .modelo()
                .agente(&s)
                .and_then(|a| a.resumo.convocacao.as_ref())
                != Some(c)
        });
        // Settings covers the canvas: the keyboard cannot go to a terminal that is not on the screen.
        if self.estado.area == Area::Settings {
            self.estado.area = Area::Canvas;
        }
        self.estado.canvas.enquadrar_agente(&s, rotulo, agora);
        if self.estado.canvas.detalhe == Detalhe::Resumo {
            self.estado.canvas.detalhe = Detalhe::Terminal;
        }
        self.focar_terminal(&s, window, cx);
        cx.notify();
    }

    // ── Faixas ──────────────────────────────────────────────────────────────────────────────────────────────

    /// A faixa do sistema que aparece, quando ela tem ação e é de erro (Enter faz a ação).
    fn faixa_com_acao_em_destaque(&self) -> Option<AcaoDaFaixa> {
        let visivel = self.estado.faixa_visivel()?;
        let f = self.faixas_do_sistema.iter().find(|f| &f.vm == visivel)?;
        let sem_decisao = self.esperas.is_empty();
        match (&f.acao, f.vm.tom) {
            (Some(a), TomDaFaixa::Erro) => Some(a.clone()),
            (Some(a), _) if sem_decisao => Some(a.clone()),
            _ => None,
        }
    }

    fn acao_da_faixa_visivel(&self) -> Option<AcaoDaFaixa> {
        let visivel = self.estado.faixa_visivel()?;
        self.faixas_do_sistema
            .iter()
            .find(|f| &f.vm == visivel)
            .and_then(|f| f.acao.clone())
    }

    fn agir_na_faixa(&mut self, a: AcaoDaFaixa, cx: &mut Context<Self>) {
        match a {
            AcaoDaFaixa::TentarSupervisor => self.fonte.enviar(Comando::TentarSupervisor),
            AcaoDaFaixa::RecrutarDeNovo => {
                let parados: Vec<String> = self
                    .estado
                    .canvas
                    .canvas
                    .nos
                    .iter()
                    .filter_map(|n| n.agente())
                    .filter(|a| a.fica_ate_decidir)
                    .map(|a| a.sessao.clone())
                    .collect();
                for s in parados {
                    self.recrutar_de_novo(&s, cx);
                }
            }
            AcaoDaFaixa::UsarUltimaBoa => self.fonte.enviar(Comando::RestaurarUltimaBoa),
            AcaoDaFaixa::FicarComEsta => self.fonte.enviar(Comando::SubstituirCanvas(Box::new(
                self.canvas_para_gravar(),
            ))),
            AcaoDaFaixa::CriarWorkRoot => self.fonte.enviar(Comando::CriarWorkRoot),
            AcaoDaFaixa::GravarDeNovo => self
                .fonte
                .enviar(Comando::GravarCanvas(Box::new(self.canvas_para_gravar()))),
        }
        cx.notify();
    }

    // ── Agentes ─────────────────────────────────────────────────────────────────────────────────────────────

    /// Recruta de novo com o mesmo pedido (retomando a sessão do agente quando o adaptador declara) e tira o nó
    /// antigo do canvas.
    pub fn recrutar_de_novo(&mut self, sessao: &str, cx: &mut Context<Self>) {
        let Some(a) = self.fonte.modelo().agente(sessao) else {
            return;
        };
        let pedido = PedidoRecrutar {
            adaptador: a.resumo.adaptador.clone(),
            dir: a.resumo.dir.clone(),
            dir_chosen: false,
            modelo: a.resumo.estado.modelo.clone(),
            esforco: a.esforco.clone(),
            nome: Some(a.resumo.nome.clone()),
            retomar_sessao: a
                .retomavel
                .then(|| a.resumo.sessao_agente.clone())
                .flatten(),
            projeto: a.resumo.projeto.clone(),
            convocacao: a.resumo.convocacao.clone(),
            prompt_inicial: None,
        };
        self.fonte.enviar(Comando::TirarDoCanvas {
            sessao: sessao.to_owned(),
        });
        self.fonte.enviar(Comando::Recrutar(pedido));
        cx.notify();
    }

    pub fn dispensar(&mut self, sessao: &str, cx: &mut Context<Self>) {
        self.fonte.enviar(Comando::Dispensar {
            sessao: sessao.to_owned(),
        });
        cx.notify();
    }

    /// The X of an ended agent: it leaves the canvas for the History now, instead of in 10 minutes.
    pub fn tirar_do_canvas(&mut self, sessao: &str, cx: &mut Context<Self>) {
        self.fonte.enviar(Comando::TirarDoCanvas {
            sessao: sessao.to_owned(),
        });
        self.estado.canvas.limpar_selecao();
        cx.notify();
    }

    /// O canvas local com a câmera atual, para gravar.
    fn canvas_para_gravar(&self) -> argos_core::canvas::Canvas {
        let mut c = self.estado.canvas.canvas.clone();
        c.camera = self.estado.canvas.camera;
        c
    }

    /// Saves the local copy of the canvas (for the screenshot demo).
    pub fn gravar_canvas_publico(&mut self) {
        self.gravar_canvas();
    }

    fn gravar_canvas(&mut self) {
        let gravar = self.canvas_para_gravar();
        self.fonte.enviar(Comando::GravarCanvas(Box::new(gravar)));
    }

    /// `N` (at the mouse) or the bar's button (in the middle of the area): a new note, selected and already being
    /// edited.
    pub fn nova_nota(&mut self, no_mouse: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.estado.teclado != Teclado::Argos {
            self.devolver_ao_canvas(window, cx);
        }
        let id = format!("nota-{}", self.agora());
        let c = &mut self.estado.canvas;
        let centro = match c.mouse.filter(|_| no_mouse) {
            Some((x, y)) => camera::para_canvas(&c.camera, c.area, x, y),
            None => c.camera.centro,
        };
        let t = argos_core::canvas::TAMANHO_NOTA;
        c.canvas.adicionar_nota(
            id.clone(),
            Ponto {
                x: (centro.x - t.w / 2.0).round(),
                y: (centro.y - t.h / 2.0).round(),
            },
            "",
        );
        c.selecionar_so(&id);
        self.gravar_canvas();
        self.editar_nota(&id, window, cx);
    }

    /// Double-click or `Enter` on a note: the text becomes a multiline field.
    pub fn editar_nota(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(texto) = self
            .estado
            .canvas
            .canvas
            .no(id)
            .and_then(|n| match &n.tipo {
                argos_core::canvas::TipoNo::Nota { texto } => Some(texto.clone()),
                _ => None,
            })
        else {
            return;
        };
        self.estado.canvas.editando = Some(id.to_owned());
        self.estado.canvas.selecionar_so(id);
        self.estado.teclado = Teclado::Nota { id: id.to_owned() };
        self.campo_da_nota.update(cx, |c, cx| {
            c.definir_texto(&texto, window, cx);
            // The caret goes to the end: editing again goes on from where the text stops.
            let fim = texto.len();
            c.estado()
                .update(cx, |e, cx| e.set_selected_range(fim..fim, cx));
        });
        focar_campo(&self.campo_da_nota, window, cx);
        cx.notify();
    }

    /// Ends editing the note with the given text. A note left empty is deleted, with Undo.
    pub fn salvar_nota(&mut self, texto: Option<String>) {
        let Some(id) = self.estado.canvas.editando.take() else {
            return;
        };
        let texto = texto.unwrap_or_default();
        let c = &mut self.estado.canvas;
        let antes = c.canvas.no(&id).cloned();
        let Some(antes) = antes else { return };
        if texto.trim().is_empty() {
            let cabos: Vec<argos_core::canvas::Cabo> =
                gestos::cabos_de(&c.canvas.cabos, std::slice::from_ref(&id))
                    .into_iter()
                    .cloned()
                    .collect();
            c.canvas.remover(&id);
            c.selecao.remove(&id);
            // Only notifies if there was text to lose; a new note that never got text goes away quietly.
            let tinha_texto = matches!(&antes.tipo, argos_core::canvas::TipoNo::Nota { texto } if !texto.trim().is_empty());
            if tinha_texto {
                let agora = self.fonte.modelo().agora_ms;
                self.estado.canvas.toast = Some(Toast {
                    agentes: Vec::new(),
                    notas: vec![antes],
                    cabos,
                    ate_ms: agora + gestos::JANELA_DESFAZER_MS,
                });
            }
        } else if let Some(n) = c.canvas.nos.iter_mut().find(|n| n.id == id) {
            n.tipo = argos_core::canvas::TipoNo::Nota { texto };
        }
        self.gravar_canvas();
    }

    /// `Delete`/`Backspace`: dismisses the selected agents and deletes the selected notes, all in one notice with one
    /// Undo.
    pub fn apagar_selecao(&mut self, cx: &mut Context<Self>) {
        let c = &mut self.estado.canvas;
        c.normalizar_selecao();
        let ids = c.ids_selecionados();
        if ids.is_empty() {
            return;
        }
        let mut agentes = Vec::new();
        let mut notas = Vec::new();
        let mut encerrados = Vec::new();
        for id in &ids {
            match self.estado.canvas.sessao_do_no(id) {
                Some(sessao) => {
                    let m = self.fonte.modelo();
                    let Some(ag) = m.agente(&sessao) else {
                        continue;
                    };
                    let vivo = mapear::estado(ag.estado(), m.agora_ms).estado
                        != crate::modelo::Estado::Encerrado;
                    if !vivo {
                        // Already ended: nothing to dismiss, it just leaves the canvas for the History.
                        encerrados.push(sessao);
                    } else if m.dispensa(&sessao).is_none() {
                        agentes.push(telas::canvas::Dispensado {
                            sessao: sessao.clone(),
                            nome: ag.resumo.nome.clone(),
                            token: None,
                        });
                    }
                }
                None if self.estado.canvas.eh_nota(id) => notas.push(id.clone()),
                None => {}
            }
        }
        let c = &mut self.estado.canvas;
        let cabos: Vec<argos_core::canvas::Cabo> = gestos::cabos_de(&c.canvas.cabos, &notas)
            .into_iter()
            .cloned()
            .collect();
        let removidas: Vec<argos_core::canvas::No> =
            notas.iter().filter_map(|id| c.canvas.remover(id)).collect();
        c.limpar_selecao();
        for d in &agentes {
            self.fonte.enviar(Comando::Dispensar {
                sessao: d.sessao.clone(),
            });
        }
        for sessao in encerrados {
            self.fonte.enviar(Comando::TirarDoCanvas { sessao });
        }
        if !removidas.is_empty() {
            self.gravar_canvas();
        }
        if !agentes.is_empty() || !removidas.is_empty() {
            let agora = self.fonte.modelo().agora_ms;
            self.estado.canvas.toast = Some(Toast {
                agentes,
                notas: removidas,
                cabos,
                ate_ms: agora + gestos::JANELA_DESFAZER_MS,
            });
        }
        cx.notify();
    }

    /// Undo of the notice (button or `Ctrl+Z`): the agents come back and the notes come back with their cables.
    pub fn desfazer(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.estado.canvas.toast.take() else {
            return;
        };
        for d in t.agentes {
            match d.token {
                Some(token) => self.fonte.enviar(Comando::Desfazer { token }),
                None => {
                    self.estado.canvas.desfazer_ao_chegar.insert(d.sessao);
                }
            }
        }
        if !t.notas.is_empty() {
            let c = &mut self.estado.canvas.canvas;
            for n in t.notas {
                if c.no(&n.id).is_none() {
                    c.nos.push(n);
                }
            }
            for cb in t.cabos {
                if c.no(&cb.de).is_some()
                    && c.no(&cb.para).is_some()
                    && !c.cabos.iter().any(|x| x.id == cb.id)
                {
                    c.cabos.push(cb);
                }
            }
            self.gravar_canvas();
        }
        cx.notify();
    }

    /// Links two nodes with a straight cable and saves.
    fn ligar(&mut self, de: &str, para: &str, cx: &mut Context<Self>) {
        let r =
            self.estado
                .canvas
                .canvas
                .ligar(de, para, argos_core::canvas::FormaCabo::Reto, None);
        match r {
            Ok(_) => self.gravar_canvas(),
            Err(e) => {
                self.faixa_passageira = Some((
                    FaixaVm::new(
                        TomDaFaixa::Aviso,
                        tr("The cable was not linked.", "O cabo não foi ligado."),
                    )
                    .texto(e),
                    self.agora() + FAIXA_DE_ERRO_MS,
                ));
                self.montar_faixas();
            }
        }
        cx.notify();
    }

    /// `L` with a note selected: the next click on a node links the note to it.
    fn comecar_ligar(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.estado.canvas.nota_unica() {
            self.estado.canvas.ligando = Some(id);
            cx.notify();
        }
    }

    /// Click during "Link to…": on a node it links; on empty space it gives up.
    pub fn ligar_no_clique(&mut self, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(de) = self.estado.canvas.ligando.take() else {
            return;
        };
        let (lx, ly) = self.ponto_local(ev.position);
        let c = &self.estado.canvas;
        let p = camera::para_canvas(&c.camera, c.area, lx, ly);
        let alvo = gestos::no_em(&c.exibicao(), p).filter(|id| *id != de);
        if let Some(para) = alvo {
            self.ligar(&de, &para, cx);
        }
        cx.notify();
    }

    // ── Campo de prompt do nó (`P`) ─────────────────────────────────────────────────────────────────────────

    fn abrir_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.estado.canvas.selecionado.clone() else {
            return;
        };
        if s.starts_with("conv:") || self.fonte.modelo().agente(&s).is_none() {
            return;
        }
        self.estado.canvas.prompt = Some(s.clone());
        self.estado.teclado = Teclado::Prompt { agente: s };
        self.lista_do_no = None;
        focar_campo(&self.campo_do_no, window, cx);
        cx.notify();
    }

    /// Comandos do adaptador do agente para a lista do `/`.
    fn comandos_do_agente(&self, sessao: &str) -> (String, Vec<ComandoDaLista>) {
        let m = self.fonte.modelo();
        let Some(a) = m.agente(sessao) else {
            return (String::new(), Vec::new());
        };
        let tipo = a.resumo.adaptador.clone();
        let comandos = m
            .registro
            .adaptador(&tipo)
            .and_then(|ad| ad.comandos.clone())
            .map(|c| {
                c.nativos
                    .iter()
                    .map(|k| {
                        let mut d = ComandoDaLista::new(
                            k.nome.0.clone(),
                            argos_core::adaptador::description(&k.descricao).to_owned(),
                        );
                        if let Some(arg) = &k.argumento {
                            d = d.argumento(
                                argos_core::adaptador::description(&arg.nome),
                                arg.obrigatorio,
                            );
                            let vals: Vec<&str> = arg.valores.iter().map(String::as_str).collect();
                            d = d.valores(&vals, a.resumo.estado.modelo.as_deref());
                        }
                        d
                    })
                    .collect()
            })
            .unwrap_or_default();
        (tipo, comandos)
    }

    fn evento_do_campo_do_no(
        &mut self,
        ev: &EventoDoPrompt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sessao) = self.estado.canvas.prompt.clone() else {
            return;
        };
        match ev {
            EventoDoPrompt::Enviar(texto) => {
                self.fonte.enviar(Comando::MandarPrompt {
                    sessao,
                    texto: texto.clone(),
                });
                self.lista_do_no = None;
                self.campo_do_no
                    .update(cx, |c, _| c.definir_lista_aberta(false));
            }
            EventoDoPrompt::Fechar => self.devolver_ao_canvas(window, cx),
            EventoDoPrompt::Mudou(texto) => {
                if crate::modelo::comandos::abre_lista(texto) {
                    let (tipo, comandos) = self.comandos_do_agente(&sessao);
                    self.lista_do_no =
                        Some(ListaDeComandosVm::para_texto(&tipo, comandos, None, texto));
                } else {
                    self.lista_do_no = None;
                }
                let aberta = self.lista_do_no.is_some();
                self.campo_do_no
                    .update(cx, |c, _| c.definir_lista_aberta(aberta));
            }
            EventoDoPrompt::Mover(d) => {
                if let Some(ListaDeComandosVm {
                    conteudo:
                        ConteudoDaLista::Itens {
                            visiveis,
                            escolhido,
                        },
                    ..
                }) = &mut self.lista_do_no
                {
                    let n = visiveis.len() as i32;
                    *escolhido = (*escolhido as i32 + d).rem_euclid(n.max(1)) as usize;
                }
            }
            EventoDoPrompt::Completar => {
                if let Some(ListaDeComandosVm {
                    comandos,
                    conteudo:
                        ConteudoDaLista::Itens {
                            visiveis,
                            escolhido,
                        },
                    ..
                }) = &self.lista_do_no
                    && let Some(c) = visiveis.get(*escolhido).and_then(|i| comandos.get(*i))
                {
                    let texto = format!("/{} ", c.nome);
                    self.campo_do_no
                        .update(cx, |campo, cx| campo.definir_texto(&texto, window, cx));
                    self.lista_do_no = None;
                    self.campo_do_no
                        .update(cx, |c, _| c.definir_lista_aberta(false));
                }
            }
        }
    }

    /// O campo do nó com a lista de comandos acima, na escala do zoom (o campo em si fica em 100%: é para
    /// digitar).
    pub fn campo_do_no_elemento(
        &mut self,
        _sessao: &str,
        _z: f32,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let mut v = div().relative().w_full().flex().flex_col().gap(px(4.0));
        if let Some(l) = &self.lista_do_no {
            let eu = cx.entity().downgrade();
            v = v.child(div().absolute().bottom(px(44.0)).left_0().right_0().child(
                ListaDeComandos::new(l).ao_escolher(move |i, _, w, cx| {
                    if let Some(e) = eu.upgrade() {
                        e.update(cx, |a, cx| {
                            let nome = a
                                .lista_do_no
                                .as_ref()
                                .and_then(|l| l.comandos.get(i))
                                .map(|c| format!("/{} ", c.nome));
                            if let Some(texto) = nome {
                                a.campo_do_no
                                    .update(cx, |c, cx| c.definir_texto(&texto, w, cx));
                                a.lista_do_no = None;
                                a.campo_do_no
                                    .update(cx, |c, _| c.definir_lista_aberta(false));
                            }
                            cx.notify();
                        });
                    }
                }),
            ));
        }
        v.child(Campo::new(
            Entrada::Prompt(self.campo_do_no.clone()),
            tr("Prompt for the agent", "Prompt para o agente"),
        ))
        .child(crate::componentes::campo::dica_do_prompt(&tema(cx)))
        .into_any_element()
    }

    /// The field of the note being edited, for the canvas to put inside the note.
    pub fn campo_da_nota_elemento(&self, _z: f32, _cx: &mut Context<Self>) -> gpui::AnyElement {
        div()
            .size_full()
            .child(self.campo_da_nota.clone())
            .into_any_element()
    }

    /// `[`, the column's button or the rail's: collapses or expands the column and remembers it.
    pub fn alternar_coluna(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let estava_no_campo = self.estado.teclado == Teclado::CampoDoCoordenador;
        self.estado.alternar_coluna();
        if estava_no_campo && self.estado.coluna_recolhida {
            window.focus(&self.foco, cx);
        }
        let v = self.estado.coluna_recolhida;
        telas::settings::remember(
            self,
            [(argos_core::preferences::COLUMN_COLLAPSED, v.into())],
            cx,
        );
        cx.notify();
    }

    /// The decision box was asked for with the column collapsed: it comes back (and is remembered). `true` if it was
    /// collapsed.
    fn trazer_coluna(&mut self, cx: &mut Context<Self>) -> bool {
        let estava = self.estado.mostrar_coluna();
        if estava {
            telas::settings::remember(
                self,
                [(argos_core::preferences::COLUMN_COLLAPSED, false.into())],
                cx,
            );
        }
        estava
    }

    /// `/` and the host's command: the request box gets the keyboard, and the column comes back if it was collapsed.
    pub(crate) fn focar_coordenador(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.trazer_coluna(cx);
        self.estado.teclado = Teclado::CampoDoCoordenador;
        focar_campo(&self.campo_do_coordenador, window, cx);
        cx.notify();
    }

    // ── Gestos do canvas ────────────────────────────────────────────────────────────────────────────────────

    fn ponto_local(&self, p: gpui::Point<Pixels>) -> (f32, f32) {
        let (ox, oy) = self.estado.canvas.origem;
        (f32::from(p.x) - ox, f32::from(p.y) - oy)
    }

    /// Mouse down on the canvas background: pan (middle button, space or hand tool) or a selection rectangle.
    pub fn canvas_mouse_desce(
        &mut self,
        ev: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A click outside the terminal or the field gives the keyboard back to the canvas (and saves the note being
        // edited).
        if self.estado.teclado != Teclado::Argos || self.estado.canvas.editando.is_some() {
            self.devolver_ao_canvas(window, cx);
        }
        let (x, y) = (f32::from(ev.position.x), f32::from(ev.position.y));
        let local = self.ponto_local(ev.position);
        let c = &mut self.estado.canvas;
        let pan = ev.button == MouseButton::Middle
            || c.espaco
            || c.ferramenta == telas::canvas::Ferramenta::Mao;
        if pan {
            c.arrasto = Some(Arrasto::Fundo { x, y });
        } else if ev.button == MouseButton::Left {
            let soma = ev.modifiers.shift || ev.modifiers.control || ev.modifiers.platform;
            c.normalizar_selecao();
            if !soma {
                c.limpar_selecao();
            }
            c.arrasto = Some(Arrasto::Retangulo {
                de: local,
                ate: local,
                base: c.ids_selecionados().into_iter().collect(),
            });
        }
        cx.notify();
    }

    /// Mouse down on a node (a note's body, or an agent node outside the header and the terminal). Shift/Ctrl adds or
    /// removes; double-click on a note edits; `arrasta` starts moving the selection.
    pub fn no_desce(
        &mut self,
        id: &str,
        ev: &MouseDownEvent,
        arrasta: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sessao = self.estado.canvas.sessao_do_no(id);
        let no_proprio_prompt = sessao
            .as_ref()
            .is_some_and(|s| self.estado.teclado == Teclado::Prompt { agente: s.clone() });
        if (self.estado.teclado != Teclado::Argos && !no_proprio_prompt)
            || self
                .estado
                .canvas
                .editando
                .as_deref()
                .is_some_and(|e| e != id)
        {
            self.devolver_ao_canvas(window, cx);
        }
        if self.estado.canvas.espaco
            || self.estado.canvas.ferramenta == telas::canvas::Ferramenta::Mao
        {
            let (x, y) = (f32::from(ev.position.x), f32::from(ev.position.y));
            self.estado.canvas.arrasto = Some(Arrasto::Fundo { x, y });
            cx.notify();
            return;
        }
        if ev.modifiers.shift || ev.modifiers.control || ev.modifiers.platform {
            self.estado.canvas.alternar_na_selecao(id);
            cx.notify();
            return;
        }
        if sessao.is_none() && ev.click_count >= 2 {
            self.editar_nota(id, window, cx);
            return;
        }
        if !self.estado.canvas.esta_selecionado(id) {
            self.estado.canvas.selecionar_so(id);
        }
        if arrasta {
            self.comecar_mover(ev);
        }
        cx.notify();
    }

    /// Mouse down on an agent's header: selects (or adds, with Shift/Ctrl) and starts moving the selection.
    pub fn cabecalho_desce(
        &mut self,
        id_no: &str,
        _sessao: &str,
        ev: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        // Clique duplo no cabeçalho abre o foco.
        if ev.click_count >= 2 && !(ev.modifiers.shift || ev.modifiers.control) {
            if self.estado.teclado != Teclado::Argos {
                self.devolver_ao_canvas(window, cx);
            }
            self.estado.canvas.selecionar_so(id_no);
            self.estado.canvas.arrasto = None;
            self.estado.abrir_foco();
            cx.notify();
            return;
        }
        self.no_desce(id_no, ev, true, window, cx);
    }

    /// Starts moving the whole selection from the mouse.
    fn comecar_mover(&mut self, ev: &MouseDownEvent) {
        let (lx, ly) = self.ponto_local(ev.position);
        let c = &mut self.estado.canvas;
        let de = camera::para_canvas(&c.camera, c.area, lx, ly);
        let origens: Vec<(String, Ponto)> = c
            .ids_selecionados()
            .into_iter()
            .filter_map(|id| c.canvas.no(&id).map(|n| (id, n.pos)))
            .collect();
        if !origens.is_empty() {
            c.arrasto = Some(Arrasto::Mover {
                de,
                origens,
                moveu: false,
            });
        }
    }

    /// Mouse down on a node's edge: starts resizing. The agent's terminal holds the PTY until release.
    pub fn borda_desce(
        &mut self,
        id: &str,
        borda: gestos::Borda,
        ev: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.estado.teclado != Teclado::Argos || self.estado.canvas.editando.is_some() {
            self.devolver_ao_canvas(window, cx);
        }
        let (lx, ly) = self.ponto_local(ev.position);
        let c = &mut self.estado.canvas;
        if !c.esta_selecionado(id) {
            c.selecionar_so(id);
        }
        let Some(no) = c.canvas.no(id) else { return };
        let inicio = no.retangulo();
        let de = camera::para_canvas(&c.camera, c.area, lx, ly);
        c.arrasto = Some(Arrasto::Redimensionar {
            id: id.to_owned(),
            borda,
            de,
            inicio,
            moveu: false,
        });
        if let Some(s) = c.sessao_do_no(id)
            && let Some(t) = self.terminais.get(&s)
        {
            t.update(cx, |t, _| {
                t.definir_adiado(true);
            });
        }
        cx.notify();
    }

    /// Mouse down on the note's cable handle: pulls a cable to the mouse.
    pub fn alca_do_cabo_desce(&mut self, id: &str, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        let ate = self.ponto_local(ev.position);
        self.estado.canvas.ligando = None;
        self.estado.canvas.arrasto = Some(Arrasto::Cabo {
            de: id.to_owned(),
            ate,
        });
        cx.notify();
    }

    pub fn canvas_mouse_move(
        &mut self,
        ev: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (lx, ly) = self.ponto_local(ev.position);
        self.estado.canvas.mouse = Some((lx, ly));
        if self.estado.canvas.ligando.is_some() {
            cx.notify();
        }
        if ev.pressed_button.is_none() {
            if self.estado.canvas.arrasto.is_some() {
                self.terminar_arrasto(cx);
            }
            return;
        }
        let c = &mut self.estado.canvas;
        let p = camera::para_canvas(&c.camera, c.area, lx, ly);
        match c.arrasto.clone() {
            Some(Arrasto::Fundo { x, y }) => {
                let (nx, ny) = (f32::from(ev.position.x), f32::from(ev.position.y));
                let cam = camera::arrastar(c.camera, nx - x, ny - y);
                c.mexer(cam);
                c.arrasto = Some(Arrasto::Fundo { x: nx, y: ny });
            }
            Some(Arrasto::Mover { de, origens, .. }) => {
                let (dx, dy) = (p.x - de.x, p.y - de.y);
                let para = |o: Ponto| Ponto {
                    x: (o.x + dx).round(),
                    y: (o.y + dy).round(),
                };
                if let [(id, o)] = origens.as_slice() {
                    // A single node: pushes the neighbours away while it moves, as always.
                    c.canvas.mover(id, para(*o));
                } else {
                    for (id, o) in &origens {
                        if let Some(n) = c.canvas.nos.iter_mut().find(|n| &n.id == id) {
                            n.pos = para(*o);
                        }
                    }
                }
                c.arrasto = Some(Arrasto::Mover {
                    de,
                    origens,
                    moveu: true,
                });
            }
            Some(Arrasto::Retangulo { de, base, .. }) => {
                let ate = (lx, ly);
                let r = gestos::retangulo_entre(de, ate);
                let a0 = camera::para_canvas(&c.camera, c.area, r.x, r.y);
                let a1 = camera::para_canvas(&c.camera, c.area, r.direita(), r.baixo());
                let no_canvas = gestos::retangulo_entre((a0.x, a0.y), (a1.x, a1.y));
                let tocados = if r.w < 3.0 && r.h < 3.0 {
                    Vec::new()
                } else {
                    gestos::nos_no_retangulo(&c.exibicao(), &no_canvas)
                };
                c.aplicar_retangulo(&base, tocados);
                c.arrasto = Some(Arrasto::Retangulo { de, ate, base });
            }
            Some(Arrasto::Redimensionar {
                id,
                borda,
                de,
                inicio,
                ..
            }) => {
                let minimo = c
                    .canvas
                    .no(&id)
                    .map(gestos::minimo_de)
                    .unwrap_or(gestos::MINIMO_NOTA);
                let r = gestos::redimensionar(inicio, borda, p.x - de.x, p.y - de.y, minimo);
                if let Some(n) = c.canvas.nos.iter_mut().find(|n| n.id == id) {
                    n.pos = Ponto { x: r.x, y: r.y };
                    n.tam = argos_core::canvas::Tamanho { w: r.w, h: r.h };
                }
                c.arrasto = Some(Arrasto::Redimensionar {
                    id,
                    borda,
                    de,
                    inicio,
                    moveu: true,
                });
            }
            Some(Arrasto::Cabo { de, .. }) => {
                c.arrasto = Some(Arrasto::Cabo { de, ate: (lx, ly) });
            }
            None => return,
        }
        cx.notify();
    }

    pub fn canvas_mouse_sobe(&mut self, _: &MouseUpEvent, cx: &mut Context<Self>) {
        self.terminar_arrasto(cx);
    }

    fn terminar_arrasto(&mut self, cx: &mut Context<Self>) {
        match self.estado.canvas.arrasto.take() {
            Some(Arrasto::Mover {
                origens,
                moveu: true,
                ..
            }) => {
                if origens.len() > 1 {
                    // Several: pushes away whoever ended up underneath, without disturbing the selection itself.
                    let c = &mut self.estado.canvas.canvas;
                    let fixos: Vec<(String, Ponto)> = origens
                        .iter()
                        .filter_map(|(id, _)| c.no(id).map(|n| (id.clone(), n.pos)))
                        .collect();
                    for (id, _) in &fixos {
                        c.afastar_vizinhos(id);
                    }
                    for (id, pos) in fixos {
                        if let Some(n) = c.nos.iter_mut().find(|n| n.id == id) {
                            n.pos = pos;
                        }
                    }
                }
                self.gravar_canvas();
            }
            Some(Arrasto::Redimensionar { id, moveu, .. }) => {
                if moveu {
                    self.estado.canvas.canvas.afastar_vizinhos(&id);
                    self.gravar_canvas();
                }
                // Released: the terminal asks for the new PTY size once.
                if let Some(s) = self.estado.canvas.sessao_do_no(&id)
                    && let Some(t) = self.terminais.get(&s)
                {
                    t.update(cx, |t, cx| {
                        t.definir_adiado(false);
                        cx.notify();
                    });
                }
            }
            Some(Arrasto::Cabo { de, ate }) => {
                let c = &self.estado.canvas;
                let p = camera::para_canvas(&c.camera, c.area, ate.0, ate.1);
                let alvo = gestos::no_em(&c.exibicao(), p).filter(|id| *id != de);
                if let Some(para) = alvo {
                    self.ligar(&de, &para, cx);
                }
            }
            _ => {}
        }
        self.estado.canvas.arrasto = None;
        cx.notify();
    }

    pub fn canvas_roda(&mut self, ev: &ScrollEvent, cx: &mut Context<Self>) {
        let d = ev.delta.pixel_delta(px(20.0));
        let (dx, dy) = (f32::from(d.x), f32::from(d.y));
        let c = &mut self.estado.canvas;
        if ev.modifiers.control || ev.modifiers.platform {
            let (lx, ly) = {
                let (ox, oy) = c.origem;
                (f32::from(ev.position.x) - ox, f32::from(ev.position.y) - oy)
            };
            let z = c.camera.zoom * camera::fator_da_roda(-dy);
            let cam = camera::zoom_em(c.camera, c.area, lx, ly, z);
            c.mexer(cam);
        } else if ev.modifiers.shift && dx == 0.0 {
            let cam = camera::arrastar(c.camera, dy, 0.0);
            c.mexer(cam);
        } else {
            let cam = camera::arrastar(c.camera, dx, dy);
            c.mexer(cam);
        }
        cx.notify();
    }

    pub fn canvas_pinca(&mut self, ev: &PinchEvent, cx: &mut Context<Self>) {
        let c = &mut self.estado.canvas;
        let (ox, oy) = c.origem;
        let (lx, ly) = (f32::from(ev.position.x) - ox, f32::from(ev.position.y) - oy);
        let cam = camera::zoom_em(c.camera, c.area, lx, ly, c.camera.zoom * (1.0 + ev.delta));
        c.mexer(cam);
        cx.notify();
    }

    pub fn zoom_passo(&mut self, mais: bool, cx: &mut Context<Self>) {
        let c = &mut self.estado.canvas;
        let z = camera::passo(c.camera.zoom, mais);
        let cam = camera::zoom_em(c.camera, c.area, c.area.w / 2.0, c.area.h / 2.0, z);
        let agora = self.fonte.modelo().agora_ms;
        c.ir_para(cam, agora);
        c.enquadrado = None;
        cx.notify();
    }

    fn ir(&mut self, d: Destino, window: &mut Window, cx: &mut Context<Self>) {
        self.estado.ir_para(d);
        window.focus(&self.foco, cx);
        cx.notify();
    }

    fn contexto_de_teclas(&self) -> KeyContext {
        let mut k = KeyContext::default();
        k.add(acoes::CONTEXTO);
        k.add(self.estado.area.contexto());
        k
    }

    /// A proposta da conversa como cartão, com Aceitar, Mudar e Cancelar.
    fn proposta_na_conversa(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let m = self.fonte.modelo();
        let p = m.proposta_na_conversa()?.clone();
        let espera = Espera::Proposta(p.clone());
        let vm = mapear::decisao(&espera, m, &[]);
        let eu = cx.entity().downgrade();
        let id = p.id.clone();
        let mut card = Decisao::new(&vm).ao_responder(move |r, _, w, cx| {
            if let Some(e) = eu.upgrade() {
                e.update(cx, |a, cx| {
                    let Some(p) = a
                        .fonte
                        .modelo()
                        .propostas
                        .iter()
                        .find(|x| x.id == id)
                        .cloned()
                    else {
                        return;
                    };
                    let e = Espera::Proposta(p);
                    match r {
                        0 => a.mandar_escolha(&e, Escolha::Aceitar),
                        1 => {
                            a.texto_da_decisao = Some((e.id(), TextoPedido::Mudar));
                            focar_campo(&a.campo_do_coordenador, w, cx);
                            a.estado.teclado = Teclado::CampoDoCoordenador;
                        }
                        _ => a.mandar_escolha(&e, Escolha::Cancelar),
                    }
                    cx.notify();
                });
            }
        });
        card = card.em_foco(false);
        Some(card.into_any_element())
    }
}

/// Dá o teclado a um campo de prompt.
fn focar_campo(c: &Entity<CampoDePrompt>, window: &mut Window, cx: &mut App) {
    let e = c.read(cx).estado().clone();
    e.update(cx, |e, cx| e.focus(window, cx));
}

impl Focusable for Argos {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.foco.clone()
    }
}

impl Render for Argos {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.conferir_teclado(window, cx);
        let t = tema(cx);
        let eu = cx.entity().downgrade();
        let eu_coluna = eu.clone();
        let trilho = Trilho::new(self.estado.area.destino(), self.estado.esperando())
            .ao_ir(move |d, _, w, cx| {
                if let Some(e) = eu.upgrade() {
                    e.update(cx, |a, cx| a.ir(d, w, cx));
                }
            })
            .coluna(self.estado.coluna_recolhida, move |_, w, cx| {
                if let Some(e) = eu_coluna.upgrade() {
                    e.update(cx, |a, cx| a.alternar_coluna(w, cx));
                }
            });

        let largura_janela = f32::from(window.viewport_size().width);
        let largura_coluna = if largura_janela < JANELA_ESTREITA {
            COLUNA_ESTREITA
        } else {
            medida::COLUNA
        };
        // Recolhidas que cabem abaixo da aberta (cada uma ~44 px); o resto vira "+N abaixo".
        let altura_janela = f32::from(window.viewport_size().height);
        let cabem = (((altura_janela - ALTURA_SEM_RECOLHIDAS) / ALTURA_DA_RECOLHIDA).floor() as i32)
            .max(1) as usize;
        let recolhida = self.estado.coluna_recolhida;
        let mut coluna = ColunaDoCoordenador::new(&self.estado.coluna)
            .cabem(cabem)
            .recrutando(self.estado.canvas.propostos.len())
            .campo(
                Campo::new(
                    Entrada::Prompt(self.campo_do_coordenador.clone()),
                    tr("Ask the team", "Peça ao time"),
                )
                .icone(hades_ui::IconName::MessagesSquare),
            )
            .largura(largura_coluna)
            .campo_focado(
                self.campo_do_coordenador
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window),
            )
            .em_foco(
                self.estado.decisao_em_foco
                    && self.estado.teclado == Teclado::Argos
                    && self.estado.area != Area::Settings,
            );
        {
            let eu = cx.entity().downgrade();
            coluna = coluna.ao_recolher(move |_, w, cx| {
                if let Some(e) = eu.upgrade() {
                    e.update(cx, |a, cx| a.alternar_coluna(w, cx));
                }
            });
            let eu = cx.entity().downgrade();
            coluna = coluna.ao_abrir(move |i, _, _, cx| {
                if let Some(e) = eu.upgrade() {
                    e.update(cx, |a, cx| {
                        a.abrir_decisao(i);
                        cx.notify();
                    });
                }
            });
            let eu = cx.entity().downgrade();
            coluna = coluna.ao_ver_historico(move |_, w, cx| {
                if let Some(e) = eu.upgrade() {
                    e.update(cx, |a, cx| a.ir(Destino::Historico, w, cx));
                }
            });
            let eu = cx.entity().downgrade();
            coluna = coluna.ao_responder(move |i, r, _, w, cx| {
                if let Some(e) = eu.upgrade() {
                    e.update(cx, |a, cx| a.responder(i, r, w, cx));
                }
            });
            let eu = cx.entity().downgrade();
            coluna = coluna.ao_escolher(move |i, k, _, w, cx| {
                if let Some(e) = eu.upgrade() {
                    e.update(cx, |a, cx| {
                        a.estado.coluna.aberta = i;
                        a.escolher_opcao(k + 1, w, cx);
                    });
                }
            });
            let eu = cx.entity().downgrade();
            coluna = coluna.ao_abrir_terminal(move |i, _, w, cx| {
                if let Some(e) = eu.upgrade() {
                    e.update(cx, |a, cx| {
                        a.estado.coluna.aberta = i;
                        a.abrir_terminal_da_decisao(w, cx);
                    });
                }
            });
        }
        if let Some(e) = &self.estado.coluna.erro_do_coordenador {
            coluna = coluna.campo(
                Campo::new(
                    Entrada::Prompt(self.campo_do_coordenador.clone()),
                    tr("Ask the team", "Peça ao time"),
                )
                .icone(hades_ui::IconName::MessagesSquare)
                .desativado(e.clone()),
            );
        }
        // Texto livre da decisão aberta: pergunta que aceita texto, ou depois de "Pedir mudança"/"Mudar".
        let aberta = self.estado.coluna.aberta;
        let mostra_livre = match (
            self.estado.coluna.decisoes.get(aberta).map(|d| &d.pedido),
            &self.texto_da_decisao,
            self.esperas.get(aberta),
        ) {
            (_, Some((id, _)), Some(e)) if *id == e.id() => true,
            (Some(Pedido::Pergunta { texto_livre, .. }), _, _) => *texto_livre,
            _ => false,
        };
        if mostra_livre {
            coluna = coluna.campo_livre(Campo::new(
                Entrada::Prompt(self.campo_livre.clone()),
                tr("Answer with text", "Responder com texto"),
            ));
        }
        if let Some(p) = self.proposta_na_conversa(cx) {
            coluna = coluna.proposta(p);
        }

        let conteudo = match self.estado.area {
            Area::Canvas => telas::canvas::render(self, window, cx),
            Area::Foco => telas::foco::render(&self.estado, window, cx),
            Area::Adaptadores => telas::adaptadores::render(&self.estado, window, cx),
            Area::Historico => telas::historico::render(&self.estado, window, cx),
            Area::Squads => telas::squads::render(&self.estado, window, cx),
            Area::Settings => telas::settings::render(&self.estado, cx),
        };
        let mut area = div()
            .id("area")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(t.canvas)
            .child(conteudo);
        if let Some(f) = self.estado.faixa_visivel() {
            let mut faixa = Faixa::new("faixa-da-area", f);
            if self.acao_da_faixa_visivel().is_some() {
                faixa = faixa.ao_agir(cx.listener(|a: &mut Argos, _: &ClickEvent, _, cx| {
                    if let Some(acao) = a.acao_da_faixa_visivel() {
                        a.agir_na_faixa(acao, cx);
                    }
                }));
            }
            let medida = self.altura_da_faixa.clone();
            area = area.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .child(
                        gpui::canvas(
                            move |b, _, _| medida.set(f32::from(b.size.height)),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(faixa),
            );
        } else {
            self.altura_da_faixa.set(0.0);
        }
        if let Some(flutuante) = telas::recrutar::render(&self.estado, window, cx) {
            area = area.child(div().absolute().inset_0().child(flutuante));
        }

        telas::ligar_acoes(div().id("argos"), cx)
            .key_context(self.contexto_de_teclas())
            .track_focus(&self.foco)
            .size_full()
            .flex()
            .bg(t.canvas)
            .text_color(t.text)
            .font_family(fonte::SANS)
            .text_size(px(tipo::BODY.tamanho))
            .line_height(px(tipo::BODY.linha))
            .on_key_down(cx.listener(|a, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "space"
                    && a.estado.teclado == Teclado::Argos
                    && a.estado.area == Area::Canvas
                    && !a.estado.canvas.espaco
                {
                    a.estado.canvas.espaco = true;
                    cx.notify();
                }
            }))
            .on_key_up(cx.listener(|a, ev: &KeyUpEvent, _, cx| {
                if ev.keystroke.key == "space" && a.estado.canvas.espaco {
                    a.estado.canvas.espaco = false;
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|a, _: &FocarCoordenador, window, cx| {
                a.focar_coordenador(window, cx);
            }))
            .on_action(cx.listener(|a, _: &ProximaDecisao, _, cx| {
                a.trazer_coluna(cx);
                let i = (a.estado.coluna.aberta + 1).min(a.esperas.len().saturating_sub(1));
                a.abrir_decisao(i);
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &DecisaoAnterior, _, cx| {
                a.trazer_coluna(cx);
                let i = a.estado.coluna.aberta.saturating_sub(1);
                a.abrir_decisao(i);
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &AceitarRecomendada, w, cx| {
                // Enter on a button that Tab reached presses that button and nothing else. In Settings the keyboard
                // is of the rows and buttons: it never answers an agent.
                if a.estado.area == Area::Settings || !a.foco.is_focused(w) {
                    cx.propagate();
                    return;
                }
                // A selected note: Enter edits it.
                if a.estado.area == Area::Canvas
                    && let Some(id) = a.estado.canvas.nota_unica()
                {
                    a.editar_nota(&id, w, cx);
                    return;
                }
                // Collapsed column: Enter shows the decision instead of answering blind.
                if a.trazer_coluna(cx) {
                    cx.notify();
                    return;
                }
                a.aceitar_recomendada(w, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &Opcao1, w, cx| {
                if !a.trazer_coluna(cx) {
                    a.escolher_opcao(1, w, cx)
                }
            }))
            .on_action(cx.listener(|a, _: &Opcao2, w, cx| {
                if !a.trazer_coluna(cx) {
                    a.escolher_opcao(2, w, cx)
                }
            }))
            .on_action(cx.listener(|a, _: &Opcao3, w, cx| {
                if !a.trazer_coluna(cx) {
                    a.escolher_opcao(3, w, cx)
                }
            }))
            .on_action(cx.listener(|a, _: &Opcao4, w, cx| {
                if !a.trazer_coluna(cx) {
                    a.escolher_opcao(4, w, cx)
                }
            }))
            .on_action(cx.listener(|a, _: &Opcao5, w, cx| {
                if !a.trazer_coluna(cx) {
                    a.escolher_opcao(5, w, cx)
                }
            }))
            .on_action(cx.listener(|a, _: &Opcao6, w, cx| {
                if !a.trazer_coluna(cx) {
                    a.escolher_opcao(6, w, cx)
                }
            }))
            .on_action(cx.listener(|a, _: &Opcao7, w, cx| {
                if !a.trazer_coluna(cx) {
                    a.escolher_opcao(7, w, cx)
                }
            }))
            .on_action(cx.listener(|a, _: &Opcao8, w, cx| {
                if !a.trazer_coluna(cx) {
                    a.escolher_opcao(8, w, cx)
                }
            }))
            .on_action(cx.listener(|a, _: &Opcao9, w, cx| {
                if !a.trazer_coluna(cx) {
                    a.escolher_opcao(9, w, cx)
                }
            }))
            .on_action(cx.listener(|a, _: &AbrirTerminalDaDecisao, w, cx| {
                a.abrir_terminal_da_decisao(w, cx);
            }))
            .on_action(cx.listener(|a, _: &PromptNoNo, w, cx| a.abrir_prompt(w, cx)))
            .on_action(cx.listener(|a, _: &AbrirFoco, _, cx| {
                if a.estado.abrir_foco() {
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|a, _: &Voltar, window, cx| {
                if a.estado.voltar() {
                    a.estado.canvas.prompt = None;
                    window.focus(&a.foco, cx);
                    cx.notify();
                } else if a.estado.area == Area::Canvas && a.estado.canvas.ligando.is_some() {
                    a.estado.canvas.ligando = None;
                    cx.notify();
                } else if a.estado.area == Area::Canvas
                    && !a.estado.canvas.ids_selecionados().is_empty()
                {
                    a.estado.canvas.limpar_selecao();
                    cx.notify();
                } else if let Some(p) = a.fonte.modelo().proposta_na_conversa().cloned() {
                    // Proposta na conversa: Esc cancela e volta às decisões.
                    a.mandar_escolha(&Espera::Proposta(p), Escolha::Cancelar);
                    cx.notify();
                } else if a.embedded {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|a, _: &Recrutar, _, cx| {
                a.estado.recrutar.aberto = true;
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &DevolverTeclado, window, cx| {
                if a.estado.devolver_teclado() {
                    a.estado.decisao_em_foco = true;
                    window.focus(&a.foco, cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|a, _: &RecolherSessao, _, cx| {
                a.estado.foco.sessao_recolhida = !a.estado.foco.sessao_recolhida;
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &RecolherPendencia, _, cx| {
                a.estado.foco.pendencia_recolhida = !a.estado.foco.pendencia_recolhida;
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &Detalhes, _, cx| {
                a.estado.foco.detalhes_abertos = !a.estado.foco.detalhes_abertos;
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &AlternarColuna, w, cx| a.alternar_coluna(w, cx)))
            .on_action(cx.listener(|a, _: &ApagarSelecao, w, cx| {
                // With a button reached by Tab (or anything else) focused, Delete and Backspace are not the canvas's.
                if !a.foco.is_focused(w) {
                    cx.propagate();
                    return;
                }
                a.apagar_selecao(cx);
            }))
            .on_action(cx.listener(|a, _: &SelecionarTudo, _, cx| {
                a.estado.canvas.selecionar_todos();
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &NovaNota, w, cx| a.nova_nota(true, w, cx)))
            .on_action(cx.listener(|a, _: &LigarA, _, cx| a.comecar_ligar(cx)))
            .on_action(cx.listener(|a, _: &FerramentaSelecionar, _, cx| {
                a.estado.canvas.ferramenta = telas::canvas::Ferramenta::Selecionar;
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &FerramentaMao, _, cx| {
                a.estado.canvas.ferramenta = telas::canvas::Ferramenta::Mao;
                cx.notify();
            }))
            .on_action(cx.listener(|a, _: &DesfazerAviso, _, cx| a.desfazer(cx)))
            .on_action(cx.listener(|a, _: &Sair, _, cx| {
                if a.janela_propria {
                    a.fonte.encerrar();
                    sair_com_prazo();
                    cx.quit();
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|a, _: &AlternarTema, window, cx| {
                if a.embedded {
                    cx.propagate();
                    return;
                }
                let next = tema::toggled(cx);
                telas::settings::apply(a, telas::settings::Set::Theme(next), window, cx);
            }))
            .children((!self.embedded).then_some(trilho))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .child(if recolhida {
                                let eu = cx.entity().downgrade();
                                ColunaRecolhida::new(&self.estado.coluna)
                                    .ao_expandir(move |_, w, cx| {
                                        if let Some(e) = eu.upgrade() {
                                            e.update(cx, |a, cx| a.alternar_coluna(w, cx));
                                        }
                                    })
                                    .into_any_element()
                            } else {
                                coluna.into_any_element()
                            })
                            .child(area),
                    )
                    .children((!self.embedded).then(|| BarraDeEstado::new(&self.estado.barra))),
            )
    }
}

/// How long the process waits after the window closes before exiting anyway, in case something (a thread, a
/// `Drop`, a clipboard handover) holds up the normal shutdown.
const PRAZO_PARA_SAIR: Duration = Duration::from_millis(1500);

/// Makes sure the process exits: a separate thread ends it after [`PRAZO_PARA_SAIR`]. Calling it twice is harmless.
pub fn sair_com_prazo() {
    static ARMADO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if ARMADO.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("argos-saida".into())
        .spawn(|| {
            std::thread::sleep(PRAZO_PARA_SAIR);
            std::process::exit(0);
        });
}

/// Opens the main window. Closing it (by the compositor, by X, by `Ctrl+Q`) saves what is pending, drops the
/// connection to the supervisor and ends the process; the supervisor and the agents stay alive.
pub fn abrir_janela(
    cx: &mut App,
    estado: EstadoDoApp,
    fonte: Box<dyn Fonte>,
    tamanho: Option<(f32, f32)>,
) {
    let mut opcoes = janela(cx);
    if let Some((l, a)) = tamanho {
        opcoes.window_bounds = Some(gpui::WindowBounds::Windowed(gpui::Bounds::centered(
            None,
            gpui::size(px(l), px(a)),
            cx,
        )));
    }
    let aberta = cx.open_window(opcoes, |window, cx| {
        window.set_window_title(crate::NOME);
        tema::seguir_sistema(window, cx);
        let argos = cx.new(|cx| {
            let mut a = Argos::new(estado, fonte, window, cx);
            a.janela_propria = true;
            a
        });
        let fraco = argos.downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            if let Some(a) = fraco.upgrade() {
                a.update(cx, |a, _| a.fonte.encerrar());
            }
            sair_com_prazo();
            true
        });
        cx.new(|cx| gpui_component::Root::new(argos, window, cx))
    });
    if aberta.is_err() {
        cx.quit();
        return;
    }
    // The last window closed: quit (gpui already does on Linux; this holds on every platform and has a deadline).
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            sair_com_prazo();
            cx.quit();
        }
    })
    .detach();
}

/// Opções da janela: 1440 × 900, centralizada.
pub fn janela(cx: &mut App) -> gpui::WindowOptions {
    gpui::WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::centered(
            None,
            gpui::size(px(1440.0), px(900.0)),
            cx,
        ))),
        app_id: Some("argos".into()),
        ..Default::default()
    }
}
