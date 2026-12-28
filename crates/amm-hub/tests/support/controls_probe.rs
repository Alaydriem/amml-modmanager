#![allow(clippy::unwrap_used)]

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::runtime::Runtime;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error, Message};

use super::McpProbe;

// What one `/controls` client saw.
pub struct ControlsProbe {
    pub catalog: Vec<String>,
    pub on: Option<bool>,
    pub accepted: bool,
}

impl ControlsProbe {
    // the HTTP status of a WebSocket request to `path` with `secret` as the bearer
    pub fn status(port: u16, path: &str, secret: &str) -> u16 {
        let runtime = Runtime::new().unwrap();
        runtime.block_on(async {
            let mut request = format!("ws://127.0.0.1:{port}{path}").into_client_request().unwrap();
            let bearer = format!("Bearer {secret}").parse().unwrap();
            request.headers_mut().insert("authorization", bearer);
            match tokio_tungstenite::connect_async(request).await {
                Ok((_, response)) => response.status().as_u16(),
                Err(Error::Http(response)) => response.status().as_u16(),
                Err(error) => panic!("no answer: {error}"),
            }
        })
    }

    // waits for a state that holds the control, presses it once, then waits for the answer
    pub fn read_then_press(port: u16, mod_id: &str, control: &str) -> ControlsProbe {
        let runtime = Runtime::new().unwrap();
        runtime.block_on(async {
            let mut request = format!("ws://127.0.0.1:{port}/controls").into_client_request().unwrap();
            let bearer = format!("Bearer {}", McpProbe::CONTROLS_SECRET).parse().unwrap();
            request.headers_mut().insert("authorization", bearer);
            let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
            let mut seen = ControlsProbe { catalog: Vec::new(), on: None, accepted: false };
            let mut pressed = false;
            tokio::time::timeout(McpProbe::WAIT, async {
                while let Some(Ok(Message::Text(text))) = socket.next().await {
                    let message: Value = serde_json::from_str(&text).unwrap();
                    match message["type"].as_str() {
                        Some("catalog") => {
                            let controls = &message["instances"][0]["groups"][0]["controls"];
                            seen.catalog = controls
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|control| control["id"].as_str().map(str::to_owned))
                                .collect();
                        }
                        Some("state") => {
                            seen.on = message["states"][0]["on"].as_bool();
                            if seen.on.is_some() && !pressed {
                                pressed = true;
                                let press = json!({"type": "press", "press": 1, "mod_id": mod_id,
                                    "control": control, "step": 0});
                                socket.send(Message::text(press.to_string())).await.unwrap();
                            }
                        }
                        Some("accepted") => {
                            seen.accepted = true;
                            break;
                        }
                        _ => break,
                    }
                }
            })
            .await
            .unwrap();
            seen
        })
    }
}
