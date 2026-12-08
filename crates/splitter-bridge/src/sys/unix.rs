//! Linux and macOS: a Unix domain socket in a folder only the user can open.
//!
//! * The folder is made with mode 0700, must belong to the user and must not be a link; a folder
//!   that is open to others is closed (0700) or, if it belongs to someone else, refused.
//! * The socket is 0600. Nobody else can reach it anyway (the folder is 0700); the mode is a
//!   second wall.
//! * The token file is written new (`O_CREAT|O_EXCL`, never through a link) with mode 0600 and
//!   moved into place, so a reader sees the whole token or none.
//! * Each side checks that the other end of the socket runs as the same user (`SO_PEERCRED` on
//!   Linux, `getpeereid`, which reads `LOCAL_PEERCRED`, on macOS and the BSDs).
//!
//! The only `unsafe` code is the two libc calls for the user ids.
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

pub const SOCKET_NAME: &str = "bridge.sock";

/// Longest socket path the platform takes (`sun_path` minus the final NUL; macOS has 104).
#[cfg(any(target_os = "linux", target_os = "android"))]
const MAX_SOCKET_PATH: usize = 107;
#[cfg(not(any(target_os = "linux", target_os = "android")))]
const MAX_SOCKET_PATH: usize = 103;

fn denied(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, what.to_string())
}

pub fn current_uid() -> u32 {
    // SAFETY: geteuid has no preconditions and cannot fail.
    unsafe { libc::geteuid() }
}

/// The user id of the process at the other end of `stream`.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: u32::MAX,
        gid: u32::MAX,
    };
    let mut len = libc::socklen_t::try_from(std::mem::size_of::<libc::ucred>())
        .map_err(|_| io::Error::other("ucred size"))?;
    // SAFETY: `cred` and `len` are valid for writes of the sizes given; the fd is a live socket
    // owned by `stream` for the duration of the call.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast(),
            &mut len,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    if usize::try_from(len).ok() != Some(std::mem::size_of::<libc::ucred>()) {
        return Err(io::Error::other("short peer credentials"));
    }
    Ok(cred.uid)
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd",
    target_os = "dragonfly"
))]
pub fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    let mut uid: libc::uid_t = libc::uid_t::MAX;
    let mut gid: libc::gid_t = libc::gid_t::MAX;
    // SAFETY: both out-pointers are valid; the fd is a live socket owned by `stream`.
    let rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(uid)
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd",
    target_os = "dragonfly"
)))]
pub fn peer_uid(_stream: &UnixStream) -> io::Result<u32> {
    // Without a way to learn the peer's user the bridge refuses every connection.
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

/// Checks that `meta` (from `symlink_metadata`) is a real folder of this user, open to nobody else.
fn check_private_dir(meta: &fs::Metadata) -> io::Result<()> {
    if !meta.file_type().is_dir() {
        return Err(denied("bridge folder is not a plain folder"));
    }
    if meta.uid() != current_uid() {
        return Err(denied("bridge folder belongs to another user"));
    }
    if meta.mode() & 0o077 != 0 {
        return Err(denied("bridge folder is open to other users"));
    }
    Ok(())
}

/// Makes (or checks) the bridge folder: 0700, owned by the user, not a link. A folder of the user
/// that is open to others is closed to 0700 first.
pub fn prepare_private_dir(dir: &Path) -> io::Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if let Some(parent) = dir.parent() {
                fs::create_dir_all(parent)?;
            }
            DirBuilder::new().mode(0o700).create(dir)?;
        }
        Err(e) => return Err(e),
    }
    let meta = fs::symlink_metadata(dir)?;
    if meta.file_type().is_dir() && meta.uid() == current_uid() && meta.mode() & 0o077 != 0 {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    check_private_dir(&fs::symlink_metadata(dir)?)
}

/// The client's check of the folder: it does not change anything, it refuses.
pub fn verify_private_dir(dir: &Path) -> io::Result<()> {
    check_private_dir(&fs::symlink_metadata(dir)?)
}

/// Identity of a file we made, so we only ever remove that file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileId {
    dev: u64,
    ino: u64,
}

fn file_id(path: &Path) -> io::Result<FileId> {
    let m = fs::symlink_metadata(path)?;
    Ok(FileId {
        dev: m.dev(),
        ino: m.ino(),
    })
}

/// Removes `path` only if it is still the file we made.
pub fn remove_if_ours(path: &Path, id: FileId) {
    if file_id(path).ok() == Some(id) {
        let _ = fs::remove_file(path);
    }
}

/// Clears a leftover of an earlier run at `path` (an app that ended without cleaning up): only a
/// socket or regular file of this user is removed; anything else is refused.
fn clear_leftover(path: &Path, socket: bool) -> io::Result<()> {
    use std::os::unix::fs::FileTypeExt;
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(m) => {
            let kind_ok = if socket {
                m.file_type().is_socket()
            } else {
                m.file_type().is_file()
            };
            if kind_ok && m.uid() == current_uid() {
                fs::remove_file(path)
            } else {
                Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "unexpected file in the bridge folder",
                ))
            }
        }
    }
}

/// Writes `bytes` as a new file at `path`, readable by the user only: a temporary file made with
/// `O_EXCL|O_NOFOLLOW` and mode 0600, then moved into place.
pub fn write_private_file(path: &Path, bytes: &[u8]) -> io::Result<FileId> {
    let tmp = path.with_extension("tmp");
    clear_leftover(&tmp, false)?;
    clear_leftover(path, false)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&tmp)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = written.and_then(|()| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    file_id(path)
}

/// Reads a small file the user alone may read (the token file): refused when it is a link, not a
/// plain file, someone else's, or readable by others.
pub fn read_private_file(path: &Path, max: u64) -> io::Result<Vec<u8>> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .map_err(|e| match e.raw_os_error() {
            // O_NOFOLLOW on a link ends in ELOOP, which std leaves uncategorised: say what it
            // means, so the caller does not mistake a planted link for a missing file.
            Some(libc::ELOOP) => denied("token file is a link"),
            _ => e,
        })?;
    let meta = file.metadata()?;
    if !meta.file_type().is_file() || meta.uid() != current_uid() || meta.mode() & 0o077 != 0 {
        return Err(denied("token file is not private"));
    }
    let mut bytes = Vec::new();
    file.take(max).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The listening end.
pub struct Listener {
    listener: UnixListener,
    path: PathBuf,
    id: FileId,
}

/// Where the client finds the server (nothing beyond the folder on Unix).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Endpoint;

impl Endpoint {
    pub fn pipe_name(&self) -> Option<&str> {
        None
    }
    pub fn from_pipe_name(_name: Option<String>) -> Self {
        Self
    }
}

impl Listener {
    /// Binds the socket in the (prepared) folder `dir`, mode 0600.
    pub fn bind(dir: &Path) -> io::Result<(Self, Endpoint)> {
        let path = dir.join(SOCKET_NAME);
        if path.as_os_str().len() > MAX_SOCKET_PATH {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "bridge folder path too long for a socket",
            ));
        }
        clear_leftover(&path, true)?;
        let listener = UnixListener::bind(&path)?;
        // The folder is 0700, so nobody else can reach the socket between bind and chmod.
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        let id = file_id(&path)?;
        Ok((Self { listener, path, id }, Endpoint))
    }

    pub fn accept(&self) -> io::Result<Conn> {
        let (stream, _) = self.listener.accept()?;
        Ok(Conn { stream })
    }

    /// Wakes a blocked [`Listener::accept`] (on shutdown) by connecting once.
    pub fn wake(&self) {
        let _ = UnixStream::connect(&self.path);
    }

    /// Removes the socket file, if it is still ours.
    pub fn remove(&self) {
        remove_if_ours(&self.path, self.id);
    }
}

/// One connection, either end.
pub struct Conn {
    stream: UnixStream,
}

/// Closes a connection from another thread: a blocked read or write on it returns at once.
pub struct Closer {
    stream: UnixStream,
}

impl Closer {
    pub fn close(&self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

impl Conn {
    pub fn closer(&self) -> io::Result<Closer> {
        Ok(Closer {
            stream: self.stream.try_clone()?,
        })
    }

    /// The process at the other end runs as this user.
    pub fn peer_is_same_user(&self) -> io::Result<bool> {
        Ok(peer_uid(&self.stream)? == current_uid())
    }

    /// A write that cannot go on for `timeout` (the other end does not read) fails instead of
    /// blocking (`SO_SNDTIMEO`). The server's watchdog bounds the whole answer on top of this.
    pub fn set_write_timeout(&self, timeout: std::time::Duration) -> io::Result<()> {
        self.stream.set_write_timeout(Some(timeout))
    }

    /// The client's side: connect to the server in `dir`.
    pub fn connect(dir: &Path, _endpoint: &Endpoint) -> io::Result<Self> {
        Ok(Self {
            stream: UnixStream::connect(dir.join(SOCKET_NAME))?,
        })
    }
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.stream.read(buf)
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

/// For tests: the mode bits of `path` (no links followed).
pub fn mode_of(path: &Path) -> io::Result<u32> {
    Ok(fs::symlink_metadata(path)?.mode() & 0o7777)
}
