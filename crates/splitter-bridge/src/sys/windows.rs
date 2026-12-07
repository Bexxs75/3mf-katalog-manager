//! Windows: a named pipe that only the current user can open, local clients only.
//!
//! NOT TESTED ON WINDOWS. This module builds for Windows targets only; it was type-checked with a
//! Windows target but never run. The rules it relies on (descriptor text, pipe names) are plain
//! functions in `pipe_rules.rs` with tests that run everywhere. A Windows run of the bridge tests
//! is required before this ships.
//!
//! * The pipe's DACL is protected and holds one deny entry for network logons and one allow entry
//!   for the user's SID (`pipe_rules::pipe_sddl`); the first instance is made with
//!   `FILE_FLAG_FIRST_PIPE_INSTANCE`, so an existing pipe of that name (squatting) fails the
//!   start; `PIPE_REJECT_REMOTE_CLIENTS` refuses clients from other machines.
//! * The pipe name is random per switch-on and stands in the token file.
//! * Each side checks the SID of the process at the other end against its own.
//! * The token file lives in the app's local data folder below the user's profile, whose ACL keeps
//!   other (non-administrator) users out; it is written new and moved into place.
//! * A connection is closed from another thread with `CancelIoEx` (ends a blocked read or write of
//!   the connection thread) and `DisconnectNamedPipe`.
use super::pipe_rules;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};
use std::path::Path;
use std::ptr::null_mut;
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
    GetNamedPipeServerProcessId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::System::IO::CancelIoEx;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by this module and is closed once, here.
        unsafe { CloseHandle(self.0) };
    }
}

/// The SID (as text) of the user a process token belongs to.
fn token_user_sid(process: HANDLE) -> io::Result<String> {
    let mut token: HANDLE = null_mut();
    // SAFETY: `process` is a valid process handle (pseudo-handle or opened); `token` is an
    // out-pointer that receives a handle we close through `OwnedHandle`.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let token = OwnedHandle(token);
    let mut len: u32 = 0;
    // SAFETY: a size query with a null buffer; it fails and sets `len`.
    unsafe { GetTokenInformation(token.0, TokenUser, null_mut(), 0, &mut len) };
    if len == 0 || len > 64 * 1024 {
        return Err(io::Error::last_os_error());
    }
    // u64 storage keeps the TOKEN_USER (pointer-aligned) properly aligned.
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: `buf` holds at least `len` bytes and lives across the call.
    if unsafe { GetTokenInformation(token.0, TokenUser, buf.as_mut_ptr().cast(), len, &mut len) }
        == 0
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success the buffer starts with a TOKEN_USER whose SID points into the buffer.
    let user = unsafe { &*(buf.as_ptr().cast::<TOKEN_USER>()) };
    let mut text: *mut u16 = null_mut();
    // SAFETY: the SID is valid while `buf` lives; `text` receives a LocalAlloc'd string.
    if unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `text` is a NUL-terminated UTF-16 string from the call above, freed right after.
    let sid = unsafe {
        let mut n = 0;
        while *text.add(n) != 0 {
            n += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
        LocalFree(text.cast());
        s
    };
    Ok(sid)
}

pub fn current_user_sid() -> io::Result<String> {
    // SAFETY: GetCurrentProcess returns a pseudo-handle that needs no closing.
    token_user_sid(unsafe { GetCurrentProcess() })
}

fn process_user_sid(pid: u32) -> io::Result<String> {
    // SAFETY: plain call; the returned handle is closed by `OwnedHandle`.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    let process = OwnedHandle(process);
    token_user_sid(process.0)
}

pub fn prepare_private_dir(dir: &Path) -> io::Result<()> {
    let meta = match fs::symlink_metadata(dir) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(dir)?;
            fs::symlink_metadata(dir)?
        }
        Err(e) => return Err(e),
    };
    verify_meta(&meta)
}

pub fn verify_private_dir(dir: &Path) -> io::Result<()> {
    verify_meta(&fs::symlink_metadata(dir)?)
}

fn verify_meta(meta: &fs::Metadata) -> io::Result<()> {
    if meta.file_type().is_dir() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "bridge folder is not a plain folder",
        ))
    }
}

/// On Windows the file is identified by its path and length; it is ours when both still match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileId {
    len: u64,
}

pub fn remove_if_ours(path: &Path, id: FileId) {
    if fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == id.len) {
        let _ = fs::remove_file(path);
    }
}

pub fn write_private_file(path: &Path, bytes: &[u8]) -> io::Result<FileId> {
    let tmp = path.with_extension("tmp");
    let _ = fs::remove_file(&tmp);
    let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = written.and_then(|()| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(FileId {
        len: bytes.len() as u64,
    })
}

pub fn read_private_file(path: &Path, max: u64) -> io::Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "token file is not a plain file",
        ));
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(max).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Where the client finds the server: the random pipe name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Endpoint {
    pipe: Option<String>,
}

impl Endpoint {
    pub fn pipe_name(&self) -> Option<&str> {
        self.pipe.as_deref()
    }
    pub fn from_pipe_name(name: Option<String>) -> Self {
        Self { pipe: name }
    }
}

fn create_instance(name: &[u16], sddl: &[u16], first: bool) -> io::Result<HANDLE> {
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `sddl` is NUL-terminated; `descriptor` receives a LocalAlloc'd descriptor.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    let open_mode = PIPE_ACCESS_DUPLEX
        | if first {
            FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            0
        };
    // SAFETY: `name` is NUL-terminated, `attributes` and its descriptor live across the call.
    let handle = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            open_mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            64 * 1024,
            64 * 1024,
            0,
            &attributes,
        )
    };
    let error = io::Error::last_os_error();
    // SAFETY: the descriptor came from the conversion above and is freed once.
    unsafe { LocalFree(descriptor) };
    if handle == INVALID_HANDLE_VALUE {
        return Err(error);
    }
    Ok(handle)
}

/// The listening end: one pipe instance waits for the next client.
pub struct Listener {
    name: Vec<u16>,
    name_text: String,
    sddl: Vec<u16>,
    waiting: Mutex<Option<usize>>,
}

impl Listener {
    pub fn bind(_dir: &Path) -> io::Result<(Self, Endpoint)> {
        let sid = current_user_sid()?;
        let sddl = pipe_rules::pipe_sddl(&sid).ok_or_else(|| io::Error::other("user sid"))?;
        let mut raw = [0u8; 16];
        getrandom::fill(&mut raw).map_err(|_| io::Error::other("no randomness"))?;
        let suffix: String = raw.iter().map(|b| format!("{b:02x}")).collect();
        let name_text =
            pipe_rules::pipe_name(&suffix).ok_or_else(|| io::Error::other("pipe name"))?;
        let name = wide(&name_text);
        let sddl = wide(&sddl);
        let first = create_instance(&name, &sddl, true)?;
        Ok((
            Self {
                name,
                name_text: name_text.clone(),
                sddl,
                waiting: Mutex::new(Some(first as usize)),
            },
            Endpoint {
                pipe: Some(name_text),
            },
        ))
    }

    pub fn accept(&self) -> io::Result<Conn> {
        let handle = match self
            .waiting
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            Some(h) => h as HANDLE,
            None => create_instance(&self.name, &self.sddl, false)?,
        };
        // SAFETY: `handle` is a pipe instance of this listener, not yet connected.
        let connected = unsafe { ConnectNamedPipe(handle, null_mut()) } != 0
            // SAFETY: plain call, no arguments.
            || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
        let next = create_instance(&self.name, &self.sddl, false).ok();
        *self.waiting.lock().unwrap_or_else(|e| e.into_inner()) = next.map(|h| h as usize);
        if !connected {
            let error = io::Error::last_os_error();
            // SAFETY: the instance is ours and not handed out.
            unsafe { CloseHandle(handle) };
            return Err(error);
        }
        // SAFETY: the handle is a connected pipe instance owned from here on by the File.
        let file = unsafe { File::from_raw_handle(handle as RawHandle) };
        Ok(Conn::new(file))
    }

    pub fn wake(&self) {
        let _ = OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .open(&self.name_text);
    }

    pub fn remove(&self) {
        if let Some(h) = self
            .waiting
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            // SAFETY: the waiting instance is ours and closed once.
            unsafe { CloseHandle(h as HANDLE) };
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.remove();
    }
}

/// One connection, either end. `live` holds the raw handle while the file is open, so a
/// [`Closer`] never acts on a handle that was closed (and possibly reused) meanwhile.
pub struct Conn {
    file: File,
    live: Arc<Mutex<Option<usize>>>,
    server: bool,
}

impl Conn {
    fn new(file: File) -> Self {
        let raw = file.as_raw_handle() as usize;
        Self {
            file,
            live: Arc::new(Mutex::new(Some(raw))),
            server: true,
        }
    }

    pub fn closer(&self) -> io::Result<Closer> {
        Ok(Closer {
            live: Arc::clone(&self.live),
            server: self.server,
        })
    }

    /// A synchronous named pipe has no write timeout of its own. A write to a client that does
    /// not read blocks in `WriteFile` until the server's watchdog runs out and its [`Closer`]
    /// cancels the write (`CancelIoEx`) and disconnects the pipe (`DisconnectNamedPipe`); that
    /// write then fails and the connection is cleaned up as usual.
    pub fn set_write_timeout(&self, _timeout: std::time::Duration) -> io::Result<()> {
        Ok(())
    }

    pub fn peer_is_same_user(&self) -> io::Result<bool> {
        let handle = self.file.as_raw_handle() as HANDLE;
        let mut pid: u32 = 0;
        // SAFETY: the handle is a live pipe handle owned by `self.file`.
        let ok = unsafe {
            if self.server {
                GetNamedPipeClientProcessId(handle, &mut pid)
            } else {
                GetNamedPipeServerProcessId(handle, &mut pid)
            }
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(process_user_sid(pid)? == current_user_sid()?)
    }

    /// The client's side: open the pipe named in the token file. Only names of this bridge are
    /// opened; the server may only identify (not impersonate) the client.
    pub fn connect(_dir: &Path, endpoint: &Endpoint) -> io::Result<Self> {
        let name = endpoint
            .pipe
            .as_deref()
            .filter(|n| pipe_rules::is_bridge_pipe_name(n))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "pipe name"))?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .open(name)?;
        let mut conn = Self::new(file);
        conn.server = false;
        Ok(conn)
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        // Taken under the lock: a closer either finished with the handle or will not touch it.
        *self.live.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.file.read(buf)
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

pub struct Closer {
    live: Arc<Mutex<Option<usize>>>,
    server: bool,
}

impl Closer {
    pub fn close(&self) {
        let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(raw) = *live {
            let handle = raw as HANDLE;
            // SAFETY: the handle is still open (the owner clears `live` under this lock before it
            // closes the file); cancelling and disconnecting do not close it.
            unsafe {
                CancelIoEx(handle, null_mut());
                if self.server {
                    DisconnectNamedPipe(handle);
                }
            }
        }
    }
}
