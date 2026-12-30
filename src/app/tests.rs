//! The whole window, driven headlessly: no config files, no NetworkManager,
//! no daemons — a defaults store, optionally populated as if every backend had
//! spoken.

use std::cell::Cell;
use std::rc::Rc;

use crownos_audio::{AudioCommand, CommandReceiver, command_channel};
use crowntest::{Role, TestApp, role, text};
use crownui::prelude::{Cx, component};
use futures_util::FutureExt;

use super::fixtures::{
    populate, sample_mixer, show_low_battery, show_restart_required, show_rolled_back,
};
use super::root::shell;
use crate::net::mixer::{self, MixerProblem, MixerSnapshot, MixerState};
use crate::net::outputs::{Confirmation, InfoState, Mode, Monitor, Transform};
use crate::net::updates::{ApplyStep, DownloadStatus, InProgress};
use crate::pages;
use crate::state::Store;

const WIDTH: f32 = 1040.0;
const HEIGHT: f32 = 720.0;

fn window(ordinal: usize, live: bool) -> TestApp {
    TestApp::with_size(
        component(move |cx| {
            let store = Store::defaults(cx);
            if live {
                populate(cx, store);
            }
            shell(cx, store, ordinal)
        }),
        WIDTH,
        HEIGHT,
    )
}

fn ordinal_of(title: &str) -> usize {
    pages::all_pages()
        .position(|page| page.title == title)
        .unwrap_or_else(|| panic!("{title} is registered"))
}

/// Each page has to assemble in the state it shows before any backend has
/// spoken, and open the way a user opens it.
#[test]
fn every_page_opens_from_the_sidebar() {
    let mut app = window(pages::DEFAULT_PAGE, false);
    for page in pages::all_pages() {
        app.click(role(Role::MenuItem).name(page.title));
        app.settle();
        assert!(
            app.exists(role(Role::ScrollView).name(page.title)),
            "{} did not open:\n{}",
            page.title,
            app.semantics_snapshot()
        );
    }
}

#[test]
fn every_page_builds_with_every_backend_populated() {
    for page in pages::all_pages() {
        let mut app = window(ordinal_of(page.title), true);
        app.settle();
        assert!(app.exists(role(Role::ScrollView).name(page.title)));
    }
}

/// A secured network grows a password field in its own row, and Join does
/// not arm until the key is one NetworkManager would accept.
#[test]
fn joining_a_secured_network_asks_for_a_password_first() {
    let mut app = window(ordinal_of("Wi-Fi"), true);
    let field = || role(Role::TextField).name("Password for Café");
    assert!(!app.exists(field()));

    app.click(role(Role::Button).name("Join Café"));
    assert!(app.exists(field()), "the prompt opens in the row");
    assert!(
        !app.exists(role(Role::Button).name("Join Café")),
        "the row's own Join steps aside"
    );
    assert!(app.find(role(Role::Button).name("Join")).states.disabled);

    // Secure fields refuse agent typing, so this types the way a person does.
    app.click(field());
    press(&mut app, "hunter");
    assert!(
        app.find(role(Role::Button).name("Join")).states.disabled,
        "six bytes is too short"
    );
    press(&mut app, "22");
    assert!(!app.find(role(Role::Button).name("Join")).states.disabled);

    app.click(role(Role::Button).name("Join"));
    assert!(!app.exists(field()), "submitting closes the prompt");
}

#[test]
fn searching_opens_the_picked_page_and_clears_the_bar() {
    let mut app = window(pages::DEFAULT_PAGE, false);
    let bar = || role(Role::SearchField).name("Search settings");
    app.click(bar());
    press(&mut app, "lock");
    app.settle();
    app.click(role(Role::ListItem).name("Lock Screen"));
    app.settle();
    assert!(app.exists(role(Role::ScrollView).name("Lock Screen")));
    assert_eq!(app.find(bar()).value.as_deref(), Some(""));
}

#[test]
fn enter_opens_the_first_match() {
    let mut app = window(pages::DEFAULT_PAGE, false);
    app.click(role(Role::SearchField));
    press(&mut app, "battery");
    app.press_key("Enter");
    app.settle();
    assert!(app.exists(role(Role::ScrollView).name("Battery & Power")));
}

#[test]
fn a_keyword_finds_the_page_that_holds_it() {
    let mut app = window(pages::DEFAULT_PAGE, false);
    app.click(role(Role::SearchField));
    press(&mut app, "noise");
    app.press_key("Enter");
    app.settle();
    assert!(app.exists(role(Role::ScrollView).name("AI Enhancements")));
}

fn press(app: &mut TestApp, keys: &str) {
    for key in keys.chars() {
        app.press_key(&key.to_string());
    }
}

#[test]
fn details_expand_and_collapse_inline() {
    let mut app = window(ordinal_of("Wi-Fi"), true);
    assert!(!app.exists(role(Role::Button).name("Disconnect")));
    app.click(role(Role::Button).name("Details…"));
    assert!(app.exists(role(Role::Button).name("Disconnect")));
    app.click(role(Role::Button).name("Hide Details"));
    assert!(!app.exists(role(Role::Button).name("Disconnect")));
}

#[test]
fn appearance_has_three_shared_sliders() {
    let mut app = window(ordinal_of("Appearance"), true);
    app.settle();
    assert_eq!(app.count(role(Role::Slider)), 3);
    for label in ["Blur", "Transparency", "Frost"] {
        assert!(app.exists(role(Role::Slider).name(label)));
    }
    assert!(app.exists(role(Role::Button).name("wallpaper-0")));
}

/// Thumbnails are GPU memory spent on a grid the user may rarely look at:
/// leaving the picker hands every one back to the renderer.
#[test]
fn leaving_the_picker_frees_every_thumbnail() {
    let mut app = window(ordinal_of("Appearance"), true);
    app.settle();
    let uploaded = app.inline().renderer().image_count();
    assert!(uploaded > 0, "the gallery's thumbnails are on the GPU");

    app.click(role(Role::MenuItem).name("Display"));
    app.settle();
    assert_eq!(app.inline().renderer().image_count(), 0);
}

/// An enabled plugin that declares settings grows a sidebar row of its own,
/// and its page draws every declared field.
#[test]
fn plugin_settings_get_their_own_sidebar_page() {
    let mut app = window(pages::DEFAULT_PAGE, false);
    assert!(!app.exists(role(Role::MenuItem).name("Weather")));

    let mut app = window(pages::DEFAULT_PAGE, true);
    app.settle();
    app.click(role(Role::MenuItem).name("Weather"));
    app.settle();
    assert!(
        app.exists(role(Role::ScrollView).name("Weather")),
        "the plugin page did not open:\n{}",
        app.semantics_snapshot()
    );
    assert!(app.exists(role(Role::Switch).name("Use Celsius")));
    assert!(app.exists(role(Role::Slider).name("Refresh every")));
    assert!(
        app.exists(text("30 min")),
        "the stored value, not the default"
    );
    assert!(app.exists(role(Role::ComboBox).name("Icon color")));
    assert!(app.exists(role(Role::TextField).name("API key")));
    assert!(app.exists(role(Role::TextField).name("Icon pack")));
}

/// `--plugin <id>` opens the Plugins & Themes page on that entity.
#[test]
fn a_plugin_detail_groups_its_capabilities_by_level() {
    let mut app = TestApp::with_size(
        component(|cx| {
            let store = Store::defaults(cx);
            store
                .plugins
                .update(cx, |plugins| plugins.open("broken".to_owned()));
            populate(cx, store);
            shell(cx, store, pages::plugins_ordinal())
        }),
        WIDTH,
        HEIGHT,
    );
    app.settle();
    assert!(
        app.exists(role(Role::Button).name("All Plugins & Themes")),
        "{}",
        app.semantics_snapshot()
    );
    assert!(app.exists(text("panicked three times")));
    assert!(app.exists(role(Role::Group).name("Permission for Use net")));
    assert!(app.exists(role(Role::Group).name("Permission for Use exec")));
    assert!(
        !app.exists(role(Role::Group).name("Permission for Use timer")),
        "a safe capability is granted, not asked"
    );
    assert!(app.exists(text("attempt to index a nil value")));

    app.click(role(Role::Button).name("All Plugins & Themes"));
    app.settle();
    assert!(app.exists(role(Role::Switch).name("Enable Weather")));
    assert!(app.exists(role(Role::Button).name("Use Stock look")));
}

#[test]
fn a_missing_plugin_daemon_reads_as_a_calm_notice() {
    let mut app = TestApp::with_size(
        component(|cx| {
            let store = Store::defaults(cx);
            store.plugins.update(cx, |plugins| {
                plugins.link = crate::net::plugins::Link::Offline
            });
            shell(cx, store, pages::plugins_ordinal())
        }),
        WIDTH,
        HEIGHT,
    );
    app.settle();
    assert!(app.exists(text("Plugins aren't running")));
}

/// The enhancement belongs to the system-wide microphone, so it waits for
/// that to be switched on; the hardware choice applies to every stream.
#[test]
fn the_enhancement_waits_for_the_all_apps_switch() {
    let mut app = window(ordinal_of("AI Enhancements"), false);
    app.settle();
    let all_apps = role(Role::Switch).name("Enhance microphone for all apps");
    assert_eq!(app.find(all_apps).states.checked, Some(false));
    assert!(
        app.find(role(Role::ComboBox).name("Noise suppression"))
            .states
            .disabled
    );
    assert!(
        !app.find(role(Role::ComboBox).name("Automatic"))
            .states
            .disabled
    );
    assert!(app.exists(text("Checking…")));
}

#[test]
fn the_voice_status_names_the_backend_or_stays_calm_without_one() {
    let mut app = window(ordinal_of("AI Enhancements"), true);
    app.settle();
    assert!(app.exists(text("cpu: Ryzen 7 7840U")));

    let mut app = TestApp::with_size(
        component(|cx| {
            let store = Store::defaults(cx);
            store.voice.update(cx, |voice| {
                voice.service = crate::net::voice::VoiceService::NotInstalled;
            });
            shell(cx, store, ordinal_of("AI Enhancements"))
        }),
        WIDTH,
        HEIGHT,
    );
    app.settle();
    assert!(app.exists(text("Not installed")));
    assert!(!app.exists(role(Role::Dialog)));
}

/// The Sound page over the sample machine, with the commands that it sends.
struct SoundPage {
    app: TestApp,
    store: Store,
    commands: CommandReceiver,
}

impl SoundPage {
    fn open() -> Self {
        let (sender, commands) = command_channel();
        let opened = Rc::new(Cell::new(None));
        let store = opened.clone();
        let mut app = TestApp::with_size(
            component(move |cx| {
                let store = Store::defaults(cx);
                store.mixer.set(cx, MixerState::sending_to(sender.clone()));
                populate(cx, store);
                opened.set(Some(store));
                shell(cx, store, ordinal_of("Sound"))
            }),
            WIDTH,
            HEIGHT,
        );
        app.settle();
        let Some(store) = store.get() else {
            panic!("the page did not open");
        };
        Self {
            app,
            store,
            commands,
        }
    }

    fn sent(&mut self) -> Vec<AudioCommand> {
        self.commands
            .next_batch()
            .now_or_never()
            .flatten()
            .unwrap_or_default()
    }

    /// The mixer publishes `change` of what it published before.
    fn publish(&mut self, change: impl FnOnce(&mut MixerSnapshot)) {
        let mut snapshot = sample_mixer();
        change(&mut snapshot);
        mixer::show(self.app.ui().cx(), self.store.mixer, snapshot);
        self.app.settle();
    }

    fn is_disabled(&mut self, control: Role, name: &str) -> bool {
        self.app.find(role(control).name(name)).states.disabled
    }

    fn is_muted(&mut self, name: &str) -> bool {
        self.app.find(role(Role::Switch).name(name)).states.checked == Some(true)
    }
}

#[test]
fn the_sound_page_shows_the_mixer_and_changes_nothing_by_itself() {
    let mut page = SoundPage::open();
    for name in ["Output volume", "Input volume"] {
        assert!(page.app.exists(role(Role::Slider).name(name)), "{name}");
    }
    page.publish(|snapshot| {
        snapshot.output.percent = 12.0;
        snapshot.input.muted = true;
        snapshot.output.selected = Some(1);
    });
    assert!(page.is_muted("Mute input"));
    assert_eq!(page.sent(), []);
}

/// The bar can boost an output above the end of this page's slider.
#[test]
fn a_boosted_level_is_not_turned_down_by_opening_the_page() {
    let mut page = SoundPage::open();
    page.publish(|snapshot| snapshot.output.percent = 140.0);
    assert_eq!(page.sent(), []);
}

#[test]
fn muting_the_input_reaches_the_selected_microphone() {
    let mut page = SoundPage::open();
    page.app.click(role(Role::Switch).name("Mute input"));
    page.app.settle();
    assert_eq!(
        page.sent(),
        [AudioCommand::SetDeviceMuted {
            name: "alsa_input.pci-analog".to_owned(),
            muted: true,
        }]
    );
    assert!(page.is_disabled(Role::Slider, "Input volume"));
    assert!(!page.is_disabled(Role::Slider, "Output volume"));
}

#[test]
fn a_sound_device_is_chosen_by_its_node_name() {
    let mut page = SoundPage::open();
    page.app.click(role(Role::ComboBox).name("Output device"));
    page.app.settle();
    page.app
        .click(role(Role::ListItem).name("Bluetooth Headphones"));
    page.app.settle();
    assert_eq!(
        page.sent(),
        [AudioCommand::SetDefaultOutput(
            "bluez_output.headphones".to_owned()
        )]
    );
}

/// The mixer took the change, and then reports the same state as before it.
#[test]
fn a_change_without_effect_goes_back_although_the_mixer_never_moved() {
    let mut page = SoundPage::open();
    page.app.click(role(Role::Switch).name("Mute output"));
    page.app.settle();
    assert!(page.is_muted("Mute output"));
    page.publish(|_| ());
    assert!(!page.is_muted("Mute output"));
    assert_eq!(page.sent().len(), 1, "going back sends nothing");
}

#[test]
fn a_change_that_the_mixer_does_not_take_goes_back() {
    let mut page = SoundPage::open();
    page.commands = command_channel().1;
    page.app.click(role(Role::Switch).name("Mute output"));
    page.app.settle();
    assert!(!page.is_muted("Mute output"));
    assert!(
        page.app
            .semantics_snapshot()
            .contains("sound service is not running")
    );
}

/// Headphones take over while the user drags the level of the speakers. The
/// rest of the drag must not reach the headphones.
#[test]
fn a_drag_does_not_move_on_to_the_next_device() {
    let mut page = SoundPage::open();
    let slider = page
        .app
        .find(role(Role::Slider).name("Output volume"))
        .bounds;
    let y = slider.center().y;
    page.app.pointer_down(slider.center().x, y);
    page.app.pointer_move(slider.center().x + 40.0, y);
    let sent = page.sent();
    assert!(
        matches!(
            sent.as_slice(),
            [AudioCommand::SetDeviceVolume { name, .. }] if name == "alsa_output.pci-analog"
        ),
        "{sent:?}"
    );

    page.publish(|snapshot| {
        snapshot.output.selected = Some(1);
        snapshot.output.percent = 10.0;
    });
    page.app.pointer_move(slider.center().x + 90.0, y);
    page.app.pointer_up(slider.center().x + 90.0, y);
    page.app.settle();
    assert_eq!(page.sent(), []);
}

#[test]
fn a_lost_sound_server_disables_the_controls_and_sends_nothing() {
    let mut page = SoundPage::open();
    page.publish(|snapshot| {
        *snapshot = MixerSnapshot {
            problem: Some(MixerProblem::NoServer),
            ..MixerSnapshot::default()
        };
    });
    for (control, name) in [
        (Role::Slider, "Output volume"),
        (Role::Switch, "Mute output"),
        (Role::ComboBox, "Output device"),
        (Role::Slider, "Input volume"),
        (Role::Switch, "Mute input"),
        (Role::ComboBox, "Input device"),
    ] {
        assert!(page.is_disabled(control, name), "{name}");
    }
    assert_eq!(page.sent(), []);

    page.publish(|_| ());
    assert!(!page.is_disabled(Role::Slider, "Output volume"));
    assert_eq!(page.sent(), []);
}

#[test]
fn the_microphone_picker_lists_pipewire_sources_by_description() {
    let mut app = window(ordinal_of("Input"), true);
    app.settle();
    assert!(
        app.exists(role(Role::ComboBox).name("Automatic (Built-in Audio)")),
        "{}",
        app.semantics_snapshot()
    );
}

#[test]
fn the_dictation_card_offers_nemotron_and_parakeet_models() {
    let mut app = window(ordinal_of("Input"), true);
    app.settle();

    let model = app.find(role(Role::ComboBox).name("Speech model"));
    assert_eq!(model.value.as_deref(), Some("Nemotron 0.6B (Default)"));
    assert!(!model.states.disabled);
    assert!(app.exists(text(
        "Nemotron (default) punctuates and capitalizes English; Parakeet is lighter on CPU and outputs lowercase without punctuation"
    )));

    app.click(role(Role::ComboBox).name("Speech model"))
        .settle();
    app.click(role(Role::ListItem).name("Parakeet 120M (Lightweight)"))
        .settle();
    assert_eq!(
        app.find(role(Role::ComboBox).name("Speech model"))
            .value
            .as_deref(),
        Some("Parakeet 120M (Lightweight)")
    );
}

/// Renders every page through Impeller's offscreen GLES target into
/// `$CROWNSETTINGS_RENDER_DIR/<ordinal>.png` (and, with every backend
/// populated, `<ordinal>-live.png`), for looking at.
#[test]
#[ignore = "needs a GPU; writes PNGs for manual inspection"]
fn render_every_page() {
    use crownui::prelude::Size;

    let Some(dir) = std::env::var_os("CROWNSETTINGS_RENDER_DIR") else {
        return;
    };
    let size = Size::new(WIDTH, 1400.0);
    let only = std::env::var("CROWNSETTINGS_RENDER_PAGE")
        .ok()
        .map(|title| ordinal_of(&title));
    let shots = (0..pages::all_pages().count())
        .filter(|ordinal| only.is_none_or(|only| only == *ordinal))
        .flat_map(|ordinal| [(ordinal, false), (ordinal, true)]);
    for (ordinal, live) in shots {
        let root = component(move |cx| {
            let store = Store::defaults(cx);
            if live {
                populate(cx, store);
                store.wifi.update(cx, |wifi| {
                    wifi.prompt = Some("Café".to_owned());
                    wifi.details_open = true;
                });
            }
            shell(cx, store, ordinal)
        });
        let name = if live {
            format!("{ordinal}-live.png")
        } else {
            format!("{ordinal}.png")
        };
        write_png(root, size, &std::path::Path::new(&dir).join(name));
    }
}

/// Renders the System Updates page in each state of the update hardening
/// into `$CROWNSETTINGS_RENDER_DIR/updates-<state>.png`. Impeller crashes on
/// the second offscreen target of a process: set `CROWNSETTINGS_RENDER_STATE`
/// to render one state for each run.
#[test]
#[ignore = "needs a GPU; writes PNGs for manual inspection"]
fn render_update_states() {
    use crownui::prelude::Size;

    let Some(dir) = std::env::var_os("CROWNSETTINGS_RENDER_DIR") else {
        return;
    };
    let only = std::env::var("CROWNSETTINGS_RENDER_STATE").ok();
    for (name, show) in update_states() {
        if only.as_deref().is_some_and(|only| only != name) {
            continue;
        }
        write_png(
            updates_root(show),
            Size::new(WIDTH, 1000.0),
            &std::path::Path::new(&dir).join(format!("updates-{name}.png")),
        );
    }
}

fn write_png(
    root: impl crownui::prelude::View + 'static,
    size: crownui::prelude::Size,
    path: &std::path::Path,
) {
    use crownui::ext::{InlineApp, TextSystem};
    use crownui::kit::{INTER_FAMILY, inter_font};
    use impeller::{ImpellerBackend, Offscreen};
    use taffy_layout::TaffyEngine;

    let surface = Offscreen {
        width: size.width as u32,
        height: size.height as u32,
        scale: 1.0,
    };
    let mut app = InlineApp::<ImpellerBackend, TaffyEngine>::with_surface(
        root,
        TaffyEngine::new(),
        size,
        1.0,
        &surface,
    )
    .expect("an offscreen renderer");
    app.text_cache()
        .system_mut()
        .register_font(inter_font().to_vec(), Some(INTER_FAMILY))
        .expect("Inter registers");
    app.settle().expect("a frame renders");
    let pixels = app.renderer_mut().read_pixels().expect("pixels read back");
    let png = impeller::encode_png(&pixels).expect("PNG encodes");
    std::fs::write(path, png).expect("PNG written");
}

type ShowUpdateState = fn(&mut Cx, Store);

fn update_states() -> [(&'static str, ShowUpdateState); 4] {
    [
        ("restart-after-update", |_, _| {}),
        ("restart-required", show_restart_required),
        ("rolled-back", show_rolled_back),
        ("low-battery", show_low_battery),
    ]
}

fn updates_root(show: ShowUpdateState) -> impl crownui::prelude::View {
    component(move |cx| {
        let store = Store::defaults(cx);
        populate(cx, store);
        show(cx, store);
        shell(cx, store, ordinal_of("System Updates"))
    })
}

fn updates_window(show: ShowUpdateState) -> TestApp {
    let mut app = TestApp::with_size(updates_root(show), WIDTH, 1000.0);
    app.settle();
    app
}

/// The restart is visible before Apply, with the packages that cause it.
#[test]
fn the_restart_an_update_needs_shows_before_apply() {
    let mut app = updates_window(|_, _| {});
    assert!(
        app.exists(role(Role::Text).name("After the update: Restart computer. It updates linux."))
    );
}

/// An old daemon asks for a restart of the computer, not for a retry.
#[test]
fn an_old_daemon_asks_for_a_restart_of_the_computer() {
    let mut app = updates_window(show_restart_required);
    assert!(app.exists(role(Role::Text).name("Restart the computer to finish the update.")));
    assert!(app.exists(role(Role::Button).name("Restart computer")));
    assert!(!app.exists(role(Role::Text).name("The update service is not running")));
    assert!(!app.exists(role(Role::Button).name("Update now")));
}

/// A rollback holds the failed release until the user tries it again.
#[test]
fn a_rollback_holds_the_failed_release() {
    let mut app = updates_window(show_rolled_back);
    assert!(app.exists(role(Role::Text).name("You went back to 0.4.0")));
    assert!(app.exists(
        role(Role::Text).name("The update to 0.4.1 is held until you choose to try again.")
    ));
    assert!(app.exists(role(Role::Button).name("Try 0.4.1 again")));
    assert!(!app.exists(role(Role::Button).name("Update now")));
}

/// A low battery shows its message in the notes card and in the failure card,
/// where an apply can start too. It disables nothing.
#[test]
fn a_low_battery_message_shows_where_the_user_clicked() {
    let mut app = updates_window(show_low_battery);
    assert_eq!(
        app.count(
            role(Role::Text).name("The battery is at 18 %. Connect the charger, then update.")
        ),
        2
    );
    assert!(
        !app.find(role(Role::Button).name("Update now"))
            .states
            .disabled
    );
}

/// The next release brings its notes and verbs, a failure its way back, and
/// a session restart says what closes.
#[test]
fn system_updates_show_the_next_release_and_the_way_back() {
    let mut app = window(ordinal_of("System Updates"), true);
    app.settle();
    for line in [
        "CrownOS 0.4.0",
        "What's new in 0.4.1",
        "Highlights",
        "A new dock",
        "The update did not finish",
        #[cfg(target_arch = "aarch64")]
        "To go back, hold Space while the computer starts and choose the previous CrownOS 0.4.0 entry (crownos-rollback.efi).",
        #[cfg(not(target_arch = "aarch64"))]
        "To go back, hold Space while the computer starts and choose Rollback to CrownOS 0.4.0.",
    ] {
        assert!(
            app.exists(role(Role::Text).name(line)),
            "{line:?} is missing:\n{}",
            app.semantics_snapshot()
        );
    }
    assert!(app.exists(role(Role::Button).name("Download")));
    assert!(
        !app.find(role(Role::Button).name("Update now"))
            .states
            .disabled
    );
    assert!(
        !app.find(role(Role::Button).name("Try again"))
            .states
            .disabled
    );

    app.click(role(Role::Button).name("Dismiss"));
    app.settle();
    assert!(!app.exists(role(Role::Text).name("The update did not finish")));
}

/// An interrupted update can only go on: Check waits and says why, and both
/// the notes card and the failure card continue the update.
#[test]
fn an_interrupted_update_offers_only_to_continue() {
    let mut app = TestApp::with_size(
        component(|cx| {
            let store = Store::defaults(cx);
            populate(cx, store);
            store.updates.update(cx, |updates| {
                let Some(snapshot) = updates.snapshot.as_mut() else {
                    return;
                };
                let (Ok(from), Ok(to)) = ("0.4.0".parse(), "0.4.1".parse()) else {
                    return;
                };
                if let Some(next) = snapshot.next.as_mut() {
                    next.download = DownloadStatus::Complete;
                }
                snapshot.in_progress = Some(InProgress {
                    from,
                    to,
                    completed: ApplyStep::Install,
                });
            });
            shell(cx, store, ordinal_of("System Updates"))
        }),
        WIDTH,
        HEIGHT,
    );
    app.settle();
    assert!(
        app.find(role(Role::Button).name("Check for updates"))
            .states
            .disabled
    );
    assert!(app.exists(role(Role::Text).name("Finish the current update first.")));
    assert_eq!(app.count(role(Role::Button).name("Continue update")), 2);
    assert!(!app.exists(role(Role::Button).name("Update now")));
    assert!(!app.exists(role(Role::Button).name("Download")));
}

fn side_by_side() -> Vec<Monitor> {
    ["DP-1", "DP-2"]
        .into_iter()
        .zip([0, 1920])
        .map(|(name, x)| Monitor {
            name: name.to_owned(),
            description: String::new(),
            make: None,
            model: None,
            serial: None,
            enabled: true,
            modes: vec![Mode {
                width: 1920,
                height: 1080,
                refresh: 60_000,
                preferred: true,
            }],
            current_mode: Some(0),
            position: (x, 0),
            scale: 1.0,
            transform: Transform::Normal,
            vrr_capable: false,
            info: InfoState::Unserved,
            brightness: None,
        })
        .collect()
}

fn display_with_two_monitors() -> TestApp {
    TestApp::with_size(
        component(move |cx| {
            let store = Store::defaults(cx);
            store.outputs.update(cx, |outputs| {
                outputs.monitors = side_by_side();
                outputs.reset_drafts();
                outputs.loaded = true;
                outputs.selected = Some("DP-1".to_owned());
            });
            shell(cx, store, ordinal_of("Display"))
        }),
        WIDTH,
        HEIGHT,
    )
}

/// Dragging a monitor on the arrangement selects it and leaves an
/// unapplied change; the page offers Apply.
#[test]
fn dragging_a_monitor_on_the_arrangement_drafts_its_new_place() {
    let mut app = display_with_two_monitors();
    app.settle();
    let arrangement = role(Role::Image)
        .name("Monitor arrangement: drag a monitor to move it, click it to select it");
    let bounds = app.find(arrangement).bounds;
    let right_monitor = (
        bounds.origin.x + bounds.size.width * 0.75,
        bounds.origin.y + bounds.size.height / 2.0,
    );
    assert!(!app.exists(text("Unapplied changes")));
    let badge = app.find(text("Primary")).bounds;
    assert!(
        bounds.contains(badge.origin),
        "the labels sit over the tiles: {badge:?} is outside {bounds:?}"
    );

    app.pointer_down(right_monitor.0, right_monitor.1);
    for step in 1..=10 {
        let travel = step as f32 * 8.0;
        app.pointer_move(right_monitor.0, right_monitor.1 + travel);
    }
    app.pointer_up(right_monitor.0, right_monitor.1 + 80.0);
    app.settle();

    assert!(
        app.exists(text("Unapplied changes")),
        "the drag did not reach the drafts:\n{}",
        app.semantics_snapshot()
    );
    assert!(app.exists(role(Role::Switch).name("Show dock")));
}

/// A remote screen keeps its place on the arrangement but offers no shell
/// surfaces, primary or brightness.
#[test]
fn a_remote_screen_offers_no_shell_surfaces() {
    let mut app = TestApp::with_size(
        component(move |cx| {
            let store = Store::defaults(cx);
            store.outputs.update(cx, |outputs| {
                let mut monitors = side_by_side();
                monitors[1].name = "VIRTUAL-1".to_owned();
                outputs.monitors = monitors;
                outputs.reset_drafts();
                outputs.loaded = true;
                outputs.selected = Some("VIRTUAL-1".to_owned());
            });
            shell(cx, store, ordinal_of("Display"))
        }),
        WIDTH,
        HEIGHT,
    );
    app.settle();
    assert!(!app.exists(role(Role::Switch).name("Show bar")));
    assert!(!app.exists(role(Role::Switch).name("Use as primary")));
}

/// Brightness is per monitor now: the selected monitor's card has the
/// slider, and the page leads with the workspace scope.
#[test]
fn the_selected_monitor_has_its_own_brightness() {
    let mut app = window(ordinal_of("Display"), true);
    app.settle();
    assert!(app.exists(role(Role::Slider).name("Brightness")));
    let scope = app.find(role(Role::ComboBox).name("Workspaces"));
    assert_eq!(scope.value.as_deref(), Some("Each monitor on its own"));
}

/// "Use as primary" acts like a radio button: the primary's switch is on and
/// locked, and switching another monitor on moves the badge there.
#[test]
fn the_primary_moves_and_never_switches_off_in_place() {
    let mut app = display_with_two_monitors();
    app.settle();
    let primary = || role(Role::Switch).name("Use as primary");
    let state = app.find(primary()).states;
    assert!(state.checked == Some(true) && state.disabled, "{state:?}");

    app.click(role(Role::Button).name("Settings"));
    app.settle();
    let state = app.find(primary()).states;
    assert!(state.checked != Some(true) && !state.disabled, "{state:?}");

    app.click(primary());
    app.settle();
    let state = app.find(primary()).states;
    assert!(state.checked == Some(true) && state.disabled, "{state:?}");
}

/// The keep prompt says how long is left, one second at a time.
#[test]
fn the_keep_prompt_counts_down() {
    let outputs_slot = Rc::new(Cell::new(None));
    let slot = Rc::clone(&outputs_slot);
    let mut app = TestApp::with_size(
        component(move |cx| {
            let store = Store::defaults(cx);
            store.outputs.update(cx, |outputs| {
                outputs.monitors = side_by_side();
                outputs.reset_drafts();
                outputs.loaded = true;
                outputs.confirmation = Some(Confirmation::Countdown { seconds_left: 15 });
            });
            slot.set(Some(store.outputs));
            shell(cx, store, ordinal_of("Display"))
        }),
        WIDTH,
        HEIGHT,
    );
    app.settle();
    let prompt = |seconds: &str| {
        text(format!(
            "Keep these display settings? They go back in {seconds}."
        ))
    };
    assert!(
        app.exists(prompt("15 seconds")),
        "{}",
        app.semantics_snapshot()
    );

    let Some(outputs) = outputs_slot.get() else {
        panic!("the page was never built");
    };
    for (seconds_left, shown) in [(14, "14 seconds"), (1, "1 second")] {
        outputs.update(app.ui().cx(), |outputs| {
            outputs.confirmation = Some(Confirmation::Countdown { seconds_left });
        });
        app.settle();
        assert!(app.exists(prompt(shown)), "{}", app.semantics_snapshot());
    }
    assert!(app.exists(role(Role::Button).name("Keep")));
}

#[test]
fn app_access_lists_grants_and_revoking_moves_an_app_to_the_refused_list() {
    let mut app = window(ordinal_of("App Access"), true);
    app.settle();
    let revoke = role(Role::Button).name("Revoke access for crownos-computer-use");
    assert!(app.exists(revoke.clone()), "{}", app.semantics_snapshot());
    assert!(app.exists(role(Role::Button).name("Revoke access for org.example.Notes")));
    assert!(app.exists(role(Role::Button).name("Let scraper ask again")));

    app.click(revoke);
    app.settle();
    assert!(
        app.exists(role(Role::Button).name("Let crownos-computer-use ask again")),
        "{}",
        app.semantics_snapshot()
    );
    assert!(!app.exists(role(Role::Button).name("Revoke access for crownos-computer-use")));
}

#[test]
fn screen_context_lists_the_excluded_apps() {
    let mut app = window(ordinal_of("Screen Context"), false);
    app.settle();
    for app_id in ["org.keepassxc.KeePassXC", "bitwarden"] {
        assert!(
            app.exists(role(Role::Button).name(format!("Remove {app_id}"))),
            "{}",
            app.semantics_snapshot()
        );
    }
}
