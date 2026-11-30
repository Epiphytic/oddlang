//! Capture bounded binary streams while the child runs. One process group per observation.
use rustix::{
    fd::AsFd,
    fs::{OFlags, fcntl_getfl, fcntl_setfl},
    process::{Pid, Signal, kill_process_group},
};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Read, Seek, Write},
    os::unix::process::{CommandExt, ExitStatusExt},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Exit(i32),
    Signal(i32),
    Timeout,
    CaptureLimit,
}
pub struct Observation {
    pub status: Status,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}
struct Child(std::process::Child);
impl Drop for Child {
    fn drop(&mut self) {
        if let Some(pid) = Pid::from_raw(self.0.id() as i32) {
            let _ = kill_process_group(pid, Signal::KILL);
        }
        let _ = self.0.wait();
    }
}
fn nonblock(pipe: &impl AsFd) -> io::Result<()> {
    Ok(fcntl_setfl(pipe, fcntl_getfl(pipe)? | OFlags::NONBLOCK)?)
}
fn capture(pipe: &mut impl Read, bytes: &mut Vec<u8>, limit: usize) -> io::Result<bool> {
    let mut buf = [0; 16384];
    match pipe.read(&mut buf) {
        Ok(0) => Ok(true),
        Ok(n) => {
            bytes.extend_from_slice(&buf[..n.min(limit + 1 - bytes.len())]);
            Ok(false)
        }
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
            ) =>
        {
            Ok(false)
        }
        Err(e) => Err(e),
    }
}
pub fn invoke(
    mut cmd: Command,
    input: &[u8],
    timeout: u64,
    limit: usize,
) -> io::Result<Observation> {
    let mut stdin = tempfile::tempfile()?;
    stdin.write_all(input)?;
    stdin.rewind()?;
    let mut child = Child(
        cmd.stdin(stdin)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()?,
    );
    let mut out = child.0.stdout.take().unwrap();
    let mut err = child.0.stderr.take().unwrap();
    nonblock(&out)?;
    nonblock(&err)?;
    let start = Instant::now();
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let status = loop {
        let before = (stdout.len(), stderr.len());
        let eof_out = capture(&mut out, &mut stdout, limit)?;
        let eof_err = capture(&mut err, &mut stderr, limit)?;
        if stdout.len() > limit || stderr.len() > limit {
            stdout.truncate(limit);
            stderr.truncate(limit);
            break Status::CaptureLimit;
        }
        if eof_out
            && eof_err
            && let Some(status) = child.0.try_wait()?
        {
            break match status.code() {
                Some(n) => Status::Exit(n),
                None => Status::Signal(status.signal().unwrap_or_default()),
            };
        }
        if start.elapsed() >= Duration::from_millis(timeout) {
            break Status::Timeout;
        }
        if before == (stdout.len(), stderr.len()) {
            std::thread::sleep(Duration::from_millis(2))
        }
    };
    Ok(Observation {
        status,
        stdout,
        stderr,
    })
}
