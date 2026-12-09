//! The AI Enhancements page: AI effects for the microphone and the camera.
//!
//! The Microphone and Processing cards write `voice.ron`, which crown-voiced follows
//! live. With the switch on, the daemon puts an enhanced copy of the
//! microphone in place as the system default source, so an app that opens the
//! default input is enhanced without knowing it.
//!
//! The status row is the daemon's own answer to `status()`. Asking is also
//! what socket-activates it, which is why the page asks again the moment the
//! switch goes on: the enhanced microphone should exist before the user goes
//! looking for it.
//!
//! The Video card writes the effects in `camera.ron`, which the Camera app
//! applies to its preview, photos and recordings.

use crownos_config::schema::{BackgroundEffect, VoiceBackend, VoiceEnhancement, camera, voice};
use crownui::kit::icons;
use crownui::prelude::{AnyView, Cx, Semantic, View, bind};

use crate::controls::{Options, choice, fraction_slider, switch, switch_then};
use crate::layout::{
    glyph, setting_row_desc, setting_row_icon, settings_card_titled, settings_divider, value_text,
};
use crate::net::voice::{VoiceService, VoiceState};
use crate::pages::{PageDescriptor, page};
use crate::state::Store;

const ENHANCE_ALL_APPS: &str = "Enhance microphone for all apps";

static ENHANCEMENTS: Options<VoiceEnhancement> = Options::new(&[
    ("Off", VoiceEnhancement::Off),
    ("Light", VoiceEnhancement::Light),
    ("Noise suppression", VoiceEnhancement::NoiseSuppression),
    ("Studio voice", VoiceEnhancement::StudioVoice),
]);

static BACKGROUNDS: Options<BackgroundEffect> = Options::new(&[
    ("Off", BackgroundEffect::None),
    ("Blur", BackgroundEffect::Blur),
    ("Replace with an image", BackgroundEffect::Replace),
]);

static BACKENDS: Options<VoiceBackend> = Options::new(&[
    ("Automatic", VoiceBackend::Automatic),
    ("CPU only", VoiceBackend::Cpu),
]);

pub const PAGE: PageDescriptor = PageDescriptor {
    title: "AI Enhancements",
    slug: "ai-enhancements",
    icon: icons::SPARKLES,
    keywords: &[
        "voice",
        "noise",
        "microphone",
        "enhance",
        "video",
        "camera",
        "background",
        "blur",
        "framing",
    ],
    build,
};

fn build(cx: &mut Cx, store: Store) -> AnyView {
    store.voice.with_untracked(cx, VoiceState::refresh);
    let not_enhancing = bind(move |runtime| !store.get(runtime, voice::EnhanceAllApps));
    let enhance_all_apps = switch_then(cx, store, voice::EnhanceAllApps, move |runtime, on| {
        if on {
            store.voice.with_untracked(runtime, VoiceState::refresh);
        }
    })
    .label(ENHANCE_ALL_APPS);

    page(
        &PAGE,
        (
            settings_card_titled(
                "Microphone",
                (
                    setting_row_desc(
                        ENHANCE_ALL_APPS,
                        "Apps that record from the default microphone hear the enhanced voice",
                        enhance_all_apps,
                    ),
                    settings_divider(),
                    setting_row_icon(
                        glyph(icons::WAND_SPARKLES),
                        "Enhancement",
                        choice(cx, store, voice::AllAppsEnhancement, &ENHANCEMENTS)
                            .disabled(not_enhancing),
                    ),
                ),
            ),
            video_card(cx, store),
            settings_card_titled(
                "Processing",
                (
                    setting_row_desc(
                        "Processing hardware",
                        "Automatic picks the best this machine can run",
                        choice(cx, store, voice::Backend, &BACKENDS),
                    ),
                    settings_divider(),
                    setting_row_icon(
                        glyph(icons::CPU),
                        "Running on",
                        value_text(bind(move |runtime| {
                            store
                                .voice
                                .with(runtime, |voice| service_label(&voice.service))
                        })),
                    ),
                ),
            ),
        ),
    )
}

fn video_card(cx: &mut Cx, store: Store) -> impl View + use<> {
    let not_blurred =
        bind(move |runtime| store.get(runtime, camera::Background) != BackgroundEffect::Blur);
    settings_card_titled(
        "Video",
        (
            setting_row_desc(
                "Background",
                "Pick the image for Replace in the Camera app",
                choice(cx, store, camera::Background, &BACKGROUNDS),
            ),
            settings_divider(),
            setting_row_desc(
                "Blur strength",
                "How much the background is blurred",
                fraction_slider(cx, store, camera::BlurStrength)
                    .label("Background blur strength")
                    .disabled(not_blurred),
            ),
            settings_divider(),
            setting_row_desc(
                "Enhance video",
                "Removes noise and compression artifacts, and corrects low light",
                switch(cx, store, camera::Enhance).label("Enhance video"),
            ),
            settings_divider(),
            setting_row_desc(
                "Super resolution",
                "Makes the picture sharper with more detail",
                switch(cx, store, camera::SuperResolution).label("Super resolution"),
            ),
            settings_divider(),
            setting_row_desc(
                "Auto framing",
                "Keeps you in the centre of the picture as you move",
                switch(cx, store, camera::AutoFrame).label("Auto framing"),
            ),
        ),
    )
}

/// What the status row says: the backend in use, or why there is none.
fn service_label(service: &VoiceService) -> String {
    match service {
        VoiceService::Checking => "Checking…".to_owned(),
        VoiceService::Running {
            backend: Some(backend),
        } => backend.clone(),
        VoiceService::Running { backend: None } => "No backend available".to_owned(),
        VoiceService::NotRunning => "Not running".to_owned(),
        VoiceService::NotInstalled => "Not installed".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_row_names_the_backend_or_says_why_there_is_none() {
        let running = |backend: Option<&str>| VoiceService::Running {
            backend: backend.map(str::to_owned),
        };
        assert_eq!(
            service_label(&running(Some("cpu: Ryzen 7 7840U"))),
            "cpu: Ryzen 7 7840U"
        );
        assert_eq!(service_label(&running(None)), "No backend available");
        assert_eq!(service_label(&VoiceService::NotRunning), "Not running");
        assert_eq!(service_label(&VoiceService::NotInstalled), "Not installed");
    }
}
