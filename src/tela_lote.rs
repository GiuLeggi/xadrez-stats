//! Abas "Partidas recentes" e "Painel de aberturas".
use crate::analise::{self, Analise, Opcoes};
use crate::lote::{Ficha, cor_do_usuario, familia, ficha, por_abertura, resultado};
use crate::metricas::Classe;
use crate::partida::{self, Partida};
use crate::tela::{Aba, App, Fonte, cor_da_classe, grafico};
use crate::{fonte, motor};
use eframe::egui;
use egui_plot::{Line, PlotPoints, Points};
use shakmaty::Color;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

pub struct Item {
    pgn: String,
    partida: Partida,
    marcada: bool,
    analise: Option<Analise>,
    ficha: Option<Ficha>,
    falha: Option<String>,
}

enum Mensagem {
    Lista(Vec<String>),
    Status(String),
    Pronta(usize, Box<Result<Analise, String>>),
    Erro(String),
    Fim,
}

pub struct Lote {
    itens: Vec<Item>,
    /// Quem é o dono da lista carregada.
    usuario: String,
    quantidade: usize,
    profundidade: u32,
    canal: Option<mpsc::Receiver<Mensagem>>,
    cancelar: Arc<AtomicBool>,
    status: String,
    erro: Option<String>,
}

impl Default for Lote {
    fn default() -> Self {
        Lote {
            itens: Vec::new(),
            usuario: String::new(),
            quantidade: 20,
            profundidade: 12,
            canal: None,
            cancelar: Arc::default(),
            status: String::new(),
            erro: None,
        }
    }
}

impl Lote {
    pub fn receber(&mut self) {
        while let Some(canal) = &self.canal {
            match canal.try_recv() {
                Ok(Mensagem::Lista(pgns)) => {
                    // Partidas sem lances (abandonadas no início) ficam de fora.
                    self.itens = pgns
                        .into_iter()
                        .filter_map(|pgn| {
                            let partida = partida::ler(&pgn).ok()?;
                            Some(Item {
                                pgn,
                                partida,
                                marcada: true,
                                analise: None,
                                ficha: None,
                                falha: None,
                            })
                        })
                        .collect();
                    if self.itens.is_empty() {
                        self.erro = Some("Nenhuma partida de xadrez padrão encontrada.".into());
                    }
                }
                Ok(Mensagem::Status(s)) => self.status = s,
                Ok(Mensagem::Pronta(i, r)) => {
                    if let Some(item) = self.itens.get_mut(i) {
                        match *r {
                            Ok(a) => {
                                item.ficha = ficha(&a, &self.usuario);
                                item.analise = Some(a);
                                item.falha = None;
                            }
                            Err(e) => item.falha = Some(e),
                        }
                    }
                }
                Ok(Mensagem::Erro(e)) => self.erro = Some(e),
                Ok(Mensagem::Fim) | Err(mpsc::TryRecvError::Disconnected) => {
                    self.canal = None;
                    self.status.clear();
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
    }

    fn tarefa(
        &mut self,
        ctx: &egui::Context,
        trabalho: impl FnOnce(&dyn Fn(Mensagem), &AtomicBool) + Send + 'static,
    ) {
        let (envio, recebimento) = mpsc::channel();
        self.canal = Some(recebimento);
        self.erro = None;
        self.cancelar = Arc::default();
        let cancelar = self.cancelar.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mandar = |m| {
                let _ = envio.send(m);
                ctx.request_repaint();
            };
            trabalho(&mandar, &cancelar);
            mandar(Mensagem::Fim);
        });
    }

    fn listar(&mut self, ctx: &egui::Context, site: Fonte, usuario: String) {
        self.itens.clear();
        self.usuario = usuario.clone();
        self.status = "Buscando partidas...".into();
        let n = self.quantidade;
        self.tarefa(ctx, move |mandar, _| {
            let r = if site == Fonte::Chesscom {
                fonte::chesscom_recentes(&usuario, n)
            } else {
                fonte::lichess_recentes(&usuario, n)
            };
            match r {
                Ok(l) => mandar(Mensagem::Lista(l)),
                Err(e) => mandar(Mensagem::Erro(format!("{e:#}"))),
            }
        });
    }

    fn analisar_marcadas(&mut self, ctx: &egui::Context, mut o: Opcoes) {
        o.profundidade = self.profundidade;
        // O que já foi analisado nesta lista não é refeito.
        let fila: Vec<(usize, Partida)> = self
            .itens
            .iter()
            .enumerate()
            .filter(|(_, i)| i.marcada && i.analise.is_none())
            .map(|(n, i)| (n, i.partida.clone()))
            .collect();
        self.status = "Abrindo o motor...".into();
        self.tarefa(ctx, move |mandar, cancelar| {
            // Se o motor nem abre, avisa uma vez só em vez de falhar partida por partida.
            if let Err(e) = motor::Motor::abrir(&o.stockfish, 1, 16) {
                mandar(Mensagem::Erro(format!("{e:#}")));
                return;
            }
            let total = fila.len();
            for (k, (n, p)) in fila.into_iter().enumerate() {
                if cancelar.load(Ordering::Relaxed) {
                    break;
                }
                let r = analise::avaliar(p, &o, |i, t| {
                    mandar(Mensagem::Status(format!(
                        "Partida {}/{total}: posição {i}/{t}",
                        k + 1
                    )))
                });
                mandar(Mensagem::Pronta(
                    n,
                    Box::new(r.map_err(|e| format!("{e:#}"))),
                ));
            }
        });
    }
}

impl Drop for Lote {
    fn drop(&mut self) {
        self.cancelar.store(true, Ordering::Relaxed);
    }
}

fn nome_da_cor(c: Color) -> &'static str {
    if c.is_white() { "brancas" } else { "pretas" }
}

impl App {
    pub fn painel_lote(&mut self, ui: &mut egui::Ui) {
        let por_usuario = matches!(self.fonte, Fonte::Chesscom | Fonte::LichessUsuario);
        let ocupado = self.lote.canal.is_some();
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::Slider::new(&mut self.lote.quantidade, 5..=100).text("partidas"));
            let usuario = self.texto.trim().to_string();
            let pode = !ocupado && por_usuario && !usuario.is_empty();
            if ui
                .add_enabled(pode, egui::Button::new("Listar partidas"))
                .clicked()
            {
                self.lote.listar(ui.ctx(), self.fonte, usuario);
            }
            ui.separator();
            ui.add(
                egui::Slider::new(&mut self.lote.profundidade, 8..=20).text("profundidade do lote"),
            );
            let faltam = self
                .lote
                .itens
                .iter()
                .filter(|i| i.marcada && i.analise.is_none())
                .count();
            let botao = egui::Button::new(format!("▶ Analisar marcadas ({faltam})"));
            if ui.add_enabled(!ocupado && faltam > 0, botao).clicked() {
                let o = self.opcoes_atuais();
                self.lote.analisar_marcadas(ui.ctx(), o);
            }
        });
        if !por_usuario {
            ui.label("Para listar, escolha Chess.com ou Lichess (última partida) no primeiro campo e informe o usuário.");
        }
        if ocupado {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(&self.lote.status);
                if ui.button("Parar após esta partida").clicked() {
                    self.lote.cancelar.store(true, Ordering::Relaxed);
                }
            });
        }
        if let Some(e) = &self.lote.erro {
            ui.colored_label(cor_da_classe(Classe::Capivarada), format!("Erro: {e}"));
        }
        ui.separator();
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            if self.aba == Aba::Painel {
                self.painel_aberturas(ui);
            } else {
                self.lista_de_partidas(ui);
            }
        });
    }

    fn lista_de_partidas(&mut self, ui: &mut egui::Ui) {
        if self.lote.itens.is_empty() {
            ui.label("Clique em Listar partidas.");
            return;
        }
        ui.horizontal(|ui| {
            if ui.button("Marcar todas").clicked() {
                self.lote.itens.iter_mut().for_each(|i| i.marcada = true);
            }
            if ui.button("Desmarcar todas").clicked() {
                self.lote.itens.iter_mut().for_each(|i| i.marcada = false);
            }
        });
        let mut abrir = None;
        egui::Grid::new("lista")
            .striped(true)
            .spacing([18.0, 6.0])
            .show(ui, |ui| {
                for t in [
                    "",
                    "Data",
                    "Adversário",
                    "Cor",
                    "Resultado",
                    "Abertura",
                    "Precisão",
                    "",
                ] {
                    ui.strong(t);
                }
                ui.end_row();
                for (n, item) in self.lote.itens.iter_mut().enumerate() {
                    let p = &item.partida;
                    let cor = cor_do_usuario(p, &self.lote.usuario).unwrap_or(Color::White);
                    let (nome, elo) = if cor.is_white() {
                        ("Black", "BlackElo")
                    } else {
                        ("White", "WhiteElo")
                    };
                    ui.checkbox(&mut item.marcada, "");
                    // Lichess usa UTCDate; Chess.com usa Date.
                    let data = p.tags.get("UTCDate").map_or(p.tag("Date"), String::as_str);
                    ui.label(data);
                    ui.label(format!("{} ({})", p.tag(nome), p.tag(elo)));
                    ui.label(nome_da_cor(cor));
                    ui.label(resultado(p, cor).map_or("-", |r| r.nome()));
                    ui.label(familia(p));
                    match (&item.ficha, &item.falha) {
                        (Some(f), _) => ui.label(format!("{:.1}%", f.precisao)),
                        (None, Some(e)) => ui.label("falhou").on_hover_text(e),
                        _ => ui.label("-"),
                    };
                    if ui.button("Abrir").clicked() {
                        abrir = Some(n);
                    }
                    ui.end_row();
                }
            });
        if let Some(n) = abrir {
            self.abrir_item(ui.ctx(), n);
        }
    }

    /// Abre a partida na aba principal, fazendo a análise completa (com aberturas).
    fn abrir_item(&mut self, ctx: &egui::Context, n: usize) {
        if self.canal.is_some() {
            self.aba = Aba::Partida; // há uma análise em andamento
            return;
        }
        let item = &self.lote.itens[n];
        let mut o = self.opcoes_atuais();
        o.origem = analise::Origem::Pgn(item.pgn.clone());
        self.girado = cor_do_usuario(&item.partida, &self.lote.usuario) == Some(Color::Black);
        self.iniciar_com(ctx, o);
    }

    fn painel_aberturas(&mut self, ui: &mut egui::Ui) {
        // Da mais antiga para a mais recente.
        let fichas: Vec<Ficha> = self
            .lote
            .itens
            .iter()
            .rev()
            .filter_map(|i| i.ficha.clone())
            .collect();
        if fichas.is_empty() {
            ui.label("Liste as partidas e clique em Analisar marcadas para montar o painel.");
            return;
        }
        let n = fichas.len() as f64;
        let media = |f: fn(&Ficha) -> f64| fichas.iter().map(f).sum::<f64>() / n;
        ui.heading(format!(
            "{} partidas de {}",
            fichas.len(),
            self.lote.usuario
        ));
        ui.label(format!(
            "Precisão média {:.1}% | perda média {:.0} cp | {:.1} erros e {:.1} capivaradas por partida",
            media(|f| f.precisao),
            media(|f| f.acpl),
            media(|f| f.erros as f64),
            media(|f| f.capivaradas as f64),
        ));

        ui.add_space(12.0);
        ui.heading("Precisão ao longo do tempo");
        let curva: Vec<[f64; 2]> = fichas
            .iter()
            .enumerate()
            .map(|(i, f)| [(i + 1) as f64, f.precisao])
            .collect();
        grafico("evolucao", 200.0)
            .x_axis_label("partida (da mais antiga para a mais recente)")
            .y_axis_label("precisão (%)")
            .include_y(0.0)
            .include_y(100.0)
            .show(ui, |g| {
                g.line(Line::new("precisão", PlotPoints::from(curva.clone())).width(2.0));
                g.points(Points::new("partidas", PlotPoints::from(curva)).radius(4.0));
            });

        ui.add_space(12.0);
        ui.heading("Por abertura");
        egui::Grid::new("aberturas")
            .striped(true)
            .spacing([18.0, 6.0])
            .show(ui, |ui| {
                for t in [
                    "Abertura",
                    "Cor",
                    "Jogos",
                    "V / E / D",
                    "Aproveit.",
                    "Precisão",
                    "Perda (cp)",
                    "Capivaradas",
                ] {
                    ui.strong(t);
                }
                ui.end_row();
                for g in por_abertura(&fichas) {
                    ui.label(&g.abertura);
                    ui.label(nome_da_cor(g.cor));
                    ui.label(g.partidas.to_string());
                    ui.label(format!("{} / {} / {}", g.vitorias, g.empates, g.derrotas));
                    ui.label(
                        g.aproveitamento()
                            .map_or("-".into(), |a| format!("{a:.0}%")),
                    );
                    ui.label(format!("{:.1}%", g.precisao));
                    ui.label(format!("{:.0}", g.acpl));
                    ui.label(g.capivaradas.to_string());
                    ui.end_row();
                }
            });
        ui.small("Aberturas com poucos jogos dizem pouco: leia o aproveitamento junto com a coluna Jogos.");
    }
}
