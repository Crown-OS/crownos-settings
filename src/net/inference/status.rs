//! One `GET /v1/models` on the daemon's socket, and what its answer means for the page.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::UnixStream;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{sleep, timeout};

use super::{InferenceCommand, InferenceService, LocalModel};
use crate::util::worker::MessageProxy;

/// Where the package installs the daemon, which tells a daemon that is not running from one
/// that is not installed.
const DAEMON_EXECUTABLE: &str = "/usr/bin/crownos-inferenced";
const SOCKET: &str = "crownos-inference/api.sock";
const REQUEST: &[u8] = b"GET /v1/models HTTP/1.0\r\nHost: localhost\r\n\r\n";
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);
/// The daemon reads the changed file through inotify and then stops or starts models.
const SETTLE_TIME: Duration = Duration::from_secs(1);

#[derive(Deserialize)]
struct ModelList {
    enabled: bool,
    data: Vec<ListedModel>,
}

#[derive(Deserialize)]
struct ListedModel {
    id: String,
    #[serde(default)]
    bytes: u64,
    #[serde(default)]
    loaded: bool,
}

/// Returns only when the command channel closes, i.e. with the window.
pub(super) async fn run(
    proxy: MessageProxy<InferenceService>,
    mut commands: UnboundedReceiver<InferenceCommand>,
) {
    while let Some(command) = commands.recv().await {
        if command == InferenceCommand::RefreshAfterChange {
            sleep(SETTLE_TIME).await;
        }
        if proxy.message(query().await).is_err() {
            return;
        }
    }
}

async fn query() -> InferenceService {
    let Some(socket) = socket_path() else {
        return InferenceService::NotRunning;
    };
    match timeout(ANSWER_TIMEOUT, ask(&socket)).await {
        Ok(Some(list)) => InferenceService::Running {
            enabled: list.enabled,
            models: list
                .data
                .into_iter()
                .map(|model| LocalModel {
                    id: model.id,
                    bytes: model.bytes,
                    loaded: model.loaded,
                })
                .collect(),
        },
        _ if !Path::new(DAEMON_EXECUTABLE).exists() => InferenceService::NotInstalled,
        _ => InferenceService::NotRunning,
    }
}

async fn ask(socket: &Path) -> Option<ModelList> {
    let mut stream = UnixStream::connect(socket).await.ok()?;
    stream.write_all(REQUEST).await.ok()?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).await.ok()?;
    parse_answer(&answer)
}

/// The JSON body of an HTTP/1.0 answer with status 200.
fn parse_answer(answer: &[u8]) -> Option<ModelList> {
    let split = answer.windows(4).position(|window| window == b"\r\n\r\n")?;
    let (head, body) = answer.split_at(split);
    let status_line = head.split(|&byte| byte == b'\n').next()?;
    if !status_line.windows(5).any(|window| window == b" 200 ") {
        return None;
    }
    serde_json::from_slice(body.get(4..)?).ok()
}

fn socket_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|runtime| PathBuf::from(runtime).join(SOCKET))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_models_out_of_an_answer() {
        let answer = b"HTTP/1.0 200 OK\r\ncontent-type: application/json\r\n\r\n\
            {\"enabled\":true,\"data\":[{\"id\":\"qwen\",\"bytes\":5,\"loaded\":true}]}";
        let list = parse_answer(answer);
        assert!(list.as_ref().is_some_and(|list| list.enabled));
        let models = list.map(|list| list.data).unwrap_or_default();
        assert_eq!(models.first().map(|model| model.id.as_str()), Some("qwen"));
        assert_eq!(models.first().map(|model| model.loaded), Some(true));
    }

    #[test]
    fn an_error_answer_reads_as_none() {
        assert!(parse_answer(b"HTTP/1.0 503 Service Unavailable\r\n\r\n{}").is_none());
        assert!(parse_answer(b"garbage").is_none());
    }
}
