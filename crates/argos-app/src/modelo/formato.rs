//! How Argos writes numbers: cost `US$ 0.42`, hour `14:05`, time `12s` / `4 min`, percentage `38%`. In Portuguese,
//! `US$ 0,42` and `14h05`.

use argos_core::lang::is_portuguese;
use argos_core::tr;

/// `US$ 1,234.50`, or `US$ 1.234,50` in Portuguese.
pub fn custo(usd: f64) -> String {
    let centavos = (usd.abs() * 100.0).round() as u64;
    let (inteiro, frac) = (centavos / 100, centavos % 100);
    let mut s = inteiro.to_string();
    let mut com_ponto = String::new();
    let (milhar, casas) = if is_portuguese() {
        ('.', ',')
    } else {
        (',', '.')
    };
    while s.len() > 3 {
        let resto = s.split_off(s.len() - 3);
        com_ponto = format!("{milhar}{resto}{com_ponto}");
    }
    let sinal = if usd < 0.0 && centavos > 0 { "-" } else { "" };
    format!("{sinal}US$ {s}{com_ponto}{casas}{frac:02}")
}

/// `~US$ 0,60`, para custo estimado.
pub fn custo_estimado(usd: f64) -> String {
    format!("~{}", custo(usd))
}

/// `14:05`, or `14h05` in Portuguese.
pub fn hora(h: u8, m: u8) -> String {
    if is_portuguese() {
        format!("{h}h{m:02}")
    } else {
        format!("{h}:{m:02}")
    }
}

/// `Nov 28`, or `28/11` in Portuguese. `month` counts from 1.
pub fn day(month: u32, day: u32) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    match MONTHS.get((month as usize).wrapping_sub(1)) {
        Some(m) if !is_portuguese() => format!("{m} {day}"),
        _ => format!("{day:02}/{month:02}"),
    }
}

/// Tempo desde o último sinal: `12s`, `4 min`, `2 h`, `3 d`.
pub fn tempo(segundos: u64) -> String {
    match segundos {
        0..=59 => format!("{segundos}s"),
        60..=3599 => format!("{} min", segundos / 60),
        3600..=86_399 => format!("{} h", segundos / 3600),
        _ => format!("{} d", segundos / 86_400),
    }
}

/// Idade de uma pendência: `agora` abaixo de 10 s, depois como [`tempo`].
pub fn idade(segundos: u64) -> String {
    if segundos < 10 {
        tr("now", "agora").to_owned()
    } else {
        tempo(segundos)
    }
}

/// `38%`.
pub fn porcentagem(p: u8) -> String {
    format!("{}%", p.min(100))
}

/// One decimal (`1.5`, or `1,5` in Portuguese).
pub fn decimal(v: f64) -> String {
    argos_core::decimal(v, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custo_em_dolar_com_virgula() {
        assert_eq!(custo(0.42), "US$ 0,42");
        assert_eq!(custo(4.18), "US$ 4,18");
        assert_eq!(custo(12.4), "US$ 12,40");
        assert_eq!(custo(1234.5), "US$ 1.234,50");
        assert_eq!(custo(0.0), "US$ 0,00");
        assert_eq!(custo_estimado(0.6), "~US$ 0,60");
    }

    #[test]
    fn numbers_and_dates_in_english() {
        argos_core::lang::set_for_this_thread(Some(argos_core::lang::Lang::English));
        assert_eq!(custo(1234.5), "US$ 1,234.50");
        assert_eq!(custo(0.42), "US$ 0.42");
        assert_eq!(hora(14, 5), "14:05");
        assert_eq!(day(11, 28), "Nov 28");
        assert_eq!(idade(3), "now");
        assert_eq!(decimal(1.5), "1.5");
        argos_core::lang::set_for_this_thread(None);
        assert_eq!(day(11, 28), "28/11");
    }

    #[test]
    fn hora_em_24h() {
        assert_eq!(hora(14, 5), "14h05");
        assert_eq!(hora(9, 30), "9h30");
    }

    #[test]
    fn tempo_curto() {
        assert_eq!(tempo(12), "12s");
        assert_eq!(tempo(240), "4 min");
        assert_eq!(tempo(7200), "2 h");
        assert_eq!(idade(3), "agora");
        assert_eq!(idade(40), "40s");
    }

    #[test]
    fn porcentagem_e_decimal() {
        assert_eq!(porcentagem(38), "38%");
        assert_eq!(porcentagem(140), "100%");
        assert_eq!(decimal(1.5), "1,5");
    }
}
