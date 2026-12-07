//! A stand-in for crown-androidd that answers `stop` only, for the tests of
//! the worker and the daemon connection.

use std::path::PathBuf;

use android_protocol::android;
use crownos_ipc::adapter::tokio::{AsyncClient, serve};
use crownos_ipc::{Error as IpcError, MethodMsg, PeerId, Server, ServiceBuilder};

/// What the stand-in does with a `stop` request: `peer` sent it as `request_id`.
pub(super) type StopAnswer = fn(&mut Server, PeerId, u32) -> Result<(), IpcError>;

/// Serves `answer_stop` in its own socket folder, named for `test`, and
/// returns a client that follows `RuntimeChanged`.
pub(super) async fn connect(test: &str, answer_stop: StopAnswer) -> Result<AsyncClient, IpcError> {
    let directory = socket_directory(test);
    let mut server = ServiceBuilder::new(android::SERVICE)
        .directory(&directory)
        .build()?;
    tokio::spawn(async move {
        serve(&mut server, |server, peer, request| {
            if request.selector == <android::stop as MethodMsg>::SELECTOR {
                answer_stop(server, peer, request.req_id)?;
            }
            Ok(true)
        })
        .await
    });
    let mut client = AsyncClient::connect_in(&directory, android::SERVICE)?;
    client.subscribe::<android::RuntimeChanged>().await?;
    Ok(client)
}

fn socket_directory(test: &str) -> PathBuf {
    std::env::temp_dir().join(format!("crownsettings-{test}-{}", std::process::id()))
}
