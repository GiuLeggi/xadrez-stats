//! De onde vem o PGN: arquivo, Lichess ou Chess.com.
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::io::Read;

fn baixar(url: &str) -> Result<String> {
    ureq::get(url)
        .header("User-Agent", "xadrez-stats/0.1")
        .header("Accept", "application/x-chess-pgn, application/json")
        .call()
        .with_context(|| format!("falha ao baixar {url}"))?
        .body_mut()
        .with_config()
        .limit(50 * 1024 * 1024)
        .read_to_string()
        .context("resposta inválida")
}

pub fn arquivo(caminho: &str) -> Result<String> {
    if caminho == "-" {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s)?;
        return Ok(s);
    }
    std::fs::read_to_string(caminho).with_context(|| format!("não consegui ler '{caminho}'"))
}

/// Aceita o ID ou o link da partida (links com o ID do jogador têm 12 caracteres).
pub fn id_lichess(entrada: &str) -> Result<String> {
    let sem_esquema = entrada.split("lichess.org/").last().unwrap_or(entrada);
    let id: String = sem_esquema
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect();
    if id.len() != 8 && id.len() != 12 {
        bail!("ID de partida do Lichess inválido: '{entrada}'");
    }
    Ok(id[..8].to_string())
}

fn usuario_valido(u: &str) -> Result<&str> {
    if u.is_empty()
        || !u
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        bail!("nome de usuário inválido: '{u}'");
    }
    Ok(u)
}

pub fn lichess_partida(entrada: &str) -> Result<String> {
    baixar(&format!(
        "https://lichess.org/game/export/{}?clocks=true&evals=false",
        id_lichess(entrada)?
    ))
}

pub fn lichess_ultima(usuario: &str) -> Result<String> {
    let u = usuario_valido(usuario)?;
    baixar(&format!(
        "https://lichess.org/api/games/user/{u}?max=1&clocks=true&evals=false"
    ))
}

pub fn chesscom_ultima(usuario: &str) -> Result<String> {
    let u = usuario_valido(usuario)?.to_lowercase();
    let lista: Value = serde_json::from_str(&baixar(&format!(
        "https://api.chess.com/pub/player/{u}/games/archives"
    ))?)?;
    let meses = lista["archives"]
        .as_array()
        .context("sem arquivos de partidas")?;
    for mes in meses.iter().rev() {
        let url = mes.as_str().context("URL de arquivo inválida")?;
        let dados: Value = serde_json::from_str(&baixar(url)?)?;
        let ultima = dados["games"].as_array().and_then(|jogos| {
            jogos
                .iter()
                .filter(|j| j["rules"] == "chess" && j["pgn"].is_string())
                .max_by_key(|j| j["end_time"].as_u64())
        });
        if let Some(j) = ultima {
            return Ok(j["pgn"].as_str().unwrap_or_default().to_string());
        }
    }
    bail!("nenhuma partida de xadrez padrão encontrada para '{u}'")
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn extrai_id() {
        for e in [
            "q7ZvsdUF",
            "https://lichess.org/q7ZvsdUF/black",
            "lichess.org/q7ZvsdUFabcd",
        ] {
            assert_eq!(id_lichess(e).unwrap(), "q7ZvsdUF");
        }
        assert!(id_lichess("abc").is_err());
    }
}
