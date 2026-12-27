//! A tela de um terminal (grade vt100) vinda da fonte. Quem alimenta (a thread do supervisor ou a demo) e quem
//! desenha (o terminal do nó e do foco) dividem o mesmo `Arc`; a `geracao` sobe a cada mudança, para a interface
//! redesenhar só quem mudou.

use std::num::NonZeroU16;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Scrollback lines kept per session in the app, and asked from the supervisor when it opens.
pub const HISTORICO: usize = 5000;

/// Tela de um terminal, compartilhada.
#[derive(Clone)]
pub struct TelaDoTerminal {
    grade: Arc<Mutex<vt100::Parser>>,
    geracao: Arc<AtomicU64>,
    /// Linhas que rolaram para cima desde a última vez que o dono viu o fim (aviso "↓ N linhas novas").
    novas: Arc<AtomicU64>,
}

impl std::fmt::Debug for TelaDoTerminal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TelaDoTerminal")
            .field("geracao", &self.geracao())
            .finish()
    }
}

fn nz(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v.max(1)).unwrap_or(NonZeroU16::MIN)
}

impl TelaDoTerminal {
    pub fn nova(linhas: u16, colunas: u16) -> TelaDoTerminal {
        TelaDoTerminal {
            grade: Arc::new(Mutex::new(vt100::Parser::new(
                nz(linhas),
                nz(colunas),
                HISTORICO,
            ))),
            geracao: Arc::new(AtomicU64::new(1)),
            novas: Arc::new(AtomicU64::new(0)),
        }
    }

    fn travar(&self) -> MutexGuard<'_, vt100::Parser> {
        // Um pânico com a trava na mão não deixa a grade inválida: segue com ela.
        self.grade.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Bytes do PTY. Se o dono estava lendo o histórico, conta as linhas novas e mantém a posição.
    pub fn alimentar(&self, bytes: &[u8]) {
        let mut g = self.travar();
        let rolagem = g.screen().scrollback();
        let antes = g.screen().scrollback_len();
        g.process(bytes);
        if rolagem > 0 {
            let depois = g.screen().scrollback_len();
            let ganho = depois.saturating_sub(antes) as u64;
            self.novas.fetch_add(ganho, Ordering::AcqRel);
            g.screen_mut().set_scrollback(rolagem + ganho as usize);
        }
        drop(g);
        self.geracao.fetch_add(1, Ordering::AcqRel);
    }

    /// Starts over from a snapshot of the supervisor (scrollback included), in its size. The input modes stay, and so
    /// does the position of whoever is reading the scrollback.
    pub fn repaint(&self, rows: u16, columns: u16, bytes: &[u8]) {
        let mut g = self.travar();
        let offset = g.screen().scrollback();
        let mut fresh = vt100::Parser::new(nz(rows), nz(columns), HISTORICO);
        fresh.process(g.screen().input_mode_formatted().as_bytes());
        if g.screen().hide_cursor() {
            fresh.process(b"\x1b[?25l");
        }
        fresh.process(bytes);
        fresh.screen_mut().set_scrollback(offset);
        *g = fresh;
        drop(g);
        if offset == 0 {
            self.novas.store(0, Ordering::Release);
        }
        self.geracao.fetch_add(1, Ordering::AcqRel);
    }

    /// Sobe a cada mudança.
    pub fn geracao(&self) -> u64 {
        self.geracao.load(Ordering::Acquire)
    }

    /// Lê a tela.
    pub fn com<R>(&self, f: impl FnOnce(&vt100::Screen) -> R) -> R {
        f(self.travar().screen())
    }

    /// Mexe na tela (rolagem).
    pub fn com_mut<R>(&self, f: impl FnOnce(&mut vt100::Screen) -> R) -> R {
        let r = f(self.travar().screen_mut());
        self.geracao.fetch_add(1, Ordering::AcqRel);
        r
    }

    /// Linhas e colunas.
    pub fn tamanho(&self) -> (u16, u16) {
        self.com(|s| {
            let (l, c) = s.size();
            (l.get(), c.get())
        })
    }

    /// Muda o tamanho da grade (o cliente avisa o supervisor à parte).
    pub fn redimensionar(&self, linhas: u16, colunas: u16) {
        let mut g = self.travar();
        if (g.screen().size().0.get(), g.screen().size().1.get()) != (linhas, colunas) {
            g.set_size(nz(linhas), nz(colunas));
            drop(g);
            self.geracao.fetch_add(1, Ordering::AcqRel);
        }
    }

    /// Linhas acima do fim que o dono está vendo (0 = no fim).
    pub fn rolagem(&self) -> usize {
        self.com(|s| s.scrollback())
    }

    /// Rola `passos` linhas (positivo sobe); no fim, zera as linhas novas.
    pub fn rolar(&self, passos: isize) {
        self.com_mut(|s| {
            let atual = s.scrollback() as isize;
            s.set_scrollback((atual + passos).max(0) as usize);
        });
        if self.rolagem() == 0 {
            self.novas.store(0, Ordering::Release);
        }
    }

    /// Volta ao fim.
    pub fn ir_ao_fim(&self) {
        self.com_mut(|s| s.set_scrollback(0));
        self.novas.store(0, Ordering::Release);
    }

    /// Linhas novas desde que o dono saiu do fim.
    pub fn linhas_novas(&self) -> u32 {
        self.novas.load(Ordering::Acquire).min(u64::from(u32::MAX)) as u32
    }

    /// As últimas `n` linhas com texto (para "Ver as últimas linhas" e a decisão sem opções).
    pub fn ultimas_linhas(&self, n: usize) -> Vec<String> {
        self.com(|s| {
            let (_, cols) = s.size();
            let v: Vec<String> = s
                .rows(0, cols.get())
                .map(|l| l.trim_end().to_owned())
                .collect();
            let fim = v.iter().rposition(|l| !l.is_empty()).map_or(0, |i| i + 1);
            v[..fim]
                .iter()
                .skip(fim.saturating_sub(n))
                .cloned()
                .collect()
        })
    }

    /// Modos que o teclado precisa (cursor de aplicação, colagem entre colchetes).
    pub fn modos(&self) -> (bool, bool) {
        self.com(|s| (s.application_cursor(), s.bracketed_paste()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alimentar_sobe_a_geracao_e_guarda_o_texto() {
        let t = TelaDoTerminal::nova(4, 20);
        let g0 = t.geracao();
        t.alimentar(b"ola\r\nmundo");
        assert!(t.geracao() > g0);
        assert_eq!(t.ultimas_linhas(5), vec!["ola", "mundo"]);
        assert_eq!(t.ultimas_linhas(1), vec!["mundo"]);
    }

    #[test]
    fn lendo_o_historico_conta_linhas_novas_e_nao_pula() {
        let t = TelaDoTerminal::nova(3, 10);
        for i in 0..10 {
            t.alimentar(format!("l{i}\r\n").as_bytes());
        }
        t.rolar(2);
        assert_eq!(t.rolagem(), 2);
        t.alimentar(b"a\r\nb\r\n");
        assert_eq!(t.linhas_novas(), 2);
        assert_eq!(t.rolagem(), 4);
        t.ir_ao_fim();
        assert_eq!(t.linhas_novas(), 0);
        assert_eq!(t.rolagem(), 0);
    }

    #[test]
    fn a_repaint_keeps_the_cursor_hidden() {
        let t = TelaDoTerminal::nova(3, 10);
        t.alimentar(b"\x1b[?25l");
        t.repaint(3, 10, b"text");
        assert!(t.com(|s| s.hide_cursor()));
        t.alimentar(b"\x1b[?25h");
        t.repaint(3, 10, b"text");
        assert!(!t.com(|s| s.hide_cursor()));
    }

    #[test]
    fn redimensionar_so_mexe_quando_muda() {
        let t = TelaDoTerminal::nova(3, 10);
        let g = t.geracao();
        t.redimensionar(3, 10);
        assert_eq!(t.geracao(), g);
        t.redimensionar(5, 12);
        assert_eq!(t.tamanho(), (5, 12));
    }
}
