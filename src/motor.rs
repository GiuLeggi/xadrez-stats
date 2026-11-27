//! Conversa com um motor UCI (Stockfish).
use anyhow::{Context, Result, bail};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

/// Avaliação em centipeões do ponto de vista de quem joga.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Nota {
    Cp(i32),
    /// Mate em N: positivo = quem joga dá mate.
    Mate(i32),
}

pub struct Motor {
    processo: Child,
    entrada: ChildStdin,
    saida: BufReader<ChildStdout>,
}

pub fn interpretar_info(linha: &str) -> Option<Nota> {
    if !linha.starts_with("info ") || linha.contains("bound") {
        return None;
    }
    let mut t = linha
        .split_whitespace()
        .skip_while(|&t| t != "score")
        .skip(1);
    match (t.next()?, t.next()?.parse().ok()?) {
        ("cp", v) => Some(Nota::Cp(v)),
        ("mate", v) => Some(Nota::Mate(v)),
        _ => None,
    }
}

impl Motor {
    pub fn abrir(caminho: &str, threads: u32, hash_mb: u32) -> Result<Motor> {
        let mut processo = Command::new(caminho)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .with_context(|| format!("não consegui abrir o motor '{caminho}'. Instale o Stockfish ou use --stockfish <caminho>"))?;
        let entrada = processo.stdin.take().context("sem stdin")?;
        let saida = BufReader::new(processo.stdout.take().context("sem stdout")?);
        let mut m = Motor {
            processo,
            entrada,
            saida,
        };
        m.enviar("uci")?;
        m.esperar("uciok")?;
        m.enviar(&format!("setoption name Threads value {threads}"))?;
        m.enviar(&format!("setoption name Hash value {hash_mb}"))?;
        m.enviar("ucinewgame")?;
        m.enviar("isready")?;
        m.esperar("readyok")?;
        Ok(m)
    }

    fn enviar(&mut self, cmd: &str) -> Result<()> {
        writeln!(self.entrada, "{cmd}")?;
        self.entrada.flush()?;
        Ok(())
    }

    fn ler_linha(&mut self) -> Result<String> {
        let mut l = String::new();
        if self.saida.read_line(&mut l)? == 0 {
            bail!("o motor encerrou inesperadamente");
        }
        Ok(l.trim().to_string())
    }

    fn esperar(&mut self, alvo: &str) -> Result<()> {
        while self.ler_linha()? != alvo {}
        Ok(())
    }

    /// Retorna (nota, melhor lance em UCI).
    pub fn avaliar(&mut self, fen: &str, profundidade: u32) -> Result<(Nota, String)> {
        self.enviar(&format!("position fen {fen}"))?;
        self.enviar(&format!("go depth {profundidade}"))?;
        let mut nota = None;
        loop {
            let linha = self.ler_linha()?;
            if let Some(n) = interpretar_info(&linha) {
                nota = Some(n);
            }
            if let Some(resto) = linha.strip_prefix("bestmove ") {
                let melhor = resto.split_whitespace().next().unwrap_or("").to_string();
                return Ok((nota.context("motor não devolveu avaliação")?, melhor));
            }
        }
    }
}

impl Drop for Motor {
    fn drop(&mut self) {
        let _ = self.enviar("quit");
        let _ = self.processo.wait();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_cp_e_mate() {
        assert_eq!(
            interpretar_info("info depth 10 score cp -35 nodes 1"),
            Some(Nota::Cp(-35))
        );
        assert_eq!(
            interpretar_info("info depth 10 score mate 3 pv e2e4"),
            Some(Nota::Mate(3))
        );
        assert_eq!(
            interpretar_info("info depth 10 score cp 20 lowerbound"),
            None
        );
    }
}
