# xadrez-stats

Estatísticas pós-partida de xadrez no terminal.

## Preparação
1. Rust 1.97+ (`rustup update`).
2. Stockfish: `brew install stockfish` (macOS), `sudo apt install stockfish` (Linux, fica em
   `/usr/games/stockfish`) ou baixe em stockfishchess.org (Windows) e use `--stockfish C:\caminho\stockfish.exe`.
3. Token do Lichess para a parte de aberturas: lichess.org/account/oauth/token, sem marcar escopos.
   `export LICHESS_TOKEN=...` (PowerShell: `$env:LICHESS_TOKEN="..."`). Não comite o token.

## Baixar (Windows)
Pegue o `xadrez-stats.exe` na página **Releases** do repositório. O Stockfish é instalado à parte
(stockfishchess.org). Como o executável não é assinado, o Windows pode exibir um aviso.

## Uso: tela
    cargo run --release

Escolha a origem, informe o usuário (ou link/arquivo), o caminho do Stockfish e clique em **Analisar**.
No tabuleiro, use as setas do teclado, os botões, a lista de lances ou clique no gráfico.
A seta verde mostra o melhor lance na posição atual. O programa lembra o usuário e o caminho do motor;
o token nunca é salvo (preencha na tela ou use `LICHESS_TOKEN`).

### Várias partidas
Escolha Chess.com ou Lichess, informe o usuário e abra a aba **Partidas recentes**. Liste, marque e
analise em lote. A aba **Painel de aberturas** mostra resultado e precisão por abertura e cor.
O lote não consulta o Opening Explorer (use **Abrir** numa partida para isso) e os resultados
ficam só na memória: fechar o programa apaga.

## Uso: terminal
    cargo run --release -- exemplos/opera.pgn
    cargo run --release -- --lichess https://lichess.org/XXXXXXXX
    cargo run --release -- --lichess-user SEU_USUARIO
    cargo run --release -- --chesscom-user SEU_USUARIO
    cargo run --release -- --help

Acrescente `--tela` a qualquer um desses para abrir a janela já analisando.

## Como os números são calculados
- **Precisão:** porte das fórmulas do Lichess (AccuracyPercent.scala). Os valores podem diferir do site,
  porque a análise do motor (versão, profundidade) é outra. Não é comparável ao Chess.com.
- **Erros:** queda de 5/10/15 pontos de chance de vitória. Mates viram ±1000 cp (o Lichess os trata à parte).
- **Rating sugerido:** heurística 3100·e^(-0,01·ACPL), sem validação. Exige 15+ lances por lado.
- **Novidade:** primeiro lance cuja posição tem no máximo N partidas na base (`--tolerancia`).
  Só vale para as bases do Lichess/Mestres, que não cobrem tudo o que já foi jogado.

## Estrutura
`partida.rs` (PGN) · `motor.rs` (UCI) · `metricas.rs` · `explorador.rs` (aberturas) ·
`fonte.rs` (downloads) · `analise.rs` (orquestração) · `lote.rs` e `tela_lote.rs` (várias partidas) · `relatorio.rs` (terminal) · `tela.rs` (janela, com egui)

## Próximos passos
- Cache local das posições (SQLite) para não repetir consultas
- Precisão por fase (abertura, meio-jogo, final)
- Calibrar o rating com as suas próprias partidas (ACPL x rating, por ritmo)
- Saída `--json`

## Créditos
As peças e símbolos usam a fonte DejaVu Sans (licença em `assets/DejaVuSans-LICENSE.txt`).
