use crate::data::{Job, Snapshot};
use crate::gpu::GpuDetail;
use crossterm::event::KeyCode;
use ratatui::{prelude::*, widgets::*};
use std::time::Instant;

const NAMES: [&str; 3] = ["Partitions", "Pending", "Running & other"];
// Xterm palette: cornflower, amber and jade.
const ACCENTS: [Color; 3] = [Color::Indexed(111), Color::Indexed(222), Color::Indexed(79)];
const BORDERS: [Color; 3] = [Color::Indexed(67), Color::Indexed(137), Color::Indexed(36)];
#[derive(Default)]
pub struct App {
    pub data: Snapshot,
    pub source: String,
    pub error: Option<String>,
    pub last: Option<Instant>,
    pub busy: bool,
    focus: usize,
    selected: [usize; 3],
    filter: String,
    editing: bool,
    partition: Option<String>,
    picker: Option<usize>,
    detail: Option<String>,
    pub gpu: Option<GpuDetail>,
    scroll: u16,
}
pub enum Action {
    None,
    Quit,
    Refresh,
}
fn ratio((used, total): (u64, u64)) -> String {
    if total == 0 {
        return "—".into();
    }
    format!("{used}/{total} {:.0}%", 100.0 * used as f64 / total as f64)
}
fn job_details(j: &Job) -> String {
    let estimate = if j.state == "PENDING" {
        format!(
            "\nEstimated start (cluster time)   {}",
            j.estimated_start.as_deref().unwrap_or("No estimate")
        )
    } else {
        String::new()
    };
    format!(
        "Job         {}\nName        {}\nPartition   {}\nState       {}\nElapsed     {}\nTime limit  {}{estimate}\nNodes / reason   {}\nWorkDir     {}",
        j.id, j.name, j.partition, j.state, j.elapsed, j.limit, j.location, j.directory
    )
}

impl App {
    fn jobs(&self, pane: usize) -> impl Iterator<Item = &Job> {
        self.data.jobs.iter().filter(move |j| {
            (j.state == "PENDING") == (pane == 1)
                && j.directory.contains(&self.filter)
                && self
                    .partition
                    .as_ref()
                    .is_none_or(|name| j.partition.split(',').any(|p| p.trim() == name))
        })
    }
    fn count(&self, pane: usize) -> usize {
        if pane == 0 {
            self.data.partitions.len()
        } else {
            self.jobs(pane).count()
        }
    }
    fn key_at(&self, pane: usize, index: usize) -> Option<&str> {
        if pane == 0 {
            self.data.partitions.get(index).map(|p| p.name.as_str())
        } else {
            self.jobs(pane).nth(index).map(|j| j.id.as_str())
        }
    }
    pub fn update(&mut self, data: Snapshot) {
        let keys: [Option<String>; 3] =
            std::array::from_fn(|p| self.key_at(p, self.selected[p]).map(str::to_owned));
        let cursor = self
            .picker
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| self.data.partitions.get(i))
            .map(|p| p.name.clone());
        self.data = data;
        if self
            .partition
            .as_ref()
            .is_some_and(|name| !self.data.partitions.iter().any(|p| p.name == *name))
        {
            self.partition = None;
        }
        if self.picker.is_some() {
            self.picker = Some(self.partition_index(cursor.as_deref()));
        }
        for (p, key) in keys.iter().enumerate() {
            let count = self.count(p);
            self.selected[p] = key
                .as_ref()
                .and_then(|k| {
                    if p == 0 {
                        self.data.partitions.iter().position(|v| v.name == *k)
                    } else {
                        self.jobs(p).position(|v| v.id == *k)
                    }
                })
                .unwrap_or(self.selected[p].min(count.saturating_sub(1)));
        }
        if let Some(gpu) = &mut self.gpu {
            if let Some(job) = self
                .data
                .jobs
                .iter()
                .find(|job| job.id == gpu.job && job.state == "RUNNING")
            {
                gpu.refresh = true;
                self.detail = Some(job_details(job));
            } else {
                self.detail = Some(format!(
                    "Job {} is no longer running in this queue.",
                    gpu.job
                ));
                self.gpu = None;
            }
        }
        self.last = Some(Instant::now());
        self.error = None;
    }
    fn partition_index(&self, name: Option<&str>) -> usize {
        self.data
            .partitions
            .iter()
            .position(|p| Some(p.name.as_str()) == name)
            .map_or(0, |i| i + 1)
    }
    fn select_partition(&mut self, partition: Option<String>) {
        self.partition = partition;
        self.selected[1..].fill(0);
    }
    fn details(&self) -> Option<String> {
        let i = self.selected[self.focus];
        if self.focus == 0 {
            let p = self.data.partitions.get(i)?;
            Some(format!(
                "Partition   {}\nState       {}\nNodes (allocated/idle/other)   {}\nCPU allocated   {}\nGPU allocated   {}",
                p.name,
                p.state,
                p.nodes,
                ratio(p.cpu),
                ratio(p.gpu)
            ))
        } else {
            self.jobs(self.focus).nth(i).map(job_details)
        }
    }
    pub fn key(&mut self, key: KeyCode) -> Action {
        use KeyCode::*;
        if self.editing {
            match key {
                Esc => {
                    self.filter.clear();
                    self.editing = false
                }
                Enter => self.editing = false,
                Backspace => {
                    self.filter.pop();
                }
                Char(c) => self.filter.push(c),
                _ => {}
            }
            self.selected[1..].fill(0);
            return Action::None;
        }
        if key == Char('q') {
            return Action::Quit;
        }
        if let Some(index) = self.picker {
            match key {
                Up | Char('k') => self.picker = Some(index.saturating_sub(1)),
                Down | Char('j') => self.picker = Some((index + 1).min(self.data.partitions.len())),
                Enter => {
                    let name = index
                        .checked_sub(1)
                        .and_then(|i| self.data.partitions.get(i))
                        .map(|p| p.name.clone());
                    self.select_partition(name);
                    self.picker = None;
                }
                Esc | Char('p') => self.picker = None,
                _ => {}
            }
            return Action::None;
        }
        if self.detail.is_some() {
            match key {
                Char('c') | Esc | Enter => {
                    self.detail = None;
                    self.gpu = None;
                }
                Char('r') => {
                    if let Some(gpu) = &mut self.gpu {
                        gpu.refresh = true;
                    }
                }
                Down | Char('j') => self.scroll = self.scroll.saturating_add(1),
                Up | Char('k') => self.scroll = self.scroll.saturating_sub(1),
                _ => {}
            }
            return Action::None;
        }
        match key {
            Left | BackTab | Char('h') => self.focus = (self.focus + 2) % 3,
            Right | Tab | Char('l') => self.focus = (self.focus + 1) % 3,
            Up | Char('k') => {
                self.selected[self.focus] = self.selected[self.focus].saturating_sub(1)
            }
            Down | Char('j') => {
                self.selected[self.focus] =
                    (self.selected[self.focus] + 1).min(self.count(self.focus).saturating_sub(1))
            }
            Char('p') => self.picker = Some(self.partition_index(self.partition.as_deref())),
            Char(' ') if self.focus == 0 => {
                if let Some(p) = self.data.partitions.get(self.selected[0]) {
                    let name = (self.partition.as_ref() != Some(&p.name)).then(|| p.name.clone());
                    self.select_partition(name);
                }
            }
            Char('/') => self.editing = true,
            Esc => self.filter.clear(),
            Char('r') => return Action::Refresh,
            Enter => {
                self.detail = self.details();
                if self.focus == 2 {
                    let gpu = self
                        .jobs(2)
                        .nth(self.selected[2])
                        .filter(|job| job.state == "RUNNING")
                        .map(|job| GpuDetail::new(job.id.clone()));
                    self.gpu = gpu;
                }
                self.scroll = 0;
            }
            _ => {}
        }
        Action::None
    }
    fn pane(&self, f: &mut Frame, p: usize, area: Rect) {
        let active = self.focus == p;
        let block = Block::bordered()
            .border_type(if active {
                BorderType::Thick
            } else {
                BorderType::Rounded
            })
            .border_style(if active { ACCENTS[p] } else { BORDERS[p] })
            .title(format!(" {} · {} ", NAMES[p], self.count(p)));
        let inner = block.inner(area);
        f.render_widget(block, area);
        if self.count(p) == 0 {
            let msg = if self.last.is_none() {
                "Awaiting data"
            } else if p != 0 && (!self.filter.is_empty() || self.partition.is_some()) {
                "No matching jobs"
            } else {
                "None"
            };
            f.render_widget(Paragraph::new(msg).dim(), inner);
            return;
        }
        let wide = area.width >= 76;
        let (header, widths, rows): (Vec<&str>, Vec<Constraint>, Vec<Row>) = if p == 0 {
            let mut head = vec!["Partition", "CPU alloc.", "GPU alloc."];
            let mut w = vec![26, 37, 37];
            if wide {
                head.extend(["State", "Nodes A/I/O"]);
                w = vec![20, 24, 22, 12, 22];
            }
            (
                head,
                w.into_iter().map(Constraint::Percentage).collect(),
                self.data
                    .partitions
                    .iter()
                    .map(|v| {
                        let mut cells = vec![v.name.clone(), ratio(v.cpu), ratio(v.gpu)];
                        if wide {
                            cells.extend([v.state.clone(), v.nodes.clone()]);
                        }
                        Row::new(cells)
                    })
                    .collect(),
            )
        } else if p == 1 {
            let mut head = vec!["Job", "Est. start", "Reason"];
            let mut widths = vec![
                Constraint::Length(if wide { 14 } else { 9 }),
                Constraint::Length(16),
                Constraint::Fill(2),
            ];
            if wide {
                head.extend(["Name", "Partition", "Limit"]);
                widths.extend([
                    Constraint::Fill(2),
                    Constraint::Fill(1),
                    Constraint::Length(10),
                ]);
            }
            let rows = self
                .jobs(p)
                .map(|j| {
                    let mut cells = vec![
                        j.id.as_str(),
                        j.estimated_start.as_deref().unwrap_or("No estimate"),
                        &j.location,
                    ];
                    if wide {
                        cells.extend([j.name.as_str(), &j.partition, &j.limit]);
                    }
                    Row::new(cells)
                })
                .collect();
            (head, widths, rows)
        } else {
            let mut head = vec!["Job", "State", "Nodes / reason"];
            let mut w = vec![25, 23, 52];
            if wide {
                head.extend(["Name", "Partition", "Elapsed", "Limit"]);
                w = vec![12, 12, 19, 16, 12, 14, 15];
            }
            (
                head,
                w.into_iter().map(Constraint::Percentage).collect(),
                self.jobs(p)
                    .map(|j| {
                        let mut cells = vec![&j.id, &j.state, &j.location];
                        if wide {
                            cells.extend([&j.name, &j.partition, &j.elapsed, &j.limit]);
                        }
                        Row::new(cells.into_iter().map(String::as_str))
                    })
                    .collect(),
            )
        };
        let table = Table::new(rows, widths)
            .header(Row::new(header).style(Style::new().fg(ACCENTS[p]).bold()))
            .row_highlight_style(if active {
                Style::new().fg(Color::Black).bg(ACCENTS[p]).bold()
            } else {
                Style::new().bold()
            });
        f.render_stateful_widget(
            table,
            inner,
            &mut TableState::default().with_selected(self.selected[p]),
        );
    }
    pub fn draw(&mut self, f: &mut Frame) {
        let area = f.area();
        let [head, body, status, filter, help] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(u16::from(self.editing || !self.filter.is_empty())),
            Constraint::Length(1),
        ])
        .areas(area);
        let id = &self.data.identity;
        f.render_widget(
            Paragraph::new(format!(
                " slurmtop   [p] {}   {}   {}",
                self.partition.as_deref().unwrap_or("All partitions"),
                self.source,
                id
            ))
            .bold()
            .fg(Color::Cyan),
            head,
        );
        if let Some(d) = &self.detail {
            let block = Block::bordered()
                .border_style(ACCENTS[self.focus])
                .title(" Details ");
            let mut text = Text::from(d.as_str());
            if let Some(gpu) = &self.gpu {
                text.push_line("");
                let age = gpu
                    .updated
                    .map(|t| format!("{}s ago", t.elapsed().as_secs()))
                    .unwrap_or_default();
                let status = if gpu.error.is_some() {
                    "Unavailable"
                } else if gpu.updated.is_none() {
                    "Loading…"
                } else {
                    &age
                };
                text.push_line(
                    Line::from(format!("NVIDIA GPUs  ·  {status}"))
                        .fg(ACCENTS[2])
                        .bold(),
                );
                if let Some(error) = &gpu.error {
                    text.push_line(
                        Line::from(error.lines().collect::<Vec<_>>().join(" ")).yellow(),
                    );
                    if !gpu.sample.is_empty() {
                        text.push_line(Line::from(format!("Last sample · {age}")).yellow());
                    }
                }
                for line in gpu.sample.lines() {
                    let row = Line::from(line);
                    text.push_line(if line.starts_with("  ") {
                        row
                    } else {
                        row.bold()
                    });
                }
            }
            let para = Paragraph::new(text).wrap(Wrap { trim: false }).block(block);
            self.scroll = self.scroll.min(
                para.line_count(body.width)
                    .saturating_sub(body.height as usize)
                    .min(u16::MAX as usize) as u16,
            );
            f.render_widget(para.scroll((self.scroll, 0)), body);
        } else if body.height < 14 {
            let mut panel = body;
            if panel.height > 4 {
                panel.height -= 1;
            }
            self.pane(f, self.focus, panel);
        } else {
            // Keep one data row per panel even on a short screen.
            let mut panels = body;
            if panels.height >= 15 {
                panels.height -= 1;
            }
            let available = panels.height - 2;
            let top = (self.count(0) + 3).max(4).min(usize::from(available / 3)) as u16;
            let pending = (self.count(1) + 3)
                .max(4)
                .min(usize::from((available - top) / 2)) as u16;
            let regions = Layout::vertical([
                Constraint::Length(top),
                Constraint::Length(pending),
                Constraint::Min(4),
            ])
            .spacing(1)
            .split(panels);
            for (p, r) in regions.iter().enumerate() {
                self.pane(f, p, *r);
            }
        }
        if let Some(index) = self.picker {
            let width = body.width.min(44);
            let height = body
                .height
                .min((self.data.partitions.len() + 3).min(18) as u16);
            let popup = Rect::new(
                body.x + (body.width - width) / 2,
                body.y + (body.height - height) / 2,
                width,
                height,
            );
            let options = std::iter::once("All partitions")
                .chain(self.data.partitions.iter().map(|p| p.name.as_str()));
            let list = List::new(options)
                .block(
                    Block::bordered()
                        .border_type(BorderType::Rounded)
                        .border_style(ACCENTS[0])
                        .title(" Select partition "),
                )
                .highlight_symbol("› ")
                .highlight_style(Style::new().fg(Color::Black).bg(ACCENTS[0]).bold());
            f.render_widget(Clear, popup);
            f.render_stateful_widget(
                list,
                popup,
                &mut ListState::default().with_selected(Some(index)),
            );
        }
        let age = self
            .last
            .map(|t| format!("updated {}s ago", t.elapsed().as_secs()))
            .unwrap_or_default();
        let (msg, color) = if let Some(e) = &self.error {
            (
                format!(
                    " {} {}  {}",
                    if self.last.is_some() {
                        "STALE"
                    } else {
                        "ERROR"
                    },
                    age,
                    e.lines().collect::<Vec<_>>().join(" ")
                ),
                Color::Yellow,
            )
        } else {
            (
                format!(
                    " {}  {}",
                    if self.busy {
                        "Refreshing…"
                    } else {
                        "Connected"
                    },
                    age
                ),
                Color::Gray,
            )
        };
        f.render_widget(Paragraph::new(msg).fg(color), status);
        f.render_widget(
            Paragraph::new(format!(
                " WorkDir / {}{}",
                self.filter,
                if self.editing { "▏" } else { "" }
            ))
            .fg(Color::Yellow),
            filter,
        );
        let hints = if self.picker.is_some() {
            " ↑↓/kj select   Enter apply   Esc cancel"
        } else if self.editing {
            " Enter apply   Esc clear"
        } else if self.gpu.is_some() {
            " c/Esc back   ↑↓/kj scroll   r refresh GPUs   q quit"
        } else if self.detail.is_some() {
            " c/Esc back   ↑↓/kj scroll   q quit"
        } else {
            " p partition   / WorkDir   ←→/hl pane   ↑↓/kj row   Enter details   r refresh   q quit"
        };
        f.render_widget(Paragraph::new(hints).dim(), help);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyCode::*;
    use ratatui::backend::TestBackend;
    fn sample() -> Snapshot {
        crate::data::parse(include_str!("../tests/fixtures/snapshot.txt")).unwrap()
    }
    fn app() -> App {
        let mut app = App::default();
        app.update(sample());
        app
    }
    fn screen(app: &mut App, w: u16, h: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .chunks(w as usize)
            .map(|r| r.iter().map(|c| c.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }
    #[test]
    fn equivalent_navigation_and_selection_memory() {
        let mut a = app();
        let mut b = app();
        for (arrow, vim) in [
            (Down, 'j'),
            (Right, 'l'),
            (Down, 'j'),
            (Right, 'l'),
            (Down, 'j'),
            (Up, 'k'),
            (Left, 'h'),
            (Left, 'h'),
        ] {
            a.key(arrow);
            b.key(Char(vim));
            assert_eq!((a.focus, a.selected), (b.focus, b.selected));
        }
        assert_eq!(a.selected[0], 1);
        a.key(Enter);
        b.key(Enter);
        a.key(Down);
        b.key(Char('j'));
        assert_eq!(a.scroll, b.scroll);
        a.key(Up);
        b.key(Char('k'));
        assert_eq!(a.scroll, b.scroll);
    }
    #[test]
    fn directory_search_and_narrow_layout() {
        let mut app = app();
        app.key(Char('/'));
        for c in "hjkl path".chars() {
            app.key(Char(c));
        }
        app.key(Enter);
        assert_eq!((app.count(0), app.count(1), app.count(2)), (2, 0, 1));
        app.key(Char('h'));
        assert!(screen(&mut app, 44, 12).contains("RUNNING"));
        app.key(Enter);
        assert!(screen(&mut app, 44, 20).contains("/work/hjkl path"));
        app.key(Esc);
        app.key(Esc);
        assert_eq!(app.count(2), 2);
    }
    #[test]
    fn partition_selection_combines_with_directory_and_survives_refresh() {
        let mut app = app();
        let mut data = sample();
        data.jobs[0].partition = "short,long".into();
        app.update(data);
        app.key(Char('p'));
        app.key(Char('j'));
        assert!(screen(&mut app, 80, 24).contains("Select partition"));
        app.key(Enter);
        assert_eq!(app.partition.as_deref(), Some("short"));
        assert_eq!((app.count(1), app.count(2)), (1, 1));
        app.key(Char('/'));
        app.key(Char('h'));
        app.key(Enter);
        assert_eq!((app.count(1), app.count(2)), (0, 1));
        app.key(Esc);
        app.update(sample());
        assert_eq!(app.partition.as_deref(), Some("short"));
        app.key(Char('p'));
        app.key(Up);
        app.key(Esc);
        assert_eq!(app.partition.as_deref(), Some("short"));
        app.key(Char(' '));
        assert_eq!((app.count(1), app.count(2)), (1, 2));
    }
    #[test]
    fn pending_estimate_visible_on_narrow_screen_and_in_details() {
        let mut app = app();
        app.key(Right);
        assert!(screen(&mut app, 42, 12).contains("2026-12-08 09:36"));
        let mut data = sample();
        data.jobs[0].estimated_start = None;
        app.update(data);
        assert!(screen(&mut app, 80, 30).contains("No estimate"));
        app.key(Enter);
        assert!(screen(&mut app, 80, 24).contains("Estimated start (cluster time)   No estimate"));
    }
    #[test]
    fn top_panel_fits_partitions_and_leaves_room_for_jobs() {
        let mut app = app();
        let output = screen(&mut app, 100, 48);
        assert_eq!(
            output.lines().position(|line| line.contains("Pending ·")),
            Some(7)
        );
        let lines: Vec<_> = output.lines().collect();
        for label in ["Pending ·", "Running & other ·", "Connected"] {
            let index = lines.iter().position(|line| line.contains(label)).unwrap();
            assert!(lines[index - 1].trim().is_empty());
            assert!(!lines[index - 2].trim().is_empty());
        }
        assert!(output.contains("COMPLETING"));
        let compact = screen(&mut app, 80, 17);
        for row in ["short", "Priority", "RUNNING"] {
            assert!(compact.contains(row));
        }
    }

    #[test]
    fn c_returns_from_every_detail_and_types_in_search() {
        let mut app = app();
        for pane in 0..3 {
            app.key(Enter);
            assert!(screen(&mut app, 40, 18).contains("c/Esc back"));
            app.key(Char('c'));
            assert!(app.detail.is_none() && app.gpu.is_none());
            assert_eq!(app.focus, pane);
            app.key(Right);
        }
        app.key(Char('/'));
        app.key(Char('c'));
        assert_eq!(app.filter, "c");
    }

    #[test]
    fn gpu_details_follow_the_open_job_and_stop_on_exit() {
        let mut app = app();
        app.key(Left);
        app.key(Enter);
        let gpu = app.gpu.as_mut().unwrap();
        assert_eq!(gpu.job, "2");
        gpu.refresh = false;
        gpu.finish(Ok(
            "@dashboard:gpus\nnode1\t7\tA100\t83 %\t32 MiB\t80 MiB\t60 C\tpython (PID 42)\n".into(),
        ));
        let text = screen(&mut app, 100, 26);
        assert!(text.contains("GPU 7") && text.contains("83 % util") && text.contains("PID 42"));
        app.key(Char('r'));
        assert!(app.gpu.as_ref().unwrap().refresh);
        let mut data = sample();
        data.jobs.reverse();
        app.update(data);
        assert!(screen(&mut app, 100, 26).contains("train"));
        app.update(Snapshot::default());
        assert!(app.gpu.is_none());
        assert!(screen(&mut app, 100, 26).contains("no longer running"));
        app.key(Esc);
        app.update(sample());
        app.key(Down);
        app.key(Enter);
        assert!(app.gpu.is_none());
    }

    #[test]
    fn stale_data_and_recovery() {
        let mut app = app();
        app.error = Some("Disconnected".into());
        let stale = screen(&mut app, 100, 34);
        assert!(stale.contains("STALE") && stale.contains("array"));
        app.update(sample());
        let fresh = screen(&mut app, 100, 34);
        assert!(fresh.contains("Connected") && fresh.contains("Priority"));
    }
}
