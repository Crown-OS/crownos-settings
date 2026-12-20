use crownos_config::Key;
use crownos_config::schema::{
    Inference,
    inference::{self, SujaProvider},
};
use crownui::kit::{TextInputOptions, select};
use crownui::prelude::{Cx, Semantic, Signal, View, vstack};

use crate::controls::{NamedOption, Options, choice, field_text};
use crate::layout::{setting_row_desc, settings_card_titled, settings_divider, when};
use crate::net::inference::codex;
use crate::state::Store;
use crate::util::bridge::{bridge, derived};

static PROVIDERS: Options<SujaProvider> = Options::new(&[
    ("Suja default", SujaProvider::Automatic),
    ("Codex", SujaProvider::Codex),
    ("Claude Code", SujaProvider::ClaudeCode),
]);

pub fn card(cx: &mut Cx, store: Store) -> impl View + use<> {
    settings_card_titled(
        "Suja",
        (
            setting_row_desc(
                "Base model provider",
                "Codex and Claude Code can send your transcript and desktop context to their services",
                choice(cx, store, inference::Provider, &PROVIDERS).label("Base model provider"),
            ),
            when(
                move |runtime| store.get(runtime, inference::Provider) == SujaProvider::Codex,
                move |cx| {
                    let models = cx.signal(Vec::new());
                    cx.spawn(codex::models(), move |cx, catalog| {
                        models.set(
                            cx,
                            catalog
                                .into_iter()
                                .map(|model| NamedOption {
                                    name: model.slug,
                                    label: model.display_name,
                                })
                                .collect(),
                        );
                    });
                    model_rows(cx, store, inference::CodexModel, "Codex model", models)
                },
            ),
            when(
                move |runtime| store.get(runtime, inference::Provider) == SujaProvider::ClaudeCode,
                move |cx| {
                    let models = cx.signal(
                        ["Opus", "Sonnet", "Haiku", "Fable"]
                            .into_iter()
                            .map(|name| NamedOption {
                                name: name.to_lowercase(),
                                label: name.to_owned(),
                            })
                            .collect(),
                    );
                    model_rows(
                        cx,
                        store,
                        inference::ClaudeCodeModel,
                        "Claude Code model",
                        models,
                    )
                },
            ),
        ),
    )
}

fn model_rows<K: Key<Section = Inference, Value = Option<String>>>(
    cx: &mut Cx,
    store: Store,
    key: K,
    title: &'static str,
    models: Signal<Vec<NamedOption>>,
) -> impl View + use<K> {
    let labels = derived(cx, move |runtime| {
        models.with(runtime, |models| {
            std::iter::once("CLI default".to_owned())
                .chain(models.iter().map(|model| model.label.clone()))
                .chain(["Custom".to_owned()])
                .collect()
        })
    });
    let custom = cx.signal(false);
    let selected = bridge(
        cx,
        move |runtime| {
            let editing = custom.get(runtime);
            let current = store.get(runtime, key);
            models.with(runtime, |models| {
                Some(match current {
                    _ if editing => models.len() + 1,
                    None => 0,
                    Some(id) => {
                        models
                            .iter()
                            .position(|model| model.name == id)
                            .unwrap_or(models.len())
                            + 1
                    }
                })
            })
        },
        move |runtime, index| {
            let Some(index) = index else { return };
            let model = models.with(runtime, |models| match index {
                0 => Some(None),
                _ => models.get(index - 1).map(|model| Some(model.name.clone())),
            });
            custom.set(runtime, model.is_none());
            if let Some(model) = model {
                store.set(runtime, key, model);
            }
        },
    );
    vstack((
        settings_divider(),
        setting_row_desc(
            title,
            "Requires a signed-in CLI. It uses its own read-only tools instead of Suja’s desktop tools",
            select(labels, selected).label(title),
        ),
        when(
            move |runtime| {
                selected.get(runtime) == models.with(runtime, |models| Some(models.len() + 1))
            },
            move |cx| {
                vstack((
                    settings_divider(),
                    setting_row_desc(
                        "Model ID",
                        "Press Enter to save. Clear the field to use the CLI default",
                        field_text(
                            cx,
                            move |runtime| store.get(runtime, key).unwrap_or_default(),
                            move |runtime, value| {
                                let id = value.trim();
                                store.set(runtime, key, (!id.is_empty()).then(|| id.to_owned()));
                                custom.set(runtime, false);
                            },
                        )
                        .width(220.0)
                        .label("Model ID"),
                    ),
                ))
            },
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crowntest::{Role, TestApp, role};
    use crownui::prelude::component;

    fn choose(app: &mut TestApp, name: &str, option: &str) {
        app.click(role(Role::ComboBox).name(name)).settle();
        app.click(role(Role::ListItem).name(option)).settle();
    }

    #[test]
    fn providers_switch_with_local_ai_off_and_keep_their_model_choices() {
        let mut app = TestApp::with_size(
            component(|cx| {
                let store = Store::defaults(cx);
                card(cx, store)
            }),
            840.0,
            560.0,
        );
        app.settle();
        let provider = "Base model provider";
        let codex = "Codex model";
        let claude = "Claude Code model";
        let field = || role(Role::TextField).name("Model ID");
        choose(&mut app, provider, "Claude Code");
        choose(&mut app, claude, "Sonnet");
        choose(&mut app, provider, "Codex");
        choose(&mut app, codex, "Custom");
        app.click(field())
            .type_text("test-model")
            .press_key("Enter")
            .settle();
        choose(&mut app, provider, "Claude Code");
        assert_eq!(
            app.find(role(Role::ComboBox).name(claude)).value.as_deref(),
            Some("Sonnet")
        );
        choose(&mut app, provider, "Codex");
        assert_eq!(app.find(field()).value.as_deref(), Some("test-model"));
        choose(&mut app, codex, "CLI default");
        assert!(!app.exists(field()));
        choose(&mut app, provider, "Suja default");
        assert!(!app.exists(role(Role::ComboBox).name(codex)));
    }
}
