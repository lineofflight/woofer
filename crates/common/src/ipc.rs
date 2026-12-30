//! The daemon's socket, a Unix socket. One request line per connection;
//! what is asked and answered is the caller's.

use anyhow::{Context, Result};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

/// What a client holds to the daemon, and the daemon to a client.
pub trait Connection: Read + Write + Send {
    /// Another handle to the same connection, so one thread can read it
    /// while another writes.
    fn try_clone(&self) -> std::io::Result<Box<dyn Connection>>;
    /// Reads no more, through any handle: one waiting to read wakes to
    /// the end. Writing goes on.
    fn close_read(&self) -> std::io::Result<()>;
}

impl Connection for std::os::unix::net::UnixStream {
    fn try_clone(&self) -> std::io::Result<Box<dyn Connection>> {
        Ok(Box::new(std::os::unix::net::UnixStream::try_clone(self)?))
    }

    fn close_read(&self) -> std::io::Result<()> {
        self.shutdown(std::net::Shutdown::Read)
    }
}

/// How long a client may take to say its piece, and to take the reply;
/// and how long a client waits for a reply unless it asks for longer.
pub const TIMEOUT: Duration = Duration::from_secs(2);
/// How long a client has in all to say its piece: a client that drips a
/// byte at a time is cut off here, not held for as long as it likes.
/// Shorter in tests, which wait it out.
const REQUEST_DEADLINE: Duration = if cfg!(test) {
    Duration::from_millis(300)
} else {
    Duration::from_secs(2)
};
/// The longest one read of the request waits, so the deadline is noticed
/// soon after it passes.
const READ_SLICE: Duration = Duration::from_millis(250);
/// The most a client is read for: the longest command names an agent and
/// its 2 folders.
pub const MAX_REQUEST: u64 = 8192;
/// How long the server waits after failing to take a connection: one
/// failure that persists, as with no file descriptors left, would spin.
const ACCEPT_PAUSE: Duration = Duration::from_millis(100);

/// Reads from `inner` until `deadline`, then fails.
struct Deadline<R> {
    inner: R,
    deadline: Instant,
}

impl<R: Read> Read for Deadline<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if Instant::now() >= self.deadline {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        let n = match self.inner.read(buf) {
            // A read timeout is a slice of the deadline: go on until it.
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return self.read(buf);
            }
            other => other?,
        };
        Ok(n)
    }
}

/// Read up to a newline from `reader`, a byte at a time so nothing past it
/// is taken: what the client sends next is for the handler. At most `left`
/// bytes in all.
fn read_line(reader: &mut impl Read, left: &mut u64) -> Result<String> {
    let mut bytes = Vec::new();
    let mut byte = [0u8];
    while *left > 0 {
        if reader.read(&mut byte)? == 0 {
            break;
        }
        *left -= 1;
        bytes.push(byte[0]);
        if byte[0] == b'\n' {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Read one request from `stream`.
fn request(stream: &mut impl Read) -> Result<String> {
    let mut reader = Deadline {
        inner: stream,
        deadline: Instant::now() + REQUEST_DEADLINE,
    };
    let mut left = MAX_REQUEST;
    Ok(read_line(&mut reader, &mut left)?.trim().to_string())
}

/// Read a client's request and hand it, with the client, to `handle`.
/// `ready` readies the stream for the handler, which may keep it.
fn answer<S: Connection + 'static>(
    mut stream: S,
    ready: impl FnOnce(&S),
    handle: &dyn Fn(String, Box<dyn Connection>),
) -> Result<()> {
    let line = request(&mut stream)?;
    ready(&stream);
    handle(line, Box::new(stream));
    Ok(())
}

/// A connection taken, or after a failure, logged, a pause and none.
fn accepted<S>(stream: std::io::Result<S>) -> Option<S> {
    match stream {
        Ok(stream) => Some(stream),
        Err(e) => {
            tracing::debug!("socket: cannot take a connection: {e}");
            std::thread::sleep(ACCEPT_PAUSE);
            None
        }
    }
}

/// `e`, from reading a reply given `within` to come: a read that timed
/// out says so, where the system's words would be "Resource temporarily
/// unavailable".
pub fn unanswered(e: std::io::Error, within: Duration) -> anyhow::Error {
    match e.kind() {
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => {
            anyhow::anyhow!("woofer did not answer within {} s", within.as_secs_f32())
        }
        _ => e.into(),
    }
}

/// The whole reply on `conn`, each read waiting up to `within`, trimmed
/// at the end.
fn read_reply(mut conn: Box<dyn Connection>, within: Duration) -> Result<String> {
    let mut bytes = Vec::new();
    conn.read_to_end(&mut bytes)
        .map_err(|e| unanswered(e, within))?;
    Ok(String::from_utf8_lossy(&bytes).trim_end().to_string())
}

/// Send `line` to the daemon on `path` and return its whole reply.
pub fn send(path: &Path, line: &str) -> Result<String> {
    send_within(path, line, TIMEOUT)
}

/// As `send`, waiting up to `reply_within` for the reply, for a request
/// the daemon takes longer over.
pub fn send_within(path: &Path, line: &str, reply_within: Duration) -> Result<String> {
    read_reply(connect_within(path, line, reply_within)?, reply_within)
}

/// Connect to the daemon on `path` and write `line`; the reply is to be
/// read from the connection, within `TIMEOUT`.
pub fn connect(path: &Path, line: &str) -> Result<Box<dyn Connection>> {
    connect_within(path, line, TIMEOUT)
}

pub use unix::{connect_within, serve};

mod unix {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};

    /// Answer clients on `path` from a thread until the process ends, each
    /// one's first line going to `handle` with the connection. `handle`
    /// must return promptly: a command that streams hands its connection
    /// to a thread of its own. Fails if another daemon already answers
    /// there.
    pub fn serve(
        path: &Path,
        handle: impl Fn(String, Box<dyn Connection>) + Send + Sync + 'static,
    ) -> Result<()> {
        if UnixStream::connect(path).is_ok() {
            anyhow::bail!(
                "woofer is already running (its socket {} answers)",
                path.display()
            );
        }
        let _ = std::fs::remove_file(path);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
            // A directory anyone may write to is fine only with the sticky
            // bit (/tmp), where others cannot replace the socket.
            let mode = std::fs::metadata(dir)?.permissions().mode();
            if mode & 0o002 != 0 && mode & 0o1000 == 0 {
                anyhow::bail!("{} is writable by everyone", dir.display());
            }
        }
        let listener = UnixListener::bind(path)
            .with_context(|| format!("cannot listen on {}", path.display()))?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        std::thread::Builder::new()
            .name("woofer-socket".into())
            .spawn(move || {
                for stream in listener.incoming().filter_map(accepted) {
                    let _ = stream.set_read_timeout(Some(READ_SLICE));
                    let _ = stream.set_write_timeout(Some(TIMEOUT));
                    let ready = |s: &UnixStream| {
                        let _ = s.set_read_timeout(None);
                    };
                    if let Err(e) = answer(stream, ready, &handle) {
                        tracing::debug!("socket client: {e:#}");
                    }
                }
            })?;
        Ok(())
    }

    /// Connect to the daemon on `path` and write `line`; the reply is to be
    /// read from the connection, each read waiting up to `reply_within`.
    pub fn connect_within(
        path: &Path,
        line: &str,
        reply_within: Duration,
    ) -> Result<Box<dyn Connection>> {
        let mut stream = UnixStream::connect(path).with_context(|| {
            format!(
                "woofer is not running; `woofer start` starts it (nothing answers on {})",
                path.display()
            )
        })?;
        stream.set_read_timeout(Some(reply_within))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        writeln!(stream, "{line}")?;
        Ok(Box::new(stream))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// The answer a handler gives: the line it was sent, said back.
    fn reply(line: &str) -> String {
        format!("heard {line}")
    }

    fn echo(line: String, mut conn: Box<dyn Connection>) {
        let _ = writeln!(conn, "{}", reply(&line));
    }

    #[test]
    fn a_long_request_is_cut_off() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d.sock");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = seen.clone();
        serve(&path, move |line, conn| {
            kept.lock().unwrap().push(line.len());
            echo(line, conn);
        })
        .unwrap();
        let started = Instant::now();
        let mut stream = std::os::unix::net::UnixStream::connect(&path).unwrap();
        stream.set_read_timeout(Some(TIMEOUT)).unwrap();
        // The server may close on the unread rest: both can fail.
        let _ = stream.write_all(format!("{}\n", "x".repeat(10_000)).as_bytes());
        let mut reply = Vec::new();
        let _ = stream.read_to_end(&mut reply);
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(String::from_utf8_lossy(&reply).starts_with("heard x"));
        assert_eq!(*seen.lock().unwrap(), [MAX_REQUEST as usize]);
    }

    #[test]
    fn a_slow_reply_is_waited_for_as_long_as_asked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d.sock");
        serve(&path, |line, mut conn| {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                let _ = writeln!(conn, "{}", reply(&line));
            });
        })
        .unwrap();
        let waited = send_within(&path, "off say", Duration::from_secs(2)).unwrap();
        assert_eq!(waited, "heard off say");
        assert!(send_within(&path, "off say", Duration::from_millis(100)).is_err());
    }

    #[test]
    fn a_reply_that_never_comes_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d.sock");
        // Kept open, unanswered.
        let held = Arc::new(Mutex::new(Vec::new()));
        let kept = held.clone();
        serve(&path, move |_, conn| kept.lock().unwrap().push(conn)).unwrap();
        let e = send_within(&path, "status", Duration::from_millis(100)).unwrap_err();
        assert_eq!(e.to_string(), "woofer did not answer within 0.1 s");
    }

    #[test]
    fn a_dripping_client_is_cut_off_and_the_next_is_answered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d.sock");
        serve(&path, echo).unwrap();
        let mut drip = std::os::unix::net::UnixStream::connect(&path).unwrap();
        let dripper = std::thread::spawn(move || {
            for _ in 0..40 {
                if drip.write_all(b"x").is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let started = Instant::now();
        assert_eq!(send(&path, "status").unwrap(), "heard status");
        assert!(started.elapsed() < Duration::from_secs(5));
        dripper.join().unwrap();
    }

    #[test]
    fn the_socket_is_private_and_a_silent_client_does_not_block_the_next() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d.sock");
        serve(&path, echo).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0);
        let _silent = std::os::unix::net::UnixStream::connect(&path).unwrap();
        let started = Instant::now();
        assert_eq!(send(&path, "status").unwrap(), "heard status");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_second_server_on_the_socket_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d.sock");
        serve(&path, echo).unwrap();
        let error = serve(&path, echo).unwrap_err();
        assert!(
            error.to_string().contains("woofer is already running"),
            "{error:#}"
        );
    }

    #[test]
    fn a_handler_keeps_the_connection_to_stream_a_reply() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d.sock");
        serve(&path, |line, mut conn| {
            if line == "hear" {
                std::thread::spawn(move || {
                    let _ = conn.write_all(b"one ");
                    std::thread::sleep(Duration::from_millis(50));
                    let _ = conn.write_all(b"two");
                });
            } else {
                echo(line, conn);
            }
        })
        .unwrap();
        let mut hearing = connect(&path, "hear").unwrap();
        assert_eq!(send(&path, "status").unwrap(), "heard status");
        let mut heard = String::new();
        hearing.read_to_string(&mut heard).unwrap();
        assert_eq!(heard, "one two");
    }

    #[test]
    fn what_follows_the_first_line_reaches_the_handler() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d.sock");
        serve(&path, |line, mut conn| {
            let mut more = Vec::new();
            let mut byte = [0u8];
            while conn.read(&mut byte).unwrap_or(0) == 1 && byte[0] != b'\n' {
                more.push(byte[0]);
            }
            let _ = writeln!(conn, "{line} then {}", String::from_utf8_lossy(&more));
        })
        .unwrap();
        let mut stream = std::os::unix::net::UnixStream::connect(&path).unwrap();
        stream.set_read_timeout(Some(TIMEOUT)).unwrap();
        stream.write_all(b"hear\nmore\n").unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        assert_eq!(reply.trim(), "hear then more");
    }
}
