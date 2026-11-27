//! Leitura do PGN (só a linha principal) e reconstrução das posições.
use anyhow::{Context, Result, bail};
use shakmaty::{CastlingMode, Chess, Color, EnPassantMode, Position, fen::Fen, san::SanPlus};
use std::collections::HashMap;

#[derive(Clone)]
pub struct Lance {
    pub san: String,
    pub uci: String,
    pub cor: Color,
    pub numero: u32,
    /// Relógio restante após o lance, em segundos (tag %clk).
    pub relogio: Option<f64>,
}

#[derive(Clone)]
pub struct Partida {
    pub tags: HashMap<String, String>,
    pub lances: Vec<Lance>,
    /// posicoes[i] = antes do lance i; a última é a posição final.
    pub posicoes: Vec<Chess>,
}

impl Partida {
    pub fn tag(&self, nome: &str) -> &str {
        self.tags.get(nome).map_or("?", String::as_str)
    }
}

pub fn fen(pos: &Chess) -> String {
    Fen::from_position(pos, EnPassantMode::Legal).to_string()
}

fn relogio(comentario: &str) -> Option<f64> {
    let resto = comentario.split("[%clk ").nth(1)?;
    resto
        .split(']')
        .next()?
        .trim()
        .split(':')
        .try_fold(0.0, |total, parte| {
            parte.parse::<f64>().ok().map(|v| total * 60.0 + v)
        })
}

/// Lê a primeira partida do texto.
pub fn ler(pgn: &str) -> Result<Partida> {
    let mut tags = HashMap::new();
    let mut corpo = String::new();
    for linha in pgn.trim_start_matches('\u{feff}').lines() {
        let l = linha.trim();
        if corpo.is_empty() && l.starts_with('[') {
            if let Some((nome, valor)) = l.trim_matches(['[', ']']).split_once(' ') {
                tags.insert(nome.to_string(), valor.trim_matches('"').to_string());
            }
        } else if !corpo.is_empty() && l.starts_with("[Event ") {
            break; // começou a próxima partida
        } else if !l.starts_with('%') && !(corpo.is_empty() && l.is_empty()) {
            corpo.push_str(linha);
            corpo.push('\n');
        }
    }

    if let Some(v) = tags.get("Variant")
        && !v.eq_ignore_ascii_case("standard")
        && !v.eq_ignore_ascii_case("from position")
    {
        bail!("variante '{v}' não é suportada (só xadrez padrão)");
    }
    let mut pos: Chess = match tags.get("FEN") {
        Some(f) => f.parse::<Fen>()?.into_position(CastlingMode::Standard)?,
        None => Chess::default(),
    };

    let mut lances: Vec<Lance> = Vec::new();
    let mut posicoes = vec![pos.clone()];
    let mut chars = corpo.chars().peekable();
    let mut variacao = 0u32;

    while let Some(c) = chars.next() {
        match c {
            '{' => {
                let comentario: String = chars.by_ref().take_while(|&c| c != '}').collect();
                if variacao == 0
                    && let (Some(l), Some(r)) = (lances.last_mut(), relogio(&comentario))
                {
                    l.relogio = Some(r);
                }
            }
            ';' => {
                chars.by_ref().find(|&c| c == '\n');
            }
            '(' => variacao += 1,
            ')' => variacao = variacao.saturating_sub(1),
            c if c.is_whitespace() => {}
            c => {
                let mut token = String::from(c);
                while let Some(&p) = chars.peek() {
                    if p.is_whitespace() || "{}();".contains(p) {
                        break;
                    }
                    token.push(p);
                    chars.next();
                }
                if variacao > 0 || token.starts_with('$') {
                    continue;
                }
                if matches!(token.as_str(), "1-0" | "0-1" | "1/2-1/2" | "*") {
                    break;
                }
                // remove numeração ("12." / "12..." / "12.e4") e anotações (!?)
                let digitos =
                    token.len() - token.trim_start_matches(|c: char| c.is_ascii_digit()).len();
                let mut san = token.as_str();
                if digitos > 0 && (san[digitos..].starts_with('.') || san.len() == digitos) {
                    san = san[digitos..].trim_start_matches('.');
                }
                let san = san.trim_start_matches('.').trim_end_matches(['!', '?']);
                if san.is_empty() {
                    continue;
                }
                let san = san.replace("0-0-0", "O-O-O").replace("0-0", "O-O");
                let lance = SanPlus::from_ascii(san.as_bytes())
                    .with_context(|| format!("token inválido no PGN: '{token}'"))?
                    .san
                    .to_move(&pos)
                    .with_context(|| {
                        format!(
                            "lance ilegal no PGN: '{token}' (meio-lance {})",
                            lances.len() + 1
                        )
                    })?;
                lances.push(Lance {
                    san: SanPlus::from_move(pos.clone(), lance).to_string(),
                    uci: lance.to_uci(CastlingMode::Standard).to_string(),
                    cor: pos.turn(),
                    numero: pos.fullmoves().get(),
                    relogio: None,
                });
                pos.play_unchecked(lance);
                posicoes.push(pos.clone());
            }
        }
    }
    if lances.is_empty() {
        bail!("nenhum lance encontrado no PGN");
    }
    Ok(Partida {
        tags,
        lances,
        posicoes,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ignora_comentarios_variacoes_e_nags() {
        let p = ler("[White \"A\"]\n\n1. e4 { [%clk 0:03:00] } 1... e5 (1... c5 {x} (1... e6)) 2.Nf3!? $1 Nc6 1-0").unwrap();
        let sans: Vec<_> = p.lances.iter().map(|l| l.san.as_str()).collect();
        assert_eq!(sans, ["e4", "e5", "Nf3", "Nc6"]);
        assert_eq!(p.lances[0].relogio, Some(180.0));
        assert_eq!(p.posicoes.len(), 5);
        assert_eq!(p.tag("White"), "A");
    }

    #[test]
    fn aceita_roque_com_zeros() {
        let p = ler("1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5 4. 0-0 *").unwrap();
        assert_eq!(p.lances[6].san, "O-O");
    }

    #[test]
    fn rejeita_lance_ilegal() {
        assert!(ler("1. e4 e4 *").is_err());
    }
}
