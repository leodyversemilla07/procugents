use axum::{
    extract::{WebSocketUpgrade, ws::Message},
    response::Response,
};
use tokio::sync::broadcast::error::RecvError;

use crate::analysis::EVENTS;

pub async fn subscribe(ws: WebSocketUpgrade) -> Response {
    let mut events = EVENTS.subscribe();
    ws.on_upgrade(|mut socket| async move {
        loop {
            tokio::select! {
                event = events.recv() => match event {
                    Ok(data) => {
                        if socket.send(Message::Text(data.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => break,
                },
                incoming = socket.recv() => match incoming {
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    Some(Ok(_)) => {}
                }
            }
        }
    })
}
