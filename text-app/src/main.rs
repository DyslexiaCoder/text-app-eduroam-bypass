#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod log;
mod network;
mod ui;

use eframe::egui;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

#[derive(Default)]
pub struct SharedState {
    pub my_id: String,
    pub status: String,
    pub logs: Vec<String>,
    pub messages: Vec<String>,
    pub connected: bool,
    pub connecting: bool,
}

impl SharedState {
    pub fn log(&mut self, entry: impl Into<String>) {
        let msg = entry.into();
        self.status = msg.clone();
        self.logs.push(msg);
    }
}

pub enum UiCommand {
    Connect(String),
    CancelConnect,
    Disconnect,
    SendMessage(String),
}

fn main() -> eframe::Result<()> {
    // Tell rustls explicitly to use `ring` for TLS encryption
    rustls::crypto::ring::default_provider()
        .install_default()
        .ok();

    let state = Arc::new(Mutex::new(SharedState {
        my_id: "Starting...".to_string(),
        status: "Connecting to relay...".to_string(),
        logs: vec!["Initializing WebSocket client...".to_string()],
        ..Default::default()
    }));

    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel::<UiCommand>();

    network::start_network_thread(state.clone(), cmd_rx);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([540.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Eduroam P2P Chat",
        options,
        Box::new(move |_cc| Ok(Box::new(ui::ChatApp::new(state, cmd_tx)))),
    )
}
