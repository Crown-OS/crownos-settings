//! The Default Apps page: the app that opens links, folders and each kind of
//! file. One choice sets a whole group of file types.

use crownui::kit::{SelectOptions, icons, select};
use crownui::prelude::{AnyView, Cx, Runtime, Semantic, Signal, View, bind};
use tokio::sync::mpsc::UnboundedSender;

use crate::layout::{
    dismissible_failure, glyph, setting_row_icon_desc, settings_card_titled, settings_divider,
};
use crate::net::default_apps::{
    APPS, AppCategory, CategoryChoices, DefaultApps, FILES, read_default_apps, set_default,
};
use crate::pages::{PageDescriptor, page};
use crate::state::Store;
use crate::util::bridge::{bridge, derived};
use crate::util::worker::mailbox;

const NO_APP: &str = "No installed app opens these";
const NOT_SET: &str = "Not set";

pub const PAGE: PageDescriptor = PageDescriptor {
    title: "Default Apps",
    slug: "default-apps",
    icon: icons::LAYOUT_GRID,
    keywords: &[
        "default",
        "open with",
        "mime",
        "file types",
        "browser",
        "file manager",
        "email",
        "editor",
        "code",
        "images",
        "videos",
        "music",
        "pdf",
    ],
    build,
};

type Requests = UnboundedSender<(&'static AppCategory, String)>;

#[derive(Clone, Copy)]
struct DefaultAppsView {
    apps: Signal<Option<DefaultApps>>,
    applying: Signal<bool>,
}

impl DefaultAppsView {
    fn choices<T>(
        self,
        runtime: &mut Runtime,
        category: &AppCategory,
        read: impl FnOnce(Option<&CategoryChoices>) -> T,
    ) -> T {
        self.apps.with(runtime, |apps| {
            read(apps.as_ref().and_then(|apps| apps.choices(category)))
        })
    }
}

fn build(cx: &mut Cx, _store: Store) -> AnyView {
    let view = DefaultAppsView {
        apps: cx.signal(None),
        applying: cx.signal(false),
    };
    let failure = cx.signal(None);
    cx.spawn(read_default_apps(), move |cx, apps| {
        view.apps.set(cx, Some(apps));
    });
    let requests = mailbox(
        cx,
        move |cx, (category, desktop_id): (&'static AppCategory, String)| {
            view.applying.set(cx, true);
            failure.set(cx, None);
            let applied = async move {
                let outcome = set_default(category, desktop_id).await;
                (read_default_apps().await, outcome)
            };
            cx.spawn(applied, move |cx, (apps, outcome)| {
                view.applying.set(cx, false);
                failure.set(cx, outcome.err().map(|error| format!("{error:#}")));
                view.apps.set(cx, Some(apps));
            });
        },
    );

    page(
        &PAGE,
        (
            settings_card_titled("Apps", category_rows(cx, view, &requests, APPS)),
            settings_card_titled("Files", category_rows(cx, view, &requests, FILES)),
            dismissible_failure(failure),
        ),
    )
}

fn category_rows(
    cx: &mut Cx,
    view: DefaultAppsView,
    requests: &Requests,
    categories: &'static [AppCategory],
) -> Vec<AnyView> {
    let mut rows = Vec::new();
    for category in categories {
        if !rows.is_empty() {
            rows.push(settings_divider().boxed());
        }
        rows.push(category_row(cx, view, requests.clone(), category).boxed());
    }
    rows
}

fn category_row(
    cx: &mut Cx,
    view: DefaultAppsView,
    requests: Requests,
    category: &'static AppCategory,
) -> impl View + use<> {
    let names = derived(cx, move |runtime| {
        view.choices(runtime, category, |choices| {
            choices
                .map(|choices| choices.apps.iter().map(|app| app.name.clone()).collect())
                .unwrap_or_default()
        })
    });
    let selected = bridge(
        cx,
        move |runtime| {
            view.choices(runtime, category, |choices| {
                choices.and_then(|choices| choices.current)
            })
        },
        move |runtime, index: Option<usize>| {
            let chosen = index.and_then(|index| {
                view.choices(runtime, category, |choices| {
                    choices
                        .and_then(|choices| choices.apps.get(index))
                        .map(|app| app.desktop_id.clone())
                })
            });
            if let Some(desktop_id) = chosen {
                let _ = requests.send((category, desktop_id));
            }
        },
    );
    let has_no_app = move |runtime: &mut Runtime| {
        view.choices(runtime, category, |choices| {
            choices.is_some_and(|choices| choices.apps.is_empty())
        })
    };
    setting_row_icon_desc(
        glyph(category.icon),
        category.title,
        bind(move |runtime| {
            let line = if has_no_app(runtime) {
                NO_APP
            } else {
                category.description
            };
            line.to_owned()
        }),
        select(names, selected)
            .placeholder(NOT_SET)
            .disabled(bind(move |runtime| {
                view.applying.get(runtime) || names.with(runtime, Vec::is_empty)
            })),
    )
}
