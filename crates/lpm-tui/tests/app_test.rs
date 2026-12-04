//! Key handling and state of the terminal UI (no terminal needed).
use lpm_tui::app::{App, Cmd, Filter, Mode, Msg, Prompt, Tab};
use lpm_tui::model::{Listener, ManagedBy, Project, Service};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn key(c: KeyCode) -> KeyEvent {
    KeyEvent::new(c, KeyModifiers::NONE)
}
fn ch(c: char) -> KeyEvent {
    key(KeyCode::Char(c))
}
fn typed(a: &mut App, s: &str) {
    for c in s.chars() {
        a.on_key(ch(c));
    }
}

fn listener(port: u16, name: &str, system: bool) -> Listener {
    Listener {
        port,
        pid: Some(1000 + port as u32),
        process_name: Some(name.into()),
        cwd: Some(format!("C:\\code\\{name}-app")),
        system,
        ..Default::default()
    }
}

fn app_with_ports() -> App {
    let mut a = App::new(Mode::Widget);
    a.on_msg(Msg::Listeners(vec![
        listener(5173, "node.exe", false),
        listener(135, "svchost.exe", true),
        listener(3000, "python.exe", false),
        Listener {
            managed_by: Some(ManagedBy {
                project_name: "shop".into(),
                service_name: "api".into(),
                ..Default::default()
            }),
            ..listener(3101, "node.exe", false)
        },
    ]));
    a
}

fn ports(a: &App) -> Vec<u16> {
    a.visible_ports().iter().map(|l| l.port).collect()
}

#[test]
fn widget_hides_system_ports_and_sorts() {
    assert_eq!(ports(&app_with_ports()), vec![3000, 3101, 5173]);
}

#[test]
fn filter_cycles_dev_all_lpm() {
    let mut a = app_with_ports();
    a.on_key(ch('t'));
    assert_eq!(a.filter, Filter::All);
    assert_eq!(a.visible_ports().len(), 4);
    a.on_key(ch('t'));
    assert_eq!(a.filter, Filter::Lpm);
    assert_eq!(ports(&a), vec![3101]);
    a.on_key(ch('t'));
    assert_eq!(a.filter, Filter::Dev);
}

#[test]
fn search_filters_by_port_process_and_folder() {
    let mut a = app_with_ports();
    a.on_key(ch('/'));
    typed(&mut a, "python");
    assert_eq!(ports(&a), vec![3000]);
    a.on_key(key(KeyCode::Enter));
    assert!(!a.editing_query);
    a.on_key(key(KeyCode::Esc));
    assert!(a.query.is_empty());
    assert!(!a.quit, "Esc with a search only clears it");
    a.on_key(ch('/'));
    typed(&mut a, "shop");
    assert_eq!(ports(&a), vec![3101]);
}

#[test]
fn kill_asks_first_and_sends_command_on_yes() {
    let mut a = app_with_ports();
    a.on_key(key(KeyCode::Down));
    a.on_key(key(KeyCode::Down));
    assert!(a.on_key(ch('x')).is_empty());
    match &a.prompt {
        Some(Prompt::ConfirmKill { port, force, label }) => {
            assert_eq!((*port, *force), (5173, false));
            assert!(label.contains("node.exe") && label.contains("6173"), "{label}");
        }
        p => panic!("expected confirm, got {p:?}"),
    }
    assert_eq!(
        a.on_key(ch('y')),
        vec![Cmd::Kill {
            port: 5173,
            force: false
        }]
    );
    assert!(a.prompt.is_none());
}

#[test]
fn kill_cancel_and_force() {
    let mut a = app_with_ports();
    a.on_key(ch('X'));
    assert!(matches!(
        a.prompt,
        Some(Prompt::ConfirmKill {
            port: 3000,
            force: true,
            ..
        })
    ));
    assert!(a.on_key(ch('n')).is_empty());
    assert!(a.prompt.is_none());
    a.on_key(key(KeyCode::Delete));
    a.on_key(ch('z'));
    assert!(a.prompt.is_some(), "other keys keep the dialog open");
}

#[test]
fn system_ports_cannot_be_killed() {
    let mut a = app_with_ports();
    a.on_key(ch('t'));
    assert_eq!(a.selected_port().unwrap().port, 135);
    assert!(a.on_key(ch('x')).is_empty());
    assert!(a.prompt.is_none());
    let (text, ok, _) = a.notice.clone().unwrap();
    assert!(!ok && text.contains("system"), "{text}");
}

#[test]
fn selection_is_clamped_when_ports_disappear() {
    let mut a = app_with_ports();
    a.on_key(key(KeyCode::End));
    assert_eq!(a.port_sel, 2);
    a.on_msg(Msg::Listeners(vec![listener(8080, "java.exe", false)]));
    assert_eq!(a.port_sel, 0);
    assert_eq!(a.selected_port().unwrap().port, 8080);
}

#[test]
fn open_and_quit() {
    let mut a = app_with_ports();
    assert_eq!(
        a.on_key(ch('o')),
        vec![Cmd::OpenUrl("http://localhost:3000".into())]
    );
    a.on_key(ch('q'));
    assert!(a.quit);
    let mut b = app_with_ports();
    b.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(b.quit);
}

#[test]
fn f_toggles_full_page_and_tabs() {
    let mut a = app_with_ports();
    assert_eq!(a.on_key(ch('f')), vec![Cmd::SetFull(true)]);
    assert_eq!(a.mode, Mode::Full);
    a.on_key(ch('2'));
    assert_eq!(a.tab, Tab::Projects);
    a.on_key(key(KeyCode::Tab));
    assert_eq!(a.tab, Tab::Logs);
    a.on_key(key(KeyCode::Tab));
    assert_eq!(a.tab, Tab::Ports);
    a.on_key(key(KeyCode::BackTab));
    assert_eq!(a.tab, Tab::Logs);
    assert_eq!(a.on_key(ch('f')), vec![Cmd::SetFull(false)]);
    assert_eq!(a.mode, Mode::Widget);
}

fn projects() -> Vec<Project> {
    vec![Project {
        id: "p1".into(),
        name: "shop".into(),
        status: "partial".into(),
        services: vec![
            Service {
                id: "s1".into(),
                name: "web".into(),
                state: "running".into(),
                url: Some("http://localhost:3100".into()),
                ..Default::default()
            },
            Service {
                id: "s2".into(),
                name: "api".into(),
                state: "stopped".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    }]
}

#[test]
fn projects_tab_lifecycle_and_logs() {
    let mut a = App::new(Mode::Full);
    a.on_msg(Msg::Projects(projects()));
    a.on_key(ch('2'));
    assert_eq!(
        a.on_key(ch('s')),
        vec![Cmd::Project {
            id: "p1".into(),
            action: "start"
        }]
    );
    a.on_key(key(KeyCode::Down));
    assert_eq!(
        a.on_key(ch('r')),
        vec![Cmd::Service {
            id: "s1".into(),
            action: "restart"
        }]
    );
    assert_eq!(
        a.on_key(ch('o')),
        vec![Cmd::OpenUrl("http://localhost:3100".into())]
    );
    a.on_key(key(KeyCode::Down));
    assert_eq!(
        a.on_key(ch('x')),
        vec![Cmd::Service {
            id: "s2".into(),
            action: "stop"
        }]
    );
    assert_eq!(
        a.on_key(key(KeyCode::Enter)),
        vec![Cmd::FollowLogs(Some("s2".into()))]
    );
    assert_eq!(a.tab, Tab::Logs);
    assert_eq!(a.log_service.as_ref().unwrap().1, "shop › api");
    a.on_msg(Msg::Logs("s1".into(), vec![Default::default()]));
    assert!(a.logs.is_empty(), "logs for another service are ignored");
    a.on_key(ch('b'));
    assert_eq!(a.tab, Tab::Projects);
}

#[test]
fn run_folder_and_stop_all_prompts() {
    let mut a = App::new(Mode::Full);
    a.on_key(ch('a'));
    typed(&mut a, "\"C:\\code\\shop\"");
    assert_eq!(
        a.on_key(key(KeyCode::Enter)),
        vec![Cmd::RunFolder("C:\\code\\shop".into())]
    );
    a.on_key(ch('S'));
    typed(&mut a, "STO");
    assert!(a.on_key(key(KeyCode::Enter)).is_empty(), "needs the full word");
    a.on_key(ch('P'));
    assert_eq!(a.on_key(key(KeyCode::Enter)), vec![Cmd::StopAll]);
    let mut w = App::new(Mode::Widget);
    w.on_key(ch('S'));
    assert!(w.prompt.is_none(), "widget mode has no stop-all shortcut");
}

#[test]
fn offline_then_online() {
    let mut a = App::new(Mode::Widget);
    a.on_msg(Msg::Offline("refused".into()));
    assert!(a.offline.is_some());
    a.on_msg(Msg::Listeners(vec![]));
    assert!(a.offline.is_none() && a.loaded);
}

#[test]
fn dev_filter_hides_os_service_names() {
    let mut a = App::new(Mode::Widget);
    a.on_msg(Msg::Listeners(vec![
        listener(5040, "svchost.exe", false),
        listener(3000, "node.exe", false),
    ]));
    assert_eq!(ports(&a), vec![3000]);
    a.on_key(ch('t'));
    assert_eq!(ports(&a), vec![3000, 5040]);
}
