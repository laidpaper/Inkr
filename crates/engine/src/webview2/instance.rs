//! The named pipe between a start of the browser and the one already running (ADR-012).

use std::{fs::File, io::Write as _, os::windows::io::AsRawHandle as _, time::Duration};

use futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};
use windows::Win32::{
    Foundation::{CloseHandle, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE},
    Storage::FileSystem::{ReadFile, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND},
    System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
        PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
    },
    UI::WindowsAndMessaging::AllowSetForegroundWindow,
};

use super::util::hstring;
use crate::EngineError;

/// The longest message read.
const LIMIT: usize = 64 * 1024;

/// Sends `message` to the browser listening on `name`. `false` if none is (or it cannot be
/// reached), in which case this start should carry on by itself.
pub fn send_to_running(name: &str, message: &str) -> bool {
    for _ in 0..20 {
        match File::options().write(true).open(name) {
            Ok(mut pipe) => {
                let handle = HANDLE(pipe.as_raw_handle());
                let mut server = 0u32;
                // SAFETY: `pipe` is an open client handle; `server` outlives the call.
                if unsafe { GetNamedPipeServerProcessId(handle, &mut server) }.is_ok() {
                    // This process was just started by the user, so it may take the foreground;
                    // it passes that on.
                    // SAFETY: plain call with a process id.
                    let _ = unsafe { AllowSetForegroundWindow(server) };
                }
                return pipe.write_all(message.as_bytes()).is_ok();
            }
            // Another start is talking to it right now.
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => return false,
        }
    }
    false
}

/// A pipe instance, closed when dropped.
struct Pipe(HANDLE);

impl Drop for Pipe {
    fn drop(&mut self) {
        // SAFETY: the handle was returned by `CreateNamedPipeW` and is closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

// SAFETY: a pipe handle is a process-wide kernel object; it is used by one thread at a time (it
// is moved into the listening thread).
unsafe impl Send for Pipe {}

fn create(name: &str) -> Result<Pipe, EngineError> {
    let wide = hstring(name);
    // SAFETY: `wide` outlives the call; no security attributes (the default lets only this user
    // and the system write).
    let handle = unsafe {
        CreateNamedPipeW(
            &wide,
            // Fails if somebody else already made a pipe of this name.
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            LIMIT as u32,
            0,
            None,
        )
    };
    if handle.is_invalid() {
        Err(std::io::Error::last_os_error().into())
    } else {
        Ok(Pipe(handle))
    }
}

/// Waits for one sender and reads what it writes.
fn receive(pipe: &Pipe) -> Option<String> {
    // SAFETY: a live pipe handle; blocking (no overlapped structure).
    if let Err(e) = unsafe { ConnectNamedPipe(pipe.0, None) } {
        // A sender that connected before the wait began is not an error.
        if e.code() != ERROR_PIPE_CONNECTED.to_hresult() {
            tracing::debug!(error = %e, "waiting on the instance pipe failed");
            std::thread::sleep(Duration::from_millis(500));
            // SAFETY: as above.
            let _ = unsafe { DisconnectNamedPipe(pipe.0) };
            return None;
        }
    }
    let mut message = Vec::new();
    let mut buffer = [0u8; 4096];
    while message.len() < LIMIT {
        let mut read = 0u32;
        // SAFETY: `buffer` and `read` outlive the call; blocking read.
        let ok = unsafe { ReadFile(pipe.0, Some(&mut buffer), Some(&mut read), None) };
        // An error here is the sender closing its end.
        if ok.is_err() || read == 0 {
            break;
        }
        message.extend_from_slice(&buffer[..read as usize]);
    }
    // SAFETY: as above; makes the instance ready for the next sender.
    let _ = unsafe { DisconnectNamedPipe(pipe.0) };
    String::from_utf8(message).ok()
}

fn serve(pipe: Pipe, sender: UnboundedSender<String>) {
    while !sender.is_closed() {
        if let Some(message) = receive(&pipe) {
            if sender.unbounded_send(message).is_err() {
                return;
            }
        }
    }
}

/// Starts listening on `name`; every message arrives on the returned channel. The listening
/// thread lasts as long as the process.
pub fn listen(name: &str) -> Result<UnboundedReceiver<String>, EngineError> {
    let pipe = create(name)?;
    let (sender, receiver) = mpsc::unbounded();
    std::thread::Builder::new()
        .name("inkr-instance".into())
        .spawn(move || serve(pipe, sender))?;
    Ok(receiver)
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::{executor::block_on, StreamExt as _};

    #[test]
    fn a_message_reaches_the_listener() {
        let name = format!(r"\\.\pipe\inkr-test-{}", std::process::id());
        assert!(!send_to_running(&name, "nobody"));
        let mut messages = listen(&name).expect("listen");
        assert!(listen(&name).is_err(), "the name is taken");
        for text in ["first", "second"] {
            assert!(send_to_running(&name, text));
            assert_eq!(block_on(messages.next()).as_deref(), Some(text));
        }
    }
}
