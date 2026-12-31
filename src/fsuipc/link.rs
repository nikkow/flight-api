use std::ffi::CString;
use std::process;
use std::ptr;
use std::slice;
use std::sync::atomic::{AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE, SetLastError};
use windows_sys::Win32::System::DataExchange::{GlobalAddAtomA, GlobalDeleteAtom};
use windows_sys::Win32::System::Memory::{CreateFileMappingA, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, PAGE_READWRITE, UnmapViewOfFile};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowA, RegisterWindowMessageA, SMTO_ABORTIFHUNG, SMTO_BLOCK, SendMessageTimeoutA};

use super::Error;
use super::wire::{self, BUFFER_LEN, Range};

const TIMEOUT_MS: u32 = 2000;
const SUCCESS: usize = 1;

// FSUIPC tells its clients apart by the name of their memory: never the same one twice.
static NEXT: AtomicU32 = AtomicU32::new(0);

/// An exchange with the running FSUIPC.
///
/// FSUIPC finds the shared memory by its name, held in a global atom, and answers in
/// place while the window message is being handled.
pub struct Link {
    window: HWND,
    message: u32,
    memory: SharedMemory,
}

impl Link {
    /// Finds the running FSUIPC and prepares the memory shared with it.
    ///
    /// # Errors
    /// [`Error::NotRunning`], or [`Error::System`] when Windows refuses the memory.
    pub fn open() -> Result<Self, Error> {
        // SAFETY: both strings are constants ending with a zero.
        let window = unsafe { FindWindowA(c"UIPCMAIN".as_ptr().cast(), ptr::null()) };
        if window.is_null() {
            return Err(Error::NotRunning);
        }
        // SAFETY: as above.
        let message = unsafe { RegisterWindowMessageA(c"FsasmLib:IPC".as_ptr().cast()) };
        if message == 0 {
            return Err(last_error());
        }
        Ok(Self {
            window,
            message,
            memory: SharedMemory::new()?,
        })
    }

    /// Reads `ranges` in one exchange, in the same order.
    ///
    /// # Errors
    /// Any [`Error`]; the link is then to be opened again.
    pub fn read(&mut self, ranges: &[Range]) -> Result<Vec<Vec<u8>>, Error> {
        wire::encode(ranges, self.memory.bytes());
        let mut answer = 0;
        // SAFETY: the message carries an atom, no pointer; `answer` outlives the call.
        let sent = unsafe {
            SetLastError(0);
            SendMessageTimeoutA(
                self.window,
                self.message,
                usize::from(self.memory.atom),
                0,
                SMTO_BLOCK | SMTO_ABORTIFHUNG,
                TIMEOUT_MS,
                &mut answer,
            )
        };
        if sent == 0 {
            // SAFETY: no precondition.
            return Err(if unsafe { GetLastError() } == ERROR_ACCESS_DENIED {
                Error::AccessDenied
            } else {
                Error::NoAnswer
            });
        }
        if answer != SUCCESS {
            return Err(Error::BadAnswer);
        }
        wire::decode(ranges, self.memory.bytes())
    }
}

struct SharedMemory {
    mapping: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    atom: u16,
}

impl SharedMemory {
    fn new() -> Result<Self, Error> {
        let index = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = CString::new(format!("FsasmLib:IPC:{:X}:{index:X}", process::id())).expect("no zero in the name");
        // SAFETY: `name` ends with a zero and outlives the calls. Every handle is checked
        // before use, and released by `drop` once `memory` owns it.
        unsafe {
            let mapping = CreateFileMappingA(INVALID_HANDLE_VALUE, ptr::null(), PAGE_READWRITE, 0, BUFFER_LEN as u32, name.as_ptr().cast());
            if mapping.is_null() {
                return Err(last_error());
            }
            let view = MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, 0);
            if view.Value.is_null() {
                let error = last_error();
                CloseHandle(mapping);
                return Err(error);
            }
            let mut memory = Self { mapping, view, atom: 0 };
            memory.atom = GlobalAddAtomA(name.as_ptr().cast());
            if memory.atom == 0 {
                return Err(last_error());
            }
            Ok(memory)
        }
    }

    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: the view is BUFFER_LEN bytes long and lives as long as `self`. FSUIPC only
        // writes to it while `Link::read` waits for its answer.
        unsafe { slice::from_raw_parts_mut(self.view.Value.cast(), BUFFER_LEN) }
    }
}

impl Drop for SharedMemory {
    fn drop(&mut self) {
        // SAFETY: the three were created by `new` and are released once.
        unsafe {
            if self.atom != 0 {
                GlobalDeleteAtom(self.atom);
            }
            UnmapViewOfFile(self.view);
            CloseHandle(self.mapping);
        }
    }
}

fn last_error() -> Error {
    // SAFETY: no precondition.
    Error::System(unsafe { GetLastError() })
}
