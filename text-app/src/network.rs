use crate::{SharedState, UiCommand};
use futures_util::{SinkExt, StreamExt};
use rand::{distributions::Alphanumeric, Rng};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};

const RELAY_URL: &str = "wss://name.name.workers.dev";

fn generate_room_code() -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(6)
        .map(char::from)
        .collect::<String>()
        .to_uppercase()
}

pub fn start_network_thread(
    state: Arc<Mutex<SharedState>>,
    mut cmd_rx: mpsc::UnboundedReceiver<UiCommand>,
) {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async move {
            let my_room = generate_room_code();

            {
                let mut s = state.lock().unwrap();
                s.my_id = my_room.clone();
                s.log("Ready! Share your Room ID or enter Friend's ID.");
            }

            let mut next_room = my_room.clone();

            loop {
                let is_hosting = next_room == my_room;
                {
                    let mut s = state.lock().unwrap();
                    if !is_hosting {
                        s.connecting = true;
                    }
                    s.log(format!("Connecting to Cloudflare room [{}]...", next_room));
                }

                let ws_url = format!("{}/?room={}", RELAY_URL, next_room);
                let connect_res =
                    tokio::time::timeout(Duration::from_secs(10), connect_async(&ws_url)).await;

                let ws_stream = match connect_res {
                    Ok(Ok((stream, _))) => stream,
                    Ok(Err(e)) => {
                        let mut s = state.lock().unwrap();
                        s.connecting = false;
                        s.log(format!("Relay error: {}", e));
                        tokio::time::sleep(Duration::from_secs(3)).await;
                        continue;
                    }
                    Err(_) => {
                        let mut s = state.lock().unwrap();
                        s.connecting = false;
                        s.log("Connection timed out (10s).");
                        tokio::time::sleep(Duration::from_secs(3)).await;
                        continue;
                    }
                };

                {
                    let mut s = state.lock().unwrap();
                    s.connecting = false;
                    s.connected = true;
                    if is_hosting {
                        s.log(format!("Online on Room [{}] — Ready!", next_room));
                    } else {
                        s.log(format!("Connected to Room [{}]!", next_room));
                    }
                }

                let (mut write, mut read) = ws_stream.split();
                let (internal_tx, mut internal_rx) = mpsc::unbounded_channel::<String>();

                let recv_state = state.clone();
                let active_room = next_room.clone();
                let tx_close = internal_tx.clone();

                // Task 1: Read incoming WebSocket messages
                let recv_task = tokio::spawn(async move {
                    while let Some(Ok(msg)) = read.next().await {
                        if let Message::Text(text) = msg {
                            if let Some(chat_line) = text.strip_prefix(&format!("{}:", active_room))
                            {
                                recv_state
                                    .lock()
                                    .unwrap()
                                    .messages
                                    .push(chat_line.to_string());
                            }
                        }
                    }
                    let _ = tx_close.send("__CLOSED__".to_string());
                });

                // Task 2: Write outgoing messages to WebSocket
                let write_task = tokio::spawn(async move {
                    while let Some(payload) = internal_rx.recv().await {
                        if payload == "__CLOSED__" {
                            break;
                        }
                        if write.send(Message::Text(payload.into())).await.is_err() {
                            break;
                        }
                    }
                    let _ = write.close().await;
                });

                // Main loop: Handle UI buttons cleanly without tokio::select!
                while let Some(cmd) = cmd_rx.recv().await {
                    if write_task.is_finished() || recv_task.is_finished() {
                        state.lock().unwrap().log("Relay connection closed.");
                        break;
                    }
                    match cmd {
                        UiCommand::SendMessage(text) => {
                            let payload = format!("{}:{}", next_room, text);
                            let _ = internal_tx.send(payload);
                        }
                        UiCommand::Connect(friend_room) => {
                            next_room = friend_room.trim().to_uppercase();
                            break;
                        }
                        UiCommand::Disconnect => {
                            state
                                .lock()
                                .unwrap()
                                .log("Disconnected — returning to own room.");
                            next_room = my_room.clone();
                            break;
                        }
                        UiCommand::CancelConnect => {
                            state.lock().unwrap().connecting = false;
                            next_room = my_room.clone();
                            break;
                        }
                    }
                }

                let _ = internal_tx.send("__CLOSED__".to_string());
                recv_task.abort();
                write_task.abort();
                state.lock().unwrap().connected = false;
            }
        });
    });
}
