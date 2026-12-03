//! The Extensions page's side of the window: one operation at a time, carried out by the engine
//! through a page that is never shown.

use std::{path::PathBuf, time::Duration};

use gpui::{Context, Entity, PathPromptOptions, Window};
use inkr_core::{EngineEvent, ExtensionOp, ExtensionOutcome, TabId, BUILT_IN_EXTENSIONS};
use inkr_engine::PageView as _;
use inkr_ui::extensions_page::{ExtensionRow, ExtensionsEvent, ExtensionsPage};

use super::BrowserWindow;
use crate::{
    extensions::{self, Prepared},
    profile,
};

/// The id of the page that talks to the engine about extensions. No tab ever has it.
pub(super) const EXTENSIONS_PAGE: TabId = TabId(u64::MAX - 2);

/// An operation that has said nothing for this long is given up.
const PATIENCE: Duration = Duration::from_secs(30);

/// The operation under way.
pub(super) struct Running {
    page: inkr_engine::PageHandle,
    /// The unpacked extension an `Add` is about.
    adding: Option<Prepared>,
    number: u64,
}

impl BrowserWindow {
    pub(super) fn on_extensions_event(
        &mut self,
        _page: &Entity<ExtensionsPage>,
        event: &ExtensionsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ExtensionsEvent::AddArchive => self.choose_extension(false, window, cx),
            ExtensionsEvent::AddFolder => self.choose_extension(true, window, cx),
            ExtensionsEvent::SetEnabled { id, on } => {
                let op = ExtensionOp::SetEnabled {
                    id: id.clone(),
                    on: *on,
                };
                self.run_extension_op(op, None, window, cx);
            }
            ExtensionsEvent::Remove(id) => {
                self.run_extension_op(ExtensionOp::Remove(id.clone()), None, window, cx)
            }
            ExtensionsEvent::OpenSettings(id) => {
                let Some(page) = extensions::record(cx, id).and_then(|r| r.options_page) else {
                    return;
                };
                let after = self.state.active;
                self.state
                    .open_tab(&format!("chrome-extension://{id}/{page}"), after);
                self.after_tab_change(window, cx);
            }
        }
    }

    pub(super) fn refresh_extensions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let private = profile::is_private();
        self.extensions_page
            .update(cx, |page, _| page.set_private(private));
        if !private {
            self.run_extension_op(ExtensionOp::List, None, window, cx);
        }
    }

    /// Asks the user for a `.zip` or a folder, then adds it.
    fn choose_extension(&mut self, folder: bool, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(e)) => {
                    tracing::warn!(error = %e, "the file dialog did not open");
                    None
                }
            };
            if let Some(path) = path {
                let _ = this.update_in(cx, |this, window, cx| this.add_extension(path, window, cx));
            }
        })
        .detach();
    }

    /// Unpacks the chosen folder or archive off the main thread, then has the engine add it.
    pub(crate) fn add_extension(
        &mut self,
        source: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if profile::is_private() || self.extension_op.is_some() {
            return;
        }
        self.extensions_page
            .update(cx, |page, cx| page.set_status(true, "Unpacking…", cx));
        let unpacked = cx
            .background_executor()
            .spawn(async move { extensions::prepare(&source) });
        cx.spawn_in(window, async move |this, cx| {
            let unpacked = unpacked.await;
            let _ = this.update_in(cx, |this, window, cx| match unpacked {
                Ok(prepared) => {
                    let op = ExtensionOp::Add(prepared.path.clone());
                    this.run_extension_op(op, Some(prepared), window, cx);
                }
                Err(e) => this.extension_failed(format!("{e:#}"), cx),
            });
        })
        .detach();
    }

    fn run_extension_op(
        &mut self,
        op: ExtensionOp,
        adding: Option<Prepared>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.extension_op.is_some() {
            if let Some(prepared) = &adding {
                extensions::discard(prepared);
            }
            return;
        }
        let Some(engine) = &self.engine else {
            self.extension_failed("the web engine is not running".to_owned(), cx);
            return;
        };
        let page = engine.create_utility_page(EXTENSIONS_PAGE);
        self.extension_ops += 1;
        let number = self.extension_ops;
        tracing::info!(?op, "extension operation");
        page.manage_extensions(op);
        self.extension_op = Some(Running {
            page,
            adding,
            number,
        });
        self.extensions_page
            .update(cx, |page, cx| page.set_status(true, "Working…", cx));
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(PATIENCE).await;
            let _ = this.update(cx, |this, cx| {
                if this
                    .extension_op
                    .as_ref()
                    .is_some_and(|r| r.number == number)
                {
                    this.extension_failed("the engine did not answer".to_owned(), cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn on_extension_engine_event(&mut self, event: EngineEvent, cx: &mut Context<Self>) {
        match event {
            EngineEvent::Extensions(Ok(outcome)) => self.extension_done(outcome, cx),
            EngineEvent::Extensions(Err(message)) | EngineEvent::Failed(message) => {
                self.extension_failed(message, cx)
            }
            _ => {}
        }
    }

    fn extension_done(&mut self, outcome: ExtensionOutcome, cx: &mut Context<Self>) {
        let adding = self.stop_extension_op();
        extensions::settle(cx, &outcome, adding);
        let rows: Vec<ExtensionRow> = outcome
            .entries
            .iter()
            .filter(|e| !BUILT_IN_EXTENSIONS.contains(&e.id.as_str()))
            .map(|entry| {
                let record = extensions::record(cx, &entry.id);
                ExtensionRow {
                    id: entry.id.clone(),
                    name: entry.name.clone().into(),
                    version: record
                        .as_ref()
                        .map(|r| r.version.clone())
                        .unwrap_or_default()
                        .into(),
                    enabled: entry.enabled,
                    has_settings: record.as_ref().is_some_and(|r| r.options_page.is_some()),
                    blocks: record.is_some_and(|r| r.blocks_requests),
                }
            })
            .collect();
        for row in &rows {
            tracing::info!(id = %row.id, name = %row.name, enabled = row.enabled, "extension");
        }
        tracing::info!(count = rows.len(), "extensions listed");
        self.extensions_page.update(cx, |page, cx| {
            page.set_rows(rows, cx);
            page.set_status(false, "", cx);
        });
        self.sync_shield(cx);
    }

    fn extension_failed(&mut self, message: String, cx: &mut Context<Self>) {
        tracing::warn!(%message, "extension operation failed");
        if let Some(prepared) = self.stop_extension_op() {
            extensions::discard(&prepared);
        }
        self.extensions_page.update(cx, |page, cx| {
            page.set_status(false, format!("That did not work: {message}"), cx)
        });
    }

    /// Closes the working page; returns the extension that was being added.
    pub(super) fn stop_extension_op(&mut self) -> Option<Prepared> {
        let running = self.extension_op.take()?;
        running.page.close();
        running.adding
    }
}
