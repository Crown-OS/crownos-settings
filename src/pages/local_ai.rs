//! The Local AI page: AI models that run on this computer.
//!
//! Everything on it writes `inference.ron`. crownos-inferenced follows that file live: off,
//! it stops every model. sujad follows it too and starts again with the chosen models, so
//! the assistant model talks with the user and the expert model takes harder questions.
//!
//! The model lists and the status row are the daemon's own answer to `GET /v1/models`.

use crownos_config::schema::inference;
use crownui::kit::icons;
use crownui::prelude::{AnyView, Cx, Runtime, Semantic, bind};

use crate::controls::{NamedOption, auto_name_choice, switch};
use crate::layout::{
    glyph, setting_row_desc, setting_row_icon, settings_card_titled, settings_divider, value_text,
};
use crate::net::inference::{InferenceService, InferenceState, LocalModel};
use crate::pages::{PageDescriptor, page};
use crate::state::Store;
use crate::util::bridge::derived;

const RUN_LOCALLY: &str = "Run AI models on this computer";
const GIB: f64 = (1u64 << 30) as f64;

pub const PAGE: PageDescriptor = PageDescriptor {
    title: "Local AI",
    slug: "local-ai",
    icon: icons::BRAIN_CIRCUIT,
    keywords: &[
        "model",
        "llm",
        "suja",
        "assistant",
        "expert",
        "inference",
        "offline",
        "gpu",
    ],
    build,
};

fn build(cx: &mut Cx, store: Store) -> AnyView {
    store.inference.with_untracked(cx, InferenceState::refresh);
    let off = move || bind(move |runtime: &mut Runtime| !store.get(runtime, inference::Enabled));
    let options = derived(cx, move |runtime| {
        store
            .inference
            .with(runtime, |state| model_options(state.models()))
    });
    // The switch changes from this page or from the file: ask the daemon again either way.
    let mut was_enabled = cx.untrack(|runtime| store.get(runtime, inference::Enabled));
    cx.effect(move |runtime| {
        let enabled = store.get(runtime, inference::Enabled);
        if enabled != was_enabled {
            was_enabled = enabled;
            store
                .inference
                .with_untracked(runtime, InferenceState::refresh_after_change);
        }
    });
    let enabled = switch(cx, store, inference::Enabled).label(RUN_LOCALLY);
    let assistant = auto_name_choice(cx, store, inference::BaseModel, options, |_| {
        "First installed model".to_owned()
    })
    .disabled(off());
    let expert = auto_name_choice(cx, store, inference::ExpertModel, options, |_| {
        "None".to_owned()
    })
    .disabled(off());

    page(
        &PAGE,
        (
            settings_card_titled(
                "Local AI",
                (
                    setting_row_desc(
                        RUN_LOCALLY,
                        "Suja talks with a model on this computer. Off, Suja uses the models in its own settings",
                        enabled,
                    ),
                    settings_divider(),
                    setting_row_icon(
                        glyph(icons::CPU),
                        "Status",
                        value_text(bind(move |runtime| {
                            if !store.get(runtime, inference::Enabled) {
                                return "Off".to_owned();
                            }
                            store
                                .inference
                                .with(runtime, |state| status_label(&state.service))
                        })),
                    ),
                ),
            ),
            settings_card_titled(
                "Models",
                (
                    setting_row_desc(
                        "Assistant model",
                        "The model Suja talks with. A small model answers fastest",
                        assistant,
                    ),
                    settings_divider(),
                    setting_row_desc(
                        "Expert model",
                        "A larger model that Suja asks harder questions. It loads when Suja first needs it",
                        expert,
                    ),
                ),
            ),
        ),
    )
}

/// Each model by its id, with its size on the drive.
fn model_options(models: &[LocalModel]) -> Vec<NamedOption> {
    models
        .iter()
        .map(|model| NamedOption {
            name: model.id.clone(),
            label: format!("{} · {:.1} GB", model.id, model.bytes as f64 / GIB),
        })
        .collect()
}

/// What the status row says: the loaded models, or why there are none.
fn status_label(service: &InferenceService) -> String {
    match service {
        InferenceService::Checking => "Checking…".to_owned(),
        InferenceService::NotInstalled => "Not installed".to_owned(),
        InferenceService::NotRunning => "Not running".to_owned(),
        InferenceService::Running { enabled: false, .. } => "Off".to_owned(),
        InferenceService::Running { models, .. } => {
            let loaded: Vec<&str> = models
                .iter()
                .filter(|model| model.loaded)
                .map(|model| model.id.as_str())
                .collect();
            if loaded.is_empty() {
                "Ready, no model loaded".to_owned()
            } else {
                format!("Running {}", loaded.join(", "))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(id: &str, loaded: bool) -> LocalModel {
        LocalModel {
            id: id.to_owned(),
            bytes: 3 << 30,
            loaded,
        }
    }

    #[test]
    fn the_status_row_names_the_loaded_models_or_says_why_there_are_none() {
        let running = |models| InferenceService::Running {
            enabled: true,
            models,
        };
        assert_eq!(
            status_label(&running(vec![model("qwen", true), model("gemma", false)])),
            "Running qwen"
        );
        assert_eq!(
            status_label(&running(vec![model("qwen", false)])),
            "Ready, no model loaded"
        );
        assert_eq!(
            status_label(&InferenceService::Running {
                enabled: false,
                models: Vec::new()
            }),
            "Off"
        );
        assert_eq!(
            status_label(&InferenceService::NotInstalled),
            "Not installed"
        );
    }

    #[test]
    fn each_option_shows_the_model_size() {
        let options = model_options(&[model("qwen", false)]);
        assert_eq!(
            options.first().map(|option| option.label.as_str()),
            Some("qwen · 3.0 GB")
        );
    }
}
