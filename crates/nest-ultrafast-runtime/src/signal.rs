//! Process signals for `app.enableShutdownHooks()`.
//!
//! Node runs the listeners of `process.on('SIGTERM', ...)` on its event loop: Nest's
//! listener closes the application (shutdown hooks, then the server) and sends the
//! signal to the process again with no listener left, so the process ends the way the
//! signal ends it (`process.kill(process.pid, signal)`). Here a C signal handler writes
//! the signal's number into a socket pair, the accept loop reads it, runs the same
//! shutdown, then restores the default action and raises the signal ([`reraise`]).
//!
//! Only the C library that every Rust program links is used (`signal`, `raise`,
//! `write`), through declarations of its own: no other crate is needed.

#[cfg(unix)]
mod unix {
    use std::{
        ffi::{c_int, c_void},
        io::{self, Write},
        os::{
            fd::{IntoRawFd, RawFd},
            unix::net::UnixStream,
        },
        sync::atomic::{AtomicI32, Ordering},
    };

    unsafe extern "C" {
        fn signal(signum: c_int, handler: usize) -> usize;
        fn raise(signum: c_int) -> c_int;
        fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    }

    const SIG_DFL: usize = 0;
    const SIG_ERR: usize = usize::MAX;

    /// The write end of the socket pair, for the handler.
    static WRITE_END: AtomicI32 = AtomicI32::new(-1);

    /// The signal handler: async-signal-safe, it only writes one byte.
    extern "C" fn on_signal(signum: c_int) {
        let fd: RawFd = WRITE_END.load(Ordering::Relaxed);
        if fd >= 0 {
            let byte = signum as u8;
            // SAFETY: `fd` is the non-blocking write end, never closed; a full buffer
            // drops the byte, which only loses a signal that arrives during shutdown.
            unsafe { write(fd, (&raw const byte).cast(), 1) };
        }
    }

    /// The number of a signal Node knows by this name on this platform. The synchronous
    /// fault signals (`SIGSEGV`, `SIGBUS`, `SIGILL`, `SIGFPE`) are left out: a handler
    /// that returns would hide a real fault (and Rust's stack overflow report).
    pub fn number(name: &str) -> Option<c_int> {
        let linux = cfg!(any(target_os = "linux", target_os = "android"));
        Some(match name {
            "SIGHUP" => 1,
            "SIGINT" => 2,
            "SIGQUIT" => 3,
            "SIGTRAP" => 5,
            "SIGABRT" | "SIGIOT" => 6,
            "SIGUSR1" if linux => 10,
            "SIGUSR1" => 30,
            "SIGUSR2" if linux => 12,
            "SIGUSR2" => 31,
            "SIGPIPE" => 13,
            "SIGALRM" => 14,
            "SIGTERM" => 15,
            "SIGCHLD" if linux => 17,
            "SIGCHLD" => 20,
            "SIGCONT" if linux => 18,
            "SIGCONT" => 19,
            "SIGTSTP" if linux => 20,
            "SIGTSTP" => 18,
            "SIGTTIN" => 21,
            "SIGTTOU" => 22,
            "SIGURG" if linux => 23,
            "SIGURG" => 16,
            "SIGXCPU" => 24,
            "SIGXFSZ" => 25,
            "SIGVTALRM" => 26,
            "SIGPROF" => 27,
            "SIGWINCH" => 28,
            "SIGIO" if linux => 29,
            "SIGIO" => 23,
            "SIGSYS" if linux => 31,
            "SIGSYS" => 12,
            "SIGPWR" if linux => 30,
            "SIGINFO" if !linux => 29,
            _ => return None,
        })
    }

    /// The signals being listened to, read from the socket pair.
    pub struct Listener {
        reader: tokio::net::UnixStream,
        names: Vec<(c_int, &'static str)>,
    }

    /// Installs the handler for every name this platform knows (others are events no
    /// one sends, as in Node).
    pub fn listen(names: &[&'static str]) -> io::Result<Listener> {
        let (reader, writer) = UnixStream::pair()?;
        writer.set_nonblocking(true)?;
        reader.set_nonblocking(true)?;
        let previous = WRITE_END.swap(writer.into_raw_fd(), Ordering::Relaxed);
        assert!(previous < 0, "the shutdown signals are listened to once");
        let mut listened = Vec::new();
        for &name in names {
            if let Some(signum) = number(name) {
                // SAFETY: `on_signal` is async-signal-safe.
                if unsafe { signal(signum, on_signal as extern "C" fn(c_int) as usize) } == SIG_ERR
                {
                    return Err(io::Error::last_os_error());
                }
                listened.push((signum, name));
            }
        }
        Ok(Listener {
            reader: tokio::net::UnixStream::from_std(reader)?,
            names: listened,
        })
    }

    impl Listener {
        /// The name of the next signal received.
        pub async fn recv(&mut self) -> &'static str {
            loop {
                if self.reader.readable().await.is_err() {
                    std::future::pending::<()>().await;
                }
                let mut byte = [0u8; 1];
                if let Ok(1) = self.reader.try_read(&mut byte)
                    && let Some(&(_, name)) = self
                        .names
                        .iter()
                        .find(|(signum, _)| *signum == c_int::from(byte[0]))
                {
                    return name;
                }
            }
        }
    }

    /// `process.kill(process.pid, signal)` once no listener is left: the signal's
    /// default action. If that does not end the process (`SIGWINCH`, `SIGCHLD`, ...
    /// are ignored by default), it ends as Node's does with nothing left to run.
    pub fn reraise(name: &str) -> ! {
        let _ = io::stdout().flush();
        let _ = io::stderr().flush();
        if let Some(signum) = number(name) {
            // SAFETY: restoring the default action and raising a signal.
            unsafe {
                signal(signum, SIG_DFL);
                raise(signum);
            }
        }
        std::process::exit(0)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn numbers_of_the_default_shutdown_signals() {
            assert_eq!(number("SIGTERM"), Some(15));
            assert_eq!(number("SIGINT"), Some(2));
            assert_eq!(number("SIGHUP"), Some(1));
            assert!(number("SIGUSR2").is_some());
            // Fault signals are not caught; unknown names are no signals.
            assert_eq!(number("SIGSEGV"), None);
            assert_eq!(number("SIGFOO"), None);
        }
    }
}

#[cfg(unix)]
pub(crate) use unix::{Listener, listen, reraise};

#[cfg(not(unix))]
mod other {
    use std::io;

    /// Signals are not listened to on this platform.
    pub struct Listener;

    pub fn listen(_: &[&'static str]) -> io::Result<Listener> {
        Ok(Listener)
    }

    impl Listener {
        pub async fn recv(&mut self) -> &'static str {
            std::future::pending().await
        }
    }

    pub fn reraise(_: &str) -> ! {
        std::process::exit(0)
    }
}

#[cfg(not(unix))]
pub(crate) use other::{Listener, listen, reraise};
