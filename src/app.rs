//! The main window: connection bar, photo + audio pickers, aspect and quality,
//! the queue and its single background worker (MECHANICS.md "Layout" and "Behaviour").

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Key, KeyboardShortcut, Label, Layout, Margin,
    Modifiers, Sense, Vec2,
};

use crate::pipeline::{self, Account};
use crate::theme::{self, *};
use crate::{auth, diag, platform};

pub const APP_NAME: &str = "Vídeo Falante";
const UI_REFRESH_MS: u64 = 120;
const SCREENSHOT_FRAMES: u64 = 120;
const ASPECTS: [&str; 2] = ["9:16", "16:9"];
const RESOLUTIONS: [&str; 2] = ["720p", "1080p"];
const HELP_HINT: &str = "Algo falhou. Clique em Copiar relatório e cole na conversa para pedir ajuda.";
/// A queue row's progress or error line is cut to this many characters, prefix
/// included (app.py `_job_status` l.368: `text[:120]`). The full text stays in the report.
const JOB_STATUS_MAX_CHARS: usize = 120;

/// The first `max` characters of `text`, like Python's `text[:max]`.
fn cut_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

enum UiMsg {
    Status(String, Color32),
    ConnOk(Account),
    ConnErr(String),
    JobProg(u32, String),
    JobDone(u32, PathBuf),
    JobErr(u32, String),
}

struct WorkItem {
    id: u32,
    photo: PathBuf,
    audio: PathBuf,
    aspect: String,
    resolution: String,
    out_dir: PathBuf,
}

#[derive(PartialEq)]
enum JobState {
    Waiting,
    Working,
    Done,
    Failed,
}

struct JobRow {
    id: u32,
    detail: String,
    status: String,
    color: Color32,
    state: JobState,
    path: Option<PathBuf>,
}

struct Conn {
    dot: Color32,
    label: String,
    button: String,
    button_enabled: bool,
    logout_enabled: bool,
}

pub struct App {
    photo: Option<PathBuf>,
    audio: Option<PathBuf>,
    aspect: String,
    resolution: String,
    out_dir: PathBuf,
    jobs: Vec<JobRow>,
    job_counter: u32,
    conn: Conn,
    status: (String, Color32),
    ui_tx: Sender<UiMsg>,
    ui_rx: Receiver<UiMsg>,
    work_tx: Sender<WorkItem>,
    screenshot: Option<PathBuf>,
    frames: u64,
    screenshot_requested: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        theme::install_style(&cc.egui_ctx);

        let (ui_tx, ui_rx) = channel::<UiMsg>();
        let (work_tx, work_rx) = channel::<WorkItem>();
        spawn_worker(work_rx, ui_tx.clone(), cc.egui_ctx.clone());

        let mut app = App {
            photo: None,
            audio: None,
            aspect: "9:16".into(),
            resolution: "1080p".into(),
            out_dir: platform::default_out_dir(),
            jobs: Vec::new(),
            job_counter: 0,
            conn: Conn {
                dot: ERR_RED,
                label: "Não conectado".into(),
                button: "Conectar HeyGen".into(),
                button_enabled: true,
                logout_enabled: false,
            },
            status: ("Pronto.".into(), MUTED),
            ui_tx,
            ui_rx,
            work_tx,
            screenshot,
            frames: 0,
            screenshot_requested: false,
        };
        app.refresh_conn_state();
        app
    }

    /// `--demo`: sample rows in every state, to look at the queue without HeyGen.
    pub fn fill_demo(&mut self) {
        let rows = [
            ("retrato.jpg", "fala-01.mp3", "9:16", "1080p", "✅ Pronto — heygen_3f9c1a.mp4", OK_GREEN, JobState::Done),
            ("estudio.png", "fala-02.wav", "16:9", "720p", "⚙ Status: processing", MUTED, JobState::Working),
            ("perfil.webp", "fala-03.m4a", "9:16", "1080p", "⏳ Na fila", MUTED, JobState::Waiting),
            ("antiga.jpg", "fala-04.mp3", "9:16", "720p", "❌ HeyGen falhou: crédito insuficiente", ERR_RED, JobState::Failed),
        ];
        for (photo, audio, aspect, res, status, color, state) in rows {
            self.job_counter += 1;
            let path = (state == JobState::Done).then(|| self.out_dir.join("heygen_3f9c1a.mp4"));
            self.jobs.push(JobRow {
                id: self.job_counter,
                detail: format!("{photo}  +  {audio}  ·  {aspect} · {res}"),
                status: status.into(),
                color,
                state,
                path,
            });
        }
        self.photo = Some(PathBuf::from("retrato-novo.jpg"));
        self.set_status("Job #4 adicionado à fila.", OK_GREEN);
    }

    fn refresh_conn_state(&mut self) {
        if auth::has_token() {
            self.conn.dot = OK_GREEN;
            self.conn.label = "Conectado (clique em Conectar p/ ver a conta)".into();
            self.conn.logout_enabled = true;
        } else {
            self.conn.dot = ERR_RED;
            self.conn.label = "Não conectado — clique em Conectar".into();
            self.conn.logout_enabled = false;
        }
    }

    fn set_status(&mut self, text: impl Into<String>, color: Color32) {
        self.status = (text.into(), color);
    }

    fn pick_photo(&mut self) {
        let mut exts = vec!["png", "jpg", "jpeg", "webp"];
        if cfg!(target_os = "macos") {
            exts.extend(["heic", "heif"]);
        }
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Escolha a foto")
            .add_filter("Imagens", &exts)
            .pick_file()
        {
            self.photo = Some(p);
        }
    }

    fn pick_audio(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Escolha o áudio")
            .add_filter("Áudio", &["mp3", "wav", "m4a", "aac"])
            .pick_file()
        {
            self.audio = Some(p);
        }
    }

    fn pick_out_dir(&mut self) {
        let start = if self.out_dir.exists() {
            self.out_dir.clone()
        } else {
            self.out_dir.parent().map(Path::to_path_buf).unwrap_or_default()
        };
        if let Some(dir) = rfd::FileDialog::new()
            .set_title("Escolha a pasta para salvar os vídeos")
            .set_directory(start)
            .pick_folder()
        {
            self.out_dir = dir;
        }
    }

    fn on_add(&mut self) {
        let (Some(photo), Some(audio)) = (self.photo.clone(), self.audio.clone()) else {
            self.set_status("Selecione foto e áudio primeiro.", ERR_RED);
            return;
        };
        if !auth::has_token() {
            self.set_status("Conecte no HeyGen antes (botão Conectar).", ERR_RED);
            return;
        }
        self.job_counter += 1;
        let id = self.job_counter;
        let detail = format!(
            "{}  +  {}  ·  {} · {}",
            file_name(&photo),
            file_name(&audio),
            self.aspect,
            self.resolution
        );
        self.jobs.push(JobRow {
            id,
            detail,
            status: "⏳ Na fila".into(),
            color: MUTED,
            state: JobState::Waiting,
            path: None,
        });
        let _ = self.work_tx.send(WorkItem {
            id,
            photo,
            audio,
            aspect: self.aspect.clone(),
            resolution: self.resolution.clone(),
            out_dir: self.out_dir.clone(),
        });
        self.photo = None;
        self.audio = None;
        self.set_status(format!("Job #{id} adicionado à fila."), OK_GREEN);
    }

    fn on_connect(&mut self, ctx: &egui::Context) {
        self.conn.button_enabled = false;
        self.conn.button = "Conectando...".into();
        self.conn.label = "Abrindo navegador para login...".into();
        let tx = self.ui_tx.clone();
        let ctx = ctx.clone();
        diag::log("botão Conectar HeyGen clicado");
        std::thread::spawn(move || {
            let status_tx = tx.clone();
            let status_ctx = ctx.clone();
            let on_status = move |m: &str| {
                let _ = status_tx.send(UiMsg::Status(m.to_string(), MUTED));
                status_ctx.request_repaint();
            };
            let msg = match pipeline::connect_and_whoami(&on_status) {
                Ok(acc) => {
                    diag::log(format!(
                        "conectado ao HeyGen (plano: {})",
                        acc.plan.as_deref().unwrap_or("não informado")
                    ));
                    UiMsg::ConnOk(acc)
                }
                Err(e) => {
                    diag::log(format!("ERRO ao conectar: {e}"));
                    UiMsg::ConnErr(e)
                }
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    fn on_logout(&mut self) {
        diag::log("botão Sair clicado: login apagado deste computador");
        auth::logout();
        self.refresh_conn_state();
        self.conn.label = "Desconectado. Conecte para trocar de conta.".into();
        self.conn.button = "Conectar HeyGen".into();
    }

    fn queue_count(&self) -> usize {
        self.jobs
            .iter()
            .filter(|j| matches!(j.state, JobState::Waiting | JobState::Working))
            .count()
    }

    fn drain_queue(&mut self) {
        while let Ok(msg) = self.ui_rx.try_recv() {
            match msg {
                UiMsg::Status(text, color) => self.set_status(text, color),
                UiMsg::ConnOk(acc) => {
                    let who = acc
                        .email
                        .or(acc.name)
                        .unwrap_or_else(|| "conta HeyGen".into());
                    let plan = acc
                        .plan
                        .map(|p| format!("  ·  plano {p}"))
                        .unwrap_or_default();
                    self.conn.dot = OK_GREEN;
                    self.conn.label = format!("Conectado: {who}{plan}");
                    self.conn.button = "Trocar conta".into();
                    self.conn.button_enabled = true;
                    self.conn.logout_enabled = true;
                    self.set_status("Pronto.", MUTED);
                }
                UiMsg::ConnErr(e) => {
                    self.conn.dot = ERR_RED;
                    self.conn.label = format!("Falha ao conectar: {e}");
                    self.conn.button = "Conectar HeyGen".into();
                    self.conn.button_enabled = true;
                    self.conn.logout_enabled = auth::has_token();
                    self.set_status(HELP_HINT, ERR_RED);
                }
                UiMsg::JobProg(id, text) => {
                    if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
                        j.status = cut_chars(&format!("⚙ {text}"), JOB_STATUS_MAX_CHARS);
                        j.color = MUTED;
                        j.state = JobState::Working;
                    }
                    // The worker may have logged in again on its own.
                    if !self.conn.logout_enabled && auth::has_token() {
                        self.refresh_conn_state();
                    }
                }
                UiMsg::JobDone(id, path) => {
                    if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
                        j.status = format!("✅ Pronto — {}", file_name(&path));
                        j.color = OK_GREEN;
                        j.state = JobState::Done;
                        j.path = Some(path);
                    }
                }
                UiMsg::JobErr(id, e) => {
                    if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
                        j.status = cut_chars(&format!("❌ {e}"), JOB_STATUS_MAX_CHARS);
                        j.color = ERR_RED;
                        j.state = JobState::Failed;
                    }
                    self.set_status(HELP_HINT, ERR_RED);
                }
            }
        }
    }

    fn handle_shortcuts_and_drops(&mut self, ctx: &egui::Context) {
        let (audio_key, photo_key, add_key) = ctx.input_mut(|i| {
            (
                i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::O)),
                i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::O)),
                i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter)),
            )
        });
        if audio_key {
            self.pick_audio();
        } else if photo_key {
            self.pick_photo();
        }
        if add_key {
            self.on_add();
        }

        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for p in dropped {
            if pipeline::is_image(&p) {
                self.photo = Some(p);
            } else if pipeline::is_audio(&p) {
                self.audio = Some(p);
            } else {
                self.set_status(
                    format!("{} não é foto (JPG, PNG, WEBP) nem áudio (MP3, WAV, M4A).", file_name(&p)),
                    ERR_RED,
                );
            }
        }
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else {
            return;
        };
        self.frames += 1;
        ctx.request_repaint();
        if self.frames >= SCREENSHOT_FRAMES && !self.screenshot_requested {
            self.screenshot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = shot {
            if let Err(e) = save_png(&image, &path) {
                eprintln!("não consegui salvar a imagem: {e}");
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn save_png(image: &Arc<egui::ColorImage>, path: &Path) -> Result<(), String> {
    let [w, h] = image.size;
    let mut rgba = Vec::with_capacity(w * h * 4);
    for c in &image.pixels {
        rgba.extend_from_slice(&[c.r(), c.g(), c.b(), 255]);
    }
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
    }
    let img = image::RgbaImage::from_raw(w as u32, h as u32, rgba).ok_or("tamanho inválido")?;
    img.save_with_format(path, image::ImageFormat::Png)
        .map_err(|e| e.to_string())
}

/// One worker takes queued jobs in order, like the original's single thread.
fn spawn_worker(work_rx: Receiver<WorkItem>, ui_tx: Sender<UiMsg>, ctx: egui::Context) {
    std::thread::spawn(move || {
        for item in work_rx {
            let id = item.id;
            let send = |m: UiMsg| {
                let _ = ui_tx.send(m);
                ctx.request_repaint();
            };
            diag::log(format!(
                "vídeo #{id}: começando ({} + {}, {} {}, ~{} + ~{} KB)",
                file_name(&item.photo),
                file_name(&item.audio),
                item.aspect,
                item.resolution,
                std::fs::metadata(&item.photo).map(|m| m.len() / 1024).unwrap_or(0),
                std::fs::metadata(&item.audio).map(|m| m.len() / 1024).unwrap_or(0),
            ));
            send(UiMsg::JobProg(id, "Iniciando...".into()));
            let progress = |m: &str| {
                diag::log(format!("vídeo #{id}: {m}"));
                send(UiMsg::JobProg(id, m.to_string()))
            };
            match pipeline::generate_video(
                &item.photo,
                &item.audio,
                &item.out_dir,
                &item.resolution,
                &item.aspect,
                &progress,
            ) {
                Ok(path) => {
                    diag::log(format!("vídeo #{id}: pronto"));
                    send(UiMsg::JobDone(id, path))
                }
                Err(e) => {
                    diag::log(format!("ERRO no vídeo #{id}: {e}"));
                    send(UiMsg::JobErr(id, e))
                }
            }
        }
    });
}

fn hpad(left: i8, right: i8, top: i8, bottom: i8) -> Margin {
    Margin {
        left,
        right,
        top,
        bottom,
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        BG.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_queue();
        self.handle_shortcuts_and_drops(ctx);
        if self.queue_count() > 0 || !self.conn.button_enabled {
            ctx.request_repaint_after(Duration::from_millis(UI_REFRESH_MS));
        }

        let mut connect_clicked = false;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG))
            .show(ctx, |ui| {
                // On a Mac the content runs under the transparent title bar; leave room for its buttons.
                let top = if cfg!(target_os = "macos") { 34 } else { 22 };
                self.header(ui, top);
                connect_clicked = self.conn_bar(ui);
                self.input_card(ui);
                self.dest_card(ui);
                self.queue(ui);
                self.footer(ui);
            });
        if connect_clicked {
            self.on_connect(ctx);
        }

        self.drop_overlay(ctx);
        self.handle_screenshot(ctx);
    }
}

impl App {
    fn header(&mut self, ui: &mut egui::Ui, top: i8) {
        Frame::new().inner_margin(hpad(26, 26, top, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical(|ui| {
                ui.label(btxt(format!("🎬  {APP_NAME}"), 24.0, TEXT));
                ui.add_space(2.0);
                ui.label(txt("Foto + áudio → vídeo falante · com fila", 12.0, MUTED));
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    sparkle(ui, 11.0, GOLD);
                    let line = match diag::build_number() {
                        Some(n) => format!("versão para Mac · nº {n}"),
                        None => "versão para Mac".to_string(),
                    };
                    ui.label(btxt(line, 11.0, GOLD));
                });
            });
        });
    }

    fn conn_bar(&mut self, ui: &mut egui::Ui) -> bool {
        let mut connect = false;
        card(10).outer_margin(hpad(26, 26, 12, 0)).show(ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    ui.label(txt("●", 16.0, self.conn.dot));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::button(
                            ui,
                            "Sair",
                            regular(13.0),
                            Vec2::new(60.0, 28.0),
                            LOGOUT,
                            LOGOUT_HOVER,
                            6,
                            self.conn.logout_enabled,
                        )
                        .clicked()
                        {
                            self.on_logout();
                        }
                        ui.add_space(0.0);
                        if theme::button(
                            ui,
                            &self.conn.button.clone(),
                            regular(13.0),
                            Vec2::new(140.0, 28.0),
                            BTN,
                            BTN_HOVER,
                            6,
                            self.conn.button_enabled,
                        )
                        .clicked()
                        {
                            connect = true;
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(Label::new(txt(self.conn.label.clone(), 12.0, LIGHT)).truncate())
                                .on_hover_text(self.conn.label.clone());
                        });
                    });
                });
            });
        });
        connect
    }

    fn file_row(
        &mut self,
        ui: &mut egui::Ui,
        icon: &str,
        title: &str,
        value: Option<String>,
        empty: &str,
        shortcut: &str,
    ) -> bool {
        let mut clicked = false;
        Frame::new().inner_margin(hpad(16, 16, 14, 0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add_space(2.0);
                ui.label(txt(icon, 22.0, TEXT));
                ui.add_space(2.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    clicked = theme::button(
                        ui,
                        "Escolher",
                        regular(13.0),
                        Vec2::new(88.0, 28.0),
                        BTN,
                        BTN_HOVER,
                        6,
                        true,
                    )
                    .on_hover_text(shortcut)
                    .clicked();
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.label(btxt(title, 13.0, TEXT));
                        ui.add_space(2.0);
                        let (text, color) = match &value {
                            Some(v) => (v.clone(), WHITE),
                            None => (empty.to_string(), MUTED),
                        };
                        ui.add(Label::new(txt(text, 12.0, color)).truncate());
                    });
                });
            });
        });
        clicked
    }

    fn option_row(&mut self, ui: &mut egui::Ui, title: &str, which: u8, hint: &str, top: i8) {
        Frame::new().inner_margin(hpad(16, 16, top, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(90.0, 28.0), Sense::hover());
                ui.painter().text(
                    rect.left_center(),
                    egui::Align2::LEFT_CENTER,
                    title,
                    bold(13.0),
                    TEXT,
                );
                ui.add_space(0.0);
                if which == 0 {
                    theme::segmented(ui, &ASPECTS, &mut self.aspect);
                } else {
                    theme::segmented(ui, &RESOLUTIONS, &mut self.resolution);
                }
                ui.add_space(4.0);
                ui.add(Label::new(txt(hint, 11.0, MUTED)).truncate());
            });
        });
    }

    fn input_card(&mut self, ui: &mut egui::Ui) {
        let cmd = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" };
        card(14).outer_margin(hpad(26, 26, 14, 0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical(|ui| {
                let photo = self.photo.as_deref().map(file_name);
                if self.file_row(ui, "🖼", "Foto do avatar", photo, "Nenhuma foto", &format!("{cmd}O")) {
                    self.pick_photo();
                }
                let audio = self.audio.as_deref().map(file_name);
                let shift = if cfg!(target_os = "macos") { "⌘⇧O".to_string() } else { "Ctrl+Shift+O".to_string() };
                if self.file_row(ui, "🔊", "Áudio (ElevenLabs / MiniMax)", audio, "Nenhum áudio", &shift) {
                    self.pick_audio();
                }
                ui.add_space(6.0);
                self.option_row(
                    ui,
                    "Proporção",
                    0,
                    "9:16 vertical (Reels/TikTok) · 16:9 horizontal (YouTube)",
                    6,
                );
                self.option_row(ui, "Qualidade", 1, "1080p = melhor qualidade (usa mais crédito)", 0);
                Frame::new().inner_margin(hpad(16, 16, 4, 16)).show(ui, |ui| {
                    let w = ui.available_width();
                    if theme::button(
                        ui,
                        "➕  Adicionar à fila",
                        bold(16.0),
                        Vec2::new(w, 46.0),
                        ACCENT,
                        ACCENT_HOVER,
                        10,
                        true,
                    )
                    .on_hover_text(format!("{cmd}↩"))
                    .clicked()
                    {
                        self.on_add();
                    }
                });
            });
        });
    }

    fn dest_card(&mut self, ui: &mut egui::Ui) {
        card(10).outer_margin(hpad(26, 26, 12, 0)).show(ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    ui.label(btxt("💾 Salvar em:", 12.0, LIGHT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::button(
                            ui,
                            "Procurar",
                            regular(13.0),
                            Vec2::new(96.0, 28.0),
                            BTN,
                            BTN_HOVER,
                            6,
                            true,
                        )
                        .clicked()
                        {
                            self.pick_out_dir();
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add_space(4.0);
                            let shown = platform::pretty_path(&self.out_dir);
                            ui.add(Label::new(txt(shown, 12.0, GOLD)).truncate())
                                .on_hover_text(self.out_dir.display().to_string());
                        });
                    });
                });
            });
        });
    }

    fn queue(&mut self, ui: &mut egui::Ui) {
        Frame::new().inner_margin(hpad(28, 28, 14, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(btxt("Fila", 15.0, TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let n = self.queue_count();
                    let text = if self.jobs.is_empty() {
                        "0 na fila".to_string()
                    } else {
                        format!("{n} na fila/processando")
                    };
                    ui.label(txt(text, 12.0, MUTED));
                });
            });
        });

        // The queue fills what's left above the footer (32 high + 16 below + 8 gap).
        let height = (ui.available_height() - 56.0).max(80.0);
        let mut open: Option<PathBuf> = None;
        Frame::new()
            .fill(QUEUE_BG)
            .corner_radius(CornerRadius::same(12))
            .outer_margin(hpad(26, 26, 0, 8))
            .inner_margin(Margin::symmetric(0, 3))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(height - 6.0);
                if self.jobs.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(30.0);
                        ui.label(
                            txt(
                                "A fila está vazia.\nSelecione foto + áudio e clique em Adicionar.",
                                12.0,
                                MUTED,
                            ),
                        );
                        ui.add_space(10.0);
                        let tip = if cfg!(target_os = "macos") {
                            "Dica: arraste a foto e o áudio do Finder para esta janela."
                        } else {
                            "Dica: arraste a foto e o áudio para esta janela."
                        };
                        ui.label(txt(tip, 11.0, hex(0x6a6a6a)));
                    });
                    return;
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(height - 6.0)
                    .show(ui, |ui| {
                        for job in &self.jobs {
                            if let Some(p) = job_row(ui, job) {
                                open = Some(p);
                            }
                        }
                    });
            });
        if let Some(p) = open {
            platform::open_path(&p);
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        Frame::new().inner_margin(hpad(26, 26, 0, 16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let label = "📂 Abrir pasta dos vídeos";
                let w = ui
                    .painter()
                    .layout_no_wrap(label.into(), regular(13.0), WHITE)
                    .size()
                    .x
                    + 28.0;
                if theme::button(ui, label, regular(13.0), Vec2::new(w, 32.0), BTN, BTN_HOVER, 6, true)
                    .clicked()
                {
                    if let Err(e) = std::fs::create_dir_all(&self.out_dir) {
                        self.set_status(format!("não consegui criar a pasta: {e}"), ERR_RED);
                    } else {
                        platform::open_path(&self.out_dir);
                    }
                }
                // Copies the activity report, to paste into a conversation when asking for help.
                let report = "Copiar relatório";
                let rw = ui
                    .painter()
                    .layout_no_wrap(report.into(), regular(13.0), WHITE)
                    .size()
                    .x
                    + 24.0;
                if theme::button(ui, report, regular(13.0), Vec2::new(rw, 32.0), BTN, BTN_HOVER, 6, true)
                    .on_hover_text("Copia o relatório do que o app fez, para colar na conversa e pedir ajuda.")
                    .clicked()
                {
                    diag::log("relatório copiado");
                    ui.ctx().copy_text(diag::report());
                    self.set_status(
                        "Relatório copiado. Cole na conversa (⌘V) para pedir ajuda.",
                        OK_GREEN,
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (text, color) = self.status.clone();
                    ui.add(Label::new(txt(text.clone(), 11.0, color)).truncate())
                        .on_hover_text(text);
                });
            });
        });
    }

    fn drop_overlay(&self, ctx: &egui::Context) {
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if !hovering {
            return;
        }
        let screen = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("drop_overlay"),
        ));
        painter.rect_filled(screen, CornerRadius::ZERO, Color32::from_black_alpha(200));
        let inner = screen.shrink(24.0);
        painter.rect_stroke(
            inner,
            CornerRadius::same(16),
            egui::Stroke::new(2.0_f32, ACCENT),
            egui::StrokeKind::Inside,
        );
        painter.text(
            screen.center(),
            egui::Align2::CENTER_CENTER,
            "Solte a foto ou o áudio aqui",
            bold(20.0),
            WHITE,
        );
    }
}

/// The little four-point star of the credit line (no font has it everywhere).
fn sparkle(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let c = rect.center();
    let r = size * 0.5;
    let k = r * 0.28;
    let pts = vec![
        egui::pos2(c.x, c.y - r),
        egui::pos2(c.x + k, c.y - k),
        egui::pos2(c.x + r, c.y),
        egui::pos2(c.x + k, c.y + k),
        egui::pos2(c.x, c.y + r),
        egui::pos2(c.x - k, c.y + k),
        egui::pos2(c.x - r, c.y),
        egui::pos2(c.x - k, c.y - k),
    ];
    // A star isn't convex: fill it as a fan of triangles around its centre.
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(c, color);
    for p in &pts {
        mesh.colored_vertex(*p, color);
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// Draws one queued job; returns the video to open when its button was clicked.
fn job_row(ui: &mut egui::Ui, job: &JobRow) -> Option<PathBuf> {
    let mut open = None;
    Frame::new()
        .fill(JOB_ROW)
        .corner_radius(CornerRadius::same(10))
        .outer_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            Frame::new().inner_margin(hpad(12, 12, 9, 2)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.set_min_height(26.0);
                    ui.label(btxt(format!("#{}", job.id), 13.0, ACCENT));
                    ui.add_space(2.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(path) = &job.path {
                            let resp = theme::button(
                                ui,
                                "Abrir",
                                regular(12.0),
                                Vec2::new(64.0, 26.0),
                                OPEN,
                                OPEN_HOVER,
                                6,
                                true,
                            )
                            .on_hover_text(path.display().to_string());
                            if resp.clicked() {
                                open = Some(path.clone());
                            }
                            // Right-click (or two-finger click on a trackpad).
                            resp.context_menu(|ui| {
                                let label = if cfg!(target_os = "macos") {
                                    "Mostrar no Finder"
                                } else {
                                    "Mostrar na pasta"
                                };
                                if ui.button(label).clicked() {
                                    platform::reveal_path(path);
                                    ui.close_menu();
                                }
                            });
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(Label::new(txt(job.detail.clone(), 11.0, LIGHT)).truncate());
                        });
                    });
                });
            });
            Frame::new().inner_margin(hpad(14, 14, 0, 9)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(Label::new(txt(job.status.clone(), 12.0, job.color)).truncate())
                    .on_hover_text(job.status.clone());
            });
        });
    open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_lines_are_cut_like_the_original() {
        let long = format!("❌ {}", "é".repeat(300));
        let cut = cut_chars(&long, JOB_STATUS_MAX_CHARS);
        assert_eq!(cut.chars().count(), 120);
        assert!(cut.starts_with("❌ é"));
        assert_eq!(cut_chars("⚙ Baixando o MP4...", JOB_STATUS_MAX_CHARS), "⚙ Baixando o MP4...");
    }
}
