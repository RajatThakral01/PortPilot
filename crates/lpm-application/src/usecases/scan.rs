//! Workspace scan + merge.

use std::collections::HashSet;
use std::sync::Arc;

use lpm_domain::event::DomainEvent;
use lpm_domain::ids::{LinkId, ProjectId, ServiceId, WorkspaceRootId};
use lpm_domain::link::{LinkStatus, ServiceLink};
use lpm_domain::path::is_within;
use lpm_domain::project::Project;
use lpm_domain::service::{RestartPolicy, Service};

use crate::core::Core;
use crate::error::{AppError, AppResult};
use crate::ports::{DetectedProject, DetectedService};
use crate::views::{ScanError, ScanResult, ScanStatus, UpdatedProject};

impl Core {
    /// Builds a new service from a detection result.
    pub(crate) fn service_from_detected(
        &self,
        project_id: ProjectId,
        d: &DetectedService,
        sort_order: i32,
    ) -> Service {
        let now = lpm_domain::now();
        Service {
            id: ServiceId::new(),
            project_id,
            name: d.name.clone(),
            kind: d.kind,
            framework: d.framework,
            working_dir: d.working_dir.clone(),
            command: d.command.clone(),
            install_command: d.install_command.clone(),
            package_manager: d.package_manager,
            port_strategy: d.port_strategy.clone(),
            default_port: d.default_port,
            preferred_port: None,
            health_check: d
                .health_check
                .clone()
                .unwrap_or_else(|| self.settings().default_health_check),
            restart_policy: RestartPolicy::Never,
            env: vec![],
            depends_on: vec![],
            env_file_sync: None,
            docker_image: None,
            auto_start: false,
            protected: false,
            user_modified: false,
            missing: false,
            confidence: d.confidence,
            sort_order,
            created_at: now,
            updated_at: now,
        }
    }

    /// Inserts all detected services and proposed links of a new project.
    /// Backends become dependencies of frontends that link to them.
    pub(crate) async fn insert_detected(
        &self,
        project: &mut Project,
        d: &DetectedProject,
    ) -> AppResult<Vec<LinkId>> {
        let mut services: Vec<Service> = Vec::new();
        for (i, ds) in d.services.iter().enumerate() {
            let mut s = self.service_from_detected(project.id, ds, i as i32);
            s.name = unique_name(&s.name, services.iter().map(|x| x.name.as_str()));
            services.push(s);
        }
        for s in &services {
            self.p.services.save(s).await?;
        }
        let link_ids = self.add_detected_links(project.id, &services, d).await?;
        project.services = services;
        Ok(link_ids)
    }

    async fn add_detected_links(
        &self,
        project_id: ProjectId,
        services: &[Service],
        d: &DetectedProject,
    ) -> AppResult<Vec<LinkId>> {
        let existing = self.p.links.list_by_project(project_id).await?;
        let mut ids = Vec::new();
        for dl in &d.links {
            let consumer = services.iter().find(|s| s.name == dl.consumer);
            let provider = services.iter().find(|s| s.name == dl.provider);
            let (Some(c), Some(pv)) = (consumer, provider) else {
                continue;
            };
            if existing
                .iter()
                .any(|l| l.consumer_service_id == c.id && l.env_var == dl.env_var)
            {
                continue;
            }
            let link = ServiceLink {
                id: LinkId::new(),
                project_id,
                consumer_service_id: c.id,
                provider_service_id: pv.id,
                env_var: dl.env_var.clone(),
                url_template: dl.url_template.clone(),
                status: LinkStatus::Proposed,
                created_at: lpm_domain::now(),
            };
            if link.validate().is_ok() && self.p.links.save(&link).await.is_ok() {
                ids.push(link.id);
            }
        }
        Ok(ids)
    }

    /// Starts a background scan; returns its id. Progress arrives as events.
    pub async fn start_scan(
        self: &Arc<Self>,
        root_ids: Option<Vec<WorkspaceRootId>>,
        depth: Option<u8>,
    ) -> AppResult<String> {
        let all = self.p.settings.list_roots().await?;
        let roots: Vec<_> = match root_ids {
            Some(ids) => {
                for id in &ids {
                    if !all.iter().any(|r| r.id == *id) {
                        return Err(AppError::not_found("workspace root", id));
                    }
                }
                all.into_iter().filter(|r| ids.contains(&r.id)).collect()
            }
            None => all,
        };
        if roots.is_empty() {
            return Err(AppError::validation("root_ids", "no workspace roots configured"));
        }
        let depth = depth.unwrap_or(self.settings().scan_depth).clamp(1, 6);
        let scan_id = uuid::Uuid::now_v7().to_string();
        let result = ScanResult {
            scan_id: scan_id.clone(),
            status: ScanStatus::Running,
            started_at: lpm_domain::now(),
            finished_at: None,
            new_projects: vec![],
            updated_projects: vec![],
            missing_projects: vec![],
            proposed_links: vec![],
            errors: vec![],
        };
        self.scans
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(scan_id.clone(), result);
        let core = self.clone();
        let id = scan_id.clone();
        tokio::spawn(async move {
            let mut res = core.scan_result(&id).expect("inserted");
            let mut found = 0u32;
            for (i, root) in roots.iter().enumerate() {
                match core.p.detector.scan(&root.path, depth).await {
                    Ok(projects) => {
                        let seen: HashSet<String> = projects
                            .iter()
                            .map(|p| lpm_domain::path::path_key(&p.root_path))
                            .collect();
                        for dp in projects {
                            found += 1;
                            if let Err(e) = core.merge_detected(root.id, &dp, &mut res).await {
                                res.errors.push(ScanError {
                                    path: dp.root_path.display().to_string(),
                                    message: e.message,
                                });
                            }
                        }
                        // Projects under this root that were not found are flagged missing.
                        if let Ok(existing) = core.p.projects.list().await {
                            for mut p in existing {
                                if is_within(&root.path, &p.root_path)
                                    && !seen.contains(&lpm_domain::path::path_key(&p.root_path))
                                    && p.auto_detected
                                    && !p.missing
                                {
                                    p.missing = true;
                                    p.updated_at = lpm_domain::now();
                                    if core.p.projects.save(&p).await.is_ok() {
                                        res.missing_projects.push(p.id);
                                        core.publish(DomainEvent::ProjectUpdated { project_id: p.id });
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => res.errors.push(ScanError {
                        path: root.path.display().to_string(),
                        message: e.message,
                    }),
                }
                core.publish(DomainEvent::ScanProgress {
                    scan_id: id.clone(),
                    scanned_roots: i as u32 + 1,
                    found_projects: found,
                });
                core.store_scan(res.clone());
            }
            res.status = ScanStatus::Completed;
            res.finished_at = Some(lpm_domain::now());
            core.store_scan(res);
            core.publish(DomainEvent::ScanCompleted { scan_id: id });
        });
        Ok(scan_id)
    }

    fn store_scan(&self, r: ScanResult) {
        self.scans
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(r.scan_id.clone(), r);
    }

    fn scan_result(&self, id: &str) -> Option<ScanResult> {
        self.scans
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(id)
            .cloned()
    }

    /// Scan status/result.
    pub fn get_scan(&self, id: &str) -> AppResult<ScanResult> {
        self.scan_result(id)
            .ok_or_else(|| AppError::not_found("scan", id))
    }

    /// Merges one detected project into the store. Never overwrites
    /// user-modified services; flags vanished services as missing.
    pub(crate) async fn merge_detected(
        &self,
        root_id: WorkspaceRootId,
        dp: &DetectedProject,
        res: &mut ScanResult,
    ) -> AppResult<()> {
        let now = lpm_domain::now();
        let Some(mut project) = self.p.projects.find_by_path(&dp.root_path).await? else {
            let mut project = Project {
                id: ProjectId::new(),
                name: dp.name.clone(),
                root_path: dp.root_path.clone(),
                workspace_root_id: Some(root_id),
                tags: vec![],
                auto_detected: true,
                missing: false,
                services: vec![],
                created_at: now,
                updated_at: now,
                last_scanned_at: Some(now),
            };
            if project.validate().is_err() {
                project.name = "project".into();
            }
            self.p.projects.save(&project).await?;
            let links = self.insert_detected(&mut project, dp).await?;
            res.new_projects.push(project.id);
            res.proposed_links.extend(links);
            self.publish(DomainEvent::ProjectUpdated {
                project_id: project.id,
            });
            return Ok(());
        };

        let mut added = Vec::new();
        let mut changed = Vec::new();
        let mut matched: HashSet<ServiceId> = HashSet::new();
        let mut all = project.services.clone();
        for (i, ds) in dp.services.iter().enumerate() {
            let existing = all.iter_mut().find(|s| {
                !matched.contains(&s.id)
                    && ((s.working_dir == ds.working_dir && s.framework == ds.framework) || s.name == ds.name)
            });
            match existing {
                Some(s) => {
                    matched.insert(s.id);
                    let mut updated = s.clone();
                    updated.missing = false;
                    if !s.user_modified {
                        updated.kind = ds.kind;
                        updated.framework = ds.framework;
                        updated.working_dir = ds.working_dir.clone();
                        updated.command = ds.command.clone();
                        updated.install_command = ds.install_command.clone();
                        updated.package_manager = ds.package_manager;
                        updated.port_strategy = ds.port_strategy.clone();
                        updated.default_port = ds.default_port;
                        updated.confidence = ds.confidence;
                    }
                    if updated != *s {
                        updated.updated_at = now;
                        self.p.services.save(&updated).await?;
                        changed.push(updated.id);
                        *s = updated;
                    }
                }
                None => {
                    let mut s = self.service_from_detected(project.id, ds, (all.len() + i) as i32);
                    s.name = unique_name(&s.name, all.iter().map(|x| x.name.as_str()));
                    self.p.services.save(&s).await?;
                    matched.insert(s.id);
                    added.push(s.id);
                    all.push(s);
                }
            }
        }
        for s in all
            .iter_mut()
            .filter(|s| !matched.contains(&s.id) && !s.user_modified && !s.missing)
        {
            s.missing = true;
            s.updated_at = now;
            self.p.services.save(s).await?;
            changed.push(s.id);
        }
        let links = self.add_detected_links(project.id, &all, dp).await?;
        res.proposed_links.extend(links.iter().copied());
        project.missing = false;
        project.last_scanned_at = Some(now);
        project.updated_at = now;
        project.services = vec![];
        self.p.projects.save(&project).await?;
        if !added.is_empty() || !changed.is_empty() || !links.is_empty() {
            res.updated_projects.push(UpdatedProject {
                project_id: project.id,
                added_services: added,
                changed_services: changed,
            });
            self.publish(DomainEvent::ProjectUpdated {
                project_id: project.id,
            });
        }
        Ok(())
    }
}

/// Appends `-2`, `-3`, … until the name is unique.
pub(crate) fn unique_name<'a>(base: &str, existing: impl Iterator<Item = &'a str> + Clone) -> String {
    if !existing.clone().any(|n| n == base) {
        return base.to_string();
    }
    (2..)
        .map(|i| format!("{}-{i}", base.chars().take(46).collect::<String>()))
        .find(|c| !existing.clone().any(|n| n == c))
        .expect("infinite iterator")
}
