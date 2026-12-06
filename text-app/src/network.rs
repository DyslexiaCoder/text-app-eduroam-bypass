use crate::{SharedState, UiCommand};
use iroh::{
    endpoint::{presets, Connection, RecvStream, SendStream},
    Endpoint, EndpointId,
};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::mpsc;

const CHAT_ALPN: &[u8] = b"eduroam-chat/1";

pub fn start_network_thread(
    state: Arc<Mutex<SharedState>>,
    mut cmd_rx: mpsc::UnboundedReceiver<UiCommand>,
) {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async move {
            let endpoint = match Endpoint::builder(presets::N0)
                .alpns(vec![CHAT_ALPN.to_vec()])
                .bind()
                .await
            {
                Ok(ep) => ep,
                Err(e) => {
                    state.lock().unwrap().log(format!("Bind error: {}", e));
                    return;
                }
            };

            endpoint.online().await;

            {
                let mut s = state.lock().unwrap();
                s.my_id = endpoint.id().to_string();
                s.log("Online — Ready (Share ID or Connect)");
            }

            loop {
                let ep_accept = endpoint.clone();

                let session: Option<(Connection, SendStream, RecvStream)> = tokio::select! {
                    Some(incoming) = ep_accept.accept() => {
                        state.lock().unwrap().log("Incoming connection...");
                        match incoming.await {
                            Ok(conn) => match conn.accept_bi().await {
                                Ok((send, recv)) => Some((conn, send, recv)),
                                Err(e) => {
                                    state.lock().unwrap().log(format!("Stream error: {}", e));
                                    None
                                }
                            },
                            Err(e) => {
                                state.lock().unwrap().log(format!("Accept failed: {}", e));
                                None
                            }
                        }
                    }
                    Some(cmd) = cmd_rx.recv() => {
                        match cmd {
                            UiCommand::Connect(id_str) => {
                                let preview: String = id_str.chars().take(12).collect();
                                {
                                    let mut s = state.lock().unwrap();
                                    s.connecting = true;
                                    s.log(format!("Connecting to {}...", preview));
                                }

                                match id_str.parse::<EndpointId>() {
                                    Ok(remote_id) => {
                                        let connect_fut = tokio::time::timeout(
                                            Duration::from_secs(15),
                                            endpoint.connect(remote_id, CHAT_ALPN),
                                        );

                                        tokio::select! {
                                            res = connect_fut => {
                                                state.lock().unwrap().connecting = false;
                                                match res {
                                                    Ok(Ok(conn)) => match conn.open_bi().await {
                                                        Ok((send, recv)) => Some((conn, send, recv)),
                                                        Err(e) => {
                                                            state.lock().unwrap().log(format!("Stream open failed: {}", e));
                                                            None
                                                        }
                                                    },
                                                    Ok(Err(e)) => {
                                                        state.lock().unwrap().log(format!("Connect failed: {}", e));
                                                        None
                                                    }
                                                    Err(_) => {
                                                        state.lock().unwrap().log("Connection timed out (15s).");
                                                        None
                                                    }
                                                }
                                            }
                                            Some(UiCommand::CancelConnect) = cmd_rx.recv() => {
                                                let mut s = state.lock().unwrap();
                                                s.connecting = false;
                                                s.log("Connection canceled.");
                                                None
                                            }
                                        }
                                    }
                                    Err(_) => {
                                        let mut s = state.lock().unwrap();
                                        s.connecting = false;
                                        s.log("Invalid Endpoint ID format.");
                                        None
                                    }
                                }
                            }
                            _ => None,
                        }
                    }
                };

                if let Some((conn, mut send, mut recv)) = session {
                    {
                        let mut s = state.lock().unwrap();
                        s.connecting = false;
                        s.connected = true;
                        s.log("Connected!");
                    }

                    let (disc_tx, mut disc_rx) = tokio::sync::oneshot::channel::<()>();
                    let recv_state = state.clone();

                    let recv_task = tokio::spawn(async move {
                        let mut buf = vec![0u8; 4096];
                        while let Ok(Some(n)) = recv.read(&mut buf).await {
                            if n == 0 {
                                break;
                            }
                            let msg = String::from_utf8_lossy(&buf[..n]).to_string();
                            recv_state.lock().unwrap().messages.push(msg);
                        }
                        let _ = disc_tx.send(());
                    });

                    loop {
                        tokio::select! {
                            Some(cmd) = cmd_rx.recv() => {
                                match cmd {
                                    UiCommand::SendMessage(text) => {
                                        if send.write_all(text.as_bytes()).await.is_err() {
                                            state.lock().unwrap().log("Send failed (peer disconnected).");
                                            break;
                                        }
                                    }
                                    UiCommand::Disconnect => {
                                        let _ = send.finish();
                                        conn.close(0u32.into(), b"user disconnected");
                                        state.lock().unwrap().log("Disconnected.");
                                        break;
                                    }
                                    _ => {}
                                }
                            }
                            _ = &mut disc_rx => {
                                conn.close(0u32.into(), b"peer closed");
                                state.lock().unwrap().log("Friend disconnected.");
                                break;
                            }
                        }
                    }

                    recv_task.abort();
                    state.lock().unwrap().connected = false;
                }
            }
        });
    });
}
