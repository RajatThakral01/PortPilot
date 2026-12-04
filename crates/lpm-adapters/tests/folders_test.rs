//! Folder picker adapter: listing and locating folders on a real disk.

use std::fs;
use std::time::Duration;

use lpm_adapters::folders::{find_folders, list_dir, LocalFolderBrowser};
use lpm_application::ports::{FolderBrowser, FolderHint};

fn hint(name: &str, entries: &[&str]) -> FolderHint {
    FolderHint {
        name: name.into(),
        entries: entries.iter().map(|e| e.to_string()).collect(),
    }
}

#[test]
fn lists_subfolders_and_marks_projects() {
    let t = tempfile::tempdir().unwrap();
    fs::create_dir_all(t.path().join("web")).unwrap();
    fs::write(t.path().join("web/package.json"), "{}").unwrap();
    fs::create_dir_all(t.path().join("Notes")).unwrap();
    fs::create_dir_all(t.path().join(".hidden")).unwrap();
    fs::write(t.path().join("file.txt"), "x").unwrap();
    let l = list_dir(t.path()).unwrap();
    let names: Vec<_> = l.iter().map(|e| (e.name.as_str(), e.is_project)).collect();
    assert_eq!(names, vec![("Notes", false), ("web", true)]);
}

#[test]
fn finds_the_folder_by_name_and_contents() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("clients/acme/shop");
    let b = t.path().join("old/shop");
    let hidden = t.path().join("node_modules/shop");
    for d in [&a, &b, &hidden] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(a.join("package.json"), "{}").unwrap();
    fs::write(a.join("vite.config.ts"), "").unwrap();
    fs::write(b.join("package.json"), "{}").unwrap();
    fs::write(hidden.join("package.json"), "{}").unwrap();
    let roots = vec![t.path().to_path_buf()];
    let budget = Duration::from_secs(5);

    let exact = find_folders(&hint("shop", &["package.json", "vite.config.ts"]), &roots, budget);
    assert_eq!(exact, vec![dunce::canonicalize(&a).unwrap()]);

    let shallow = find_folders(&hint("shop", &["package.json"]), &roots, budget);
    assert_eq!(
        shallow,
        vec![dunce::canonicalize(&b).unwrap()],
        "shallowest match wins; node_modules is never searched"
    );

    assert!(find_folders(&hint("shop", &["missing.txt"]), &roots, budget).is_empty());
    assert!(find_folders(&hint("nope", &[]), &roots, budget).is_empty());
}

#[tokio::test]
async fn places_start_at_home() {
    let t = tempfile::tempdir().unwrap();
    fs::create_dir_all(t.path().join("Documents")).unwrap();
    let b = LocalFolderBrowser::new(Some(t.path().to_path_buf()));
    let p = b.places().await;
    assert_eq!(p[0].label, "Home");
    assert!(p.iter().any(|x| x.label == "Documents"));
    assert!(p.len() >= 3, "home, Documents and at least one drive/root");
}
