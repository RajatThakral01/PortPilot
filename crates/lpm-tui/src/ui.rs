//! Drawing: compact widget, full page and dialogs.

use std::time::Duration;

use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Cell, Clear, Paragraph, Row, Table, TableState, Tabs, Wrap};
use ratatui::Frame;

use crate::app::{App, Mode, ProjectRow, Prompt, Tab};
use crate::model::Listener;

const ACCENT: Color = Color::Green;
const DIM: Color = Color::DarkGray;
/// How long a notice stays in the footer.
const NOTICE_FOR: Duration = Duration::from_secs(6);

/// Draws the whole screen.
pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    let [header, body, footer] = split3(area);
    draw_header(f, header, app);
    match (app.mode, app.tab) {
        (Mode::Widget, _) => draw_ports(f, body, app, true),
        (Mode::Full, Tab::Ports) => draw_ports(f, body, app, false),
        (Mode::Full, Tab::Projects) => draw_projects(f, body, app),
        (Mode::Full, Tab::Logs) => draw_logs(f, body, app),
    }
    draw_footer(f, footer, app);
    if let Some(p) = &app.prompt {
        draw_prompt(f, area, p);
    }
}

fn split3(area: Rect) -> [Rect; 3] {
    let c = Layout::vertical([Constraint::Length(1), Constraint::Min(1), Constraint::Length(1)]).split(area);
    [c[0], c[1], c[2]]
}

fn draw_header(f: &mut Frame, area: Rect, app: &App) {
    let mut spans = vec![
        Span::styled(" PortPilot ", Style::new().fg(Color::Black).bg(ACCENT).bold()),
        Span::raw(" "),
    ];
    if app.mode == Mode::Full {
        let titles: Vec<Line> = Tab::ALL
            .iter()
            .enumerate()
            .map(|(i, t)| Line::from(format!("{} {}", i + 1, t.title())))
            .collect();
        let selected = Tab::ALL.iter().position(|t| *t == app.tab).unwrap_or(0);
        let tabs_width: u16 = titles.iter().map(|t| t.width() as u16 + 3).sum();
        let [left, right] = {
            let c = Layout::horizontal([Constraint::Length(6 + tabs_width), Constraint::Min(0)]).split(area);
            [c[0], c[1]]
        };
        f.render_widget(Line::from(spans), left);
        let tabs_area = Rect {
            x: left.x + 6,
            width: left.width.saturating_sub(6),
            ..left
        };
        f.render_widget(
            Tabs::new(titles)
                .select(selected)
                .highlight_style(Style::new().fg(ACCENT).bold().underlined())
                .divider(Span::styled("│", Style::new().fg(DIM))),
            tabs_area,
        );
        f.render_widget(status_line(app).alignment(Alignment::Right), right);
        return;
    }
    let shown = app.visible_ports().len();
    spans.push(Span::raw(format!("{shown} ports")));
    spans.push(Span::styled(
        format!(" · {}", app.filter.label()),
        Style::new().fg(DIM),
    ));
    let [left, right] = {
        let c = Layout::horizontal([Constraint::Min(18), Constraint::Length(22)]).split(area);
        [c[0], c[1]]
    };
    f.render_widget(Line::from(spans), left);
    f.render_widget(status_line(app).alignment(Alignment::Right), right);
}

fn status_line(app: &App) -> Line<'static> {
    if app.offline.is_some() {
        return Line::from(Span::styled("● offline ", Style::new().fg(Color::Red)));
    }
    if let Some(w) = &app.version_warning {
        return Line::from(Span::styled(format!("⚠ {w} "), Style::new().fg(Color::Yellow)));
    }
    Line::from(vec![
        Span::styled("● ", Style::new().fg(ACCENT)),
        Span::styled(format!("{} ", app.daemon_version), Style::new().fg(DIM)),
    ])
}

fn draw_footer(f: &mut Frame, area: Rect, app: &App) {
    if let Some((text, ok, at)) = &app.notice {
        if at.elapsed() < NOTICE_FOR {
            let color = if *ok { ACCENT } else { Color::Red };
            f.render_widget(
                Line::from(Span::styled(format!(" {text}"), Style::new().fg(color))),
                area,
            );
            return;
        }
    }
    if app.editing_query {
        let line = Line::from(vec![
            Span::styled(" / ", Style::new().fg(ACCENT).bold()),
            Span::raw(app.query.clone()),
            Span::styled("▏", Style::new().fg(ACCENT)),
            Span::styled("  Enter done · Esc clear", Style::new().fg(DIM)),
        ]);
        f.render_widget(line, area);
        return;
    }
    let hints: &[(&str, &str)] = match (app.mode, app.tab) {
        (Mode::Widget, _) => &[
            ("x", "kill"),
            ("t", "filter"),
            ("/", "search"),
            ("o", "open"),
            ("f", "full"),
            ("q", "quit"),
        ],
        (Mode::Full, Tab::Ports) => &[
            ("x", "kill"),
            ("X", "force"),
            ("t", "filter"),
            ("/", "search"),
            ("o", "open"),
            ("Tab", "next"),
            ("f", "widget"),
            ("?", "help"),
            ("q", "quit"),
        ],
        (Mode::Full, Tab::Projects) => &[
            ("s", "start"),
            ("x", "stop"),
            ("r", "restart"),
            ("Enter", "logs"),
            ("o", "open"),
            ("a", "run folder"),
            ("S", "stop all"),
            ("?", "help"),
            ("q", "quit"),
        ],
        (Mode::Full, Tab::Logs) => &[
            ("↑↓", "scroll"),
            ("End", "follow"),
            ("b", "back"),
            ("?", "help"),
            ("q", "quit"),
        ],
    };
    let mut spans = vec![];
    if !app.query.is_empty() && app.on_ports() {
        spans.push(Span::styled(
            format!(" /{} ", app.query),
            Style::new().fg(Color::Yellow),
        ));
    }
    for (k, v) in hints {
        spans.push(Span::styled(format!(" {k}"), Style::new().fg(ACCENT).bold()));
        spans.push(Span::styled(format!(" {v} "), Style::new().fg(DIM)));
    }
    f.render_widget(Line::from(spans), area);
}

fn draw_ports(f: &mut Frame, area: Rect, app: &App, compact: bool) {
    let ports = app.visible_ports();
    if ports.is_empty() {
        let msg = if let Some(e) = &app.offline {
            format!("Can't reach the PortPilot daemon.\n{e}\n\nRetrying… (run `lpm daemon start` in another terminal if it keeps failing)")
        } else if !app.loaded {
            "Scanning ports…".to_string()
        } else if !app.query.is_empty() {
            format!("No port matches \"{}\".", app.query)
        } else {
            "Nothing is listening. Press t to show all ports.".to_string()
        };
        f.render_widget(
            Paragraph::new(msg)
                .wrap(Wrap { trim: true })
                .alignment(Alignment::Center)
                .fg(DIM),
            area.inner(ratatui::layout::Margin {
                horizontal: 1,
                vertical: 1,
            }),
        );
        return;
    }
    let header_style = Style::new().fg(DIM).add_modifier(Modifier::BOLD);
    let (header, widths): (Row, Vec<Constraint>) = if compact {
        (
            Row::new(["PORT", "PROCESS", "PID", "WHERE"]).style(header_style),
            vec![
                Constraint::Length(6),
                Constraint::Length(16),
                Constraint::Length(7),
                Constraint::Min(8),
            ],
        )
    } else {
        (
            Row::new([
                "PORT",
                "ADDRESS",
                "PROCESS",
                "PID",
                "PortPilot / FOLDER",
                "COMMAND",
            ])
            .style(header_style),
            vec![
                Constraint::Length(6),
                Constraint::Length(16),
                Constraint::Length(18),
                Constraint::Length(7),
                Constraint::Length(28),
                Constraint::Min(10),
            ],
        )
    };
    let rows = ports.iter().map(|l| port_row(l, compact));
    let table = Table::new(rows, widths)
        .header(header)
        .column_spacing(1)
        .row_highlight_style(Style::new().bg(Color::Rgb(40, 60, 48)).bold())
        .highlight_symbol("›");
    let mut state = TableState::default().with_selected(Some(app.port_sel));
    f.render_stateful_widget(table, area, &mut state);
}

fn port_row(l: &Listener, compact: bool) -> Row<'static> {
    let port_style = if l.managed_by.is_some() {
        Style::new().fg(ACCENT).bold()
    } else if l.system {
        Style::new().fg(DIM)
    } else {
        Style::new().fg(Color::Cyan).bold()
    };
    let pid = l.pid.map(|p| p.to_string()).unwrap_or_default();
    let place = l.place();
    if compact {
        return Row::new(vec![
            Cell::from(l.port.to_string()).style(port_style),
            Cell::from(l.process().to_string()),
            Cell::from(pid).style(Style::new().fg(DIM)),
            Cell::from(place),
        ]);
    }
    Row::new(vec![
        Cell::from(l.port.to_string()).style(port_style),
        Cell::from(l.addresses.join(", ")).style(Style::new().fg(DIM)),
        Cell::from(l.process().to_string()),
        Cell::from(pid).style(Style::new().fg(DIM)),
        Cell::from(place),
        Cell::from(l.command.clone().unwrap_or_default()).style(Style::new().fg(DIM)),
    ])
}

fn state_color(state: &str) -> Color {
    match state {
        "running" => ACCENT,
        "starting" | "stopping" | "partial" => Color::Yellow,
        "unhealthy" | "degraded" => Color::LightRed,
        "crashed" => Color::Red,
        _ => DIM,
    }
}

fn draw_projects(f: &mut Frame, area: Rect, app: &App) {
    let rows_meta = app.project_rows();
    if rows_meta.is_empty() {
        f.render_widget(
            Paragraph::new("No projects yet.\n\nPress a and type a project folder path to run it.")
                .alignment(Alignment::Center)
                .fg(DIM),
            area.inner(ratatui::layout::Margin {
                horizontal: 1,
                vertical: 1,
            }),
        );
        return;
    }
    let rows = rows_meta.iter().map(|r| match *r {
        ProjectRow::Project(pi) => {
            let p = &app.projects[pi];
            Row::new(vec![
                Cell::from(p.name.clone()).style(Style::new().bold()),
                Cell::from(p.status.clone()).style(Style::new().fg(state_color(&p.status))),
                Cell::from(""),
                Cell::from(p.root_path.clone()).style(Style::new().fg(DIM)),
            ])
        }
        ProjectRow::Service(pi, si) => {
            let s = &app.projects[pi].services[si];
            let detail = s
                .message
                .clone()
                .filter(|_| matches!(s.state.as_str(), "crashed" | "unhealthy"))
                .or_else(|| s.url.clone())
                .unwrap_or_else(|| format!("{} · {}", s.kind, s.framework));
            Row::new(vec![
                Cell::from(format!("  {}{}", s.name, if s.protected { " 🛡" } else { "" })),
                Cell::from(format!("● {}", s.state)).style(Style::new().fg(state_color(&s.state))),
                Cell::from(s.port.map(|p| format!(":{p}")).unwrap_or_default())
                    .style(Style::new().fg(Color::Cyan)),
                Cell::from(detail).style(Style::new().fg(DIM)),
            ])
        }
    });
    let table = Table::new(
        rows,
        [
            Constraint::Length(26),
            Constraint::Length(13),
            Constraint::Length(7),
            Constraint::Min(10),
        ],
    )
    .header(Row::new(["PROJECT / SERVICE", "STATE", "PORT", "DETAIL"]).style(Style::new().fg(DIM).bold()))
    .column_spacing(1)
    .row_highlight_style(Style::new().bg(Color::Rgb(40, 60, 48)).bold())
    .highlight_symbol("›");
    let mut state = TableState::default().with_selected(Some(app.proj_sel));
    f.render_stateful_widget(table, area, &mut state);
}

fn draw_logs(f: &mut Frame, area: Rect, app: &App) {
    let Some((_, label)) = &app.log_service else {
        f.render_widget(
            Paragraph::new("Pick a service on the Projects tab (2) and press Enter.")
                .alignment(Alignment::Center)
                .fg(DIM),
            area.inner(ratatui::layout::Margin {
                horizontal: 1,
                vertical: 1,
            }),
        );
        return;
    };
    let follow = if app.log_scroll == 0 {
        "following"
    } else {
        "paused · End to follow"
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(DIM))
        .title(Span::styled(format!(" {label} "), Style::new().bold()))
        .title_bottom(Line::from(Span::styled(format!(" {follow} "), Style::new().fg(DIM))).right_aligned());
    let inner_h = block.inner(area).height as usize;
    let end = app.logs.len().saturating_sub(app.log_scroll);
    let start = end.saturating_sub(inner_h);
    let lines: Vec<Line> = app.logs[start..end]
        .iter()
        .map(|l| {
            let style = match l.stream.as_str() {
                "stderr" => Style::new().fg(Color::LightRed),
                "system" => Style::new().fg(Color::Yellow),
                _ => Style::new(),
            };
            Line::styled(strip_ansi(&l.text), style)
        })
        .collect();
    f.render_widget(Paragraph::new(lines).block(block), area);
}

/// Removes ANSI escape sequences (dev servers colour their output).
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if ('@'..='~').contains(&n) {
                        break;
                    }
                }
            }
            continue;
        }
        if c == '\t' {
            out.push_str("    ");
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let w = width.min(area.width);
    let h = height.min(area.height);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

fn dialog(title: &str) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(ACCENT))
        .title(Span::styled(format!(" {title} "), Style::new().bold()))
}

fn input_line(label: &str, value: &str, focused: bool) -> Line<'static> {
    let cursor = if focused { "▏" } else { "" };
    Line::from(vec![
        Span::styled(label.to_string(), Style::new().fg(DIM)),
        Span::styled(
            format!("{value}{cursor}"),
            if focused {
                Style::new().fg(ACCENT).bold()
            } else {
                Style::new()
            },
        ),
    ])
}

fn draw_prompt(f: &mut Frame, area: Rect, p: &Prompt) {
    let (title, lines, w, h): (&str, Vec<Line>, u16, u16) = match p {
        Prompt::ConfirmKill { force, label, .. } => (
            if *force { "Force kill" } else { "Kill" },
            vec![
                Line::from(format!("End {label}?")),
                Line::from(Span::styled(
                    "The whole process tree is ended.",
                    Style::new().fg(DIM),
                )),
                Line::from(""),
                Line::from(vec![
                    Span::styled("y", Style::new().fg(Color::Red).bold()),
                    Span::raw(" kill   "),
                    Span::styled("n", Style::new().fg(ACCENT).bold()),
                    Span::raw(" cancel"),
                ]),
            ],
            52,
            6,
        ),
        Prompt::RunFolder(text) => (
            "Run a folder",
            vec![
                Line::from(Span::styled(
                    "PortPilot detects the services, gives them free ports and starts them.",
                    Style::new().fg(DIM),
                )),
                Line::from(""),
                input_line("Path: ", text, true),
                Line::from(""),
                Line::from(Span::styled("Enter run · Esc cancel", Style::new().fg(DIM))),
            ],
            70,
            7,
        ),
        Prompt::StopAll(text) => (
            "Stop all PortPilot services",
            vec![
                Line::from("Stops every service PortPilot started (protected ones keep running)."),
                Line::from(Span::styled(
                    "Programs PortPilot didn't start are not touched.",
                    Style::new().fg(DIM),
                )),
                Line::from(""),
                input_line("Type STOP: ", text, true),
                Line::from(Span::styled("Enter confirm · Esc cancel", Style::new().fg(DIM))),
            ],
            66,
            7,
        ),
        Prompt::Help => (
            "Keys",
            HELP.iter()
                .map(|(k, v)| {
                    Line::from(vec![
                        Span::styled(format!("{k:<12}"), Style::new().fg(ACCENT).bold()),
                        Span::raw(*v),
                    ])
                })
                .collect(),
            60,
            HELP.len() as u16 + 2,
        ),
    };
    let r = centered(area, w, h);
    f.render_widget(Clear, r);
    f.render_widget(
        Paragraph::new(lines)
            .block(dialog(title))
            .wrap(Wrap { trim: false }),
        r,
    );
}

const HELP: &[(&str, &str)] = &[
    ("↑↓ j k", "move"),
    ("x / Del", "kill process on the port (asks first)"),
    ("X", "force kill"),
    ("t", "filter: dev → all → lpm"),
    ("/", "search port, process, folder"),
    ("o / Enter", "open http://localhost:<port>"),
    ("f", "switch widget ⇄ full page"),
    ("1 2 3 / Tab", "full page: Ports, Projects, Logs"),
    ("s x r", "projects: start, stop, restart"),
    ("Enter", "projects: show service logs"),
    ("a", "run a project folder"),
    ("S", "stop all PortPilot services (type STOP)"),
    ("q / Ctrl+C", "quit (services keep running)"),
];
