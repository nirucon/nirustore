//! A job in a pseudo-terminal that NIRUSTORE owns. The commands see a
//! real terminal: sudo asks for the password there (with echo off), apt
//! and pacman ask their questions there, and Ctrl+C is delivered by the
//! terminal itself, so it reaches the package manager even when it runs as
//! root. The window reads the output and types the answers. The password
//! goes from the keyboard to the terminal and nowhere else: it is never
//! written to a file, an argument or the environment.
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;

pub enum Event {
    Output(Vec<u8>),
    /// The job ended: its exit code, or the signal that ended it.
    Exit {
        code: Option<i32>,
        signal: Option<i32>,
    },
}

pub struct Job {
    master: OwnedFd,
    pub pid: u32,
}

fn cvt(r: libc::c_int) -> std::io::Result<libc::c_int> {
    if r < 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(r)
    }
}

/// Start `sh -c SCRIPT` in a new terminal of `cols` x `rows`. Output and
/// the end arrive on `tx`; `wake` is called after each.
pub fn spawn(
    script: &str,
    cols: u16,
    rows: u16,
    env: &[(&str, &str)],
    tx: Sender<Event>,
    wake: impl Fn() + Send + 'static,
) -> std::io::Result<Job> {
    // SAFETY: plain libc calls on descriptors this function owns.
    let master = unsafe {
        let fd = cvt(libc::posix_openpt(
            libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC,
        ))?;
        OwnedFd::from_raw_fd(fd)
    };
    let m = master.as_raw_fd();
    unsafe {
        cvt(libc::grantpt(m))?;
        cvt(libc::unlockpt(m))?;
    }
    let mut name = [0 as libc::c_char; 128];
    unsafe { cvt(libc::ptsname_r(m, name.as_mut_ptr(), name.len()))? };
    let path = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    let ws = libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    unsafe { libc::ioctl(m, libc::TIOCSWINSZ, &ws) };
    let slave = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)?;
    let mut cmd = Command::new("sh");
    cmd.arg("-c")
        .arg(script)
        .stdin(Stdio::from(slave.try_clone()?))
        .stdout(Stdio::from(slave.try_clone()?))
        .stderr(Stdio::from(slave))
        // A plain terminal: no colours to strip, no full-screen dialogs.
        .env("TERM", "dumb")
        .env_remove("COLUMNS")
        .env_remove("LINES");
    for (k, v) in env {
        cmd.env(k, v);
    }
    // SAFETY: only async-signal-safe calls between fork and exec.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            // A program started in the background of a shell inherits an
            // ignored SIGINT; the job must stop on Ctrl+C like in a
            // terminal.
            for sig in [
                libc::SIGINT,
                libc::SIGQUIT,
                libc::SIGTERM,
                libc::SIGHUP,
                libc::SIGPIPE,
            ] {
                libc::signal(sig, libc::SIG_DFL);
            }
            Ok(())
        });
    }
    let mut child = cmd.spawn()?;
    let pid = child.id();
    let reader = master.try_clone()?;
    std::thread::Builder::new()
        .name("nirustore-job".into())
        .spawn(move || {
            let mut f = File::from(reader);
            let fd = f.as_raw_fd();
            let mut buf = vec![0u8; 16 * 1024];
            let mut exited = None;
            loop {
                // Wait for output, and look whether the job has ended: a
                // program it left behind may keep the terminal open.
                let mut pfd = libc::pollfd {
                    fd,
                    events: libc::POLLIN,
                    revents: 0,
                };
                let r = unsafe { libc::poll(&mut pfd, 1, 250) };
                if r == 0 {
                    if let Ok(Some(st)) = child.try_wait() {
                        exited = Some(st);
                        break;
                    }
                    continue;
                }
                match f.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if tx.send(Event::Output(buf[..n].to_vec())).is_err() {
                            break;
                        }
                        wake();
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    // EIO: every holder of the terminal closed it.
                    Err(_) => break,
                }
            }
            let st = exited.or_else(|| child.wait().ok());
            use std::os::unix::process::ExitStatusExt;
            let _ = tx.send(Event::Exit {
                code: st.and_then(|s| s.code()),
                signal: st.and_then(|s| s.signal()),
            });
            wake();
        })?;
    Ok(Job { master, pid })
}

impl Job {
    /// Type into the terminal.
    pub fn write(&self, bytes: &[u8]) {
        let mut off = 0;
        while off < bytes.len() {
            let n = unsafe {
                libc::write(
                    self.master.as_raw_fd(),
                    bytes[off..].as_ptr() as *const libc::c_void,
                    bytes.len() - off,
                )
            };
            if n <= 0 {
                break;
            }
            off += n as usize;
        }
    }

    /// Ctrl+C, as the terminal sends it to whatever runs in front.
    pub fn interrupt(&self) {
        self.write(b"\x03");
    }

    /// The terminal does not echo: a password is being read.
    pub fn echo_off(&self) -> bool {
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        let r = unsafe { libc::tcgetattr(self.master.as_raw_fd(), &mut t) };
        r == 0 && t.c_lflag & libc::ECHO == 0
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let ws = libc::winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        unsafe { libc::ioctl(self.master.as_raw_fd(), libc::TIOCSWINSZ, &ws) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    fn collect(rx: &std::sync::mpsc::Receiver<Event>, until: &str) -> (String, Option<i32>) {
        let mut out = Vec::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            match rx.recv_timeout(left) {
                Ok(Event::Output(b)) => {
                    out.extend(b);
                    if !until.is_empty() && String::from_utf8_lossy(&out).contains(until) {
                        return (String::from_utf8_lossy(&out).into_owned(), None);
                    }
                }
                Ok(Event::Exit { code, .. }) => {
                    return (String::from_utf8_lossy(&out).into_owned(), code)
                }
                Err(_) => panic!("timed out: {}", String::from_utf8_lossy(&out)),
            }
        }
    }

    #[test]
    fn a_real_terminal_with_a_hidden_answer() {
        let (tx, rx) = channel();
        // A stand-in for sudo: echo off, read a line, echo on.
        let job = spawn(
            "test -t 0 && echo tty; stty -echo; printf 'Password: '; read p; stty echo; echo; echo \"got ${#p}\"; exit 7",
            80,
            24,
            &[],
            tx,
            || {},
        )
        .unwrap();
        let (out, _) = collect(&rx, "Password: ");
        assert!(out.contains("tty"));
        // The terminal driver changes the mode a moment after the prompt.
        std::thread::sleep(Duration::from_millis(100));
        assert!(job.echo_off());
        job.write(b"secret\n");
        let (out, code) = collect(&rx, "");
        assert!(out.contains("got 6"), "{out}");
        assert!(!out.contains("secret"));
        assert_eq!(code, Some(7));
    }

    #[test]
    fn ctrl_c_stops_the_job() {
        let (tx, rx) = channel();
        let job = spawn("echo ready; sleep 30", 80, 24, &[], tx, || {}).unwrap();
        collect(&rx, "ready");
        // As a person would: a moment after the start (a Ctrl+C in the
        // very instant a shell starts its next command can be lost, in
        // any terminal).
        std::thread::sleep(Duration::from_millis(150));
        job.interrupt();
        let t = std::time::Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_secs(10)).unwrap() {
                Event::Exit { code, signal } => {
                    assert!(code != Some(0) || signal.is_some());
                    break;
                }
                Event::Output(_) => {}
            }
        }
        assert!(t.elapsed() < Duration::from_secs(5));
    }
}
