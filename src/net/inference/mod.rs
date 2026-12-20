//! crownos-inferenced, the daemon that runs AI models on this computer: the models it can
//! serve and the ones it has loaded, for the Local AI page.
//!
//! The voice backend's shape: one [`InferenceCommand`], answered by one `GET /v1/models` on
//! the daemon's socket. The page asks when it opens and after the switch changes. It does
//! not poll, so the page costs nothing while it is closed.

pub mod codex;
mod status;

use crownui::prelude::{Cx, Signal};
use tokio::sync::mpsc::UnboundedSender;

use crate::util::worker::spawn_worker;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InferenceCommand {
    Refresh,
    /// The switch changed: give the daemon time to read the file before asking.
    RefreshAfterChange,
}

/// One model the daemon can serve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalModel {
    pub id: String,
    pub bytes: u64,
    pub loaded: bool,
}

/// What the last question to the daemon found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum InferenceService {
    #[default]
    Checking,
    Running {
        enabled: bool,
        models: Vec<LocalModel>,
    },
    NotRunning,
    NotInstalled,
}

/// The inference half of the app's [`Store`](crate::state::Store).
#[derive(Debug, Default)]
pub struct InferenceState {
    sender: Option<UnboundedSender<InferenceCommand>>,
    pub service: InferenceService,
}

impl InferenceState {
    /// Ask the daemon again. Silent without a worker, as in tests.
    pub fn refresh(&self) {
        self.send(InferenceCommand::Refresh);
    }

    pub fn refresh_after_change(&self) {
        self.send(InferenceCommand::RefreshAfterChange);
    }

    fn send(&self, command: InferenceCommand) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(command);
        }
    }

    /// The models the daemon can serve; none while it does not answer.
    pub fn models(&self) -> &[LocalModel] {
        match &self.service {
            InferenceService::Running { models, .. } => models,
            _ => &[],
        }
    }
}

/// Starts the inference backend for as long as the calling component lives.
pub fn inference_worker(cx: &mut Cx, inference: Signal<InferenceState>) {
    let sender = spawn_worker(cx, status::run, move |cx, service| {
        inference.update(cx, |state| state.service = service);
    });
    inference.update(cx, |state| state.sender = Some(sender));
}
