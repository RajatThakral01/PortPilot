//! Rendering into an in-memory terminal.
use lpm_tui::app::{App, Mode, Msg, Prompt};
use lpm_tui::model::{Listener, LogLine, Project, Service};
use lpm_tui::ui::{draw, strip_ansi};
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;

fn render(app: &App, w: u16, h: u16) -> String {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| draw(f, app)).unwrap();
    let buf = t.backend().buffer().clone();
    (0..h)
        .map(|y| {
            (0..w)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn press(a: &mut App, c: KeyCode) {
    a.on_key(KeyEvent::new(c, KeyModifiers::NONE));
}

fn ports_app(mode: Mode) -> App {
    let mut a = App::new(mode);
    a.daemon_version = "v1.0.0".into();
    a.on_msg(Msg::Listeners(vec![Listener {
        port: 5173,
        pid: Some(4242),
        process_name: Some("node.exe".into()),
        cwd: Some("/home/a/code/shop".into()),
        command: Some("node vite --port 5173".into()),
        addresses: vec!["127.0.0.1".into()],
        ..Default::default()
    }]));
    a
}

#[test]
fn widget_fits_a_small_window() {
    let s = render(&ports_app(Mode::Widget), 52, 10);
    assert!(s.contains("PortPilot") && s.contains("1 ports"), "{s}");
    assert!(
        s.contains("5173") && s.contains("node.exe") && s.contains("4242") && s.contains("shop"),
        "{s}"
    );
    assert!(s.contains("x kill"), "{s}");
}

#[test]
fn full_page_shows_tabs_and_command() {
    let s = render(&ports_app(Mode::Full), 140, 12);
    assert!(
        s.contains("1 Ports") && s.contains("2 Projects") && s.contains("3 Logs"),
        "{s}"
    );
    assert!(s.contains("node vite --port 5173"), "{s}");
}

#[test]
fn kill_dialog_renders() {
    let mut a = ports_app(Mode::Widget);
    press(&mut a, KeyCode::Char('x'));
    assert!(matches!(a.prompt, Some(Prompt::ConfirmKill { .. })));
    let s = render(&a, 60, 12);
    assert!(s.contains("End node.exe (pid 4242) on :5173?"), "{s}");
}

#[test]
fn offline_and_empty_states() {
    let mut a = App::new(Mode::Widget);
    a.on_msg(Msg::Offline("connection refused".into()));
    let s = render(&a, 60, 10);
    assert!(s.contains("offline") && s.contains("Can't reach"), "{s}");
    let mut b = App::new(Mode::Full);
    press(&mut b, KeyCode::Char('2'));
    assert!(render(&b, 80, 10).contains("No projects yet"));
}

#[test]
fn projects_and_logs_render() {
    let mut a = App::new(Mode::Full);
    a.on_msg(Msg::Projects(vec![Project {
        id: "p".into(),
        name: "shop".into(),
        status: "running".into(),
        root_path: "/code/shop".into(),
        services: vec![Service {
            id: "s".into(),
            name: "web".into(),
            state: "running".into(),
            port: Some(3100),
            ..Default::default()
        }],
    }]));
    press(&mut a, KeyCode::Char('2'));
    let s = render(&a, 100, 8);
    assert!(
        s.contains("shop") && s.contains("web") && s.contains(":3100") && s.contains("running"),
        "{s}"
    );
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Enter);
    a.on_msg(Msg::Logs(
        "s".into(),
        vec![LogLine {
            seq: 1,
            stream: "stdout".into(),
            text: "\u{1b}[32mready\u{1b}[0m in 300ms".into(),
        }],
    ));
    let s = render(&a, 100, 8);
    assert!(s.contains("shop › web") && s.contains("ready in 300ms"), "{s}");
}

#[test]
fn ansi_is_stripped() {
    assert_eq!(strip_ansi("\u{1b}[1;32mok\u{1b}[0m\tdone"), "ok    done");
}
