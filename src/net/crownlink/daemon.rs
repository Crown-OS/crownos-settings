//! The connection to crownlink, and the discipline of getting it back.

use std::time::Duration;

use crownlink_linux::client::{Backoff, LinkId, Resync, decode_event, hotspot_topic};
use crownlink_linux::ipc::proto::{self, DeviceId, DeviceInfo, Event, Topic};
use crownos_ipc::adapter::tokio::AsyncClient;
use crownos_ipc::{Error as IpcError, MethodMsg};
use tokio::time::{Instant, timeout};

use super::CrossDeviceEvent;
use crate::util::worker::MessageProxy;

/// The first retry delay; each failure doubles it up to [`LONGEST_RETRY`].
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LONGEST_RETRY: Duration = Duration::from_secs(30);
/// The daemon answers at once, or after a short exchange with a device.
const PATIENCE: Duration = Duration::from_secs(30);

const NOT_RUNNING: &str = "CrownLink is not running.";
/// The request may have worked, so nobody sends it again; the list that a new
/// connection starts with shows what came of it.
const NO_ANSWER: &str = "CrownLink did not answer. Check the device before you try again.";

/// Invariant: `client` being `None` always comes with a `retry_at`, so a
/// missing daemon is a timer the worker's `select!` is already waiting on.
pub(super) struct Daemon {
    pub(super) client: Option<AsyncClient>,
    pub(super) retry_at: Option<Instant>,
    connected_at: Option<Instant>,
    backoff: Backoff,
    resync: Resync,
    announced_offline: bool,
    proxy: MessageProxy<CrossDeviceEvent>,
}

impl Daemon {
    pub(super) fn new(proxy: MessageProxy<CrossDeviceEvent>) -> Self {
        Self {
            client: None,
            retry_at: Some(Instant::now()),
            connected_at: None,
            backoff: Backoff::new(FIRST_RETRY, LONGEST_RETRY),
            resync: Resync::default(),
            announced_offline: false,
            proxy,
        }
    }

    pub(super) fn say(&self, event: CrossDeviceEvent) {
        let _ = self.proxy.message(event);
    }

    pub(super) async fn reconnect_when_due(&mut self) {
        if self.client.is_none() && self.retry_at.is_some_and(|due| due <= Instant::now()) {
            self.connect().await;
        }
    }

    /// When to read the device list again, while there is a connection.
    pub(super) fn resync_at(&self) -> Option<Instant> {
        self.resync.due().map(Instant::from_std)
    }

    /// For a click that needs no device, which earns an immediate attempt
    /// instead of the backoff's tail.
    pub(super) async fn connect_now(&mut self) {
        if self.client.is_none() {
            self.connect().await;
        }
    }

    async fn connect(&mut self) {
        self.retry_at = None;
        let connected = timeout(PATIENCE, subscribed_client()).await;
        match connected {
            Ok(Ok((client, devices))) => {
                self.client = Some(client);
                self.connected_at = Some(Instant::now());
                self.resync = Resync::default();
                self.announced_offline = false;
                self.say(CrossDeviceEvent::Online);
                self.say(CrossDeviceEvent::Daemon(Event::DevicesChanged(
                    proto::DevicesChanged { devices },
                )));
            }
            _ => self.lost(),
        }
    }

    /// Drop the client, arm the retry with backoff, say so once per outage.
    pub(super) fn lost(&mut self) {
        self.client = None;
        self.resync = Resync::default();
        let held = self
            .connected_at
            .take()
            .map_or(Duration::ZERO, |since| since.elapsed());
        self.retry_at = Some(Instant::now() + self.backoff.pause_after(held));
        if !self.announced_offline {
            self.announced_offline = true;
            self.say(CrossDeviceEvent::Offline);
        }
    }

    /// One request of the user's, with every failure reported in words. It
    /// never connects: a request that finds no connection was made from a
    /// stale page, and is not carried over to the next one.
    pub(super) async fn call<M>(&mut self, request: &M, failure: &str) -> Option<M::Reply>
    where
        M: MethodMsg<Args = M>,
    {
        let error = match self.exchange(request).await {
            Ok(reply) => return Some(reply),
            Err(IpcError::Remote(refusal)) => format!("{failure}: {}", refusal.message),
            Err(IpcError::Timeout) => NO_ANSWER.to_owned(),
            Err(_) => NOT_RUNNING.to_owned(),
        };
        self.say(CrossDeviceEvent::Error(error));
        None
    }

    /// One read for the page's own upkeep, which fails in silence.
    async fn read<M>(&mut self, request: &M) -> Option<M::Reply>
    where
        M: MethodMsg<Args = M>,
    {
        self.exchange(request).await.ok()
    }

    /// One round trip. A connection that breaks or stays silent is lost.
    async fn exchange<M>(&mut self, request: &M) -> Result<M::Reply, IpcError>
    where
        M: MethodMsg<Args = M>,
    {
        let client = self.client.as_mut().ok_or(IpcError::Disconnected)?;
        let outcome = timeout(PATIENCE, client.call::<M>(request, Vec::new()))
            .await
            .unwrap_or(Err(IpcError::Timeout));
        if !matches!(outcome, Ok(_) | Err(IpcError::Remote(_))) {
            self.lost();
        }
        outcome
    }

    /// Fire-and-forget, and skipped while disconnected: a daemon that went
    /// away took whatever this would have closed with it.
    pub(super) async fn notify<M>(&mut self, message: &M)
    where
        M: MethodMsg<Args = M>,
    {
        let Some(client) = self.client.as_mut() else {
            return;
        };
        if client.notify::<M>(message, Vec::new()).await.is_err() {
            self.lost();
        }
    }

    pub(super) async fn read_devices(&mut self) {
        if let Some(devices) = self.read(&proto::devices {}).await {
            self.say(CrossDeviceEvent::Daemon(Event::DevicesChanged(
                proto::DevicesChanged { devices },
            )));
        }
    }

    /// Read everything the page shows again, in case an event was dropped
    /// without a trace.
    pub(super) async fn resync(&mut self) {
        self.resync.start();
        if let Some(devices) = self.read(&proto::devices {}).await {
            self.say(CrossDeviceEvent::Reread(devices));
        }
    }

    pub(super) async fn read_features(&mut self, id: DeviceId) {
        if let Some(allowed) = self.read(&proto::features { id }).await {
            self.say(CrossDeviceEvent::Features { id, allowed });
        }
    }

    pub(super) async fn read_hotspot(&mut self, link: LinkId) {
        let topic = proto::state {
            id: link.device(),
            topic: Topic::Hotspot,
        };
        if let Some(document) = self.read(&topic).await {
            self.say(CrossDeviceEvent::Hotspot {
                link,
                enabled: hotspot_topic(document.as_deref()),
            });
        }
    }

    /// Hand every queued push to the page in the order it was sent, and
    /// notice a closed socket.
    pub(super) fn forward_events(&mut self) {
        let Some(client) = self.client.as_mut() else {
            return;
        };
        while let Some(message) = client.client_mut().next_event_raw() {
            self.resync.heard_event(std::time::Instant::now());
            if let Some(event) = decode_event(&message) {
                let _ = self.proxy.message(CrossDeviceEvent::Daemon(event));
            }
        }
        if client.client().is_closed() {
            self.lost();
        }
    }
}

/// A client that could miss a push is not yet a client, so connecting,
/// subscribing and the first listing are one step.
async fn subscribed_client() -> Result<(AsyncClient, Vec<DeviceInfo>), IpcError> {
    let mut client = AsyncClient::connect(proto::SERVICE)?;
    client.subscribe::<proto::DevicesChanged>().await?;
    client.subscribe::<proto::DeviceConnected>().await?;
    client.subscribe::<proto::FeatureChanged>().await?;
    client.subscribe::<proto::FeatureFailed>().await?;
    client.subscribe::<proto::BatteryChanged>().await?;
    client.subscribe::<proto::HotspotChanged>().await?;
    client.subscribe::<proto::PairingRequest>().await?;
    client.subscribe::<proto::PairingResult>().await?;
    let devices = client
        .call::<proto::devices>(&proto::devices {}, Vec::new())
        .await?;
    Ok((client, devices))
}
