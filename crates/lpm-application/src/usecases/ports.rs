//! Port allocation use cases.

use std::collections::HashSet;

use lpm_domain::allocation::{candidate_order, BlockedPort};
use lpm_domain::event::DomainEvent;
use lpm_domain::ids::ServiceId;
use lpm_domain::port::Port;
use lpm_domain::service::Service;
use serde_json::json;

use crate::core::Core;
use crate::error::{AppError, AppResult, ErrorKind};
use crate::ports::ProbeResult;
use crate::views::{PortAllocationView, PortCheck, PortOwner, PortsOverview};

fn port_in_use_for(port: u16, why: &str, id: ServiceId) -> AppError {
    AppError::new(ErrorKind::PortInUse, format!("port {port} {why}"))
        .with_details(json!({ "port": port, "service_id": id }))
}

fn port_in_use(port: u16, why: &str) -> AppError {
    AppError::new(ErrorKind::PortInUse, format!("port {port} {why}")).with_details(json!({ "port": port }))
}

impl Core {
    /// Allocates (or confirms) a port for a service: its pinned port if set,
    /// else its previous/default port, else the first free port in the range.
    /// `exclude` skips one port (used by reassign).
    pub(crate) async fn allocate_for(&self, s: &Service, exclude: Option<u16>) -> AppResult<u16> {
        let _guard = self.alloc_lock.lock().await;
        let range = self.settings().port_range;
        let current = self.p.registry.get_for_service(s.id).await?;
        let blocked: HashSet<u16> = self
            .p
            .registry
            .blocklist()
            .await?
            .into_iter()
            .map(|b| b.port)
            .collect();
        let sticky = current.as_ref().map(|a| a.port).filter(|p| Some(*p) != exclude);
        let pinned = s.preferred_port;
        for port in candidate_order(sticky, pinned, s.default_port, range) {
            if Some(port) == exclude {
                continue;
            }
            if blocked.contains(&port) {
                if pinned.is_some() {
                    return Err(port_in_use_for(port, "is blocklisted", s.id));
                }
                continue;
            }
            if let Some(a) = self.p.registry.get_by_port(port).await? {
                if a.service_id != s.id {
                    if pinned.is_some() {
                        return Err(port_in_use_for(port, "is allocated to another service", s.id));
                    }
                    continue;
                }
            }
            match self.p.probe.probe(port).await {
                ProbeResult::Free => {}
                ProbeResult::InUse => {
                    if pinned.is_some() {
                        return Err(port_in_use_for(port, "is in use by another process", s.id));
                    }
                    continue;
                }
                ProbeResult::Forbidden => {
                    let _ = self
                        .p
                        .registry
                        .block(&BlockedPort {
                            port,
                            reason: "forbidden".into(),
                            expires_at: Some(lpm_domain::now() + time::Duration::hours(1)),
                        })
                        .await;
                    if pinned.is_some() {
                        return Err(port_in_use_for(
                            port,
                            "cannot be bound (reserved by the OS)",
                            s.id,
                        ));
                    }
                    continue;
                }
            }
            if self.p.registry.try_reserve(port, s.id, pinned.is_some()).await? {
                if current.as_ref().map(|a| a.port) != Some(port) {
                    if let Some(old) = &current {
                        self.publish(DomainEvent::PortReleased {
                            port: old.port,
                            service_id: s.id,
                        });
                    }
                    self.publish(DomainEvent::PortAllocated {
                        port,
                        service_id: s.id,
                    });
                }
                return Ok(port);
            }
        }
        if let Some(p) = pinned {
            return Err(port_in_use_for(p, "is not available", s.id));
        }
        Err(AppError::new(
            ErrorKind::PortRangeExhausted,
            format!("no free port in range {}-{}", range.start, range.end),
        ))
    }

    /// Existing allocation or a fresh one (used for link providers).
    pub(crate) async fn ensure_allocation(&self, s: &Service) -> AppResult<Option<u16>> {
        if !s.port_strategy.uses_port() {
            return Ok(None);
        }
        if let Some(a) = self.p.registry.get_for_service(s.id).await? {
            return Ok(Some(a.port));
        }
        self.allocate_for(s, None).await.map(Some)
    }

    /// All allocations, blocklist and range.
    pub async fn ports_overview(&self) -> AppResult<PortsOverview> {
        let projects = self.p.projects.list().await?;
        let mut items = Vec::new();
        for a in self.p.registry.list().await? {
            let found = projects
                .iter()
                .find_map(|p| p.services.iter().find(|s| s.id == a.service_id).map(|s| (p, s)));
            let Some((p, s)) = found else { continue };
            items.push(PortAllocationView {
                port: a.port,
                service_id: s.id,
                service_name: s.name.clone(),
                project_id: p.id,
                project_name: p.name.clone(),
                pinned: a.pinned,
                state: self.sup.info(s.id).state,
                allocated_at: a.allocated_at,
                last_used_at: a.last_used_at,
            });
        }
        Ok(PortsOverview {
            items,
            blocklist: self.p.registry.blocklist().await?,
            range: self.settings().port_range,
        })
    }

    /// Checks one port.
    pub async fn check_port(&self, port: u16) -> AppResult<PortCheck> {
        Port::new(port as u32)?;
        let alloc = self.p.registry.get_by_port(port).await?;
        let blocked = self.p.registry.blocklist().await?.iter().any(|b| b.port == port);
        let probe = self.p.probe.probe(port).await;
        let mut allocation = None;
        if let Some(a) = &alloc {
            if let Some(svc) = self.p.services.get(a.service_id).await? {
                if let Some(project) = self.p.projects.get(svc.project_id).await? {
                    allocation = Some(PortOwner {
                        project_id: project.id,
                        project_name: project.name.clone(),
                        service_id: svc.id,
                        service_name: svc.name.clone(),
                        pinned: a.pinned,
                    });
                }
            }
        }
        let holder = if probe == ProbeResult::Free {
            None
        } else {
            match self.scan_listeners().await {
                Ok(o) => o.items.into_iter().find(|l| l.listener.port == port),
                Err(_) => None,
            }
        };
        let summary = port_summary(port, probe, blocked, allocation.as_ref(), holder.as_ref());
        Ok(PortCheck {
            port,
            allocated_to: alloc.map(|a| a.service_id),
            blocked,
            probe,
            allocation,
            holder,
            summary,
        })
    }

    /// Checks that `port` could be pinned to service `id` right now, without
    /// changing anything: not allocated to another service and, unless the
    /// service already runs on it, not in use by another process.
    pub(crate) async fn check_port_for(&self, id: ServiceId, port: u16) -> AppResult<()> {
        Port::new(port as u32).map_err(|e| AppError::validation("port", e.to_string()))?;
        if let Some(a) = self.p.registry.get_by_port(port).await? {
            if a.service_id != id {
                return Err(port_in_use(port, "is allocated to another service"));
            }
        }
        let info = self.sup.info(id);
        let own_running = info.state.is_active() && info.port == Some(port);
        if !own_running && self.p.probe.probe(port).await != ProbeResult::Free {
            return Err(port_in_use(port, "is in use by another process"));
        }
        Ok(())
    }

    /// Pins a service to a port (fails with PORT_IN_USE if taken).
    pub async fn pin_port(&self, id: ServiceId, port: u16) -> AppResult<PortAllocationView> {
        Port::new(port as u32).map_err(|e| AppError::validation("port", e.to_string()))?;
        let mut s = self.load_service(id).await?;
        let info = self.sup.info(id);
        if let Some(a) = self.p.registry.get_by_port(port).await? {
            if a.service_id != id {
                return Err(port_in_use(port, "is allocated to another service"));
            }
        }
        let own_running = info.state.is_active() && info.port == Some(port);
        if !own_running {
            if info.state.is_active() {
                return Err(AppError::invalid_state(
                    "stop the service before changing its port",
                ));
            }
            if self.p.probe.probe(port).await != ProbeResult::Free {
                return Err(port_in_use(port, "is in use by another process"));
            }
        }
        let old = self.p.registry.get_for_service(id).await?;
        if !self.p.registry.try_reserve(port, id, true).await? {
            return Err(port_in_use(port, "is allocated to another service"));
        }
        if old.as_ref().map(|a| a.port) != Some(port) {
            if let Some(o) = old {
                self.publish(DomainEvent::PortReleased {
                    port: o.port,
                    service_id: id,
                });
            }
            self.publish(DomainEvent::PortAllocated { port, service_id: id });
        }
        if s.preferred_port != Some(port) {
            s.preferred_port = Some(port);
            s.user_modified = true;
            s.updated_at = lpm_domain::now();
            self.p.services.save(&s).await?;
        }
        self.allocation_view(id).await
    }

    async fn allocation_view(&self, id: ServiceId) -> AppResult<PortAllocationView> {
        let o = self.ports_overview().await?;
        o.items
            .into_iter()
            .find(|v| v.service_id == id)
            .ok_or_else(|| AppError::internal("allocation vanished"))
    }

    /// Moves a stopped service to the next free port (and unpins it).
    pub async fn reassign_port(&self, id: ServiceId) -> AppResult<PortAllocationView> {
        let mut s = self.load_service(id).await?;
        if self.sup.info(id).state.is_active() {
            return Err(AppError::invalid_state(
                "stop the service before reassigning its port",
            ));
        }
        if !s.port_strategy.uses_port() {
            return Err(AppError::validation(
                "port_strategy",
                "service does not use a port",
            ));
        }
        let exclude = self.p.registry.get_for_service(id).await?.map(|a| a.port);
        if s.preferred_port.is_some() {
            s.preferred_port = None;
            s.updated_at = lpm_domain::now();
            self.p.services.save(&s).await?;
        }
        self.allocate_for(&s, exclude).await?;
        self.allocation_view(id).await
    }

    /// Releases a stopped service's port (and unpins it).
    pub async fn release_port(&self, id: ServiceId) -> AppResult<()> {
        let mut s = self.load_service(id).await?;
        if self.sup.info(id).state.is_active() {
            return Err(AppError::invalid_state(
                "stop the service before releasing its port",
            ));
        }
        if let Some(port) = self.p.registry.release(id).await? {
            self.publish(DomainEvent::PortReleased { port, service_id: id });
        }
        if s.preferred_port.take().is_some() {
            s.updated_at = lpm_domain::now();
            self.p.services.save(&s).await?;
        }
        Ok(())
    }

    /// Adds a permanent user blocklist entry.
    pub async fn block_port(&self, port: u16, reason: String) -> AppResult<()> {
        if port == 0 {
            return Err(AppError::validation("port", "must be 1..65535"));
        }
        let reason = if reason.trim().is_empty() {
            "user".to_string()
        } else {
            reason.chars().take(200).collect()
        };
        self.p
            .registry
            .block(&BlockedPort {
                port,
                reason,
                expires_at: None,
            })
            .await
    }

    /// Removes a blocklist entry.
    pub async fn unblock_port(&self, port: u16) -> AppResult<()> {
        if !self.p.registry.unblock(port).await? {
            return Err(AppError::not_found("blocklisted port", port));
        }
        Ok(())
    }
}

/// Plain-language answer for "who is using this port?".
pub fn port_summary(
    port: u16,
    probe: ProbeResult,
    blocked: bool,
    allocation: Option<&PortOwner>,
    holder: Option<&crate::usecases::listeners::ListenerView>,
) -> String {
    let mut parts = Vec::new();
    match (probe, holder) {
        (ProbeResult::Free, _) => parts.push(format!("Port {port} is free")),
        (_, Some(h)) => {
            let who = if let Some(m) = &h.managed_by {
                format!("PortPilot service {}/{}", m.project_name, m.service_name)
            } else if let Some(c) = &h.listener.container {
                format!("container {c}")
            } else {
                let name = h
                    .listener
                    .process_name
                    .clone()
                    .unwrap_or_else(|| "an unknown process".into());
                match h.listener.pid {
                    Some(pid) => format!("{name} (pid {pid})"),
                    None => name,
                }
            };
            let place = h
                .listener
                .project_root
                .as_ref()
                .or(h.listener.cwd.as_ref())
                .map(|p| format!(" in {}", p.display()))
                .unwrap_or_default();
            let sys = if h.system { " — system process" } else { "" };
            parts.push(format!("Port {port} is in use by {who}{place}{sys}"));
        }
        (ProbeResult::InUse, None) => parts.push(format!(
            "Port {port} is in use (owner not visible: try running PortPilot elevated)"
        )),
        (ProbeResult::Forbidden, None) => parts.push(format!(
            "Port {port} cannot be used: the OS reserves it (e.g. a Windows excluded port range)"
        )),
    }
    let held_by_owner = match (allocation, holder.and_then(|h| h.managed_by.as_ref())) {
        (Some(a), Some(m)) => a.service_id == m.service_id,
        _ => false,
    };
    match allocation {
        Some(_) if held_by_owner => {}
        Some(a) => parts.push(format!(
            "reserved for PortPilot service {}/{}{}",
            a.project_name,
            a.service_name,
            if a.pinned { " (pinned)" } else { "" }
        )),
        None => {}
    }
    if blocked {
        parts.push("on the blocklist".into());
    }
    parts.join(" · ")
}
