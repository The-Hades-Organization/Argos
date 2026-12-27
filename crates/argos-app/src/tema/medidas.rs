//! Tipografia, espaço, medidas e movimento do Argos (`tokens.json`). As famílias vêm do Hades-UI.

/// Famílias de fonte, as mesmas do Hades-UI (embutidas por ele).
pub mod fonte {
    pub use hades_ui::tokens::{FONT_HEADING as DISPLAY, FONT_MONO as MONO, FONT_SANS as SANS};
}

/// Um estilo de texto: família, tamanho, altura de linha e peso.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estilo {
    pub familia: &'static str,
    pub tamanho: f32,
    pub linha: f32,
    pub peso: f32,
}

/// Estilos do `tokens.json`. O gpui não tem letter-spacing; nenhum estilo do Argos depende dele.
pub mod tipo {
    use super::{Estilo, fonte};

    const fn e(familia: &'static str, tamanho: f32, linha: f32, peso: f32) -> Estilo {
        Estilo {
            familia,
            tamanho,
            linha,
            peso,
        }
    }

    pub const CAPTION: Estilo = e(fonte::SANS, 11.0, 14.0, 500.0);
    pub const SMALL: Estilo = e(fonte::SANS, 12.0, 16.0, 400.0);
    pub const LABEL: Estilo = e(fonte::SANS, 12.0, 16.0, 600.0);
    pub const BODY: Estilo = e(fonte::SANS, 13.0, 18.0, 400.0);
    pub const BODY_STRONG: Estilo = e(fonte::SANS, 13.0, 18.0, 600.0);
    pub const NODE_TITLE: Estilo = e(fonte::SANS, 14.0, 20.0, 600.0);
    pub const PANEL_TITLE: Estilo = e(fonte::SANS, 15.0, 20.0, 600.0);
    pub const SECTION: Estilo = e(fonte::DISPLAY, 18.0, 24.0, 400.0);
    pub const PAGE_TITLE: Estilo = e(fonte::DISPLAY, 24.0, 30.0, 400.0);
    pub const DISPLAY: Estilo = e(fonte::DISPLAY, 40.0, 44.0, 400.0);
    pub const MONO_SMALL: Estilo = e(fonte::MONO, 11.0, 14.0, 400.0);
    pub const MONO: Estilo = e(fonte::MONO, 12.0, 16.0, 400.0);
    pub const TERM: Estilo = e(fonte::MONO, 13.0, 17.0, 400.0);
}

/// Espaço, base 4 px.
pub mod espaco {
    pub const S1: f32 = 4.0;
    pub const S2: f32 = 8.0;
    pub const S3: f32 = 12.0;
    pub const S4: f32 = 16.0;
    pub const S6: f32 = 24.0;
}

/// Medidas de layout.
pub mod medida {
    /// Controle compacto (barra do nó, chip clicável, botões da coluna).
    pub const CONTROLE_SM: f32 = 28.0;
    /// Controle padrão (diálogo).
    pub const CONTROLE_MD: f32 = 32.0;
    /// Botão extra pequeno (`btn xs`) da linha da sessão e da faixa.
    pub const CONTROLE_XS: f32 = 22.0;
    /// Trilho do Argos: 56 px, só ícones (o design system fixou 56 em vez dos 64 do Hades-UI).
    pub const TRILHO: f32 = 56.0;
    /// Botão do trilho.
    pub const BOTAO_TRILHO: f32 = 36.0;
    /// Coluna do coordenador.
    pub const COLUNA: f32 = 392.0;
    pub const BARRA_DE_ESTADO: f32 = 26.0;
    pub const PASSO_DA_GRADE: f32 = 20.0;
    pub const NO_L: f32 = 480.0;
    pub const NO_A: f32 = 320.0;
    /// Célula do zoom distante e da faixa do squad.
    pub const CELULA_L: f32 = 168.0;
    pub const CELULA_A: f32 = 44.0;
    /// Nó tracejado da planta do squad.
    pub const PLANTA_L: f32 = 230.0;
    pub const PLANTA_A: f32 = 116.0;
    /// Linha da sessão no foco.
    pub const LINHA_DA_SESSAO: f32 = 30.0;
    /// Abaixo disto a área do foco usa a forma curta da linha da sessão.
    pub const FOCO_ESTREITO: f32 = 900.0;
    /// Colchete de canto da seleção: braço, traço e distância para fora.
    pub const COLCHETE_BRACO: f32 = 12.0;
    pub const COLCHETE_TRACO: f32 = 2.0;
    pub const COLCHETE_FORA: f32 = 7.0;
    /// Forma do estado do agente.
    pub const FORMA_ESTADO: f32 = 8.0;
    pub const ICONE: f32 = 16.0;
    pub const ICONE_CHIP: f32 = 14.0;
    /// Contexto quase cheio a partir de (porcentagem).
    pub const CONTEXTO_QUASE_CHEIO: u8 = 90;
}

/// Motion: only where it says something, and all of it can be turned off (Settings or `ARGOS_MOVIMENTO=0`).
pub mod movimento {
    use std::sync::LazyLock;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    static CHOSEN: AtomicBool = AtomicBool::new(true);
    static OFF_BY_ENV: LazyLock<bool> =
        LazyLock::new(|| std::env::var("ARGOS_MOVIMENTO").as_deref() == Ok("0"));

    /// `ARGOS_MOVIMENTO=0` turns the motion off whatever the owner chose.
    pub fn off_by_env() -> bool {
        *OFF_BY_ENV
    }

    /// Whether anything may move.
    pub fn on() -> bool {
        CHOSEN.load(Ordering::Relaxed) && !off_by_env()
    }

    /// The choice of the owner.
    pub fn set(on: bool) {
        CHOSEN.store(on, Ordering::Relaxed);
    }

    /// Pulso de quem espera você.
    pub const PULSO: Duration = Duration::from_millis(1600);
    pub const CAMERA_ABRIR: Duration = Duration::from_millis(250);
    pub const CAMERA_VOLTAR: Duration = Duration::from_millis(200);
    pub const CAMADA: Duration = Duration::from_millis(150);
    /// Tempo para desfazer o dispensar.
    pub const DESFAZER: Duration = Duration::from_secs(5);
    /// "Copiado" fica à vista.
    pub const COPIADO: Duration = Duration::from_secs(2);
    /// Faixa verde "voltou" fica à vista.
    pub const FAIXA_VERDE: Duration = Duration::from_secs(5);

    /// Halo do pulso em px, de 3 a 6 e de volta, com `ease-in-out` (`@keyframes pulse` do bundle).
    pub fn halo_do_pulso(t: f32) -> (f32, f32) {
        let ida = if t < 0.5 { t * 2.0 } else { (1.0 - t) * 2.0 };
        let k = hades_ui::tokens::motion::ease_in_out()(ida);
        // (raio do halo, opacidade do halo)
        (3.0 + 3.0 * k, 1.0 - k)
    }
}
