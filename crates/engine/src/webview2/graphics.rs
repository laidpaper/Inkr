//! The machine's graphics cards, for choosing whether the engine starts with graphics
//! acceleration (ADR-013).

use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
};

/// The names of the machine's hardware graphics adapters, as Windows reports them ("Intel(R) UHD
/// Graphics 630"). Software adapters (Microsoft Basic Render Driver) are left out. Empty when
/// DXGI cannot be asked.
pub fn graphics_adapters() -> Vec<String> {
    // SAFETY: plain COM factory creation; the factory is released when dropped.
    let factory: IDXGIFactory1 = match unsafe { CreateDXGIFactory1() } {
        Ok(factory) => factory,
        Err(e) => {
            tracing::warn!(error = %e, "could not list the graphics adapters");
            return Vec::new();
        }
    };
    let mut names = Vec::new();
    // DXGI numbers adapters from 0 and fails (DXGI_ERROR_NOT_FOUND) past the last one.
    for index in 0.. {
        // SAFETY: `factory` is a live DXGI factory; a failure ends the list.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        // SAFETY: `adapter` is a live adapter returned just above.
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        let len = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        names.push(String::from_utf16_lossy(&desc.Description[..len]));
    }
    names
}
