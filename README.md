# xadrez-stats

Estatísticas pós-partida de xadrez no terminal.

## Preparação
1. Rust 1.97+ (`rustup update`).
2. Stockfish: `brew install stockfish` (macOS), `sudo apt install stockfish` (Linux, fica em
   `/usr/games/stockfish`) ou baixe em stockfishchess.org (Windows) e use `--stockfish C:\caminho\stockfish.exe`.
3. Token do Lichess para a parte de aberturas: lichess.org/account/oauth/token, sem marcar escopos.
   `export LICHESS_TOKEN=...` (PowerShell: `$env:LICHESS_TOKEN="..."`). Não comite o token.

## Uso
    cargo run --release -- exemplos/opera.pgn
    cargo run --release -- --lichess https://lichess.org/XXXXXXXX
    cargo run --release -- --lichess-user SEU_USUARIO
    cargo run --release -- --chesscom-user SEU_USUARIO
    cargo run --release -- --help

## Como os números são calculados
- **Precisão:** porte das fórmulas do Lichess (AccuracyPercent.scala). Os valores podem diferir do site,
  porque a análise do motor (versão, profundidade) é outra. Não é comparável ao Chess.com.
- **Erros:** queda de 5/10/15 pontos de chance de vitória. Mates viram ±1000 cp (o Lichess os trata à parte).
- **Rating sugerido:** heurística 3100·e^(-0,01·ACPL), sem validação. Exige 15+ lances por lado.
- **Novidade:** primeiro lance cuja posição tem no máximo N partidas na base (`--tolerancia`).
  Só vale para as bases do Lichess/Mestres, que não cobrem tudo o que já foi jogado.

## Estrutura
`partida.rs` (PGN) · `motor.rs` (UCI) · `metricas.rs` · `explorador.rs` (aberturas) ·
`fonte.rs` (downloads) · `relatorio.rs` (saída)

## Próximos passos
- Cache local das posições (SQLite) para não repetir consultas
- Precisão por fase (abertura, meio-jogo, final)
- Lote das últimas N partidas: aberturas mais jogadas e resultado em cada uma
- Calibrar o rating com as suas próprias partidas (ACPL x rating, por ritmo)
- Saída `--json`
