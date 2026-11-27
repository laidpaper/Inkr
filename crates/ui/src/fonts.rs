//! Bundled fonts: Inter (UI) and Newsreader (editorial text), both SIL OFL 1.1 — licences are
//! next to the files in `assets/fonts/`. Variable fonts, so one file per family covers every
//! weight.

use std::borrow::Cow;

use gpui::App;

static INTER: &[u8] = include_bytes!("../../../assets/fonts/Inter-Variable.ttf");
static NEWSREADER: &[u8] = include_bytes!("../../../assets/fonts/Newsreader-Variable.ttf");

/// Registers the bundled fonts with GPUI. Call before opening any window.
pub fn load(cx: &mut App) {
    let result = cx
        .text_system()
        .add_fonts(vec![Cow::Borrowed(INTER), Cow::Borrowed(NEWSREADER)]);
    if let Err(e) = result {
        // The UI still works: `theme::SANS`/`SERIF` fall back to system fonts.
        tracing::warn!(error = %e, "could not load bundled fonts");
    }
}
