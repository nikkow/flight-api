//! One HTTPS request, with what Windows has: no TLS library to carry.

use std::ffi::c_void;
use std::io;
use std::ptr;

use windows_sys::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts,
};

const AGENT: &str = "flightdeck-link";
const TIMEOUT_MS: i32 = 10_000;
const LONGEST: usize = 1 << 20;

/// A handle of WinHTTP, closed when dropped.
struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self, Failure> {
        if handle.is_null() { Err(failure()) } else { Ok(Self(handle)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is open and closed only here.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Why a text did not come.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The error Windows gives.
    System(i32),
    /// The server answered something else than 200.
    Status(u32),
    /// Too long, or not a text.
    Unreadable,
}

fn failure() -> Failure {
    Failure::System(io::Error::last_os_error().raw_os_error().unwrap_or_default())
}

/// The text at `path` on `host`.
///
/// # Errors
/// When it does not come whole.
pub fn get(host: &str, path: &str) -> Result<String, Failure> {
    let [agent, host, path] = [AGENT, host, path].map(|text| text.encode_utf16().chain([0]).collect::<Vec<u16>>());
    // SAFETY: every string ends with a zero and outlives the calls; the handles are open, and
    // the buffers as long as said.
    unsafe {
        let session = Handle::new(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, ptr::null(), ptr::null(), 0))?;
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS);
        let connection = Handle::new(WinHttpConnect(session.0, host.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            ptr::null(),
            path.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        if WinHttpSendRequest(request.0, ptr::null(), 0, ptr::null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(request.0, ptr::null_mut()) == 0 {
            return Err(failure());
        }
        let (mut status, mut length) = (0_u32, size_of::<u32>() as u32);
        let query = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        WinHttpQueryHeaders(request.0, query, ptr::null(), (&raw mut status).cast(), &mut length, ptr::null_mut());
        if status != 200 {
            return Err(Failure::Status(status));
        }
        let mut text = Vec::new();
        let mut part = [0_u8; 4_096];
        loop {
            let mut read = 0;
            if WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut read) == 0 {
                return Err(failure());
            }
            if text.len() > LONGEST {
                return Err(Failure::Unreadable);
            }
            if read == 0 {
                return String::from_utf8(text).map_err(|_| Failure::Unreadable);
            }
            text.extend(&part[..read as usize]);
        }
    }
}
