//! Supervise case-owned process groups and relay bytes between their standard streams.
use super::{
    model::Channel,
    process::{Group, Observation, Status, nonblocking},
};
use rustix::{
    fd::AsFd,
    process::{Pid, WaitId, WaitIdOptions, waitid},
};
use std::{
    collections::{BTreeMap, HashMap},
    io::{self, Read, Write},
    os::unix::process::CommandExt,
    process::{ChildStderr, ChildStdin, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};

struct Capture<Pipe> {
    pipe: Pipe,
    bytes: Vec<u8>,
    eof: bool,
}
impl<Pipe: AsFd + Read> Capture<Pipe> {
    fn new(pipe: Pipe) -> io::Result<Self> {
        nonblocking(&pipe)?;
        Ok(Self {
            pipe,
            bytes: vec![],
            eof: false,
        })
    }
    fn read(&mut self, limit: usize) -> io::Result<bool> {
        if self.eof {
            return Ok(false);
        }
        let mut chunk = [0; 16 * 1024];
        match self.pipe.read(&mut chunk) {
            Ok(0) => {
                self.eof = true;
                Ok(true)
            }
            Ok(n) => {
                let retained = n.min(limit - self.bytes.len());
                self.bytes.extend_from_slice(&chunk[..retained]);
                if retained < n {
                    return Err(io::Error::new(
                        io::ErrorKind::FileTooLarge,
                        "process capture limit exceeded",
                    ));
                }
                Ok(true)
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
    /// Collect bytes already buffered in the pipe at failure, up to the bound.
    fn into_prefix(mut self, limit: usize) -> Vec<u8> {
        while self.bytes.len() < limit && matches!(self.read(limit), Ok(true)) {}
        self.bytes
    }
}
struct Running {
    group: Group,
    input: Option<ChildStdin>,
    out: Capture<ChildStdout>,
    err: Capture<ChildStderr>,
}
impl Running {
    fn spawn(mut cmd: Command) -> io::Result<Self> {
        let child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()?;
        let pid = Pid::from_child(&child);
        let mut group = Group { child, pid };
        let input = group.child.stdin.take().unwrap();
        nonblocking(&input)?;
        let out = Capture::new(group.child.stdout.take().unwrap())?;
        let err = Capture::new(group.child.stderr.take().unwrap())?;
        Ok(Self {
            group,
            input: Some(input),
            out,
            err,
        })
    }
    fn drain(&mut self, limit: usize) -> io::Result<bool> {
        let out = self.out.read(limit)?;
        Ok(self.err.read(limit)? || out)
    }
}
fn tick(deadline: Instant, progress: bool, op: &str) -> io::Result<()> {
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("{op} timeout"),
        ));
    }
    if !progress {
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}
pub struct Processes {
    jobs: HashMap<String, Running>,
    limit: usize,
    timeout: Duration,
}
impl Processes {
    pub fn new(limit: usize, timeout_ms: u64) -> Self {
        Self {
            jobs: HashMap::new(),
            limit,
            timeout: Duration::from_millis(timeout_ms),
        }
    }
    pub fn start(&mut self, id: &str, cmd: Command) -> io::Result<()> {
        self.jobs.insert(id.into(), Running::spawn(cmd)?);
        Ok(())
    }
    pub fn ready(
        &mut self,
        id: &str,
        channel: &Channel,
        prefix: &[u8],
        timeout_ms: u64,
    ) -> io::Result<()> {
        if prefix.is_empty() || prefix.len() > self.limit {
            return Err(io::Error::other("invalid readiness prefix length"));
        }
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        let job = self
            .jobs
            .get_mut(id)
            .ok_or_else(|| io::Error::other("unknown running process"))?;
        loop {
            let progress = job.drain(self.limit)?;
            let (observed, eof) = match channel {
                Channel::Stdout => (&job.out.bytes, job.out.eof),
                Channel::Stderr => (&job.err.bytes, job.err.eof),
            };
            if observed.starts_with(prefix) {
                if job.group.exited()? {
                    return Err(io::Error::other("process exited before readiness"));
                }
                return Ok(());
            }
            if !prefix.starts_with(observed) || eof {
                return Err(io::Error::other("readiness prefix mismatch or EOF"));
            }
            tick(deadline, progress, "readiness")?;
        }
    }
    pub fn stream(&mut self, from: &str, to: &str) -> io::Result<usize> {
        let deadline = Instant::now() + self.timeout;
        let [Some(src), Some(dest)] = self.jobs.get_disjoint_mut([from, to]) else {
            return Err(io::Error::other("stream requires two running processes"));
        };
        let mut offset = 0;
        loop {
            let read = src.drain(self.limit)?;
            let mut progress = dest.drain(self.limit)? || read;
            if offset < src.out.bytes.len() {
                let stdin = dest
                    .input
                    .as_mut()
                    .ok_or_else(|| io::Error::other("destination stdin is closed"))?;
                match stdin.write(&src.out.bytes[offset..]) {
                    Ok(0) => {
                        return Err(io::Error::new(
                            io::ErrorKind::WriteZero,
                            "failed to stream data",
                        ));
                    }
                    Ok(n) => {
                        offset += n;
                        progress = true
                    }
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                        ) => {}
                    Err(e) => return Err(e),
                }
            }
            if src.out.eof && offset == src.out.bytes.len() {
                dest.input.take();
                return Ok(offset);
            }
            tick(deadline, progress, "stream")?;
        }
    }
    /// A deadline or overflow ends the entire case. Preserve the prefix from
    /// every open stream, including the other endpoint of a failed transfer.
    pub fn interrupt(&mut self, reason: io::ErrorKind) -> BTreeMap<String, Observation> {
        if !matches!(
            reason,
            io::ErrorKind::TimedOut | io::ErrorKind::FileTooLarge
        ) {
            return BTreeMap::new();
        }
        for job in self.jobs.values() {
            let _ = job.group.kill();
        }
        self.jobs
            .drain()
            .map(|(id, job)| {
                let status = if reason == io::ErrorKind::TimedOut {
                    Status::Timeout
                } else {
                    Status::CaptureLimit
                };
                (
                    id,
                    Observation {
                        status,
                        stdout: job.out.into_prefix(self.limit),
                        stderr: job.err.into_prefix(self.limit),
                    },
                )
            })
            .collect()
    }
    pub fn finish(&mut self, id: &str, cancel: bool) -> io::Result<Observation> {
        let deadline = Instant::now() + self.timeout;
        let job = self
            .jobs
            .get_mut(id)
            .ok_or_else(|| io::Error::other("unknown running process"))?;
        if cancel {
            job.group.kill()?
        }
        job.input.take();
        loop {
            let progress = job.drain(self.limit)?;
            let opts = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
            if job.out.eof
                && job.err.eof
                && let Some(ended) = waitid(WaitId::Pid(job.group.pid), opts)?
            {
                let status = if let Some(code) = ended.exit_status() {
                    Status::Exit(code)
                } else {
                    Status::Signal(
                        ended
                            .terminating_signal()
                            .ok_or_else(|| io::Error::other("unknown process status"))?,
                    )
                };
                let job = self
                    .jobs
                    .remove(id)
                    .expect("process stays registered until completion");
                return Ok(Observation {
                    status,
                    stdout: job.out.bytes,
                    stderr: job.err.bytes,
                });
            }
            tick(deadline, progress, "process finish")?;
        }
    }
}
