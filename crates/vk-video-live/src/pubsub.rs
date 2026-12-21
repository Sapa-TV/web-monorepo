use std::collections::{HashMap, VecDeque};
use std::result::Result as StdResult;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use crate::error::{Error, Result};

pub const PUBSUB_URL: &str =
    "wss://pubsub-dev.live.vkvideo.ru/connection/websocket?format=json&cf_protocol_version=v2";

pub struct PubSub {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    next_id: u64,
    pending: VecDeque<String>,
}

impl PubSub {
    pub async fn connect(url: &str, token: &str) -> Result<Self> {
        let (ws, _) = tokio_tungstenite::connect_async(url)
            .await
            .map_err(|e| Error::Protocol(format!("ws connect: {e}")))?;
        let mut client = Self {
            ws,
            next_id: 1,
            pending: VecDeque::new(),
        };
        let id = client
            .send_frame(json!({ "connect": { "token": token, "name": "sapa-tv" } }))
            .await?;
        let mut replies = client.collect_replies(&[id]).await?;
        let reply = replies
            .pop()
            .ok_or_else(|| Error::Protocol("connect reply missing".to_string()))?;
        if let Some(error) = reply.get("error") {
            return Err(Error::Protocol(format!("connect rejected: {error}")));
        }
        if reply.get("connect").is_none() {
            return Err(Error::Protocol("connect reply missing".to_string()));
        }
        Ok(client)
    }

    pub async fn subscribe(&mut self, channel: &str) -> Result<()> {
        let mut results = self.subscribe_many(&[channel.to_string()]).await?;
        results.pop().unwrap_or(Ok(()))
    }

    pub async fn subscribe_many(
        &mut self,
        channels: &[String],
    ) -> Result<Vec<StdResult<(), Error>>> {
        if channels.is_empty() {
            return Ok(Vec::new());
        }
        let mut ids = Vec::with_capacity(channels.len());
        for channel in channels {
            let id = self
                .send_frame(json!({ "subscribe": { "channel": channel } }))
                .await?;
            ids.push(id);
        }
        let replies = self.collect_replies(&ids).await?;
        let mut succeeded = 0;
        let mut results = Vec::with_capacity(channels.len());
        for reply in replies {
            if let Some(error) = reply
                .get("error")
                .or_else(|| reply.pointer("/subscribe/error"))
            {
                results.push(Err(Error::Protocol(format!("subscribe rejected: {error}"))));
            } else {
                succeeded += 1;
                results.push(Ok(()));
            }
        }
        if succeeded == 0 {
            let first = results
                .iter()
                .find_map(|result| result.as_ref().err())
                .map(ToString::to_string)
                .unwrap_or_else(|| "subscribe rejected".to_string());
            return Err(Error::Protocol(format!("no channels subscribed: {first}")));
        }
        Ok(results)
    }

    pub async fn next_push(&mut self) -> Result<String> {
        if let Some(frame) = self.pending.pop_front() {
            return Ok(frame);
        }
        loop {
            let text = self.read_text().await?;
            let value = parse_frame(&text)?;
            if let Some(pong) = pong_reply(&value) {
                self.send_pong(pong).await?;
                continue;
            }
            if value.get("push").is_some() {
                return Ok(text);
            }
            if let Some(id) = value.get("id").and_then(Value::as_u64) {
                return Err(Error::Protocol(format!("unexpected reply id: {id}")));
            }
            return Err(Error::Protocol(format!("unexpected frame: {value}")));
        }
    }

    pub async fn close(&mut self) {
        self.ws.close(None).await.ok();
    }

    async fn send_frame(&mut self, mut frame: Value) -> Result<u64> {
        let id = self.next_id;
        self.next_id += 1;
        frame["id"] = json!(id);
        self.ws
            .send(Message::text(frame.to_string()))
            .await
            .map_err(|e| Error::Protocol(format!("ws send: {e}")))?;
        Ok(id)
    }

    async fn send_pong(&mut self, pong: Value) -> Result<()> {
        self.ws
            .send(Message::text(pong.to_string()))
            .await
            .map_err(|e| Error::Protocol(format!("ws send: {e}")))
    }

    async fn collect_replies(&mut self, ids: &[u64]) -> Result<Vec<Value>> {
        let mut received: HashMap<u64, Value> = HashMap::new();
        while received.len() < ids.len() {
            let text = self.read_text().await?;
            let value = parse_frame(&text)?;
            if let Some(pong) = pong_reply(&value) {
                self.send_pong(pong).await?;
                continue;
            }
            if value.get("push").is_some() {
                self.pending.push_back(text);
                continue;
            }
            let Some(id) = value.get("id").and_then(Value::as_u64) else {
                return Err(Error::Protocol(format!("unexpected frame: {value}")));
            };
            if !ids.contains(&id) {
                return Err(Error::Protocol(format!("unexpected reply id: {id}")));
            }
            if received.insert(id, value).is_some() {
                return Err(Error::Protocol(format!("duplicate reply id: {id}")));
            }
        }
        ids.iter()
            .map(|id| {
                received
                    .remove(id)
                    .ok_or_else(|| Error::Protocol(format!("missing reply id: {id}")))
            })
            .collect()
    }

    async fn read_text(&mut self) -> Result<String> {
        loop {
            let msg = self
                .ws
                .next()
                .await
                .ok_or_else(|| Error::Protocol("websocket closed".to_string()))?
                .map_err(|e| Error::Protocol(format!("websocket: {e}")))?;
            match msg {
                Message::Text(text) => return Ok(text.to_string()),
                Message::Binary(_) | Message::Ping(_) | Message::Pong(_) => continue,
                Message::Close(_) => return Err(Error::Protocol("websocket closed".to_string())),
                _ => continue,
            }
        }
    }
}

fn parse_frame(text: &str) -> Result<Value> {
    serde_json::from_str(text).map_err(|e| Error::Protocol(format!("ws frame: {e}")))
}

fn pong_reply(value: &Value) -> Option<Value> {
    if let Some(ping) = value.get("ping") {
        return Some(json!({ "pong": ping }));
    }
    if value.as_object().is_some_and(|o| o.is_empty()) {
        return Some(json!({ "pong": {} }));
    }
    None
}

#[cfg(test)]
#[path = "pubsub.test.rs"]
mod tests;
