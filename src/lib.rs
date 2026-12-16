mod data;
mod gpu;
mod source;
mod ui;
use anyhow::{Result, ensure};
use clap::Parser;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use source::Source;
use std::{
    io::IsTerminal,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use ui::{Action, App};

#[derive(Parser)]
#[command(version, about = "Monitor Slurm partitions and your active jobs")]
struct Args {
    /// Always query the local Slurm installation
    #[arg(long, group = "source")]
    local: bool,
    /// Query Slurm using this OpenSSH destination
    #[arg(long, group = "source", value_name = "HOST")]
    ssh: Option<String>,
    /// Query Slurm through an attached VS Code Tunnel Bridge window
    #[arg(long, group = "source", value_name = "HOST")]
    tb: Option<String>,
}
pub fn run() -> Result<()> {
    let args = Args::parse();
    ensure!(
        std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        "Run in an interactive terminal"
    );
    let mut source = if args.local {
        Source::Local
    } else if let Some(host) = args.tb {
        Source::Tunnel(host)
    } else if let Some(host) = args.ssh {
        Source::Ssh(host)
    } else {
        Source::configured()?
    };
    let sockets = tempfile::tempdir()?;
    let mut app = App::default();
    app.source = source.label();
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = stop.clone();
    let (req, requests) = mpsc::channel::<Option<String>>();
    let (send, results) = mpsc::channel();
    let worker = thread::spawn(move || {
        while let Ok(job) = requests.recv() {
            if worker_stop.load(Ordering::Relaxed) {
                break;
            }
            let result = source.read(&worker_stop, &sockets, job.as_deref());
            let label = source.label();
            if send.send((label, job, result)).is_err() {
                break;
            }
        }
    });
    let result = ratatui::run(|terminal| -> Result<()> {
        let mut next = Instant::now();
        loop {
            if let Ok((label, job, result)) = results.try_recv() {
                app.busy = false;
                app.source = label;
                if let Some(id) = job {
                    if let Some(gpu) = app.gpu.as_mut().filter(|g| g.job == id) {
                        gpu.finish(result);
                    }
                } else {
                    match result.and_then(|raw| data::parse(&raw)) {
                        Ok(snapshot) => app.update(snapshot),
                        Err(e) => app.error = Some(format!("{e:#}")),
                    }
                    next = Instant::now() + Duration::from_secs(30);
                }
            }
            if !app.busy {
                if Instant::now() >= next {
                    req.send(None)?;
                    app.busy = true;
                } else if let Some(gpu) = &mut app.gpu
                    && gpu.refresh
                {
                    gpu.refresh = false;
                    req.send(Some(gpu.job.clone()))?;
                    app.busy = true;
                }
            }
            terminal.draw(|f| app.draw(f))?;
            if event::poll(Duration::from_millis(180))?
                && let Event::Key(key) = event::read()?
                && key.kind != KeyEventKind::Release
            {
                if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
                    break;
                }
                match app.key(key.code) {
                    Action::Quit => break,
                    Action::Refresh => next = Instant::now(),
                    Action::None => {}
                }
            }
        }
        Ok(())
    });
    stop.store(true, Ordering::Relaxed);
    drop(req);
    let _ = worker.join();
    result
}
