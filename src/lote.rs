//! Várias partidas de uma vez: resumo de cada uma e totais por abertura.
use crate::analise::Analise;
use crate::metricas::resumir;
use crate::partida::Partida;
use shakmaty::{Color, Position};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Resultado {
    Vitoria,
    Empate,
    Derrota,
}

impl Resultado {
    pub fn nome(self) -> &'static str {
        match self {
            Resultado::Vitoria => "vitória",
            Resultado::Empate => "empate",
            Resultado::Derrota => "derrota",
        }
    }
}

/// Lado em que o usuário jogou.
pub fn cor_do_usuario(p: &Partida, usuario: &str) -> Option<Color> {
    if p.tag("White").eq_ignore_ascii_case(usuario) {
        Some(Color::White)
    } else if p.tag("Black").eq_ignore_ascii_case(usuario) {
        Some(Color::Black)
    } else {
        None
    }
}

pub fn resultado(p: &Partida, cor: Color) -> Option<Resultado> {
    match (p.tag("Result"), cor) {
        ("1/2-1/2", _) => Some(Resultado::Empate),
        ("1-0", Color::White) | ("0-1", Color::Black) => Some(Resultado::Vitoria),
        ("1-0" | "0-1", _) => Some(Resultado::Derrota),
        _ => None,
    }
}

/// Família da abertura ("Sicilian Defense"), sem as variantes, para agrupar.
pub fn familia(p: &Partida) -> String {
    // Lichess manda a tag Opening; o Chess.com manda o nome dentro da URL ECOUrl.
    let nome = match (p.tags.get("Opening"), p.tags.get("ECOUrl")) {
        (Some(n), _) if n != "?" => n.clone(),
        (_, Some(url)) => url.rsplit('/').next().unwrap_or("").replace('-', " "),
        _ => String::new(),
    };
    let mut palavras = Vec::new();
    for palavra in nome.split_whitespace() {
        if palavra.starts_with(|c: char| c.is_ascii_digit()) {
            break; // começaram os lances: "...3.Nf3"
        }
        let limpa = palavra.trim_end_matches([':', ',']);
        palavras.push(limpa);
        let fim = [
            "Defense", "Defence", "Game", "Opening", "Gambit", "Attack", "System",
        ];
        if fim.contains(&limpa) || palavra.len() != limpa.len() {
            break;
        }
    }
    if palavras.is_empty() {
        p.tags
            .get("ECO")
            .map_or("Não identificada".into(), |e| format!("ECO {e}"))
    } else {
        palavras.join(" ")
    }
}

/// Números de uma partida do ponto de vista do usuário.
#[derive(Clone, Debug)]
pub struct Ficha {
    pub cor: Color,
    pub resultado: Option<Resultado>,
    pub abertura: String,
    pub precisao: f64,
    pub acpl: f64,
    pub erros: usize,
    pub capivaradas: usize,
}

pub fn ficha(a: &Analise, usuario: &str) -> Option<Ficha> {
    let cor = cor_do_usuario(&a.partida, usuario)?;
    let r = resumir(&a.cps, a.partida.posicoes[0].turn(), cor);
    Some(Ficha {
        cor,
        resultado: resultado(&a.partida, cor),
        abertura: familia(&a.partida),
        precisao: r.precisao?,
        acpl: r.acpl,
        erros: r.erros,
        capivaradas: r.capivaradas,
    })
}

#[derive(Debug)]
pub struct Grupo {
    pub abertura: String,
    pub cor: Color,
    pub partidas: usize,
    pub vitorias: usize,
    pub empates: usize,
    pub derrotas: usize,
    pub precisao: f64,
    pub acpl: f64,
    pub capivaradas: usize,
}

impl Grupo {
    /// Pontos obtidos em % (vitória = 1, empate = 0,5).
    pub fn aproveitamento(&self) -> Option<f64> {
        let n = self.vitorias + self.empates + self.derrotas;
        (n > 0).then(|| (self.vitorias as f64 + self.empates as f64 * 0.5) * 100.0 / n as f64)
    }
}

/// Agrupa por abertura e cor, das mais jogadas para as menos.
pub fn por_abertura(fichas: &[Ficha]) -> Vec<Grupo> {
    let mut grupos: Vec<Grupo> = Vec::new();
    for f in fichas {
        let i = grupos
            .iter()
            .position(|g| g.cor == f.cor && g.abertura == f.abertura)
            .unwrap_or_else(|| {
                grupos.push(Grupo {
                    abertura: f.abertura.clone(),
                    cor: f.cor,
                    partidas: 0,
                    vitorias: 0,
                    empates: 0,
                    derrotas: 0,
                    precisao: 0.0,
                    acpl: 0.0,
                    capivaradas: 0,
                });
                grupos.len() - 1
            });
        let g = &mut grupos[i];
        g.partidas += 1;
        match f.resultado {
            Some(Resultado::Vitoria) => g.vitorias += 1,
            Some(Resultado::Empate) => g.empates += 1,
            Some(Resultado::Derrota) => g.derrotas += 1,
            None => {}
        }
        // Média incremental.
        g.precisao += (f.precisao - g.precisao) / g.partidas as f64;
        g.acpl += (f.acpl - g.acpl) / g.partidas as f64;
        g.capivaradas += f.capivaradas;
    }
    grupos.sort_by(|a, b| {
        b.partidas
            .cmp(&a.partidas)
            .then_with(|| a.abertura.cmp(&b.abertura))
    });
    grupos
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::partida::ler;

    fn partida(tags: &str) -> Partida {
        ler(&format!("{tags}\n\n1. e4 c5 *")).unwrap()
    }

    #[test]
    fn familia_dos_dois_sites() {
        let chess =
            partida("[ECOUrl \"https://www.chess.com/openings/Sicilian-Defense-Open-2...d6\"]");
        assert_eq!(familia(&chess), "Sicilian Defense");
        let lichess = partida("[Opening \"Sicilian Defense: Najdorf Variation\"]");
        assert_eq!(familia(&lichess), "Sicilian Defense");
        let curta = partida("[ECOUrl \"https://www.chess.com/openings/Ruy-Lopez-3...a6\"]");
        assert_eq!(familia(&curta), "Ruy Lopez");
        assert_eq!(familia(&partida("[ECO \"B20\"]")), "ECO B20");
    }

    #[test]
    fn lado_e_resultado() {
        let p = partida("[White \"outro\"]\n[Black \"GiuLn\"]\n[Result \"0-1\"]");
        let cor = cor_do_usuario(&p, "giuln").unwrap();
        assert_eq!(cor, Color::Black);
        assert_eq!(resultado(&p, cor), Some(Resultado::Vitoria));
        assert_eq!(cor_do_usuario(&p, "ninguem"), None);
    }

    #[test]
    fn agrupa_e_tira_media() {
        let f = |resultado, precisao| Ficha {
            cor: Color::White,
            resultado: Some(resultado),
            abertura: "Italian Game".into(),
            precisao,
            acpl: 10.0,
            erros: 0,
            capivaradas: 1,
        };
        let g = por_abertura(&[f(Resultado::Vitoria, 90.0), f(Resultado::Empate, 70.0)]);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].precisao, 80.0);
        assert_eq!(g[0].aproveitamento(), Some(75.0));
        assert_eq!(g[0].capivaradas, 2);
    }
}
