use std::{cell::Cell, rc::Rc};

use crownos_actions_core::settings::Page;
use crowntest::{Role, TestApp, role};
use crownui::prelude::component;

use super::{Navigation, root::content};
use crate::{activation, pages, state::Store};

#[test]
fn each_public_request_replaces_the_visible_pane_in_one_window() -> anyhow::Result<()> {
    let handle = Rc::new(Cell::new(None));
    let mounted = handle.clone();
    let mut app = TestApp::with_size(
        component(move |cx| {
            let store = Store::defaults(cx);
            let navigation = Navigation::new(cx, store, pages::DEFAULT_PAGE);
            mounted.set(Some(navigation));
            content(cx, store, navigation)
        }),
        1040.0,
        720.0,
    );
    app.settle();
    let navigation = handle
        .get()
        .ok_or_else(|| anyhow::anyhow!("missing navigation"))?;
    for page in Page::ALL {
        activation::show(app.ui().cx(), navigation, page);
        app.settle();
        let title = pages::all_pages()
            .find(|entry| entry.slug == page.slug())
            .ok_or_else(|| anyhow::anyhow!("unregistered page {page:?}"))?
            .title;
        assert!(app.exists(role(Role::ScrollView).name(title)), "{page:?}");
    }
    Ok(())
}
