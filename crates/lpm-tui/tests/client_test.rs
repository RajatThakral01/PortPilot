//! HTTP client against a tiny fake daemon.
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;

use lpm_tui::client::{Client, ClientError};

/// Serves one canned response per connection; sends each request back.
fn fake(responses: Vec<String>) -> (String, mpsc::Receiver<String>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for resp in responses {
            let (mut s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut head = String::new();
            let mut len = 0usize;
            loop {
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                if line.to_lowercase().starts_with("content-length:") {
                    len = line[15..].trim().parse().unwrap();
                }
                head.push_str(&line);
                if line == "\r\n" || line.is_empty() {
                    break;
                }
            }
            let mut body = vec![0; len];
            r.read_exact(&mut body).unwrap();
            head.push_str(&String::from_utf8_lossy(&body));
            tx.send(head).unwrap();
            s.write_all(resp.as_bytes()).unwrap();
        }
    });
    (base, rx)
}

fn json(status: &str, body: &str, extra: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n{body}",
        body.len()
    )
}

#[test]
fn sends_token_and_parses_listeners() {
    let (base, rx) = fake(vec![json("200 OK", r#"{"items":[{"port":3000,"pid":7}]}"#, "")]);
    let items = Client::new(base, "tok123").listeners().unwrap().items;
    assert_eq!(items[0].port, 3000);
    let req = rx.recv().unwrap();
    assert!(req.starts_with("GET /api/v1/ports/listeners "), "{req}");
    assert!(req.to_lowercase().contains("x-lpm-token: tok123"), "{req}");
}

#[test]
fn kill_posts_force_flag() {
    let (base, rx) = fake(vec![json(
        "200 OK",
        r#"{"port":3000,"method":"process","pid":7,"process_name":"node","killed_pids":[7],"freed":true}"#,
        "",
    )]);
    let r = Client::new(base, "t").kill(3000, true).unwrap();
    assert!(r.freed);
    let req = rx.recv().unwrap();
    assert!(req.starts_with("POST /api/v1/ports/3000/kill "), "{req}");
    assert!(req.contains(r#""force":true"#), "{req}");
}

#[test]
fn maps_api_errors_and_401() {
    let (base, _rx) = fake(vec![
        json(
            "409 Conflict",
            r#"{"error":{"code":"FORBIDDEN","message":"refusing to kill a system process"}}"#,
            "",
        ),
        json(
            "401 Unauthorized",
            r#"{"error":{"code":"UNAUTHORIZED","message":"missing or invalid X-LPM-Token"}}"#,
            "",
        ),
    ]);
    let c = Client::new(base, "t");
    match c.kill(4, false) {
        Err(ClientError::Api(409, code, msg)) => {
            assert_eq!(code, "FORBIDDEN");
            assert!(msg.contains("system"));
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(c.projects(), Err(ClientError::Unauthorized(_))));
}

#[test]
fn offline_when_nothing_listens() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let base = format!("http://127.0.0.1:{port}");
    assert!(matches!(Client::health(&base), Err(ClientError::Offline(_))));
    assert!(matches!(
        Client::new(base, "t").listeners(),
        Err(ClientError::Offline(_))
    ));
}

#[test]
fn sends_only_the_install_token() {
    let (base, rx) = fake(vec![json("200 OK", r#"{"items":[]}"#, "")]);
    Client::new(base, "secret-token").projects().unwrap();
    let req = rx.recv().unwrap().to_lowercase();
    assert!(req.contains("x-lpm-token: secret-token"), "{req}");
    assert!(!req.contains("cookie:"), "{req}");
}
