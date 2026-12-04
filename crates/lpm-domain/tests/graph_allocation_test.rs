//! Tests for start ordering and port candidate ordering.
mod common;

use std::collections::BTreeMap;

use lpm_domain::allocation::candidate_order;
use lpm_domain::graph::{check_acyclic, start_order, stop_order};
use lpm_domain::port::PortRange;
use lpm_domain::DomainError;

#[test]
fn layers_follow_dependencies() {
    let db = common::service("db");
    let mut api = common::service("api");
    let mut web = common::service("web");
    let worker = common::service("worker");
    api.depends_on = vec![db.id];
    web.depends_on = vec![api.id];
    let layers = start_order(&[web.clone(), api.clone(), db.clone(), worker.clone()]).unwrap();
    assert_eq!(layers, vec![vec![db.id, worker.id], vec![api.id], vec![web.id]]);
    let stop = stop_order(&[web.clone(), api.clone(), db.clone(), worker.clone()]).unwrap();
    assert_eq!(stop[0], vec![web.id]);
}

#[test]
fn unknown_dependencies_are_ignored() {
    let mut a = common::service("a");
    a.depends_on = vec![lpm_domain::ids::ServiceId::new()];
    assert_eq!(start_order(&[a.clone()]).unwrap(), vec![vec![a.id]]);
}

#[test]
fn cycles_are_reported() {
    let mut a = common::service("a");
    let mut b = common::service("b");
    let c = common::service("c");
    a.depends_on = vec![b.id];
    b.depends_on = vec![a.id];
    match start_order(&[a.clone(), b.clone(), c]) {
        Err(DomainError::DependencyCycle(ids)) => {
            assert_eq!(ids.len(), 2);
            assert!(ids.contains(&a.id) && ids.contains(&b.id));
        }
        other => panic!("expected cycle, got {other:?}"),
    }
    let mut edges = BTreeMap::new();
    edges.insert(a.id, vec![b.id]);
    edges.insert(b.id, vec![a.id]);
    assert!(check_acyclic(&edges).is_err());
    edges.insert(b.id, vec![]);
    assert!(check_acyclic(&edges).is_ok());
}

#[test]
fn candidates_order_sticky_default_then_range() {
    let r = PortRange::new(3100, 3105).unwrap();
    assert_eq!(
        candidate_order(Some(3103), None, Some(3101), r),
        vec![3103, 3101, 3100, 3102, 3104, 3105]
    );
    // default outside range is skipped
    assert_eq!(candidate_order(None, None, Some(5173), r)[0], 3100);
    // sticky outside range still first (kept stable)
    assert_eq!(candidate_order(Some(4000), None, None, r)[0], 4000);
    // pinned is exclusive
    assert_eq!(candidate_order(Some(3103), Some(8080), Some(3101), r), vec![8080]);
    // no duplicates
    let c = candidate_order(Some(3100), None, Some(3100), r);
    assert_eq!(c.len(), 6);
}
