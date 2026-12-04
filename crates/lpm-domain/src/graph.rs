//! Dependency ordering of services (Kahn's algorithm in layers).

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::ids::ServiceId;
use crate::service::Service;
use crate::DomainError;

/// Computes start layers: every service in layer `n` only depends on services
/// in layers `< n`. Dependencies on services outside `services` are ignored.
/// Within a layer services are ordered by `(sort_order, name)`.
pub fn start_order(services: &[Service]) -> Result<Vec<Vec<ServiceId>>, DomainError> {
    let ids: HashSet<ServiceId> = services.iter().map(|s| s.id).collect();
    let by_id: HashMap<ServiceId, &Service> = services.iter().map(|s| (s.id, s)).collect();
    let mut indegree: HashMap<ServiceId, usize> = HashMap::new();
    let mut dependents: HashMap<ServiceId, Vec<ServiceId>> = HashMap::new();
    for s in services {
        let deps: HashSet<ServiceId> = s.depends_on.iter().copied().filter(|d| ids.contains(d)).collect();
        indegree.insert(s.id, deps.len());
        for d in deps {
            dependents.entry(d).or_default().push(s.id);
        }
    }
    let sort_key = |id: &ServiceId| {
        let s = by_id[id];
        (s.sort_order, s.name.clone())
    };
    let mut layers = Vec::new();
    let mut ready: Vec<ServiceId> = indegree
        .iter()
        .filter(|(_, d)| **d == 0)
        .map(|(id, _)| *id)
        .collect();
    let mut placed = 0usize;
    while !ready.is_empty() {
        ready.sort_by_key(sort_key);
        placed += ready.len();
        let mut next = Vec::new();
        for id in &ready {
            for dep in dependents.get(id).into_iter().flatten() {
                let e = indegree.get_mut(dep).expect("known id");
                *e -= 1;
                if *e == 0 {
                    next.push(*dep);
                }
            }
        }
        layers.push(std::mem::take(&mut ready));
        ready = next;
    }
    if placed != services.len() {
        let mut cycle: Vec<ServiceId> = indegree
            .into_iter()
            .filter(|(_, d)| *d > 0)
            .map(|(id, _)| id)
            .collect();
        cycle.sort_by_key(sort_key);
        return Err(DomainError::DependencyCycle(cycle));
    }
    Ok(layers)
}

/// Stop layers: the reverse of [`start_order`].
pub fn stop_order(services: &[Service]) -> Result<Vec<Vec<ServiceId>>, DomainError> {
    let mut layers = start_order(services)?;
    layers.reverse();
    Ok(layers)
}

/// Checks a proposed dependency map (service -> deps) for cycles.
pub fn check_acyclic(edges: &BTreeMap<ServiceId, Vec<ServiceId>>) -> Result<(), DomainError> {
    let mut indegree: HashMap<ServiceId, usize> = edges.keys().map(|k| (*k, 0)).collect();
    let mut rev: HashMap<ServiceId, Vec<ServiceId>> = HashMap::new();
    for (s, deps) in edges {
        for d in deps.iter().filter(|d| edges.contains_key(d)) {
            *indegree.get_mut(s).expect("key") += 1;
            rev.entry(*d).or_default().push(*s);
        }
    }
    let mut queue: Vec<ServiceId> = indegree
        .iter()
        .filter(|(_, d)| **d == 0)
        .map(|(k, _)| *k)
        .collect();
    let mut seen = 0;
    while let Some(n) = queue.pop() {
        seen += 1;
        for m in rev.get(&n).into_iter().flatten() {
            let e = indegree.get_mut(m).expect("key");
            *e -= 1;
            if *e == 0 {
                queue.push(*m);
            }
        }
    }
    if seen != edges.len() {
        let cycle = indegree
            .into_iter()
            .filter(|(_, d)| *d > 0)
            .map(|(k, _)| k)
            .collect();
        return Err(DomainError::DependencyCycle(cycle));
    }
    Ok(())
}
