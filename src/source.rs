use anyhow::{Context, Result, bail, ensure};
use std::{
    io::{ErrorKind, Read, Seek, Write},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempfile};

const COLLECT: &str = concat!(include_str!("slurm-env.sh"), include_str!("collect.sh"));

#[derive(Debug, PartialEq)]
pub enum Source {
    Auto,
    Local,
    Ssh(String),
    Tunnel(String),
}

impl Source {
    pub fn configured() -> Result<Self> {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::home_dir().map(|home| home.join(".config")));
        let Some(config) = config else {
            return Ok(Self::Auto);
        };
        Self::from_config(&config.join("slurmtop/tb-host"))
    }

    fn from_config(path: &Path) -> Result<Self> {
        let contents = match std::fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Self::Auto),
            Err(e) => return Err(e).with_context(|| format!("Reading {}", path.display())),
        };
        let host = contents.trim();
        ensure!(
            !host.is_empty() && !host.contains(char::is_whitespace) && !host.starts_with('-'),
            "Expected one Tunnel Bridge host in {}",
            path.display()
        );
        Ok(Self::Tunnel(host.to_owned()))
    }

    pub fn label(&self) -> String {
        match self {
            Self::Auto => "auto".into(),
            Self::Local => "local".into(),
            Self::Ssh(host) => format!("ssh {host}"),
            Self::Tunnel(host) => format!("tb {host}"),
        }
    }

    fn command(&self, sockets: &TempDir, script: &str) -> Command {
        match self {
            Self::Auto | Self::Local => {
                let mut cmd = Command::new("bash");
                cmd.arg("-ls").stdin(Stdio::piped());
                cmd
            }
            Self::Ssh(host) => {
                let mut cmd = Command::new("ssh");
                cmd.args([
                    "-T",
                    "-oBatchMode=yes",
                    "-oConnectTimeout=10",
                    "-oControlMaster=auto",
                    "-oControlPersist=60",
                ])
                .arg("-S")
                .arg(sockets.path().join("ssh"))
                .arg("--")
                .arg(host)
                .arg("bash -ls")
                .stdin(Stdio::piped());
                cmd
            }
            Self::Tunnel(host) => {
                let mut cmd = Command::new("tb");
                cmd.args(["--timeout", "45", "-N", "exec", host, script])
                    .stdin(Stdio::null());
                cmd
            }
        }
    }

    pub fn read(
        &mut self,
        stop: &AtomicBool,
        sockets: &TempDir,
        job: Option<&str>,
    ) -> Result<String> {
        let probe = job.map(crate::gpu::script).transpose()?;
        let script = probe.as_deref().unwrap_or(COLLECT);
        loop {
            let mut cmd = self.command(sockets, script);
            let mut out = tempfile()?;
            let mut err = tempfile()?;
            let mut child = cmd
                .process_group(0)
                .stdout(out.try_clone()?)
                .stderr(err.try_clone()?)
                .spawn()
                .with_context(|| format!("Starting {} query", self.label()))?;
            // Let tb report its own deadline before the local watchdog intervenes.
            let timeout = if matches!(self, Self::Tunnel(_)) {
                50
            } else {
                25
            };
            let deadline = Instant::now() + Duration::from_secs(timeout);
            let sent = child
                .stdin
                .take()
                .map(|mut stdin| stdin.write_all(script.as_bytes()))
                .transpose();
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
            if *self == Self::Auto && status.code() == Some(78) {
                *self = Self::Ssh(
                    std::env::var("SLURMTOP_HOST")
                        .ok()
                        .filter(|h| !h.trim().is_empty())
                        .unwrap_or_else(|| "orion".into()),
                );
                continue;
            }
            if *self == Self::Auto && status.success() {
                *self = Self::Local;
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
            return Ok(String::from_utf8_lossy(&bytes).into_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_tunnel_runs_collector_as_one_noninteractive_command() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tb-host");
        assert_eq!(Source::from_config(&path).unwrap(), Source::Auto);
        std::fs::write(&path, "my-tunnel\n").unwrap();
        let source = Source::from_config(&path).unwrap();
        assert_eq!(source.label(), "tb my-tunnel");
        let cmd = source.command(&dir, COLLECT);
        assert_eq!(cmd.get_program(), "tb");
        assert!(
            cmd.get_args()
                .eq(["--timeout", "45", "-N", "exec", "my-tunnel", COLLECT])
        );
        std::fs::write(&path, "  ").unwrap();
        assert!(Source::from_config(&path).is_err());
    }
}
