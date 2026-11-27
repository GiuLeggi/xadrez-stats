//! Saída em texto.
use crate::explorador::Estatistica;
use crate::metricas::{chance_vitoria, classificar, rating_estimado, resumir};
use crate::partida::{Lance, Partida};
use shakmaty::{Chess, Color, Position, san::SanPlus, uci::UciMove};

pub fn rotulo(l: &Lance) -> String {
    let pontos = if l.cor.is_white() { "." } else { "..." };
    format!("{}{pontos} {}", l.numero, l.san)
}

pub fn cabecalho(p: &Partida) {
    println!(
        "{} ({}) x {} ({})  {}",
        p.tag("White"),
        p.tag("WhiteElo"),
        p.tag("Black"),
        p.tag("BlackElo"),
        p.tag("Result")
    );
    println!(
        "{} | ritmo {} | {} lances",
        p.tag("Date"),
        p.tag("TimeControl"),
        p.lances.len().div_ceil(2)
    );
}

pub fn desempenho(p: &Partida, cps: &[i32], profundidade: u32) {
    let inicio = p.posicoes[0].turn();
    let b = resumir(cps, inicio, Color::White);
    let n = resumir(cps, inicio, Color::Black);
    let pct = |v: Option<f64>| v.map_or("-".into(), |v| format!("{v:.1}%"));
    let rating = |v: Option<u32>| v.map_or("poucos lances".into(), |v| format!("~{v}"));
    let linha = |titulo: &str, x: String, y: String| println!("  {titulo:<18}{x:>15}{y:>15}");

    println!("\nDESEMPENHO (Stockfish, profundidade {profundidade})");
    linha("", "Brancas".into(), "Pretas".into());
    linha("Precisão", pct(b.precisao), pct(n.precisao));
    linha(
        "Perda média (cp)",
        format!("{:.0}", b.acpl),
        format!("{:.0}", n.acpl),
    );
    linha(
        "Imprecisões",
        b.imprecisoes.to_string(),
        n.imprecisoes.to_string(),
    );
    linha("Erros", b.erros.to_string(), n.erros.to_string());
    linha(
        "Capivaradas",
        b.capivaradas.to_string(),
        n.capivaradas.to_string(),
    );
    linha(
        "Rating sugerido*",
        rating(rating_estimado(&b)),
        rating(rating_estimado(&n)),
    );
    println!(
        "  * Chute baseado na perda média de uma única partida: margem de centenas de pontos."
    );
}

pub fn san_de_uci(pos: &Chess, uci: &str) -> Option<String> {
    let lance = uci.parse::<UciMove>().ok()?.to_move(pos).ok()?;
    Some(SanPlus::from_move(pos.clone(), lance).to_string())
}

pub fn momentos(p: &Partida, cps: &[i32], melhores: &[String]) {
    println!("\nLANCES CRÍTICOS (avaliação do ponto de vista das brancas)");
    let mut algum = false;
    for (i, l) in p.lances.iter().enumerate() {
        let sinal = if l.cor.is_white() { 1.0 } else { -1.0 };
        let queda = sinal * (chance_vitoria(cps[i]) - chance_vitoria(cps[i + 1]));
        let Some(classe) = classificar(queda) else {
            continue;
        };
        algum = true;
        let melhor = san_de_uci(&p.posicoes[i], &melhores[i])
            .filter(|m| *m != l.san)
            .map_or(String::new(), |m| format!("  melhor: {m}"));
        println!(
            "  {:<14}{:<12}{:+6.2} → {:+6.2}{melhor}",
            rotulo(l),
            classe.nome(),
            cps[i] as f64 / 100.0,
            cps[i + 1] as f64 / 100.0
        );
    }
    if !algum {
        println!("  Nenhum.");
    }
}

/// Tempo gasto por lance: (índice, segundos), a partir dos relógios e do incremento.
pub fn tempos(p: &Partida, cor: Color) -> Vec<(usize, f64)> {
    if p.tag("TimeControl").contains('/') {
        return Vec::new(); // correspondência: tempo por lance não faz sentido
    }
    let mut ritmo = p.tag("TimeControl").split('+');
    let base: Option<f64> = ritmo.next().and_then(|s| s.parse().ok());
    let incremento: f64 = ritmo.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let mut anterior = base;
    let mut saida = Vec::new();
    for (i, l) in p.lances.iter().enumerate().filter(|(_, l)| l.cor == cor) {
        if let (Some(a), Some(r)) = (anterior, l.relogio) {
            saida.push((i, (a + incremento - r).max(0.0)));
        }
        anterior = l.relogio;
    }
    saida
}

pub fn tempo(p: &Partida) {
    let lados = [
        ("Brancas", tempos(p, Color::White)),
        ("Pretas", tempos(p, Color::Black)),
    ];
    if lados.iter().all(|(_, t)| t.is_empty()) {
        return;
    }
    println!("\nRELÓGIO");
    for (nome, t) in lados {
        let Some(&(i, max)) = t.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else {
            continue;
        };
        let media = t.iter().map(|x| x.1).sum::<f64>() / t.len() as f64;
        println!(
            "  {nome:<8} média {media:.1}s por lance | maior pensada {max:.0}s em {}",
            rotulo(&p.lances[i])
        );
    }
}

pub fn linhas_abertura(p: &Partida, e: &Estatistica) -> Vec<String> {
    let mut linhas = Vec::new();
    let total = |c: (u64, u64, u64)| c.0 + c.1 + c.2;
    let placar = |c: (u64, u64, u64)| {
        let t = total(c).max(1) as f64;
        format!(
            "brancas {:.0}% / empate {:.0}% / pretas {:.0}%",
            c.0 as f64 * 100.0 / t,
            c.1 as f64 * 100.0 / t,
            c.2 as f64 * 100.0 / t
        )
    };
    match (&e.abertura, e.vezes_abertura) {
        (Some((eco, nome)), Some(c)) => {
            linhas.push(format!(
                "{eco} {nome} (definida em {})",
                rotulo(&p.lances[e.ply_abertura - 1])
            ));
            linhas.push(format!(
                "Partidas com essa posição: {} | {}",
                total(c),
                placar(c)
            ));
        }
        _ => linhas.push("Abertura não identificada.".to_string()),
    }
    match e.novidade {
        Some(i) => {
            linhas.push(format!("Inédita a partir de {}", rotulo(&p.lances[i])));
            if let Some(c) = e.ultima_conhecida {
                linhas.push(format!(
                    "Última posição conhecida: {} partida(s) | {}",
                    total(c),
                    placar(c)
                ));
            }
        }
        None if e.limite_atingido => {
            linhas.push("Ainda conhecida no limite consultado (--max-plies).".to_string())
        }
        None => linhas.push("A partida inteira já aparece na base.".to_string()),
    }
    linhas
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tempo_gasto_considera_incremento() {
        let p = crate::partida::ler(
            "[TimeControl \"180+2\"]\n\n1. e4 {[%clk 0:03:00]} e5 {[%clk 0:02:50]} 2. Nf3 {[%clk 0:02:30]} *",
        )
        .unwrap();
        assert_eq!(tempos(&p, Color::White), [(0, 2.0), (2, 32.0)]);
        assert_eq!(tempos(&p, Color::Black), [(1, 12.0)]);
    }
}
