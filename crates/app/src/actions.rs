//! Every keyboard-reachable command. The keymap (`keymap.rs`) maps `core`'s shortcut table onto
//! these; `BrowserWindow` handles them.

gpui::actions!(
    inkr,
    [
        NewTab,
        CloseTab,
        ReopenTab,
        FocusOmnibox,
        NextTab,
        PrevTab,
        LastTab,
        SelectTab1,
        SelectTab2,
        SelectTab3,
        SelectTab4,
        SelectTab5,
        SelectTab6,
        SelectTab7,
        SelectTab8,
        Reload,
        HardReload,
        GoBack,
        GoForward,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        Find,
        OpenHistory,
        OpenDevTools,
        Print,
        ViewSource,
        NewWindow,
        ToggleFullscreen,
    ]
);
