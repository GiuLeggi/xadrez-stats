mod analise;
mod explorador;
mod fonte;
mod lote;
mod metricas;
mod motor;
mod partida;
mod relatorio;
mod tela;
mod tela_lote;

use analise::{Base, Opcoes, Origem};
use anyhow::Result;
use clap::{ArgGroup, Parser};

/// Estatísticas pós-partida de xadrez. Sem origem, abre a tela.
#[derive(Parser)]
#[command(version, group(ArgGroup::new("origem")))]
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
    /// Abre a tela mesmo informando uma origem (e já começa a analisar)
    #[arg(long)]
    tela: bool,

    /// Caminho do executável do Stockfish
    #[arg(long)]
    stockfish: Option<String>,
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
    let origem = None
        .or(a.pgn.map(Origem::Arquivo))
        .or(a.lichess.map(Origem::Lichess))
        .or(a.lichess_user.map(Origem::LichessUsuario))
        .or(a.chesscom_user.map(Origem::ChesscomUsuario));
    let abrir_tela = a.tela || origem.is_none();
    let analisar_ja = origem.is_some();
    let stockfish_informado = a.stockfish.is_some();
    let o = Opcoes {
        origem: origem.unwrap_or(Origem::ChesscomUsuario(String::new())),
        stockfish: a.stockfish.unwrap_or_else(|| "stockfish".into()),
        profundidade: a.profundidade,
        threads: a.threads,
        hash: a.hash,
        token: a.token,
        base: a.base,
        tolerancia: a.tolerancia,
        max_plies: a.max_plies,
        explorer_url: a.explorer_url,
    };
    if abrir_tela {
        return tela::abrir(o, analisar_ja, stockfish_informado);
    }

    let p = analise::carregar(&o.origem)?;
    relatorio::cabecalho(&p);
    let a = analise::avaliar(p, &o, |i, n| eprint!("\rAnalisando posição {i}/{n}..."))?;
    eprintln!();
    relatorio::desempenho(&a.partida, &a.cps, o.profundidade);
    relatorio::momentos(&a.partida, &a.cps, &a.melhores);
    relatorio::tempo(&a.partida);

    let bases = analise::aberturas(&a.partida, &o, |n| eprintln!("Consultando base {n}..."));
    if bases.is_empty() {
        println!("\nABERTURA\n  Pulado: defina LICHESS_TOKEN para consultar o Opening Explorer.");
        if let Some(eco) = a.partida.tags.get("ECO") {
            println!(
                "  Segundo o PGN: {eco} {}",
                a.partida.tags.get("Opening").map_or("", String::as_str)
            );
        }
    }
    for (nome, r) in bases {
        println!("\nABERTURA (base {nome})");
        match r {
            Ok(e) => relatorio::linhas_abertura(&a.partida, &e)
                .iter()
                .for_each(|l| println!("  {l}")),
            Err(err) => println!("  Indisponível: {err}"),
        }
    }
    Ok(())
}
