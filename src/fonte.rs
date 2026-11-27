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

/// Separa um texto com várias partidas em um PGN por partida.
pub fn separar(pgn: &str) -> Vec<String> {
    let mut partidas: Vec<String> = Vec::new();
    for linha in pgn.lines() {
        if linha.starts_with("[Event ") || partidas.is_empty() {
            partidas.push(String::new());
        }
        if let Some(p) = partidas.last_mut() {
            p.push_str(linha);
            p.push('\n');
        }
    }
    partidas.retain(|p| !p.trim().is_empty());
    partidas
}

/// As últimas `n` partidas, da mais recente para a mais antiga.
pub fn lichess_recentes(usuario: &str, n: usize) -> Result<Vec<String>> {
    let u = usuario_valido(usuario)?;
    let texto = baixar(&format!(
        "https://lichess.org/api/games/user/{u}?max={n}&clocks=true&evals=false&opening=true&perfType=ultraBullet,bullet,blitz,rapid,classical,correspondence"
    ))?;
    Ok(separar(&texto))
}

pub fn lichess_ultima(usuario: &str) -> Result<String> {
    lichess_recentes(usuario, 1)?
        .into_iter()
        .next()
        .with_context(|| format!("nenhuma partida encontrada para '{usuario}'"))
}

/// Partidas de xadrez padrão de um arquivo mensal, da mais recente para a mais antiga.
pub fn chesscom_do_mes(dados: &Value) -> Vec<String> {
    let mut jogos: Vec<&Value> = dados["games"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|j| j["rules"] == "chess" && j["pgn"].is_string())
        .collect();
    jogos.sort_by_key(|j| std::cmp::Reverse(j["end_time"].as_u64()));
    jogos
        .into_iter()
        .filter_map(|j| j["pgn"].as_str().map(str::to_string))
        .collect()
}

/// As últimas `n` partidas, juntando quantos meses forem necessários.
pub fn chesscom_recentes(usuario: &str, n: usize) -> Result<Vec<String>> {
    let u = usuario_valido(usuario)?.to_lowercase();
    let lista: Value = serde_json::from_str(&baixar(&format!(
        "https://api.chess.com/pub/player/{u}/games/archives"
    ))?)?;
    let meses = lista["archives"]
        .as_array()
        .context("sem arquivos de partidas")?;
    let mut partidas = Vec::new();
    for mes in meses.iter().rev() {
        let url = mes.as_str().context("URL de arquivo inválida")?;
        let dados: Value = serde_json::from_str(&baixar(url)?)?;
        partidas.extend(chesscom_do_mes(&dados));
        if partidas.len() >= n {
            break;
        }
    }
    partidas.truncate(n);
    Ok(partidas)
}

pub fn chesscom_ultima(usuario: &str) -> Result<String> {
    chesscom_recentes(usuario, 1)?
        .into_iter()
        .next()
        .with_context(|| format!("nenhuma partida de xadrez padrão encontrada para '{usuario}'"))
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

    #[test]
    fn separa_varias_partidas() {
        let v = separar("[Event \"a\"]\n\n1. e4 *\n\n[Event \"b\"]\n\n1. d4 *\n");
        assert_eq!(v.len(), 2);
        assert!(v[1].contains("d4"));
        assert!(separar("\n").is_empty());
    }

    #[test]
    fn ordena_e_filtra_o_mes() {
        let dados = serde_json::json!({"games": [
            {"rules": "chess", "pgn": "antiga", "end_time": 1},
            {"rules": "chess960", "pgn": "variante", "end_time": 3},
            {"rules": "chess", "pgn": "nova", "end_time": 2}
        ]});
        assert_eq!(chesscom_do_mes(&dados), ["nova", "antiga"]);
    }
}
