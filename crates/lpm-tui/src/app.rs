//! Terminal UI state and key handling (no drawing, no I/O — unit-testable).

use std::time::Instant;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::model::{Listener, LogLine, Project, Service};

/// Compact ports widget or the full page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Small always-open window: listening ports + kill.
    Widget,
    /// Full page: ports, projects/services, logs.
    Full,
}

/// Full-page tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// Listening ports.
    Ports,
    /// Projects and services.
    Projects,
    /// Logs of one service.
    Logs,
}

impl Tab {
    /// All tabs in order.
    pub const ALL: [Tab; 3] = [Tab::Ports, Tab::Projects, Tab::Logs];

    /// Title.
    pub fn title(self) -> &'static str {
        match self {
            Tab::Ports => "Ports",
            Tab::Projects => "Projects",
            Tab::Logs => "Logs",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

/// Which listening ports are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// Everything except OS/system processes.
    Dev,
    /// Every listening port.
    All,
    /// Only ports used by LPM services.
    Lpm,
}

impl Filter {
    /// Label.
    pub fn label(self) -> &'static str {
        match self {
            Filter::Dev => "dev",
            Filter::All => "all",
            Filter::Lpm => "lpm",
        }
    }

    fn next(self) -> Self {
        match self {
            Filter::Dev => Filter::All,
            Filter::All => Filter::Lpm,
            Filter::Lpm => Filter::Dev,
        }
    }

    fn keeps(self, l: &Listener) -> bool {
        match self {
            Filter::Dev => !l.is_os(),
            Filter::All => true,
            Filter::Lpm => l.managed_by.is_some(),
        }
    }
}

/// Modal dialog.
#[derive(Debug, Clone, PartialEq)]
pub enum Prompt {
    /// Confirm killing whatever holds a port.
    ConfirmKill {
        /// Port.
        port: u16,
        /// Skip the graceful stop.
        force: bool,
        /// What will be killed.
        label: String,
    },
    /// Folder path to run.
    RunFolder(String),
    /// Type `STOP` to stop every LPM service.
    StopAll(String),
    /// Key help.
    Help,
}

/// Request for the background worker (or a local action).
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    /// Kill the process tree holding a port.
    Kill {
        /// Port.
        port: u16,
        /// Force.
        force: bool,
    },
    /// Service lifecycle: `start` / `stop` / `restart`.
    Service {
        /// Service id.
        id: String,
        /// Action.
        action: &'static str,
    },
    /// Project lifecycle: `start` / `stop` / `restart`.
    Project {
        /// Project id.
        id: String,
        /// Action.
        action: &'static str,
    },
    /// Follow this service's logs (`None` stops following).
    FollowLogs(Option<String>),
    /// Run a folder in LPM.
    RunFolder(String),
    /// Stop every LPM service.
    StopAll,
    /// Poll now.
    Refresh,
    /// Whether project data is needed (full page open).
    SetFull(bool),
    /// Open a URL in the browser (handled locally).
    OpenUrl(String),
}

/// Result from the background worker.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// Fresh listening ports.
    Listeners(Vec<Listener>),
    /// Fresh projects.
    Projects(Vec<Project>),
    /// Log lines of the followed service.
    Logs(String, Vec<LogLine>),
    /// Short message; `true` = success.
    Notice(String, bool),
    /// Daemon unreachable.
    Offline(String),
    /// Requests are answered again.
    Online,
}

/// Row of the projects table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectRow {
    /// Project header (index into `projects`).
    Project(usize),
    /// Service (project index, service index).
    Service(usize, usize),
}

/// Whole UI state.
#[derive(Debug)]
pub struct App {
    /// Widget or full page.
    pub mode: Mode,
    /// Current full-page tab.
    pub tab: Tab,
    /// Port filter.
    pub filter: Filter,
    /// Search text (port, process, folder, command).
    pub query: String,
    /// Typing into the search box.
    pub editing_query: bool,
    /// Last listener scan.
    pub listeners: Vec<Listener>,
    /// Last projects fetch.
    pub projects: Vec<Project>,
    /// Selected row in the visible ports list.
    pub port_sel: usize,
    /// Selected row in the projects table.
    pub proj_sel: usize,
    /// Service whose logs are shown: (id, label).
    pub log_service: Option<(String, String)>,
    /// Log lines.
    pub logs: Vec<LogLine>,
    /// Lines scrolled up from the bottom (0 = follow).
    pub log_scroll: usize,
    /// Status line message (text, ok, when).
    pub notice: Option<(String, bool, Instant)>,
    /// Set while the daemon is unreachable.
    pub offline: Option<String>,
    /// Open dialog.
    pub prompt: Option<Prompt>,
    /// Exit requested.
    pub quit: bool,
    /// Daemon / CLI version line for the header.
    pub daemon_version: String,
    /// Shown when the running daemon is older/newer than this binary.
    pub version_warning: Option<String>,
    /// Data has arrived at least once.
    pub loaded: bool,
}

impl App {
    /// New state in `mode`.
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            tab: Tab::Ports,
            filter: Filter::Dev,
            query: String::new(),
            editing_query: false,
            listeners: vec![],
            projects: vec![],
            port_sel: 0,
            proj_sel: 0,
            log_service: None,
            logs: vec![],
            log_scroll: 0,
            notice: None,
            offline: None,
            prompt: None,
            quit: false,
            daemon_version: String::new(),
            version_warning: None,
            loaded: false,
        }
    }

    /// Ports shown with the current filter and search, sorted by port.
    pub fn visible_ports(&self) -> Vec<&Listener> {
        let q = self.query.trim().to_lowercase();
        let mut v: Vec<&Listener> = self
            .listeners
            .iter()
            .filter(|l| self.filter.keeps(l))
            .filter(|l| q.is_empty() || matches_query(l, &q))
            .collect();
        v.sort_by_key(|l| l.port);
        v
    }

    /// Selected listener.
    pub fn selected_port(&self) -> Option<&Listener> {
        self.visible_ports().get(self.port_sel).copied()
    }

    /// Flattened projects table.
    pub fn project_rows(&self) -> Vec<ProjectRow> {
        let mut rows = vec![];
        for (pi, p) in self.projects.iter().enumerate() {
            rows.push(ProjectRow::Project(pi));
            rows.extend((0..p.services.len()).map(|si| ProjectRow::Service(pi, si)));
        }
        rows
    }

    fn selected_row(&self) -> Option<ProjectRow> {
        self.project_rows().get(self.proj_sel).copied()
    }

    fn service_at(&self, pi: usize, si: usize) -> Option<&Service> {
        self.projects.get(pi)?.services.get(si)
    }

    /// Whether the ports list has focus.
    pub fn on_ports(&self) -> bool {
        self.mode == Mode::Widget || self.tab == Tab::Ports
    }

    fn note(&mut self, text: impl Into<String>, ok: bool) {
        self.notice = Some((text.into(), ok, Instant::now()));
    }

    /// Applies a worker result.
    pub fn on_msg(&mut self, msg: Msg) {
        match msg {
            Msg::Listeners(l) => {
                self.listeners = l;
                self.loaded = true;
                self.offline = None;
                self.port_sel = clamp(self.port_sel, self.visible_ports().len());
            }
            Msg::Projects(p) => {
                self.projects = p;
                self.proj_sel = clamp(self.proj_sel, self.project_rows().len());
            }
            Msg::Logs(id, lines) => {
                if self.log_service.as_ref().is_some_and(|(s, _)| *s == id) {
                    self.logs = lines;
                }
            }
            Msg::Notice(t, ok) => self.note(t, ok),
            Msg::Offline(e) => self.offline = Some(e),
            Msg::Online => self.offline = None,
        }
    }

    /// Handles a key press; returns commands for the worker.
    pub fn on_key(&mut self, key: KeyEvent) -> Vec<Cmd> {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return vec![];
        }
        if let Some(p) = self.prompt.take() {
            return self.on_prompt_key(p, key);
        }
        if self.editing_query {
            match key.code {
                KeyCode::Char(c) => self.query.push(c),
                KeyCode::Backspace => {
                    self.query.pop();
                }
                KeyCode::Esc => {
                    self.query.clear();
                    self.editing_query = false;
                }
                KeyCode::Enter | KeyCode::Down | KeyCode::Up => self.editing_query = false,
                _ => {}
            }
            self.port_sel = 0;
            return vec![];
        }
        match key.code {
            KeyCode::Char('q') => {
                self.quit = true;
                return vec![];
            }
            KeyCode::Char('?') | KeyCode::F(1) => {
                self.prompt = Some(Prompt::Help);
                return vec![];
            }
            KeyCode::Char('f') => {
                self.mode = match self.mode {
                    Mode::Widget => Mode::Full,
                    Mode::Full => Mode::Widget,
                };
                return vec![Cmd::SetFull(self.mode == Mode::Full)];
            }
            _ => {}
        }
        if self.mode == Mode::Full {
            match key.code {
                KeyCode::Char('1') => return self.switch_tab(Tab::Ports),
                KeyCode::Char('2') => return self.switch_tab(Tab::Projects),
                KeyCode::Char('3') => return self.switch_tab(Tab::Logs),
                KeyCode::Tab => {
                    let next = Tab::ALL[(self.tab.index() + 1) % Tab::ALL.len()];
                    return self.switch_tab(next);
                }
                KeyCode::BackTab => {
                    let prev = Tab::ALL[(self.tab.index() + Tab::ALL.len() - 1) % Tab::ALL.len()];
                    return self.switch_tab(prev);
                }
                KeyCode::Char('a') => {
                    self.prompt = Some(Prompt::RunFolder(String::new()));
                    return vec![];
                }
                KeyCode::Char('S') => {
                    self.prompt = Some(Prompt::StopAll(String::new()));
                    return vec![];
                }
                _ => {}
            }
        }
        if self.on_ports() {
            return self.on_ports_key(key);
        }
        match self.tab {
            Tab::Projects => self.on_projects_key(key),
            Tab::Logs => self.on_logs_key(key),
            Tab::Ports => vec![],
        }
    }

    fn switch_tab(&mut self, tab: Tab) -> Vec<Cmd> {
        self.tab = tab;
        vec![]
    }

    fn on_ports_key(&mut self, key: KeyEvent) -> Vec<Cmd> {
        let n = self.visible_ports().len();
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.port_sel = self.port_sel.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.port_sel = clamp(self.port_sel + 1, n),
            KeyCode::PageUp => self.port_sel = self.port_sel.saturating_sub(10),
            KeyCode::PageDown => self.port_sel = clamp(self.port_sel + 10, n),
            KeyCode::Home | KeyCode::Char('g') => self.port_sel = 0,
            KeyCode::End | KeyCode::Char('G') => self.port_sel = n.saturating_sub(1),
            KeyCode::Char('t') => {
                self.filter = self.filter.next();
                self.port_sel = 0;
            }
            KeyCode::Char('/') => self.editing_query = true,
            KeyCode::Esc if !self.query.is_empty() => {
                self.query.clear();
                self.port_sel = 0;
            }
            KeyCode::Char('r') | KeyCode::F(5) => return vec![Cmd::Refresh],
            KeyCode::Char('o') | KeyCode::Enter => {
                if let Some(l) = self.selected_port() {
                    return vec![Cmd::OpenUrl(format!("http://localhost:{}", l.port))];
                }
            }
            KeyCode::Char('x') | KeyCode::Char('X') | KeyCode::Delete => {
                let force = key.code == KeyCode::Char('X');
                if let Some(l) = self.selected_port() {
                    if l.system {
                        let msg = format!(":{} belongs to a system process; PortPilot won't kill it", l.port);
                        self.note(msg, false);
                    } else {
                        let pid = l.pid.map(|p| format!(" (pid {p})")).unwrap_or_default();
                        let label = format!("{}{pid} on :{}", l.process(), l.port);
                        self.prompt = Some(Prompt::ConfirmKill {
                            port: l.port,
                            force,
                            label,
                        });
                    }
                }
            }
            _ => {}
        }
        vec![]
    }

    fn on_projects_key(&mut self, key: KeyEvent) -> Vec<Cmd> {
        let n = self.project_rows().len();
        let row = self.selected_row();
        let act = |action: &'static str| -> Vec<Cmd> {
            match row {
                Some(ProjectRow::Project(pi)) => self
                    .projects
                    .get(pi)
                    .map(|p| {
                        vec![Cmd::Project {
                            id: p.id.clone(),
                            action,
                        }]
                    })
                    .unwrap_or_default(),
                Some(ProjectRow::Service(pi, si)) => self
                    .service_at(pi, si)
                    .map(|s| {
                        vec![Cmd::Service {
                            id: s.id.clone(),
                            action,
                        }]
                    })
                    .unwrap_or_default(),
                None => vec![],
            }
        };
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.proj_sel = self.proj_sel.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.proj_sel = clamp(self.proj_sel + 1, n),
            KeyCode::Home | KeyCode::Char('g') => self.proj_sel = 0,
            KeyCode::End | KeyCode::Char('G') => self.proj_sel = n.saturating_sub(1),
            KeyCode::Char('s') => return act("start"),
            KeyCode::Char('x') => return act("stop"),
            KeyCode::Char('r') => return act("restart"),
            KeyCode::Char('o') => {
                if let Some(ProjectRow::Service(pi, si)) = row {
                    if let Some(url) = self.service_at(pi, si).and_then(|s| s.url.clone()) {
                        return vec![Cmd::OpenUrl(url)];
                    }
                }
            }
            KeyCode::Enter | KeyCode::Char('l') => {
                if let Some(ProjectRow::Service(pi, si)) = row {
                    if let Some(s) = self.service_at(pi, si) {
                        let label = format!("{} › {}", self.projects[pi].name, s.name);
                        let id = s.id.clone();
                        self.log_service = Some((id.clone(), label));
                        self.logs.clear();
                        self.log_scroll = 0;
                        self.tab = Tab::Logs;
                        return vec![Cmd::FollowLogs(Some(id))];
                    }
                }
            }
            _ => {}
        }
        vec![]
    }

    fn on_logs_key(&mut self, key: KeyEvent) -> Vec<Cmd> {
        let max = self.logs.len();
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.log_scroll = (self.log_scroll + 1).min(max),
            KeyCode::Down | KeyCode::Char('j') => self.log_scroll = self.log_scroll.saturating_sub(1),
            KeyCode::PageUp => self.log_scroll = (self.log_scroll + 20).min(max),
            KeyCode::PageDown => self.log_scroll = self.log_scroll.saturating_sub(20),
            KeyCode::Home | KeyCode::Char('g') => self.log_scroll = max,
            KeyCode::End | KeyCode::Char('G') => self.log_scroll = 0,
            KeyCode::Esc | KeyCode::Char('b') => self.tab = Tab::Projects,
            _ => {}
        }
        vec![]
    }

    fn on_prompt_key(&mut self, prompt: Prompt, key: KeyEvent) -> Vec<Cmd> {
        match prompt {
            Prompt::Help => vec![],
            Prompt::ConfirmKill { port, force, label } => match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                    vec![Cmd::Kill { port, force }]
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => vec![],
                _ => {
                    self.prompt = Some(Prompt::ConfirmKill { port, force, label });
                    vec![]
                }
            },
            Prompt::RunFolder(mut text) => match key.code {
                KeyCode::Esc => vec![],
                KeyCode::Enter => {
                    let path = text.trim().trim_matches('"').to_string();
                    if path.is_empty() {
                        vec![]
                    } else {
                        self.tab = Tab::Projects;
                        vec![Cmd::RunFolder(path)]
                    }
                }
                _ => {
                    edit(&mut text, key);
                    self.prompt = Some(Prompt::RunFolder(text));
                    vec![]
                }
            },
            Prompt::StopAll(mut text) => match key.code {
                KeyCode::Esc => vec![],
                KeyCode::Enter if text == "STOP" => vec![Cmd::StopAll],
                _ => {
                    edit(&mut text, key);
                    self.prompt = Some(Prompt::StopAll(text));
                    vec![]
                }
            },
        }
    }
}

fn edit(text: &mut String, key: KeyEvent) {
    match key.code {
        KeyCode::Char(c) => text.push(c),
        KeyCode::Backspace => {
            text.pop();
        }
        _ => {}
    }
}

fn clamp(i: usize, len: usize) -> usize {
    i.min(len.saturating_sub(1))
}

fn matches_query(l: &Listener, q: &str) -> bool {
    let hay = [
        l.port.to_string(),
        l.process().to_lowercase(),
        l.pid.map(|p| p.to_string()).unwrap_or_default(),
        l.place().to_lowercase(),
        l.command.clone().unwrap_or_default().to_lowercase(),
        l.cwd.clone().unwrap_or_default().to_lowercase(),
    ];
    hay.iter().any(|h| h.contains(q))
}
