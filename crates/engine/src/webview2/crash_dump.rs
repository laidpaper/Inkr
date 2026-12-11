//! A minidump for crashes that are not Rust panics (an access violation in a library, an illegal
//! instruction): Windows calls our unhandled-exception filter, which writes
//! `<folder>\crash-<milliseconds since 1970>-<pid>.dmp` and lets Windows go on as usual (P9 9.6).
//!
//! A Rust panic never comes here: release builds abort through `__fastfail`, which skips the
//! filter, and the panic hook in `app::crash` writes its own text report.
//!
//! The filter runs in a process that is already broken, so it allocates nothing: the folder's path
//! is prepared when the filter is installed, and the file name is put together in a buffer on the
//! stack. A stack overflow usually leaves no dump: too little stack is left to write one.

use std::{os::windows::ffi::OsStrExt, path::Path, sync::OnceLock};

use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{CloseHandle, GENERIC_WRITE},
        Storage::FileSystem::{CreateFileW, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_NONE},
        System::{
            Diagnostics::Debug::{
                MiniDumpWithIndirectlyReferencedMemory, MiniDumpWithThreadInfo,
                MiniDumpWithUnloadedModules, MiniDumpWriteDump, SetUnhandledExceptionFilter,
                EXCEPTION_POINTERS, MINIDUMP_EXCEPTION_INFORMATION,
            },
            SystemInformation::GetSystemTimeAsFileTime,
            Threading::{GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId},
        },
    },
};

/// Lets Windows' own handling (Windows Error Reporting, a debugger) run after ours.
const EXCEPTION_CONTINUE_SEARCH: i32 = 0;

/// Room for the folder's path plus `\crash-<20 digits>-<10 digits>.dmp` and the final 0.
const NAME_ROOM: usize = 48;

/// The folder's path in UTF-16, without a final 0, set once by [`install_crash_dumps`].
static FOLDER: OnceLock<Vec<u16>> = OnceLock::new();

/// Writes a minidump into `folder` when the process crashes outside Rust's panic handling. The
/// folder is created now. Only the first call in a process has an effect.
pub fn install_crash_dumps(folder: &Path) {
    if std::fs::create_dir_all(folder).is_err() {
        tracing::warn!(folder = %folder.display(), "no crash folder: crash dumps are off");
        return;
    }
    let wide: Vec<u16> = folder.as_os_str().encode_wide().collect();
    // Paths longer than this would not fit the stack buffer; Windows' default limit is 260.
    if wide.len() > 512 || FOLDER.set(wide).is_err() {
        return;
    }
    // SAFETY: `on_crash` has the signature Windows expects and touches only `FOLDER`, which is set
    // above and never changed again. The previous filter (none in our process) is not kept.
    unsafe {
        SetUnhandledExceptionFilter(Some(on_crash));
    }
}

/// Writes `n` in decimal into `out` at `at`, returning the position after it.
fn put_number(out: &mut [u16], mut at: usize, mut n: u64) -> usize {
    let mut digits = [0u16; 20];
    let mut len = 0;
    loop {
        digits[len] = u16::from(b'0') + (n % 10) as u16;
        len += 1;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    while len > 0 {
        len -= 1;
        out[at] = digits[len];
        at += 1;
    }
    at
}

fn put_ascii(out: &mut [u16], mut at: usize, text: &str) -> usize {
    for b in text.bytes() {
        out[at] = u16::from(b);
        at += 1;
    }
    at
}

/// The dump's full path, 0-terminated, in `out`: `<folder>\crash-<ms>-<pid>.dmp`. The
/// milliseconds are zero-padded to 15 digits like the panic reports' names, so the two sort
/// together by time.
fn dump_path(out: &mut [u16], folder: &[u16], unix_ms: u64, pid: u32) {
    out[..folder.len()].copy_from_slice(folder);
    let mut at = put_ascii(out, folder.len(), "\\crash-");
    let digits = put_number(&mut [0u16; 20], 0, unix_ms);
    for _ in digits..15 {
        at = put_ascii(out, at, "0");
    }
    at = put_number(out, at, unix_ms);
    at = put_ascii(out, at, "-");
    at = put_number(out, at, u64::from(pid));
    at = put_ascii(out, at, ".dmp");
    out[at] = 0;
}

/// Milliseconds since 1970 from a Windows file time (100 ns steps since 1601).
fn unix_ms(file_time: u64) -> u64 {
    const FROM_1601_TO_1970: u64 = 116_444_736_000_000_000;
    file_time.saturating_sub(FROM_1601_TO_1970) / 10_000
}

unsafe extern "system" fn on_crash(info: *const EXCEPTION_POINTERS) -> i32 {
    let Some(folder) = FOLDER.get() else {
        return EXCEPTION_CONTINUE_SEARCH;
    };
    let mut path = [0u16; 512 + NAME_ROOM];
    // SAFETY: plain calls without arguments that cannot fail.
    let (now, pid, thread, process) = unsafe {
        let ft = GetSystemTimeAsFileTime();
        (
            (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime),
            GetCurrentProcessId(),
            GetCurrentThreadId(),
            GetCurrentProcess(),
        )
    };
    dump_path(&mut path, folder, unix_ms(now), pid);
    // SAFETY: `path` is 0-terminated by `dump_path` and lives until the end of this function.
    let file = unsafe {
        CreateFileW(
            PCWSTR(path.as_ptr()),
            GENERIC_WRITE.0,
            FILE_SHARE_NONE,
            None,
            CREATE_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    };
    let Ok(file) = file else {
        return EXCEPTION_CONTINUE_SEARCH;
    };
    let exception = MINIDUMP_EXCEPTION_INFORMATION {
        ThreadId: thread,
        ExceptionPointers: info.cast_mut(),
        ClientPointers: false.into(),
    };
    // SAFETY: `process` is the pseudo handle of this process, `file` was opened for writing just
    // above, and `exception` points at Windows' own record of this crash, valid during the filter.
    unsafe {
        let _ = MiniDumpWriteDump(
            process,
            pid,
            file,
            MiniDumpWithThreadInfo
                | MiniDumpWithIndirectlyReferencedMemory
                | MiniDumpWithUnloadedModules,
            Some(&exception),
            None,
            None,
        );
        let _ = CloseHandle(file);
    }
    EXCEPTION_CONTINUE_SEARCH
}

/// Crashes the process with an access violation, to check that a dump is written. Debug builds
/// call it when `INKR_CRASH=access-violation` is set.
pub fn crash_for_test() {
    // SAFETY: deliberately not safe: writing through a null pointer is the crash being tested. A
    // volatile write keeps the compiler from removing it.
    unsafe {
        std::ptr::write_volatile(std::ptr::null_mut::<u32>(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(buf: &[u16]) -> String {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }

    #[test]
    fn the_dump_is_named_like_the_panic_reports() {
        let folder: Vec<u16> = "C:\\Inkr\\crashes".encode_utf16().collect();
        let mut out = [0u16; 512 + NAME_ROOM];
        dump_path(&mut out, &folder, 1_765_400_000_123, 4242);
        assert_eq!(
            text(&out),
            "C:\\Inkr\\crashes\\crash-001765400000123-4242.dmp"
        );
    }

    #[test]
    fn the_longest_name_fits() {
        let folder = vec![u16::from(b'x'); 512];
        let mut out = [0u16; 512 + NAME_ROOM];
        dump_path(&mut out, &folder, u64::MAX, u32::MAX);
        assert!(text(&out).ends_with(".dmp"));
    }

    #[test]
    fn file_time_to_unix_milliseconds() {
        assert_eq!(unix_ms(116_444_736_000_000_000), 0);
        assert_eq!(unix_ms(116_444_736_000_000_000 + 12_345_678), 1_234);
        assert_eq!(unix_ms(0), 0);
    }
}
