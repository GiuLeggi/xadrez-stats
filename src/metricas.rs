//! Precisão no modelo do Lichess (lila: AccuracyPercent.scala; scalachess: WinPercent),
//! classificação de erros, ACPL e a estimativa heurística de rating.
//! Todas as avaliações aqui são em centipeões do ponto de vista das BRANCAS.
use crate::motor::Nota;
use shakmaty::Color;

pub const TETO: i32 = 1000;

pub fn para_cp_brancas(nota: Nota, vez: Color) -> i32 {
    let cp = match nota {
        Nota::Cp(c) => c.clamp(-TETO, TETO),
        Nota::Mate(n) if n > 0 => TETO,
        Nota::Mate(_) => -TETO, // inclui "mate 0": quem joga está em mate
    };
    if vez.is_white() { cp } else { -cp }
}

/// Chance de vitória das brancas, 0..100.
pub fn chance_vitoria(cp: i32) -> f64 {
    let cp = cp.clamp(-TETO, TETO) as f64;
    100.0 / (1.0 + (-0.00368208 * cp).exp())
}

pub fn precisao_lance(antes: f64, depois: f64) -> f64 {
    if depois >= antes {
        return 100.0;
    }
    let bruto =
        103.1668100711649 * (-0.04354415386753951 * (antes - depois)).exp() - 3.166924740191411;
    (bruto + 1.0).clamp(0.0, 100.0)
}

fn desvio_padrao(v: &[f64]) -> f64 {
    let media = v.iter().sum::<f64>() / v.len() as f64;
    (v.iter().map(|x| (x - media).powi(2)).sum::<f64>() / v.len() as f64).sqrt()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Classe {
    Imprecisao,
    Erro,
    Capivarada,
}

impl Classe {
    pub fn nome(self) -> &'static str {
        match self {
            Classe::Imprecisao => "imprecisão",
            Classe::Erro => "erro",
            Classe::Capivarada => "capivarada",
        }
    }
}

/// Limiares do Lichess: queda de 5 / 10 / 15 pontos de chance de vitória.
/// (O Lichess trata sequências de mate à parte; aqui o mate vira ±1000 cp.)
pub fn classificar(queda: f64) -> Option<Classe> {
    match queda {
        q if q >= 15.0 => Some(Classe::Capivarada),
        q if q >= 10.0 => Some(Classe::Erro),
        q if q >= 5.0 => Some(Classe::Imprecisao),
        _ => None,
    }
}

#[derive(Default, Debug)]
pub struct Resumo {
    pub lances: usize,
    pub precisao: Option<f64>,
    pub acpl: f64,
    pub imprecisoes: usize,
    pub erros: usize,
    pub capivaradas: usize,
}

/// `cps` tem uma avaliação por posição (n lances + 1). `inicio` = quem faz o 1º lance.
pub fn resumir(cps: &[i32], inicio: Color, cor: Color) -> Resumo {
    let n = cps.len().saturating_sub(1);
    let wp: Vec<f64> = cps.iter().map(|&c| chance_vitoria(c)).collect();

    // Janelas de volatilidade, usadas como peso de cada lance.
    let janela = (n / 10).clamp(2, 8).min(wp.len());
    let mut pesos: Vec<f64> = std::iter::repeat_n(&wp[..janela], janela.saturating_sub(2))
        .chain(wp.windows(janela))
        .map(|w| desvio_padrao(w).clamp(0.5, 12.0))
        .collect();
    pesos.truncate(n);

    let mut r = Resumo::default();
    let (mut soma_pond, mut soma_peso, mut soma_inv, mut perda_cp) = (0.0, 0.0, 0.0, 0.0);
    for i in 0..n {
        let vez = if i % 2 == 0 { inicio } else { !inicio };
        if vez != cor {
            continue;
        }
        let sinal = if cor.is_white() { 1 } else { -1 };
        let pov = |w: f64| if cor.is_white() { w } else { 100.0 - w };
        let (antes, depois) = (pov(wp[i]), pov(wp[i + 1]));
        let acc = precisao_lance(antes, depois);
        let peso = pesos.get(i).copied().unwrap_or(0.5);
        r.lances += 1;
        soma_pond += acc * peso;
        soma_peso += peso;
        soma_inv += 1.0 / acc.max(1.0);
        perda_cp += (sinal * (cps[i] - cps[i + 1])).max(0) as f64;
        match classificar(antes - depois) {
            Some(Classe::Imprecisao) => r.imprecisoes += 1,
            Some(Classe::Erro) => r.erros += 1,
            Some(Classe::Capivarada) => r.capivaradas += 1,
            None => {}
        }
    }
    if r.lances > 0 {
        let ponderada = soma_pond / soma_peso;
        let harmonica = r.lances as f64 / soma_inv;
        r.precisao = Some((ponderada + harmonica) / 2.0);
        r.acpl = perda_cp / r.lances as f64;
    }
    r
}

/// Heurística popular (3100·e^(-0,01·ACPL)). NÃO é um modelo validado.
pub fn rating_estimado(r: &Resumo) -> Option<u32> {
    (r.lances >= 15).then(|| ((3100.0 * (-0.01 * r.acpl).exp()) / 50.0).round() as u32 * 50)
}

#[cfg(test)]
mod testes {
    use super::*;
    use Color::{Black, White};

    #[test]
    fn formulas_basicas() {
        assert!((chance_vitoria(0) - 50.0).abs() < 1e-9);
        assert_eq!(precisao_lance(50.0, 60.0), 100.0);
        assert!((precisao_lance(50.0, 40.0) - 64.58).abs() < 0.05);
        assert_eq!(classificar(4.9), None);
        assert_eq!(classificar(15.0), Some(Classe::Capivarada));
    }

    #[test]
    fn ponto_de_vista() {
        assert_eq!(para_cp_brancas(Nota::Cp(50), Black), -50);
        assert_eq!(para_cp_brancas(Nota::Mate(0), Black), 1000);
        assert_eq!(para_cp_brancas(Nota::Mate(-2), White), -1000);
    }

    #[test]
    fn partida_perfeita_e_capivarada() {
        let r = resumir(&[15; 41], White, White);
        assert_eq!(r.lances, 20);
        assert!((r.precisao.unwrap() - 100.0).abs() < 1e-9);
        assert_eq!(rating_estimado(&r), Some(3100));
        let r = resumir(&[0, 0, -600], White, Black);
        assert_eq!(r.capivaradas, 0); // ruim para as brancas é bom para as pretas
        let r = resumir(&[0, -600, -600], White, White);
        assert_eq!(r.capivaradas, 1);
        assert_eq!(r.acpl, 600.0);
        assert_eq!(rating_estimado(&r), None); // amostra curta
    }
}
