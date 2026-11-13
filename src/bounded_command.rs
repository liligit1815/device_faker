//! Bound subprocess duration and output without an unbounded pipe reader/join.
use anyhow::{Result, bail};
use std::{
    io::{self, Read},
    os::{fd::AsRawFd, unix::process::CommandExt},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub fn output(command: &mut Command, timeout: Duration) -> Result<String> {
    output_with_limit(command, timeout, 64 * 1024)
}
pub fn output_with_limit(command: &mut Command, timeout: Duration, limit: usize) -> Result<String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()?;
    let mut stdout = child.stdout.take().expect("piped stdout");
    let mut stderr = child.stderr.take().expect("piped stderr");
    for fd in [stdout.as_raw_fd(), stderr.as_raw_fd()] {
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::last_os_error().into());
        }
    }
    let start = Instant::now();
    let mut text = Vec::new();
    let mut closed = [false; 2];
    let mut status = None;
    let result = (|| -> Result<()> {
        loop {
            for (index, pipe) in [&mut stdout as &mut dyn Read, &mut stderr as &mut dyn Read]
                .into_iter()
                .enumerate()
            {
                let mut buffer = [0; 4096];
                loop {
                    match pipe.read(&mut buffer) {
                        Ok(0) => {
                            closed[index] = true;
                            break;
                        }
                        Ok(n) => {
                            text.extend_from_slice(&buffer[..n]);
                            if text.len() > limit {
                                bail!("command output too large");
                            }
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Err(e) => return Err(e.into()),
                    }
                }
            }
            if status.is_none() {
                status = child.try_wait()?;
            }
            if let Some(status) = status
                && closed.iter().all(|closed| *closed)
            {
                if !status.success() {
                    bail!("command failed with {status}");
                }
                return Ok(());
            }
            if start.elapsed() >= timeout {
                bail!("command timed out");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    })();
    if status.is_none() {
        // The child is still owned/unreaped, so this process group cannot have
        // been reused by an unrelated process.
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGKILL);
        }
        let _ = child.wait();
    }
    result?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}
