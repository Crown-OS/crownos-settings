//! The async half: one loop that serves the page and follows the daemon.

use crownos_ipc::Error as IpcError;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{Instant, sleep_until};

use super::daemon::Daemon;
use super::removal::remove;
use super::{AndroidCommand, AndroidEvent};
use crate::util::worker::MessageProxy;

/// What woke the loop. Holds no borrows, so the handling gets the whole
/// daemon back.
enum Wake {
    Command(Option<AndroidCommand>),
    Inbound(Result<(), IpcError>),
    Retry,
}

/// Returns only when the command channel closes, i.e. with the window.
pub(super) async fn run(
    proxy: MessageProxy<AndroidEvent>,
    commands: UnboundedReceiver<AndroidCommand>,
) {
    serve(Daemon::new(proxy.clone()), proxy, commands).await;
}

/// After each wake, the events that the client queued are sent on: a call
/// reads the socket too, and the events it read wake nothing.
async fn serve(
    mut daemon: Daemon,
    proxy: MessageProxy<AndroidEvent>,
    mut commands: UnboundedReceiver<AndroidCommand>,
) {
    loop {
        let wake = match daemon.client.as_mut() {
            Some(client) => tokio::select! {
                command = commands.recv() => Wake::Command(command),
                inbound = client.pump() => Wake::Inbound(inbound),
            },
            None => tokio::select! {
                command = commands.recv() => Wake::Command(command),
                () = wait_until(daemon.retry_at) => Wake::Retry,
            },
        };
        match wake {
            Wake::Command(None) => return,
            Wake::Command(Some(AndroidCommand::Refresh)) => daemon.refresh().await,
            Wake::Retry => daemon.ask_status().await,
            Wake::Command(Some(AndroidCommand::Stop)) => daemon.stop().await,
            Wake::Command(Some(AndroidCommand::Remove(removal))) => {
                let removed = remove(removal).await;
                if proxy.message(AndroidEvent::Removed(removed)).is_err() {
                    return;
                }
                daemon.refresh().await;
            }
            Wake::Inbound(Ok(())) => {}
            Wake::Inbound(Err(_)) => daemon.unreachable(),
        }
        daemon.forward_events().await;
    }
}

/// Sleep until `deadline`, or forever when there is nothing pending.
async fn wait_until(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use android_protocol::{RuntimeStatus, android};
    use crownos_ipc::adapter::tokio::{AsyncClient, serve as serve_requests};
    use crownos_ipc::{Error as IpcError, MethodMsg, ServiceBuilder};
    use tokio::sync::mpsc::unbounded_channel;
    use tokio::time::timeout;

    use super::*;
    use crate::net::android::AndroidService;

    /// Answers `stop` as crown-androidd does: the status change goes out
    /// before the reply, and nothing follows it.
    fn serve_stop_in(directory: &Path) -> Result<(), IpcError> {
        let mut server = ServiceBuilder::new(android::SERVICE)
            .directory(directory)
            .build()?;
        tokio::spawn(async move {
            serve_requests(&mut server, |server, peer, request| {
                if request.selector == <android::stop as MethodMsg>::SELECTOR {
                    server.emit(&android::RuntimeChanged {
                        status: RuntimeStatus::stopped(),
                    })?;
                    server.reply(peer, request.req_id, &[], Vec::new())?;
                }
                Ok(true)
            })
            .await
        });
        Ok(())
    }

    #[tokio::test]
    async fn the_status_sent_during_stop_reaches_the_page() -> Result<(), IpcError> {
        let directory =
            std::env::temp_dir().join(format!("crownsettings-androidd-{}", std::process::id()));
        serve_stop_in(&directory)?;
        let mut client = AsyncClient::connect_in(&directory, android::SERVICE)?;
        client.subscribe::<android::RuntimeChanged>().await?;

        let (events, mut page) = unbounded_channel();
        let proxy = MessageProxy::from(events);
        let mut daemon = Daemon::new(proxy.clone());
        daemon.client = Some(client);
        let (commands, command_receiver) = unbounded_channel();
        tokio::spawn(serve(daemon, proxy, command_receiver));
        let _ = commands.send(AndroidCommand::Stop);

        let stopped = AndroidEvent::Service(AndroidService::Answered(RuntimeStatus::stopped()));
        let event = timeout(Duration::from_secs(5), page.recv()).await;
        assert_eq!(event.ok().flatten(), Some(stopped));
        let _ = std::fs::remove_dir_all(directory);
        Ok(())
    }
}
