use anyhow::{Context, Result, bail};
use std::{
    io::{Read, Seek, Write},
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempfile};

pub struct Source {
    pub host: Option<String>,
    pub automatic: bool,
    sockets: TempDir,
}
impl Source {
    pub fn new(host: Option<String>, automatic: bool) -> Result<Self> {
        Ok(Self {
            host,
            automatic,
            sockets: tempfile::tempdir()?,
        })
    }
    pub fn read(&mut self, stop: &AtomicBool) -> Result<crate::data::Snapshot> {
        loop {
            let mut cmd = if let Some(host) = &self.host {
                let mut cmd = Command::new("ssh");
                cmd.args([
                    "-T",
                    "-oBatchMode=yes",
                    "-oConnectTimeout=10",
                    "-oControlMaster=auto",
                    "-oControlPersist=60",
                ])
                .arg("-S")
                .arg(self.sockets.path().join("ssh"))
                .arg("--")
                .arg(host)
                .arg("bash -ls");
                cmd
            } else {
                let mut cmd = Command::new("bash");
                cmd.arg("-ls");
                cmd
            };
            let mut out = tempfile()?;
            let mut err = tempfile()?;
            let mut child = cmd
                .process_group(0)
                .stdin(Stdio::piped())
                .stdout(out.try_clone()?)
                .stderr(err.try_clone()?)
                .spawn()
                .context("Starting Slurm query")?;
            let deadline = Instant::now() + Duration::from_secs(25);
            let sent = child
                .stdin
                .take()
                .unwrap()
                .write_all(include_bytes!("collect.sh"));
            let status = loop {
                if let Some(status) = child.try_wait()? {
                    break status;
                }
                if stop.load(Ordering::Relaxed) || Instant::now() >= deadline {
                    // The child owns this process group, including local Slurm commands.
                    unsafe {
                        libc::kill(-(child.id() as i32), libc::SIGKILL);
                    }
                    child.wait()?;
                    bail!("Query interrupted or timed out");
                }
                thread::sleep(Duration::from_millis(50));
            };
            if self.automatic && status.code() == Some(78) && self.host.is_none() {
                self.host = Some(
                    std::env::var("SLURMTOP_HOST")
                        .ok()
                        .filter(|h| !h.trim().is_empty())
                        .unwrap_or_else(|| "orion".into()),
                );
                self.automatic = false;
                continue;
            }
            if !status.success() {
                err.rewind()?;
                let mut msg = String::new();
                err.read_to_string(&mut msg)?;
                bail!("Query {status}: {}", msg.trim());
            }
            sent?;
            out.rewind()?;
            let mut bytes = Vec::new();
            out.read_to_end(&mut bytes)?;
            return crate::data::parse(&String::from_utf8_lossy(&bytes));
        }
    }
}
