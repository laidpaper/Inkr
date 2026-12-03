/// Engine errors. COM/`HRESULT` details are flattened to strings and codes at the module
/// boundary so `windows` types never leak out of the engine crate.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("COM was already initialized as MTA on this thread (RPC_E_CHANGED_MODE); WebView2 needs an STA thread")]
    ComChangedMode,
    #[error("parent window handle is not a Win32 handle")]
    UnsupportedWindowHandle,
    #[error("WebView2 call failed: {context}: {message} (HRESULT {code:#010x})")]
    WebView2 {
        context: &'static str,
        message: String,
        code: i32,
    },
    #[error("Windows could not open it (code {0})")]
    Shell(usize),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}
