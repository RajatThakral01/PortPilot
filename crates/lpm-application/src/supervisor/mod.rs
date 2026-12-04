//! Supervisor: owns the live runtime state of every service and one actor
//! task per running service.

pub(crate) mod actor;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use lpm_domain::event::DomainEvent;
use lpm_domain::ids::{ProjectId, RunId, ServiceId};
use lpm_domain::state::{transition, RuntimeState, StateEvent};
use lpm_domain::DomainError;
use serde::Serialize;
use time::OffsetDateTime;
use tokio::sync::{mpsc, watch};

use crate::ports::EventPublisher;
pub(crate) use actor::ActorCmd;

/// Live (non-persisted) runtime information of a service.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct RuntimeInfo {
    /// State.
    pub state: RuntimeState,
    /// Port of the current/last run.
    pub port: Option<u16>,
    /// OS pid.
    pub pid: Option<u32>,
    /// Container id.
    pub container_id: Option<String>,
    /// Current run.
    pub run_id: Option<RunId>,
    /// Start of the current run.
    #[serde(with = "time::serde::rfc3339::option")]
    pub started_at: Option<OffsetDateTime>,
    /// Exit code of the last run.
    pub last_exit_code: Option<i32>,
    /// Re-attached after an LPM restart (no logs).
    pub adopted: bool,
    /// Automatic restarts in the current session.
    pub restarts: u32,
    /// Last status message.
    pub message: Option<String>,
}

struct Entry {
    project_id: ProjectId,
    info: Arc<watch::Sender<RuntimeInfo>>,
    cmd: Option<mpsc::Sender<ActorCmd>>,
}

/// Registry of runtime state + actor command channels.
pub struct Supervisor {
    entries: Mutex<HashMap<ServiceId, Entry>>,
    events: Arc<dyn EventPublisher>,
}

impl Supervisor {
    /// Creates an empty supervisor.
    pub fn new(events: Arc<dyn EventPublisher>) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            events,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<ServiceId, Entry>> {
        self.entries.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Current info (default = Stopped).
    pub fn info(&self, service_id: ServiceId) -> RuntimeInfo {
        self.lock()
            .get(&service_id)
            .map(|e| e.info.borrow().clone())
            .unwrap_or_default()
    }

    /// Watch channel for a service's info.
    pub fn subscribe(&self, service_id: ServiceId, project_id: ProjectId) -> watch::Receiver<RuntimeInfo> {
        let mut map = self.lock();
        Self::entry(&mut map, service_id, project_id).info.subscribe()
    }

    fn entry(
        map: &mut HashMap<ServiceId, Entry>,
        service_id: ServiceId,
        project_id: ProjectId,
    ) -> &mut Entry {
        map.entry(service_id).or_insert_with(|| Entry {
            project_id,
            info: Arc::new(watch::channel(RuntimeInfo::default()).0),
            cmd: None,
        })
    }

    /// Number of services with a live process.
    pub fn active_count(&self) -> usize {
        self.lock()
            .values()
            .filter(|e| e.info.borrow().state.is_active())
            .count()
    }

    /// Services with a live process.
    pub fn active_services(&self) -> Vec<ServiceId> {
        self.lock()
            .iter()
            .filter(|(_, e)| e.info.borrow().state.is_active())
            .map(|(k, _)| *k)
            .collect()
    }

    /// Applies a state-machine event atomically, mutating extra fields and
    /// publishing `service.state_changed` when the state changes.
    pub fn transition(
        &self,
        service_id: ServiceId,
        project_id: ProjectId,
        event: StateEvent,
        message: Option<String>,
        mutate: impl FnOnce(&mut RuntimeInfo),
    ) -> Result<RuntimeState, DomainError> {
        let mut map = self.lock();
        let entry = Self::entry(&mut map, service_id, project_id);
        let from = entry.info.borrow().state;
        let to = transition(from, event)?;
        let mut snapshot = RuntimeInfo::default();
        entry.info.send_modify(|i| {
            i.state = to;
            mutate(i);
            if message.is_some() || from != to {
                i.message = message.clone();
            }
            snapshot = i.clone();
        });
        drop(map);
        if from != to {
            self.events.publish(DomainEvent::StateChanged {
                service_id,
                project_id,
                from,
                to,
                port: snapshot.port,
                exit_code: if to == RuntimeState::Crashed || to == RuntimeState::Stopped {
                    snapshot.last_exit_code
                } else {
                    None
                },
                message,
            });
        }
        Ok(to)
    }

    /// Forces a state (used to roll back a failed start before any process existed).
    pub fn reset(
        &self,
        service_id: ServiceId,
        project_id: ProjectId,
        state: RuntimeState,
        message: Option<String>,
    ) {
        let mut map = self.lock();
        let entry = Self::entry(&mut map, service_id, project_id);
        let from = entry.info.borrow().state;
        entry.info.send_modify(|i| {
            i.state = state;
            i.message = message.clone();
        });
        let port = entry.info.borrow().port;
        drop(map);
        if from != state {
            self.events.publish(DomainEvent::StateChanged {
                service_id,
                project_id,
                from,
                to: state,
                port,
                exit_code: None,
                message,
            });
        }
    }

    /// Updates info fields without a state change.
    pub fn update(
        &self,
        service_id: ServiceId,
        project_id: ProjectId,
        mutate: impl FnOnce(&mut RuntimeInfo),
    ) {
        let mut map = self.lock();
        Self::entry(&mut map, service_id, project_id)
            .info
            .send_modify(mutate);
    }

    pub(crate) fn attach(&self, service_id: ServiceId, project_id: ProjectId, cmd: mpsc::Sender<ActorCmd>) {
        let mut map = self.lock();
        Self::entry(&mut map, service_id, project_id).cmd = Some(cmd);
    }

    pub(crate) fn detach(&self, service_id: ServiceId) {
        if let Some(e) = self.lock().get_mut(&service_id) {
            e.cmd = None;
        }
    }

    pub(crate) fn command(&self, service_id: ServiceId) -> Option<mpsc::Sender<ActorCmd>> {
        self.lock().get(&service_id).and_then(|e| e.cmd.clone())
    }

    /// Snapshot of every known service's runtime info.
    pub fn snapshot(&self) -> Vec<(ServiceId, RuntimeInfo)> {
        self.lock()
            .iter()
            .map(|(k, e)| (*k, e.info.borrow().clone()))
            .collect()
    }

    /// Drops all state of a deleted service.
    pub fn forget(&self, service_id: ServiceId) {
        self.lock().remove(&service_id);
    }

    /// Project of a known service.
    pub fn project_of(&self, service_id: ServiceId) -> Option<ProjectId> {
        self.lock().get(&service_id).map(|e| e.project_id)
    }
}
