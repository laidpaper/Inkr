//! The bookmarks every window shows. One model for the app: loaded from the database, changed
//! through it, and observed by the windows so that a change in one shows in all.

use std::collections::HashSet;

use gpui::{App, AppContext as _, Context, Entity, Global};
use inkr_storage::{queries, BookmarkKind, BookmarkNode, Connection, Result};

use crate::data;

/// Whether the bookmarks bar is shown (`"1"` / `"0"`); shown until the user hides it.
const BAR_KEY: &str = "bookmarks_bar";

pub struct Bookmarks {
    nodes: Vec<BookmarkNode>,
    urls: HashSet<String>,
    bar_visible: bool,
}

struct Handle(Entity<Bookmarks>);

impl Global for Handle {}

/// Creates the model and starts loading it. Call once, after [`data::init`].
pub fn init(cx: &mut App) {
    let model = cx.new(|cx| {
        let mut model = Bookmarks {
            nodes: Vec::new(),
            urls: HashSet::new(),
            bar_visible: true,
        };
        model.reload(cx);
        model
    });
    cx.set_global(Handle(model));
}

/// The app's model.
pub fn model(cx: &App) -> Entity<Bookmarks> {
    cx.global::<Handle>().0.clone()
}

impl Bookmarks {
    pub fn nodes(&self) -> &[BookmarkNode] {
        &self.nodes
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.urls.contains(url)
    }

    pub fn bar_visible(&self) -> bool {
        self.bar_visible
    }

    /// The top-level nodes, in order: what the bar shows.
    pub fn top_level(&self) -> impl Iterator<Item = &BookmarkNode> {
        self.nodes.iter().filter(|n| n.parent_id.is_none())
    }

    /// The children of a folder, in order.
    pub fn children(&self, folder: i64) -> Vec<&BookmarkNode> {
        let mut children: Vec<&BookmarkNode> = self
            .nodes
            .iter()
            .filter(|n| n.parent_id == Some(folder))
            .collect();
        children.sort_by_key(|n| (n.position, n.id));
        children
    }

    pub fn node(&self, id: i64) -> Option<&BookmarkNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Reads everything again from the database.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let reply = data::storage(cx).call(|conn| {
            Ok((
                queries::bookmark_all(conn)?,
                queries::kv_get(conn, BAR_KEY)?,
            ))
        });
        cx.spawn(async move |this, cx| {
            let (nodes, bar) = match reply.await {
                Ok(read) => read,
                Err(e) => {
                    tracing::warn!(error = %e, "could not read the bookmarks");
                    return;
                }
            };
            let _ = this.update(cx, |this, cx| {
                this.urls = nodes
                    .iter()
                    .filter(|n| n.kind == BookmarkKind::Url)
                    .filter_map(|n| n.url.clone())
                    .collect();
                this.nodes = nodes;
                if let Some(bar) = bar {
                    this.bar_visible = bar != "0";
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs a change in the database, then reloads, so every window sees the result.
    fn change(
        &mut self,
        cx: &mut Context<Self>,
        job: impl FnOnce(&Connection) -> Result<()> + Send + 'static,
    ) {
        let reply = data::storage(cx).call(job);
        cx.spawn(async move |this, cx| {
            if let Err(e) = reply.await {
                tracing::warn!(error = %e, "a bookmark change failed");
            }
            let _ = this.update(cx, |this, cx| this.reload(cx));
        })
        .detach();
    }

    /// Ctrl+D / the star: bookmarks the page, or removes its bookmarks if it has any.
    pub fn toggle_page(&mut self, url: &str, title: &str, cx: &mut Context<Self>) {
        let (url, title) = (url.to_owned(), title.to_owned());
        if self.is_bookmarked(&url) {
            self.urls.remove(&url);
            cx.notify();
            self.change(cx, move |conn| {
                queries::bookmark_delete_url(conn, &url).map(|_| ())
            });
        } else {
            self.urls.insert(url.clone());
            cx.notify();
            let name = if title.is_empty() { url.clone() } else { title };
            self.change(cx, move |conn| {
                queries::bookmark_add_url(conn, None, &name, &url, data::now_ms()).map(|_| ())
            });
        }
    }

    pub fn add_folder(&mut self, title: &str, cx: &mut Context<Self>) {
        let title = title.to_owned();
        self.change(cx, move |conn| {
            queries::bookmark_add_folder(conn, None, &title, data::now_ms()).map(|_| ())
        });
    }

    pub fn rename(&mut self, id: i64, title: &str, cx: &mut Context<Self>) {
        let title = title.to_owned();
        self.change(cx, move |conn| {
            queries::bookmark_rename(conn, id, &title).map(|_| ())
        });
    }

    pub fn delete(&mut self, id: i64, cx: &mut Context<Self>) {
        self.change(cx, move |conn| {
            queries::bookmark_delete(conn, id).map(|_| ())
        });
    }

    pub fn move_to(&mut self, id: i64, parent: Option<i64>, index: usize, cx: &mut Context<Self>) {
        self.change(cx, move |conn| {
            queries::bookmark_move(conn, id, parent, index)
        });
    }

    pub fn set_bar_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.bar_visible = visible;
        cx.notify();
        data::storage(cx)
            .run(move |conn| queries::kv_set(conn, BAR_KEY, if visible { "1" } else { "0" }));
    }
}
