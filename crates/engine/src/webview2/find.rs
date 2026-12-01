//! Find in page, using WebView2's native find session (`ICoreWebView2_28`) without its own
//! dialog; the app draws the bar. On a runtime without it the page simply has no `Finder`.

use futures::channel::mpsc::UnboundedSender;
use vbrowser_core::{EngineEvent, TabEvent, TabId};
use webview2_com::{
    FindActiveMatchIndexChangedEventHandler, FindMatchCountChangedEventHandler,
    FindStartCompletedHandler, Microsoft::Web::WebView2::Win32::*,
};
use windows::core::Interface;

use super::util::hstring;

pub(super) struct Finder {
    find: ICoreWebView2Find,
    environment: ICoreWebView2Environment15,
    tab: TabId,
    sender: UnboundedSender<TabEvent>,
    count_token: i64,
    index_token: i64,
}

/// Reads the session's counters and sends them to the app.
fn report(find: &ICoreWebView2Find, tab: TabId, sender: &UnboundedSender<TabEvent>) {
    let (mut active, mut total) = (0i32, 0i32);
    // SAFETY: `find` is live and used on its creating thread; the out-parameters outlive the calls.
    let read =
        unsafe { find.ActiveMatchIndex(&mut active) }.and(unsafe { find.MatchCount(&mut total) });
    if let Err(e) = read {
        tracing::debug!(error = %e, "could not read the find result");
        return;
    }
    tracing::debug!(?tab, active, total, "find result");
    let event = EngineEvent::FindResult {
        // -1 means "no active match".
        active: u32::try_from(active).unwrap_or(0),
        total: u32::try_from(total).unwrap_or(0),
    };
    let _ = sender.unbounded_send(TabEvent { tab, event });
}

impl Finder {
    pub(super) fn new(
        webview: &ICoreWebView2,
        tab: TabId,
        sender: &UnboundedSender<TabEvent>,
    ) -> windows::core::Result<Self> {
        // SAFETY (all blocks below): the interfaces are live and used on their creating thread;
        // handlers are ref-counted by COM and removed in `drop`.
        let find = unsafe { webview.cast::<ICoreWebView2_28>()?.Find()? };
        let environment = unsafe { webview.cast::<ICoreWebView2_2>()?.Environment()? }
            .cast::<ICoreWebView2Environment15>()?;

        let tx = sender.clone();
        let handler = FindMatchCountChangedEventHandler::create(Box::new(move |find, _| {
            if let Some(find) = find {
                report(&find, tab, &tx);
            }
            Ok(())
        }));
        let mut count_token = 0i64;
        unsafe { find.add_MatchCountChanged(&handler, &mut count_token)? };

        let tx = sender.clone();
        let handler = FindActiveMatchIndexChangedEventHandler::create(Box::new(move |find, _| {
            if let Some(find) = find {
                report(&find, tab, &tx);
            }
            Ok(())
        }));
        let mut index_token = 0i64;
        if let Err(e) = unsafe { find.add_ActiveMatchIndexChanged(&handler, &mut index_token) } {
            let _ = unsafe { find.remove_MatchCountChanged(count_token) };
            return Err(e);
        }

        Ok(Self {
            find,
            environment,
            tab,
            sender: sender.clone(),
            count_token,
            index_token,
        })
    }

    /// Starts a find session for `term`, replacing any running one.
    pub(super) fn start(&self, term: &str) -> windows::core::Result<()> {
        let (find, tab, sender) = (self.find.clone(), self.tab, self.sender.clone());
        let done = FindStartCompletedHandler::create(Box::new(move |result| {
            match result {
                Ok(()) => report(&find, tab, &sender),
                Err(e) => tracing::warn!(error = %e, "find failed to start"),
            }
            Ok(())
        }));
        // SAFETY: live interfaces on their creating thread; the string temporary outlives the call.
        unsafe {
            let options = self.environment.CreateFindOptions()?;
            options.SetFindTerm(&hstring(term))?;
            options.SetShouldHighlightAllMatches(true)?;
            options.SetSuppressDefaultFindDialog(true)?;
            self.find.Start(&options, &done)
        }
    }

    pub(super) fn step(&self, forward: bool) -> windows::core::Result<()> {
        // SAFETY: live interface on its creating thread.
        unsafe {
            if forward {
                self.find.FindNext()
            } else {
                self.find.FindPrevious()
            }
        }
    }

    /// Ends the session and removes the highlights.
    pub(super) fn stop(&self) -> windows::core::Result<()> {
        // SAFETY: live interface on its creating thread.
        unsafe { self.find.Stop() }
    }
}

impl Drop for Finder {
    fn drop(&mut self) {
        // SAFETY: live interface on its creating thread; failures only mean the page is gone.
        unsafe {
            let _ = self.find.remove_MatchCountChanged(self.count_token);
            let _ = self.find.remove_ActiveMatchIndexChanged(self.index_token);
        }
    }
}
