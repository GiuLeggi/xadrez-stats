mod explorador;
mod fonte;
mod metricas;
mod motor;
mod partida;
mod relatorio;

use anyhow::Result;
use clap::{ArgGroup, Parser, ValueEnum};
use shakmaty::Position;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Base {
    Lichess,
    Masters,
    Ambas,
}

/// Estatísticas pós-partida de xadrez.
#[derive(Parser)]
#[command(version, group(ArgGroup::new("origem").required(true)))]
struct Args {
    /// Arquivo PGN ("-" lê da entrada padrão)
    #[arg(group = "origem")]
    pgn: Option<String>,
    /// ID ou link de uma partida do Lichess
    #[arg(long, group = "origem")]
    lichess: Option<String>,
    /// Última partida desse usuário no Lichess
    #[arg(long, group = "origem")]
    lichess_user: Option<String>,
    /// Última partida desse usuário no Chess.com
    #[arg(long, group = "origem")]
    chesscom_user: Option<String>,

    /// Caminho do executável do Stockfish
    #[arg(long, default_value = "stockfish")]
    stockfish: String,
    /// Profundidade da análise (maior = melhor e mais lento)
    #[arg(short, long, default_value_t = 16, value_parser = clap::value_parser!(u32).range(1..=60))]
    profundidade: u32,
    #[arg(long, default_value_t = 2)]
    threads: u32,
    /// Memória do motor em MB
    #[arg(long, default_value_t = 128)]
    hash: u32,

    /// Token pessoal do Lichess (sem escopos) para o Opening Explorer
    #[arg(long, env = "LICHESS_TOKEN", hide_env_values = true)]
    token: Option<String>,
    #[arg(long, value_enum, default_value = "ambas")]
    base: Base,
    /// Posição com até N partidas conta como inédita
    /// [padrão: 1 na base do Lichess se a partida veio de lá (ela mesma), senão 0]
    #[arg(long)]
    tolerancia: Option<u64>,
    /// Máximo de meio-lances consultados no explorer
    #[arg(long, default_value_t = 60)]
    max_plies: usize,
    #[arg(long, default_value = "https://explorer.lichess.org", hide = true)]
    explorer_url: String,
}

fn main() -> Result<()> {
    let a = Args::parse();
    let pgn = match (&a.pgn, &a.lichess, &a.lichess_user, &a.chesscom_user) {
        (Some(f), ..) => fonte::arquivo(f)?,
        (_, Some(id), ..) => fonte::lichess_partida(id)?,
        (_, _, Some(u), _) => fonte::lichess_ultima(u)?,
        (_, _, _, Some(u)) => fonte::chesscom_ultima(u)?,
        _ => unreachable!("o clap exige uma origem"),
    };
    let p = partida::ler(&pgn)?;
    relatorio::cabecalho(&p);

    // 1) Motor
    let mut motor = motor::Motor::abrir(&a.stockfish, a.threads, a.hash)?;
    let total = p.posicoes.len();
    let mut cps = Vec::with_capacity(total);
    let mut melhores = Vec::with_capacity(total);
    for (i, pos) in p.posicoes.iter().enumerate() {
        eprint!("\rAnalisando posição {}/{total}...", i + 1);
        let (nota, melhor) = if pos.is_checkmate() {
            (motor::Nota::Mate(0), String::new())
        } else if pos.is_stalemate() || pos.is_insufficient_material() {
            (motor::Nota::Cp(0), String::new())
        } else {
            motor.avaliar(&partida::fen(pos), a.profundidade)?
        };
        cps.push(metricas::para_cp_brancas(nota, pos.turn()));
        melhores.push(melhor);
    }
    eprintln!();
    relatorio::desempenho(&p, &cps, a.profundidade);
    relatorio::momentos(&p, &cps, &melhores);
    relatorio::tempo(&p);

    // 2) Aberturas
    let Some(token) = a.token.filter(|t| !t.is_empty()) else {
        println!("\nABERTURA\n  Pulado: defina LICHESS_TOKEN para consultar o Opening Explorer.");
        if let Some(eco) = p.tags.get("ECO") {
            println!(
                "  Segundo o PGN: {eco} {}",
                p.tags.get("Opening").map_or("", String::as_str)
            );
        }
        return Ok(());
    };
    let ex = explorador::Explorador {
        url: a.explorer_url,
        token,
        pausa: Duration::from_millis(1000),
    };
    let do_lichess =
        a.lichess.is_some() || a.lichess_user.is_some() || p.tag("Site").contains("lichess.org");
    for (base, nome, escolha) in [
        ("masters", "Mestres", Base::Masters),
        ("lichess", "Lichess", Base::Lichess),
    ] {
        if a.base != Base::Ambas && a.base != escolha {
            continue;
        }
        let tol = a
            .tolerancia
            .unwrap_or(u64::from(base == "lichess" && do_lichess));
        eprintln!("Consultando base {nome}...");
        match ex.analisar(&p, base, tol, a.max_plies) {
            Ok(e) => relatorio::abertura(&p, nome, &e),
            // Uma falha de rede não deve derrubar o resto do relatório.
            Err(err) => println!("\nABERTURA ({nome})\n  Indisponível: {err:#}"),
        }
    }
    Ok(())
}
