use crate::{log, SharedState, UiCommand};
use eframe::egui;
use qrcode::{Color, QrCode};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

pub struct ChatApp {
    state: Arc<Mutex<SharedState>>,
    cmd_tx: mpsc::UnboundedSender<UiCommand>,
    username: String,
    remote_id_input: String,
    message_input: String,
    show_qr: bool,
    show_logs: bool,
    qr_texture: Option<egui::TextureHandle>,
    cached_qr_id: String,
}

impl ChatApp {
    pub fn new(
        state: Arc<Mutex<SharedState>>,
        cmd_tx: mpsc::UnboundedSender<UiCommand>,
    ) -> Self {
        Self {
            state,
            cmd_tx,
            username: String::new(),
            remote_id_input: String::new(),
            message_input: String::new(),
            show_qr: false,
            show_logs: false,
            qr_texture: None,
            cached_qr_id: String::new(),
        }
    }

    fn get_or_create_qr(&mut self, ctx: &egui::Context, id: &str) -> Option<&egui::TextureHandle> {
        if id.is_empty() || id.starts_with("Starting") {
            return None;
        }
        if self.cached_qr_id != id || self.qr_texture.is_none() {
            if let Ok(code) = QrCode::new(id.as_bytes()) {
                let width = code.width();
                let scale = 5;
                let border = 2;
                let total_modules = width + border * 2;
                let img_size = total_modules * scale;

                let mut pixels = vec![egui::Color32::WHITE; img_size * img_size];

                for y in 0..width {
                    for x in 0..width {
                        if code[(x, y)] == Color::Dark {
                            let start_x = (x + border) * scale;
                            let start_y = (y + border) * scale;
                            for dy in 0..scale {
                                for dx in 0..scale {
                                    pixels[(start_y + dy) * img_size + (start_x + dx)] =
                                        egui::Color32::BLACK;
                                }
                            }
                        }
                    }
                }

                let color_image = egui::ColorImage {
                    size: [img_size, img_size],
                    pixels,
                };

                self.qr_texture = Some(ctx.load_texture(
                    "endpoint_qr",
                    color_image,
                    egui::TextureOptions::NEAREST,
                ));
                self.cached_qr_id = id.to_string();
            }
        }
        self.qr_texture.as_ref()
    }
}
impl eframe::App for ChatApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));

        let (my_id, status, messages, connected, connecting) = {
            let s = self.state.lock().unwrap();
            (
                s.my_id.clone(),
                s.status.clone(),
                s.messages.clone(),
                s.connected,
                s.connecting,
            )
        };

        if self.show_logs {
            let mut logs_guard = self.state.lock().unwrap();
            log::show_log_window(ctx, &mut self.show_logs, &mut logs_guard.logs);
        }

        let has_username = !self.username.trim().is_empty();

        // Bottom Input Bar (Pinned like Discord)
        egui::TopBottomPanel::bottom("chat_input_panel")
            .exact_height(44.0)
            .show(ctx, |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let can_chat = connected && has_username;
                    let response = ui.add_enabled(
                        can_chat,
                        egui::TextEdit::singleline(&mut self.message_input)
                            .hint_text("Type a message...")
                            .desired_width(ui.available_width() - 65.0),
                    );
                    let send_clicked =
                        ui.add_enabled(can_chat, egui::Button::new("Send")).clicked();

                    if can_chat
                        && (send_clicked
                            || (response.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))))
                        && !self.message_input.trim().is_empty()
                    {
                        let formatted = format!(
                            "{}: {}",
                            self.username.trim(),
                            self.message_input.trim()
                        );

                        self.message_input.clear();
                        self.state.lock().unwrap().messages.push(formatted.clone());
                        let _ = self.cmd_tx.send(UiCommand::SendMessage(formatted));
                        response.request_focus();
                    }
                });
            });

        // Main Panel
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Eduroam P2P Chat");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let log_label = if self.show_logs {
                        "Close Log Window"
                    } else {
                        "Open Logs"
                    };
                    if ui.button(log_label).clicked() {
                        self.show_logs = !self.show_logs;
                    }
                });
            });

            ui.label(format!("Status: {}", status));
            ui.separator();

            // Username Field (50% Transparent Gray Hint)
            ui.horizontal(|ui| {
                ui.label("Your Username:");
                let hint_color = egui::Color32::from_rgba_unmultiplied(150, 150, 150, 128);
                ui.add(
                    egui::TextEdit::singleline(&mut self.username)
                        .hint_text(egui::RichText::new("Username").color(hint_color))
                        .desired_width(180.0),
                );
                if !has_username {
                    ui.colored_label(hint_color, "(Required to connect)");
                }
            });

            // Endpoint ID + Copy & QR
            ui.horizontal(|ui| {
                ui.label("Your Endpoint ID:");
                ui.add(egui::TextEdit::singleline(&mut my_id.as_str()).desired_width(240.0));
                if ui.button("Copy").clicked() {
                    ui.ctx().copy_text(my_id.clone());
                }
                let qr_label = if self.show_qr { "Hide QR" } else { "Show QR" };
                if ui.button(qr_label).clicked() {
                    self.show_qr = !self.show_qr;
                }
            });

            if self.show_qr {
                if let Some(texture) = self.get_or_create_qr(ctx, &my_id) {
                    ui.vertical_centered(|ui| {
                        ui.add_space(6.0);
                        ui.image((texture.id(), texture.size_vec2()));
                        ui.small("Scan to copy Endpoint ID");
                        ui.add_space(6.0);
                    });
                }
            }

            // Friend's ID + Connect & Disconnect
            ui.horizontal(|ui| {
                ui.label("Friend's ID:");
                ui.add_enabled(
                    has_username && !connected && !connecting,
                    egui::TextEdit::singleline(&mut self.remote_id_input)
                        .hint_text("Paste friend's Endpoint ID...")
                        .desired_width(210.0),
                );

                let can_connect = has_username
                    && !connected
                    && !connecting
                    && !self.remote_id_input.trim().is_empty();

                if ui
                    .add_enabled(can_connect, egui::Button::new("Connect"))
                    .on_disabled_hover_text("Enter username and Friend's ID first")
                    .clicked()
                {
                    let _ = self
                        .cmd_tx
                        .send(UiCommand::Connect(self.remote_id_input.trim().to_string()));
                }

                if ui
                    .add_enabled(connected, egui::Button::new("Disconnect"))
                    .clicked()
                {
                    let _ = self.cmd_tx.send(UiCommand::Disconnect);
                }
            });

            // Connecting + Cancel Button
            if connecting {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Connecting to peer...");
                    if ui.button("Cancel").clicked() {
                        let _ = self.cmd_tx.send(UiCommand::CancelConnect);
                    }
                });
            }

            ui.separator();

            // Discord-Style Fixed-Size Scrollable Chat Box
            egui::Frame::group(ui.style()).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("discord_chat_scroll")
                    .max_height(250.0)
                    .min_scrolled_height(250.0)
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for msg in &messages {
                            if let Some((user, body)) = msg.split_once(": ") {
                                ui.horizontal_wrapped(|ui| {
                                    ui.strong(format!("{}:", user));
                                    ui.label(body);
                                });
                            } else {
                                ui.label(msg);
                            }
                            ui.add_space(4.0);
                        }
                    });
            });
        });
    }
}
