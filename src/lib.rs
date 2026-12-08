mod data;
mod source;
mod ui;
use anyhow::{Result, ensure};
use clap::Parser;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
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
    #[arg(long, conflicts_with = "ssh")]
    local: bool,
    /// Query Slurm using this OpenSSH destination
    #[arg(long, value_name = "HOST")]
    ssh: Option<String>,
}
pub fn run() -> Result<()> {
    let args = Args::parse();
    ensure!(
        std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        "Run in an interactive terminal"
    );
    let auto = !args.local && args.ssh.is_none();
    let mut source = source::Source::new(args.ssh, auto)?;
    let mut app = App::default();
    app.source = source
        .host
        .clone()
        .unwrap_or_else(|| if auto { "auto".into() } else { "local".into() });
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = stop.clone();
    let (req, requests) = mpsc::channel();
    let (send, results) = mpsc::channel();
    let worker = thread::spawn(move || {
        while requests.recv().is_ok() && !worker_stop.load(Ordering::Relaxed) {
            let result = source.read(&worker_stop);
            let label = source
                .host
                .as_ref()
                .map(|h| format!("ssh {h}"))
                .unwrap_or_else(|| "local".into());
            if send.send((label, result)).is_err() {
                break;
            }
        }
    });
    let result = ratatui::run(|terminal| -> Result<()> {
        let mut next = Instant::now();
        loop {
            if let Ok((label, result)) = results.try_recv() {
                app.busy = false;
                app.source = label;
                match result {
                    Ok(snapshot) => app.update(snapshot),
                    Err(e) => app.error = Some(format!("{e:#}")),
                }
                next = Instant::now() + Duration::from_secs(30);
            }
            if !app.busy && Instant::now() >= next {
                req.send(())?;
                app.busy = true;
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
