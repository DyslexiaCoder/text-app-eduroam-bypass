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
    let state = Arc::new(Mutex::new(SharedState {
        my_id: "Starting iroh...".to_string(),
        status: "Connecting to relay...".to_string(),
        logs: vec!["Initializing iroh endpoint...".to_string()],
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
