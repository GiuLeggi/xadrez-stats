//! Interface gráfica: formulário, tabuleiro navegável e gráficos.
use crate::analise::{self, Abertura, Analise, Opcoes, Origem};
use crate::metricas::{Classe, chance_vitoria, classificar, rating_estimado, resumir};
use crate::relatorio::{linhas_abertura, rotulo, san_de_uci, tempos};
use crate::tela_lote::Lote;
use anyhow::{Result, anyhow};
use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use egui_plot::{Bar, BarChart, HLine, Line, Plot, PlotPoints, Points, VLine};
use shakmaty::{Color, Position, Role, Square};
use std::sync::{Arc, mpsc};

#[derive(Clone, Copy, PartialEq)]
pub enum Aba {
    Partida,
    Recentes,
    Painel,
}

const AZUL: Color32 = Color32::from_rgb(70, 140, 220);
const LARANJA: Color32 = Color32::from_rgb(225, 140, 50);

pub fn cor_da_classe(c: Classe) -> Color32 {
    match c {
        Classe::Imprecisao => Color32::from_rgb(210, 175, 30),
        Classe::Erro => Color32::from_rgb(230, 120, 30),
        Classe::Capivarada => Color32::from_rgb(220, 55, 55),
    }
}

fn classe_do_lance(a: &Analise, i: usize) -> Option<Classe> {
    let sinal = if a.partida.lances[i].cor.is_white() {
        1.0
    } else {
        -1.0
    };
    classificar(sinal * (chance_vitoria(a.cps[i]) - chance_vitoria(a.cps[i + 1])))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Fonte {
    Chesscom,
    LichessUsuario,
    LichessLink,
    Arquivo,
}

impl Fonte {
    const TODAS: [Fonte; 4] = [
        Fonte::Chesscom,
        Fonte::LichessUsuario,
        Fonte::LichessLink,
        Fonte::Arquivo,
    ];

    fn nome(self) -> &'static str {
        match self {
            Fonte::Chesscom => "Chess.com (última partida)",
            Fonte::LichessUsuario => "Lichess (última partida)",
            Fonte::LichessLink => "Lichess (link ou ID)",
            Fonte::Arquivo => "Arquivo PGN (caminho)",
        }
    }

    fn origem(self, texto: String) -> Origem {
        match self {
            Fonte::Chesscom => Origem::ChesscomUsuario(texto),
            Fonte::LichessUsuario => Origem::LichessUsuario(texto),
            Fonte::LichessLink => Origem::Lichess(texto),
            Fonte::Arquivo => Origem::Arquivo(texto),
        }
    }
}

pub(crate) enum Mensagem {
    Status(String),
    Analise(Box<Analise>),
    Aberturas(Vec<Abertura>),
    Erro(String),
    Fim,
}

pub struct App {
    pub(crate) opcoes: Opcoes,
    pub(crate) fonte: Fonte,
    pub(crate) texto: String,
    pub(crate) canal: Option<mpsc::Receiver<Mensagem>>,
    pub(crate) status: String,
    pub(crate) erro: Option<String>,
    pub(crate) analise: Option<Analise>,
    pub(crate) aberturas: Option<Vec<Abertura>>,
    /// Posição mostrada: 0 = inicial.
    pub(crate) ply: usize,
    pub(crate) girado: bool,
    seta: bool,
    pub(crate) aba: Aba,
    pub(crate) lote: Lote,
}

pub fn abrir(opcoes: Opcoes, analisar_ja: bool, stockfish_informado: bool) -> Result<()> {
    let janela = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "xadrez-stats",
        janela,
        Box::new(move |cc| {
            let mut fontes = egui::FontDefinitions::default();
            fontes.font_data.insert(
                "dejavu".into(),
                Arc::new(egui::FontData::from_static(include_bytes!(
                    "../assets/DejaVuSans.ttf"
                ))),
            );
            fontes
                .families
                .insert(FontFamily::Name("pecas".into()), vec!["dejavu".into()]);
            // Também serve de reserva para os símbolos dos botões e da legenda.
            for familia in [FontFamily::Proportional, FontFamily::Monospace] {
                fontes
                    .families
                    .entry(familia)
                    .or_default()
                    .push("dejavu".into());
            }
            cc.egui_ctx.set_fonts(fontes);

            let (fonte, texto) = match &opcoes.origem {
                Origem::ChesscomUsuario(t) => (Fonte::Chesscom, t.clone()),
                Origem::LichessUsuario(t) => (Fonte::LichessUsuario, t.clone()),
                Origem::Lichess(t) => (Fonte::LichessLink, t.clone()),
                Origem::Arquivo(t) => (Fonte::Arquivo, t.clone()),
                Origem::Pgn(_) => (Fonte::Arquivo, String::new()),
            };
            let mut app = App {
                opcoes,
                fonte,
                texto,
                canal: None,
                status: String::new(),
                erro: None,
                analise: None,
                aberturas: None,
                ply: 0,
                girado: false,
                seta: true,
                aba: Aba::Partida,
                lote: Lote::default(),
            };
            // Lembra o último usuário e o caminho do motor (o token nunca é salvo).
            if let Some(s) = cc.storage {
                if !stockfish_informado && let Some(v) = s.get_string("stockfish") {
                    app.opcoes.stockfish = v;
                }
                if !analisar_ja {
                    if let Some(v) = s.get_string("texto") {
                        app.texto = v;
                    }
                    if let Some(f) = s
                        .get_string("fonte")
                        .and_then(|n| Fonte::TODAS.into_iter().find(|f| f.nome() == n))
                    {
                        app.fonte = f;
                    }
                }
            }
            if analisar_ja {
                app.iniciar(&cc.egui_ctx);
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow!("não consegui abrir a tela: {e}"))
}

impl App {
    /// Opções do formulário, já sem aspas e espaços sobrando.
    pub(crate) fn opcoes_atuais(&self) -> Opcoes {
        let mut o = self.opcoes.clone();
        o.origem = self.fonte.origem(limpar(&self.texto));
        o.stockfish = limpar(&o.stockfish);
        o
    }

    fn iniciar(&mut self, ctx: &egui::Context) {
        let o = self.opcoes_atuais();
        self.iniciar_com(ctx, o);
    }

    pub(crate) fn iniciar_com(&mut self, ctx: &egui::Context, o: Opcoes) {
        self.aba = Aba::Partida;
        let (envio, recebimento) = mpsc::channel();
        self.canal = Some(recebimento);
        self.erro = None;
        self.analise = None;
        self.aberturas = None;
        self.ply = 0;
        self.status = "Carregando partida...".into();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mandar = |m| {
                let _ = envio.send(m);
                ctx.request_repaint();
            };
            let r = analise::carregar(&o.origem).and_then(|p| {
                analise::avaliar(p, &o, |i, n| {
                    mandar(Mensagem::Status(format!("Analisando posição {i}/{n}...")))
                })
            });
            match r {
                Ok(a) => {
                    // A tela já mostra a análise enquanto as aberturas são consultadas.
                    let partida = a.partida.clone();
                    mandar(Mensagem::Analise(Box::new(a)));
                    let b = analise::aberturas(&partida, &o, |n| {
                        mandar(Mensagem::Status(format!("Consultando aberturas ({n})...")))
                    });
                    mandar(Mensagem::Aberturas(b));
                }
                Err(e) => mandar(Mensagem::Erro(format!("{e:#}"))),
            }
            mandar(Mensagem::Fim);
        });
    }

    fn receber(&mut self) {
        let Some(canal) = &self.canal else { return };
        loop {
            match canal.try_recv() {
                Ok(Mensagem::Status(s)) => self.status = s,
                Ok(Mensagem::Analise(a)) => self.analise = Some(*a),
                Ok(Mensagem::Aberturas(b)) => self.aberturas = Some(b),
                Ok(Mensagem::Erro(e)) => self.erro = Some(e),
                Ok(Mensagem::Fim) | Err(mpsc::TryRecvError::Disconnected) => {
                    self.canal = None;
                    self.status.clear();
                    return;
                }
                Err(mpsc::TryRecvError::Empty) => return,
            }
        }
    }

    fn formulario(&mut self, ui: &mut egui::Ui) {
        let ocupado = self.canal.is_some();
        let mut analisar = false;
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("fonte")
                .selected_text(self.fonte.nome())
                .width(210.0)
                .show_ui(ui, |ui| {
                    for f in Fonte::TODAS {
                        ui.selectable_value(&mut self.fonte, f, f.nome());
                    }
                });
            let dica = match self.fonte {
                Fonte::Chesscom | Fonte::LichessUsuario => "usuário",
                Fonte::LichessLink => "link da partida",
                Fonte::Arquivo => "exemplos/opera.pgn",
            };
            let campo = ui.add(
                egui::TextEdit::singleline(&mut self.texto)
                    .hint_text(dica)
                    .desired_width(220.0),
            );
            analisar |= campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add(egui::Slider::new(&mut self.opcoes.profundidade, 8..=24).text("profundidade"));
            let pronto = !ocupado && !self.texto.trim().is_empty();
            analisar &= pronto;
            analisar |= ui
                .add_enabled(pronto, egui::Button::new("▶ Analisar"))
                .clicked();
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Stockfish:");
            ui.add(
                egui::TextEdit::singleline(&mut self.opcoes.stockfish)
                    .hint_text("caminho do .exe")
                    .desired_width(430.0),
            );
            ui.label("Token do Lichess:");
            let token = self.opcoes.token.get_or_insert_default();
            ui.add(
                egui::TextEdit::singleline(token)
                    .password(true)
                    .hint_text("opcional (aberturas)")
                    .desired_width(180.0),
            );
        });
        if ocupado {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(&self.status);
            });
        }
        if let Some(e) = &self.erro {
            ui.colored_label(cor_da_classe(Classe::Capivarada), format!("Erro: {e}"));
        }
        ui.add_space(6.0);
        if analisar {
            self.iniciar(ui.ctx());
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.aba, Aba::Partida, "Partida");
            ui.selectable_value(&mut self.aba, Aba::Recentes, "Partidas recentes");
            ui.selectable_value(&mut self.aba, Aba::Painel, "Painel de aberturas");
        });
    }

    fn painel_tabuleiro(&mut self, ui: &mut egui::Ui) {
        let Some(a) = &self.analise else { return };
        let ultimo = a.partida.lances.len();
        // Não rouba as setas do teclado de um campo de texto.
        if !ui.ctx().text_edit_focused() {
            ui.input(|i| {
                if i.key_pressed(egui::Key::ArrowLeft) {
                    self.ply = self.ply.saturating_sub(1);
                }
                if i.key_pressed(egui::Key::ArrowRight) {
                    self.ply = (self.ply + 1).min(ultimo);
                }
                if i.key_pressed(egui::Key::Home) {
                    self.ply = 0;
                }
                if i.key_pressed(egui::Key::End) {
                    self.ply = ultimo;
                }
            });
        }
        let jogador = |cor: Color| {
            let (nome, elo) = if cor.is_white() {
                ("White", "WhiteElo")
            } else {
                ("Black", "BlackElo")
            };
            format!("{} ({})", a.partida.tag(nome), a.partida.tag(elo))
        };
        let (em_cima, embaixo) = if self.girado {
            (Color::White, Color::Black)
        } else {
            (Color::Black, Color::White)
        };
        ui.strong(jogador(em_cima));
        let lado = (ui.available_width() - 24.0)
            .min(ui.available_height() - 130.0)
            .max(240.0);
        ui.horizontal(|ui| {
            barra_avaliacao(ui, a.cps[self.ply], lado, self.girado);
            tabuleiro(ui, a, self.ply, lado, self.girado, self.seta);
        });
        ui.strong(jogador(embaixo));
        ui.horizontal(|ui| {
            if ui.button("|◀").clicked() {
                self.ply = 0;
            }
            if ui.button("◀").clicked() {
                self.ply = self.ply.saturating_sub(1);
            }
            if ui.button("▶").clicked() {
                self.ply = (self.ply + 1).min(ultimo);
            }
            if ui.button("▶|").clicked() {
                self.ply = ultimo;
            }
            ui.checkbox(&mut self.girado, "girar");
            ui.checkbox(&mut self.seta, "melhor lance");
        });
        let avaliacao = format!("{:+.2}", a.cps[self.ply] as f64 / 100.0);
        let atual = match self.ply.checked_sub(1) {
            None => format!("Posição inicial  |  {avaliacao}"),
            Some(i) => {
                let classe =
                    classe_do_lance(a, i).map_or(String::new(), |c| format!(" ({})", c.nome()));
                format!("{}{classe}  |  {avaliacao}", rotulo(&a.partida.lances[i]))
            }
        };
        ui.label(atual);
        if let Some(m) = san_de_uci(&a.partida.posicoes[self.ply], &a.melhores[self.ply]) {
            ui.label(format!("Melhor agora: {m}"));
        }
    }

    fn painel_estatisticas(&mut self, ui: &mut egui::Ui) {
        let Some(a) = &self.analise else {
            ui.centered_and_justified(|ui| {
                ui.label("Escolha a origem da partida e clique em Analisar.");
            });
            return;
        };
        let inicio = a.partida.posicoes[0].turn();
        let b = resumir(&a.cps, inicio, Color::White);
        let n = resumir(&a.cps, inicio, Color::Black);
        let mut ir_para = None;

        ui.heading("Desempenho");
        egui::Grid::new("resumo")
            .striped(true)
            .min_col_width(110.0)
            .show(ui, |ui| {
                let pct = |v: Option<f64>| v.map_or("-".into(), |v| format!("{v:.1}%"));
                let rating = |v: Option<u32>| v.map_or("poucos lances".into(), |v| format!("~{v}"));
                let linhas = [
                    ("", "Brancas".to_string(), "Pretas".to_string()),
                    ("Precisão", pct(b.precisao), pct(n.precisao)),
                    (
                        "Perda média (cp)",
                        format!("{:.0}", b.acpl),
                        format!("{:.0}", n.acpl),
                    ),
                    (
                        "Imprecisões",
                        b.imprecisoes.to_string(),
                        n.imprecisoes.to_string(),
                    ),
                    ("Erros", b.erros.to_string(), n.erros.to_string()),
                    (
                        "Capivaradas",
                        b.capivaradas.to_string(),
                        n.capivaradas.to_string(),
                    ),
                    (
                        "Rating sugerido*",
                        rating(rating_estimado(&b)),
                        rating(rating_estimado(&n)),
                    ),
                ];
                for (titulo, x, y) in linhas {
                    ui.strong(titulo);
                    ui.label(x);
                    ui.label(y);
                    ui.end_row();
                }
            });
        ui.small(
            "* Chute baseado na perda média de uma única partida: margem de centenas de pontos.",
        );

        ui.add_space(12.0);
        ui.heading("Avaliação");
        ui.small("Acima do meio, vantagem das brancas. Clique para ir ao lance.");
        let curva: Vec<[f64; 2]> = a
            .cps
            .iter()
            .enumerate()
            .map(|(i, &c)| [i as f64, chance_vitoria(c)])
            .collect();
        let resposta = grafico("avaliacao", 190.0)
            .include_y(0.0)
            .include_y(100.0)
            .y_axis_label("chance das brancas (%)")
            .show(ui, |g| {
                g.hline(HLine::new("equilíbrio", 50.0).color(Color32::GRAY));
                g.vline(VLine::new("posição atual", self.ply as f64).color(Color32::GRAY));
                g.line(
                    Line::new("brancas", PlotPoints::from(curva.clone()))
                        .color(AZUL)
                        .width(2.0),
                );
                for classe in [Classe::Imprecisao, Classe::Erro, Classe::Capivarada] {
                    let pontos: Vec<[f64; 2]> = (0..a.partida.lances.len())
                        .filter(|&i| classe_do_lance(a, i) == Some(classe))
                        .map(|i| curva[i + 1])
                        .collect();
                    g.points(
                        Points::new(classe.nome(), PlotPoints::from(pontos))
                            .color(cor_da_classe(classe))
                            .radius(5.0),
                    );
                }
                g.pointer_coordinate()
            });
        if resposta.response.clicked()
            && let Some(p) = resposta.inner
        {
            ir_para = Some((p.x.round().max(0.0) as usize).min(a.partida.lances.len()));
        }

        let lados = [
            ("brancas", Color::White, AZUL),
            ("pretas", Color::Black, LARANJA),
        ];
        if lados.iter().any(|l| !tempos(&a.partida, l.1).is_empty()) {
            ui.add_space(12.0);
            ui.heading("Tempo por lance");
            grafico("tempo", 140.0)
                .include_y(0.0)
                .y_axis_label("segundos")
                .show(ui, |g| {
                    for (nome, cor, tinta) in lados {
                        let barras = tempos(&a.partida, cor)
                            .into_iter()
                            .map(|(i, s)| {
                                Bar::new((i + 1) as f64, s)
                                    .width(0.8)
                                    .name(rotulo(&a.partida.lances[i]))
                            })
                            .collect();
                        g.bar_chart(BarChart::new(nome, barras).color(tinta));
                    }
                });
        }

        ui.add_space(12.0);
        ui.heading("Lances");
        ui.horizontal_wrapped(|ui| {
            for (i, l) in a.partida.lances.iter().enumerate() {
                let mut texto = RichText::new(if l.cor.is_white() || i == 0 {
                    rotulo(l)
                } else {
                    l.san.clone()
                });
                if let Some(c) = classe_do_lance(a, i) {
                    texto = texto.color(cor_da_classe(c)).strong();
                }
                if ui.selectable_label(self.ply == i + 1, texto).clicked() {
                    ir_para = Some(i + 1);
                }
            }
        });
        ui.horizontal(|ui| {
            for c in [Classe::Imprecisao, Classe::Erro, Classe::Capivarada] {
                ui.colored_label(cor_da_classe(c), format!("● {}", c.nome()));
            }
        });

        ui.add_space(12.0);
        ui.heading("Abertura");
        match &self.aberturas {
            None => {
                ui.label("Consultando...");
            }
            Some(bases) if bases.is_empty() => {
                ui.label("Informe o token do Lichess para consultar as bases.");
                if let Some(eco) = a.partida.tags.get("ECO") {
                    ui.label(format!("Segundo o PGN: {eco}"));
                }
            }
            Some(bases) => {
                for (nome, r) in bases {
                    ui.strong(format!("Base {nome}"));
                    match r {
                        Ok(e) => linhas_abertura(&a.partida, e).iter().for_each(|l| {
                            ui.label(l);
                        }),
                        Err(erro) => {
                            ui.label(format!("Indisponível: {erro}"));
                        }
                    }
                    ui.add_space(6.0);
                }
            }
        }
        if let Some(p) = ir_para {
            self.ply = p;
        }
    }
}

fn limpar(s: &str) -> String {
    // Caminhos copiados do Windows costumam vir entre aspas.
    s.trim().trim_matches('"').to_string()
}

/// Gráfico fixo: sem arrastar nem dar zoom, para a rolagem da página funcionar.
pub fn grafico<'a>(id: &str, altura: f32) -> Plot<'a> {
    Plot::new(id.to_string())
        .height(altura)
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_double_click_reset(false)
        .x_axis_label("meio-lance")
}

fn barra_avaliacao(ui: &mut egui::Ui, cp: i32, altura: f32, girado: bool) {
    let (area, _) = ui.allocate_exact_size(Vec2::new(14.0, altura), Sense::hover());
    let brancas = altura * (chance_vitoria(cp) / 100.0) as f32;
    let p = ui.painter();
    p.rect_filled(area, 0.0, Color32::from_gray(45));
    let mut parte = area;
    if girado {
        parte.max.y = area.min.y + brancas;
    } else {
        parte.min.y = area.max.y - brancas;
    }
    p.rect_filled(parte, 0.0, Color32::from_gray(235));
}

fn simbolo(papel: Role) -> &'static str {
    // Sempre os glifos cheios; a cor da peça vem do preenchimento.
    match papel {
        Role::King => "\u{265A}",
        Role::Queen => "\u{265B}",
        Role::Rook => "\u{265C}",
        Role::Bishop => "\u{265D}",
        Role::Knight => "\u{265E}",
        Role::Pawn => "\u{265F}",
    }
}

fn tabuleiro(ui: &mut egui::Ui, a: &Analise, ply: usize, lado: f32, girado: bool, seta: bool) {
    let (area, _) = ui.allocate_exact_size(Vec2::splat(lado), Sense::hover());
    let casa = lado / 8.0;
    let p = ui.painter_at(area);
    let retangulo = |s: Square| {
        let (mut x, mut y) = (u32::from(s.file()), 7 - u32::from(s.rank()));
        if girado {
            (x, y) = (7 - x, 7 - y);
        }
        Rect::from_min_size(
            area.min + Vec2::new(x as f32, y as f32) * casa,
            Vec2::splat(casa),
        )
    };
    let casas_do_lance = |uci: &str| -> Option<(Square, Square)> {
        Some((uci.get(0..2)?.parse().ok()?, uci.get(2..4)?.parse().ok()?))
    };
    let anterior = ply
        .checked_sub(1)
        .and_then(|i| casas_do_lance(&a.partida.lances[i].uci));
    let pos = &a.partida.posicoes[ply];

    for s in Square::ALL {
        let clara = (u32::from(s.file()) + u32::from(s.rank())) % 2 == 1;
        let destacada = anterior.is_some_and(|(de, para)| s == de || s == para);
        let cor = match (clara, destacada) {
            (true, false) => Color32::from_rgb(240, 217, 181),
            (false, false) => Color32::from_rgb(181, 136, 99),
            (true, true) => Color32::from_rgb(205, 210, 106),
            (false, true) => Color32::from_rgb(170, 162, 58),
        };
        let r = retangulo(s);
        p.rect_filled(r, 0.0, cor);
        // Coordenadas na borda.
        let tinta = Color32::from_black_alpha(140);
        let pequena = FontId::proportional(casa * 0.16);
        if r.min.x < area.min.x + 1.0 {
            p.text(
                r.left_top() + Vec2::splat(2.0),
                Align2::LEFT_TOP,
                s.rank().char(),
                pequena.clone(),
                tinta,
            );
        }
        if r.max.y > area.max.y - 1.0 {
            p.text(
                r.right_bottom() - Vec2::splat(2.0),
                Align2::RIGHT_BOTTOM,
                s.file().char(),
                pequena,
                tinta,
            );
        }
        if let Some(peca) = pos.board().piece_at(s) {
            let fonte = FontId::new(casa * 0.78, FontFamily::Name("pecas".into()));
            let (cheio, borda) = if peca.color.is_white() {
                (Color32::WHITE, Color32::BLACK)
            } else {
                (Color32::from_gray(25), Color32::from_gray(210))
            };
            let d = (casa * 0.018).max(1.0);
            for desvio in [
                (-d, 0.0),
                (d, 0.0),
                (0.0, -d),
                (0.0, d),
                (-d, -d),
                (d, d),
                (-d, d),
                (d, -d),
            ] {
                p.text(
                    r.center() + Vec2::from(desvio),
                    Align2::CENTER_CENTER,
                    simbolo(peca.role),
                    fonte.clone(),
                    borda,
                );
            }
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                simbolo(peca.role),
                fonte,
                cheio,
            );
        }
    }

    if let Some((de, para)) = casas_do_lance(&a.melhores[ply]).filter(|_| seta) {
        let (inicio, fim): (Pos2, Pos2) = (retangulo(de).center(), retangulo(para).center());
        let traco = Stroke::new(
            casa * 0.13,
            Color32::from_rgba_unmultiplied(30, 130, 70, 175),
        );
        let direcao = (fim - inicio).normalized();
        let base = fim - direcao * casa * 0.35;
        let largura = direcao.rot90() * casa * 0.22;
        p.line_segment([inicio, base], traco);
        p.add(egui::Shape::convex_polygon(
            vec![fim, base + largura, base - largura],
            traco.color,
            Stroke::NONE,
        ));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.receber();
        self.lote.receber();
        egui::Panel::top("formulario").show(ui, |ui| self.formulario(ui));
        if self.aba != Aba::Partida {
            egui::CentralPanel::default().show(ui, |ui| self.painel_lote(ui));
            return;
        }
        if self.analise.is_some() {
            // Largura que deixa o tabuleiro o maior possível sem esmagar os gráficos.
            let largura = (ui.available_height() - 110.0)
                .min(ui.available_width() * 0.5)
                .max(360.0);
            egui::Panel::left("tabuleiro")
                .resizable(false)
                .exact_size(largura)
                .show(ui, |ui| self.painel_tabuleiro(ui));
        }
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| self.painel_estatisticas(ui));
        });
    }

    fn save(&mut self, s: &mut dyn eframe::Storage) {
        s.set_string("stockfish", self.opcoes.stockfish.clone());
        s.set_string("texto", self.texto.clone());
        s.set_string("fonte", self.fonte.nome().to_string());
    }
}
