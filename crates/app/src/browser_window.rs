use futures::{channel::mpsc, StreamExt};
use gpui::{
    canvas, div, point, prelude::*, px, size, Bounds, Context, IntoElement, Render, SharedString,
    Window, WindowBounds, WindowKind, WindowOptions,
};
use gpui_component::ActiveTheme as _;
use raw_window_handle::HasWindowHandle;
use vbrowser_core::{EngineEvent, RectI32};
use vbrowser_engine::EngineHost;

use crate::popup::Popup;

const TOP_BAR_HEIGHT: f32 = 40.0;

pub struct BrowserWindow {
    title: SharedString,
    engine: Option<EngineHost>,
    /// Set when the engine could not start; shown in place of the page.
    error: Option<SharedString>,
}

impl BrowserWindow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut error = None;
        let engine = match create_engine(window) {
            Ok((engine, rx)) => {
                cx.spawn(async move |this, cx| {
                    let mut rx = rx;
                    while let Some(event) = rx.next().await {
                        let alive = this
                            .update(cx, |this, cx| {
                                this.apply(event);
                                cx.notify();
                            })
                            .is_ok();
                        if !alive {
                            break;
                        }
                    }
                })
                .detach();
                Some(engine)
            }
            Err(e) => {
                tracing::error!(error = %e, "engine startup failed");
                error = Some(format!("{e:#}").into());
                None
            }
        };

        Self {
            title: "Loading…".into(),
            engine,
            error,
        }
    }

    /// P0 airspace spike: open a borderless popup window that overlaps the page area.
    fn open_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let origin = window.bounds().origin + point(px(200.), px(150.));
        let bounds = Bounds::new(origin, size(px(360.), px(160.)));
        let result = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                kind: WindowKind::PopUp,
                is_movable: false,
                is_resizable: false,
                ..Default::default()
            },
            |window, cx| cx.new(|cx| Popup::new(window, cx)),
        );
        match result {
            Ok(_) => tracing::info!(?bounds, "popup opened"),
            Err(e) => tracing::error!(error = %e, "popup failed to open"),
        }
    }

    fn apply(&mut self, event: EngineEvent) {
        match event {
            EngineEvent::TitleChanged(title) => self.title = title.into(),
            EngineEvent::LoadingChanged { .. } => {}
            EngineEvent::Failed(message) => {
                self.title = "V-Browser".into();
                self.error = Some(message.into());
            }
        }
    }
}

fn create_engine(
    window: &Window,
) -> anyhow::Result<(EngineHost, mpsc::UnboundedReceiver<EngineEvent>)> {
    use anyhow::Context as _;

    // `Window` also has an inherent `window_handle()` returning GPUI's own handle type, so call
    // the `raw_window_handle` trait method explicitly.
    let handle = HasWindowHandle::window_handle(window)
        .map_err(|e| anyhow::anyhow!("no window handle: {e}"))?
        .as_raw();
    tracing::info!(?handle, "got raw window handle");

    let user_data_dir = dirs::data_local_dir()
        .context("no %LOCALAPPDATA%")?
        .join("VBrowser")
        .join("Profiles")
        .join("Default")
        .join("WebView2");

    let (tx, rx) = mpsc::unbounded();
    let engine = EngineHost::new(&user_data_dir, handle, tx).context("creating EngineHost")?;
    Ok((engine, rx))
}

impl Render for BrowserWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let popup_button = div()
            .id("popup-spike")
            .ml_auto()
            .px_2()
            .border_1()
            .border_color(cx.theme().border)
            .cursor_pointer()
            .child("Popup")
            .on_click(cx.listener(|this, _, window, cx| this.open_popup(window, cx)));
        let engine = self.engine.clone();
        let theme = cx.theme();

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                div()
                    .h(px(TOP_BAR_HEIGHT))
                    .w_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .px_3()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(self.title.clone())
                    .child(popup_button),
            )
            .child(match self.error.clone() {
                // No page exists, so GPUI may draw in the content area (no airspace issue).
                Some(message) => div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .p_6()
                    .child(div().text_lg().child("The web view could not start"))
                    .child(div().text_color(theme.muted_foreground).child(message))
                    .into_any_element(),
                // Content area: GPUI draws nothing here; the WebView2 child HWND covers it.
                None => canvas(
                    move |bounds, window, _cx| {
                        if let Some(engine) = engine {
                            let scale = window.scale_factor();
                            engine.set_bounds(RectI32::from_logical(
                                f32::from(bounds.origin.x),
                                f32::from(bounds.origin.y),
                                f32::from(bounds.size.width),
                                f32::from(bounds.size.height),
                                scale,
                            ));
                        }
                    },
                    |_, _, _, _| {},
                )
                .flex_1()
                .w_full()
                .into_any_element(),
            })
    }
}
