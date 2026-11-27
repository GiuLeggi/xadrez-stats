//! Opening Explorer do Lichess (exige token pessoal desde 2026).
use crate::partida::{Partida, fen};
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::{thread::sleep, time::Duration};

pub struct Explorador {
    pub url: String,
    pub token: String,
    pub pausa: Duration,
}

pub struct Estatistica {
    /// Nome/ECO da última posição nomeada.
    pub abertura: Option<(String, String)>,
    /// Meio-lance (1 = primeiro) em que a abertura foi identificada, e partidas nela.
    pub ply_abertura: usize,
    pub vezes_abertura: Option<(u64, u64, u64)>,
    /// Índice (0 = primeiro) do primeiro lance que levou a uma posição inédita.
    pub novidade: Option<usize>,
    /// (brancas, empates, pretas) da última posição conhecida.
    pub ultima_conhecida: Option<(u64, u64, u64)>,
    pub limite_atingido: bool,
}

pub fn contagem(v: &Value) -> Result<(u64, u64, u64)> {
    let n = |k: &str| {
        v[k].as_u64()
            .with_context(|| format!("resposta do explorer sem '{k}'"))
    };
    Ok((n("white")?, n("draws")?, n("black")?))
}

impl Explorador {
    fn consultar(&self, base: &str, inicio: &str, jogados: &str) -> Result<Value> {
        for _ in 0..3 {
            let mut req = ureq::get(format!("{}/{base}", self.url))
                .config()
                .http_status_as_error(false)
                .timeout_global(Some(Duration::from_secs(30)))
                .build()
                .header("Authorization", format!("Bearer {}", self.token))
                .header("User-Agent", "xadrez-stats/0.1")
                .query("fen", inicio)
                .query("play", jogados)
                .query("moves", "1")
                .query("topGames", "0");
            if base == "lichess" {
                req = req.query("recentGames", "0");
            }
            let mut resp = req.call()?;
            match resp.status().as_u16() {
                200 => return Ok(serde_json::from_str(&resp.body_mut().read_to_string()?)?),
                429 => {
                    eprintln!("  limite de requisições atingido, esperando 60s...");
                    sleep(Duration::from_secs(60));
                }
                401 | 403 => bail!("token recusado pelo explorer (confira o LICHESS_TOKEN)"),
                s => bail!("explorer respondeu HTTP {s}"),
            }
        }
        bail!("limite de requisições persistente no explorer")
    }

    /// Percorre a partida até achar a primeira posição com no máximo `tolerancia` jogos.
    pub fn analisar(
        &self,
        p: &Partida,
        base: &str,
        tolerancia: u64,
        max_plies: usize,
    ) -> Result<Estatistica> {
        let inicio = fen(&p.posicoes[0]);
        let mut e = Estatistica {
            abertura: None,
            ply_abertura: 0,
            vezes_abertura: None,
            novidade: None,
            ultima_conhecida: None,
            limite_atingido: false,
        };
        let mut jogados: Vec<&str> = Vec::new();
        for (i, lance) in p.lances.iter().enumerate() {
            if i >= max_plies {
                e.limite_atingido = true;
                break;
            }
            jogados.push(&lance.uci);
            let v = self.consultar(base, &inicio, &jogados.join(","))?;
            let c = contagem(&v)?;
            if c.0 + c.1 + c.2 <= tolerancia {
                e.novidade = Some(i);
                break;
            }
            e.ultima_conhecida = Some(c);
            if let (Some(eco), Some(nome)) =
                (v["opening"]["eco"].as_str(), v["opening"]["name"].as_str())
            {
                // Só atualiza quando o nome muda: é onde a abertura "nasce".
                if e.abertura.as_ref().is_none_or(|(_, n)| n != nome) {
                    e.abertura = Some((eco.to_string(), nome.to_string()));
                    e.ply_abertura = i + 1;
                    e.vezes_abertura = Some(c);
                }
            }
            sleep(self.pausa);
        }
        Ok(e)
    }
}
