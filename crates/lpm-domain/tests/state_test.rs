//! Exhaustive state machine table test.
use lpm_domain::state::{transition, RuntimeState as S, StateEvent as E};

#[test]
fn every_pair_matches_the_table() {
    let states = [
        S::Stopped,
        S::Starting,
        S::Running,
        S::Unhealthy,
        S::Stopping,
        S::Crashed,
    ];
    let events = [
        E::StartRequested,
        E::ProbeOk,
        E::StartupTimedOut,
        E::ProbeFailed,
        E::StopRequested,
        E::ExitedUnexpectedly,
        E::StopCompleted,
    ];
    let expected = |s: S, e: E| -> Option<S> {
        Some(match (s, e) {
            (S::Stopped | S::Crashed, E::StartRequested) => S::Starting,
            (S::Starting | S::Unhealthy | S::Running, E::ProbeOk) => S::Running,
            (S::Starting, E::StartupTimedOut) => S::Unhealthy,
            (S::Running | S::Unhealthy, E::ProbeFailed) => S::Unhealthy,
            (S::Starting | S::Running | S::Unhealthy, E::StopRequested) => S::Stopping,
            (S::Crashed, E::StopRequested) => S::Stopped,
            (S::Starting | S::Running | S::Unhealthy, E::ExitedUnexpectedly) => S::Crashed,
            (S::Stopping, E::ExitedUnexpectedly) => S::Stopping,
            (S::Stopping, E::StopCompleted) => S::Stopped,
            _ => return None,
        })
    };
    for s in states {
        for e in events {
            match (transition(s, e), expected(s, e)) {
                (Ok(got), Some(want)) => assert_eq!(got, want, "{s:?} + {e:?}"),
                (Err(_), None) => {}
                (got, want) => panic!("{s:?} + {e:?}: got {got:?}, want {want:?}"),
            }
        }
    }
}

#[test]
fn helpers() {
    assert!(S::Stopped.can_start() && S::Crashed.can_start() && !S::Running.can_start());
    assert!(S::Stopping.is_active() && !S::Crashed.is_active());
}
