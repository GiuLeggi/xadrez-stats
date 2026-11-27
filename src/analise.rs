//! O trabalho pesado, usado tanto pelo terminal quanto pela tela.
use crate::explorador::{Estatistica, Explorador};
use crate::partida::{self, Partida};
use crate::{fonte, metricas, motor};
use anyhow::Result;
use clap::ValueEnum;
use shakmaty::Position;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, ValueEnum)]
pub enum Base {
    Lichess,
    Masters,
    Ambas,
}

#[derive(Clone)]
pub enum Origem {
    Arquivo(String),
    Lichess(String),
    LichessUsuario(String),
    ChesscomUsuario(String),
    /// PGN já baixado (partida escolhida na lista).
    Pgn(String),
}

#[derive(Clone)]
pub struct Opcoes {
    pub origem: Origem,
    pub stockfish: String,
    pub profundidade: u32,
    pub threads: u32,
    pub hash: u32,
    pub token: Option<String>,
    pub base: Base,
    pub tolerancia: Option<u64>,
    pub max_plies: usize,
    pub explorer_url: String,
}

pub struct Analise {
    pub partida: Partida,
    /// Avaliação de cada posição, em centipeões, do ponto de vista das brancas.
    pub cps: Vec<i32>,
    /// Melhor lance (UCI) em cada posição; vazio quando a partida acabou.
    pub melhores: Vec<String>,
}

/// Resultado de uma base: nome e estatística (ou o motivo da falha).
pub type Abertura = (&'static str, Result<Estatistica, String>);

pub fn carregar(origem: &Origem) -> Result<Partida> {
    let pgn = match origem {
        Origem::Arquivo(f) => fonte::arquivo(f)?,
        Origem::Lichess(id) => fonte::lichess_partida(id)?,
        Origem::LichessUsuario(u) => fonte::lichess_ultima(u)?,
        Origem::ChesscomUsuario(u) => fonte::chesscom_ultima(u)?,
        Origem::Pgn(texto) => texto.clone(),
    };
    partida::ler(&pgn)
}

pub fn avaliar(p: Partida, o: &Opcoes, progresso: impl Fn(usize, usize)) -> Result<Analise> {
    let mut motor = motor::Motor::abrir(&o.stockfish, o.threads, o.hash)?;
    let total = p.posicoes.len();
    let mut cps = Vec::with_capacity(total);
    let mut melhores = Vec::with_capacity(total);
    for (i, pos) in p.posicoes.iter().enumerate() {
        progresso(i + 1, total);
        let (nota, melhor) = if pos.is_checkmate() {
            (motor::Nota::Mate(0), String::new())
        } else if pos.is_stalemate() || pos.is_insufficient_material() {
            (motor::Nota::Cp(0), String::new())
        } else {
            motor.avaliar(&partida::fen(pos), o.profundidade)?
        };
        cps.push(metricas::para_cp_brancas(nota, pos.turn()));
        melhores.push(melhor);
    }
    Ok(Analise {
        partida: p,
        cps,
        melhores,
    })
}

/// Consulta as bases escolhidas. Sem token, devolve lista vazia.
pub fn aberturas(p: &Partida, o: &Opcoes, progresso: impl Fn(&str)) -> Vec<Abertura> {
    let Some(token) = o.token.clone().filter(|t| !t.trim().is_empty()) else {
        return Vec::new();
    };
    let ex = Explorador {
        url: o.explorer_url.clone(),
        token: token.trim().to_string(),
        pausa: Duration::from_millis(1000),
    };
    let do_lichess = matches!(o.origem, Origem::Lichess(_) | Origem::LichessUsuario(_))
        || p.tag("Site").contains("lichess.org");
    [
        ("masters", "Mestres", Base::Masters),
        ("lichess", "Lichess", Base::Lichess),
    ]
    .into_iter()
    .filter(|(_, _, escolha)| o.base == Base::Ambas || o.base == *escolha)
    .map(|(base, nome, _)| {
        progresso(nome);
        let tol = o
            .tolerancia
            .unwrap_or(u64::from(base == "lichess" && do_lichess));
        // Uma falha de rede não deve derrubar o resto do relatório.
        let r = ex
            .analisar(p, base, tol, o.max_plies)
            .map_err(|e| format!("{e:#}"));
        (nome, r)
    })
    .collect()
}
