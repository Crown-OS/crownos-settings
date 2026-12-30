//! A `tokio::sync::watch` channel mirrored into the reactive runtime.

use crownui::prelude::Cx;
use tokio::sync::watch;

/// Hands `show` the `convert` of what `receiver` holds now and of every later
/// value, for as long as the calling component lives and the sender does.
pub fn follow_watch<T, S>(
    cx: &mut Cx,
    receiver: watch::Receiver<T>,
    convert: impl Fn(&T) -> S + Copy + 'static,
    show: impl Fn(&mut Cx, S) + Copy + 'static,
) where
    T: Send + Sync + 'static,
    S: 'static,
{
    let current = convert(&receiver.borrow());
    show(cx, current);
    follow_changes(cx, receiver, convert, show);
}

fn follow_changes<T, S>(
    cx: &mut Cx,
    mut receiver: watch::Receiver<T>,
    convert: impl Fn(&T) -> S + Copy + 'static,
    show: impl Fn(&mut Cx, S) + Copy + 'static,
) where
    T: Send + Sync + 'static,
    S: 'static,
{
    let next_change = async move {
        let open = receiver.changed().await.is_ok();
        (receiver, open)
    };
    cx.spawn(next_change, move |cx, (mut receiver, open)| {
        if open {
            let current = convert(&receiver.borrow_and_update());
            show(cx, current);
            follow_changes(cx, receiver, convert, show);
        }
    });
}
