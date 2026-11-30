//! Capture bounded binary streams while the child runs. One process group per observation.
use rustix::{
    fd::AsFd,
    fs::{OFlags, fcntl_getfl, fcntl_setfl},
    process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid},
};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Read, Seek, Write},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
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
pub(super) struct Group {
    pub child: Child,
    pub pid: Pid,
}
impl Group {
    pub fn kill(&self) -> io::Result<()> {
        match kill_process_group(self.pid, Signal::KILL) {
            Err(rustix::io::Errno::SRCH) | Ok(()) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
    pub fn exited(&self) -> io::Result<bool> {
        Ok(waitid(
            WaitId::Pid(self.pid),
            WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT,
        )?
        .is_some())
    }
}
impl Drop for Group {
    fn drop(&mut self) {
        // Keep the leader unreaped until its group has been signalled, preventing PID reuse.
        let _ = self.kill();
        let _ = self.child.wait();
    }
}
pub(super) fn nonblocking(fd: &impl AsFd) -> io::Result<()> {
    Ok(fcntl_setfl(fd, fcntl_getfl(fd)? | OFlags::NONBLOCK)?)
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
    let child = cmd
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()?;
    let mut group = Group {
        pid: Pid::from_child(&child),
        child,
    };
    let mut out = group.child.stdout.take().unwrap();
    let mut err = group.child.stderr.take().unwrap();
    nonblocking(&out)?;
    nonblocking(&err)?;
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
            && let Some(status) = waitid(
                WaitId::Pid(group.pid),
                WaitIdOptions::EXITED | WaitIdOptions::NOWAIT | WaitIdOptions::NOHANG,
            )?
        {
            break match status.exit_status() {
                Some(n) => Status::Exit(n),
                None => Status::Signal(
                    status
                        .terminating_signal()
                        .ok_or_else(|| io::Error::other("unknown process status"))?,
                ),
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
