//! Env file writer and log store tests.
use lpm_adapters::config::EnvFileWriter;
use lpm_adapters::logs::FileLogStore;
use lpm_application::ports::{ConfigFileWriter, LogStore};
use lpm_domain::env::{render_managed_block, EnvMap};
use lpm_domain::event::LogStream;
use lpm_domain::ids::{RunId, ServiceId};

#[tokio::test]
async fn apply_and_restore_is_byte_identical() {
    let t = tempfile::tempdir().unwrap();
    let file = t.path().join(".env");
    let original = "A=1\r\nB=two words\r\n";
    std::fs::write(&file, original).unwrap();
    let w = EnvFileWriter;
    let mut vars = EnvMap::new();
    vars.insert("VITE_API_URL".into(), "http://localhost:3101".into());
    let old = w.read(&file).await.unwrap().unwrap();
    let new = render_managed_block(&old, &vars);
    let diff = w.diff(&old, &new, ".env");
    assert!(diff.contains("+VITE_API_URL=http://localhost:3101"));
    let applied = w.write(&file, &new, &t.path().join("backup")).await.unwrap();
    assert!(applied.backup_path.is_some());
    assert_eq!(w.hash(&file).await.unwrap(), Some(applied.hash_after.clone()));
    let on_disk = std::fs::read_to_string(&file).unwrap();
    assert!(on_disk.contains("\r\nVITE_API_URL=http://localhost:3101\r\n"));
    w.restore(&file, applied.backup_path.as_deref().map(std::path::Path::new))
        .await
        .unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), original.as_bytes());
}

#[tokio::test]
async fn creating_then_reverting_removes_file() {
    let t = tempfile::tempdir().unwrap();
    let file = t.path().join(".env.local");
    let w = EnvFileWriter;
    let applied = w.write(&file, "X=1\n", &t.path().join("b")).await.unwrap();
    assert!(applied.backup_path.is_none());
    w.restore(&file, None).await.unwrap();
    assert!(!file.exists());
    assert!(w
        .write(&t.path().join("missing-dir/.env"), "X", &t.path().join("b"))
        .await
        .is_err());
}

#[test]
fn ring_buffer_files_and_rotation() {
    let t = tempfile::tempdir().unwrap();
    let store = FileLogStore::new(Some(t.path().to_path_buf()), 3, 1024, 2);
    let sid = ServiceId::new();
    let path = store.begin_run(sid, RunId::new()).unwrap();
    for i in 0..5 {
        store.push(sid, LogStream::Stdout, format!("line {i}"));
    }
    let tail = store.tail(sid, 10, None);
    assert_eq!(
        tail.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
        vec!["line 2", "line 3", "line 4"]
    );
    assert_eq!(tail.last().unwrap().seq, 5);
    assert_eq!(store.tail(sid, 10, Some("LINE 3")).len(), 1);
    // 20 lines of 68-78 bytes (timestamps are shorter on macOS) pass the
    // 1 KiB limit exactly once on every OS.
    for i in 0..20 {
        store.push(sid, LogStream::Stderr, format!("{i:0>40}"));
    }
    store.end_run(sid);
    let content = store.read_run_file(&path).unwrap();
    assert!(
        content.contains("[out] line 0"),
        "oldest rotated part is included"
    );
    assert!(std::path::Path::new(&format!("{path}.1")).exists());
    // paths outside the log dir are refused
    assert!(store
        .read_run_file(&std::env::temp_dir().join("x.log").display().to_string())
        .is_none());
    // long lines are truncated
    let l = store.push(sid, LogStream::Stdout, "é".repeat(10_000));
    assert!(l.text.len() <= 8192 + 3);
}
