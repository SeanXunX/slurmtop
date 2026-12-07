use crate::data::{Job, Snapshot};
use crossterm::event::KeyCode;
use ratatui::{prelude::*, widgets::*};
use std::time::Instant;

const NAMES: [&str; 3] = ["Partitions", "Pending", "Running & other"];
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
    detail: Option<String>,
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
impl App {
    fn jobs(&self, pane: usize) -> impl Iterator<Item = &Job> {
        self.data.jobs.iter().filter(move |j| {
            (j.state == "PENDING") == (pane == 1) && j.directory.contains(&self.filter)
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
        self.data = data;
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
        self.last = Some(Instant::now());
        self.error = None;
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
            let j = self.jobs(self.focus).nth(i)?;
            Some(format!(
                "Job         {}\nName        {}\nPartition   {}\nState       {}\nElapsed     {}\nTime limit  {}\nNodes / reason   {}\nWorkDir     {}",
                j.id, j.name, j.partition, j.state, j.elapsed, j.limit, j.location, j.directory
            ))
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
        if let Some(detail) = &self.detail {
            match key {
                Esc | Enter => self.detail = None,
                Down | Char('j') => {
                    self.scroll = self
                        .scroll
                        .saturating_add(1)
                        .min(detail.len().min(u16::MAX as usize) as u16)
                }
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
            Char('/') => self.editing = true,
            Esc => self.filter.clear(),
            Char('r') => return Action::Refresh,
            Enter => {
                self.detail = self.details();
                self.scroll = 0;
            }
            _ => {}
        }
        Action::None
    }
    fn pane(&self, f: &mut Frame, p: usize, area: Rect) {
        let active = self.focus == p;
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(if active { Color::Cyan } else { Color::DarkGray })
            .title(format!(" {} · {} ", NAMES[p], self.count(p)));
        let inner = block.inner(area);
        f.render_widget(block, area);
        if self.count(p) == 0 {
            let msg = if self.last.is_none() {
                "Awaiting data"
            } else if p != 0 && !self.filter.is_empty() {
                "No matching jobs"
            } else {
                "None"
            };
            f.render_widget(Paragraph::new(msg).dim(), inner);
            return;
        }
        let wide = area.width >= 76;
        let (header, widths, rows): (Vec<&str>, Vec<u16>, Vec<Row>) = if p == 0 {
            let mut head = vec!["Partition", "CPU alloc.", "GPU alloc."];
            let mut w = vec![26, 37, 37];
            if wide {
                head.extend(["State", "Nodes A/I/O"]);
                w = vec![20, 24, 22, 12, 22];
            }
            (
                head,
                w,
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
        } else {
            let mut head = vec![
                "Job",
                "State",
                if p == 1 { "Reason" } else { "Nodes / reason" },
            ];
            let mut w = vec![25, 23, 52];
            if wide {
                head.extend(["Name", "Partition", "Elapsed", "Limit"]);
                w = vec![12, 12, 19, 16, 12, 14, 15];
            }
            (
                head,
                w,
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
        let table = Table::new(rows, widths.into_iter().map(Constraint::Percentage))
            .header(Row::new(header).style(Style::new().fg(Color::Cyan).bold()))
            .row_highlight_style(if active {
                Style::new().reversed()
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
            Paragraph::new(format!(" Slurm Dashboard   {}   {}", self.source, id))
                .bold()
                .fg(Color::Cyan),
            head,
        );
        if let Some(d) = &self.detail {
            let block = Block::bordered().title(" Details · at selection ");
            let para = Paragraph::new(d.as_str())
                .wrap(Wrap { trim: false })
                .block(block);
            self.scroll = self.scroll.min(
                para.line_count(body.width)
                    .saturating_sub(body.height as usize)
                    .min(u16::MAX as usize) as u16,
            );
            f.render_widget(para.scroll((self.scroll, 0)), body);
        } else if body.height < 14 {
            self.pane(f, self.focus, body);
        } else {
            let regions = Layout::vertical([
                Constraint::Fill(2),
                Constraint::Fill(1),
                Constraint::Fill(1),
            ])
            .split(body);
            for (p, r) in regions.iter().enumerate() {
                self.pane(f, p, *r);
            }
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
        let hints = if self.editing {
            " Enter apply   Esc clear"
        } else if self.detail.is_some() {
            " ↑↓/jk scroll   Esc back   q quit"
        } else {
            " ←→/hl pane   ↑↓/kj row   Enter details   / WorkDir   r refresh   q quit"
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
