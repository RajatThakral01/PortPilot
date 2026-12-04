//! In-memory fakes for every port + a harness building a `Core` on top of them.
#![allow(dead_code, missing_docs, clippy::field_reassign_with_default)]

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use lpm_application::error::{AppError, AppResult};
use lpm_application::ports::*;
use lpm_application::{Core, CoreOptions, Settings};
use lpm_domain::allocation::{BlockedPort, PortAllocation};
use lpm_domain::command::CommandSpec;
use lpm_domain::event::{DomainEvent, LogLine, LogStream};
use lpm_domain::ids::*;
use lpm_domain::link::ServiceLink;
use lpm_domain::path::{path_key, RelativePath};
use lpm_domain::port::PortRange;
use lpm_domain::project::{Project, WorkspaceRoot};
use lpm_domain::run::{EndReason, RunRecord};
use lpm_domain::service::*;
use time::OffsetDateTime;
use tokio::sync::{broadcast, mpsc, oneshot};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap()
}

// ---------------------------------------------------------------- store
#[derive(Default)]
pub struct MemStore {
    pub projects: Mutex<HashMap<ProjectId, Project>>,
    pub services: Mutex<HashMap<ServiceId, Service>>,
    pub links: Mutex<HashMap<LinkId, ServiceLink>>,
    pub runs: Mutex<Vec<RunRecord>>,
    pub settings: Mutex<Option<Settings>>,
    pub roots: Mutex<Vec<WorkspaceRoot>>,
    pub changes: Mutex<Vec<ConfigChange>>,
}

impl MemStore {
    fn with_services(&self, mut p: Project) -> Project {
        let mut s: Vec<Service> = lock(&self.services)
            .values()
            .filter(|s| s.project_id == p.id)
            .cloned()
            .collect();
        s.sort_by(|a, b| (a.sort_order, &a.name).cmp(&(b.sort_order, &b.name)));
        p.services = s;
        p
    }
}

#[async_trait]
impl ProjectRepository for MemStore {
    async fn list(&self) -> AppResult<Vec<Project>> {
        let ps: Vec<Project> = lock(&self.projects).values().cloned().collect();
        Ok(ps.into_iter().map(|p| self.with_services(p)).collect())
    }
    async fn get(&self, id: ProjectId) -> AppResult<Option<Project>> {
        let p = lock(&self.projects).get(&id).cloned();
        Ok(p.map(|p| self.with_services(p)))
    }
    async fn find_by_path(&self, root: &Path) -> AppResult<Option<Project>> {
        let k = path_key(root);
        let p = lock(&self.projects)
            .values()
            .find(|p| path_key(&p.root_path) == k)
            .cloned();
        Ok(p.map(|p| self.with_services(p)))
    }
    async fn save(&self, p: &Project) -> AppResult<()> {
        let mut p = p.clone();
        p.services.clear();
        lock(&self.projects).insert(p.id, p);
        Ok(())
    }
    async fn delete(&self, id: ProjectId) -> AppResult<()> {
        lock(&self.projects).remove(&id);
        lock(&self.services).retain(|_, s| s.project_id != id);
        lock(&self.links).retain(|_, l| l.project_id != id);
        Ok(())
    }
}

#[async_trait]
impl ServiceRepository for MemStore {
    async fn list_by_project(&self, project_id: ProjectId) -> AppResult<Vec<Service>> {
        let mut s: Vec<Service> = lock(&self.services)
            .values()
            .filter(|s| s.project_id == project_id)
            .cloned()
            .collect();
        s.sort_by(|a, b| (a.sort_order, &a.name).cmp(&(b.sort_order, &b.name)));
        Ok(s)
    }
    async fn get(&self, id: ServiceId) -> AppResult<Option<Service>> {
        Ok(lock(&self.services).get(&id).cloned())
    }
    async fn save(&self, s: &Service) -> AppResult<()> {
        lock(&self.services).insert(s.id, s.clone());
        Ok(())
    }
    async fn delete(&self, id: ServiceId) -> AppResult<()> {
        lock(&self.services).remove(&id);
        Ok(())
    }
}

#[async_trait]
impl LinkRepository for MemStore {
    async fn list_by_project(&self, project_id: ProjectId) -> AppResult<Vec<ServiceLink>> {
        Ok(lock(&self.links)
            .values()
            .filter(|l| l.project_id == project_id)
            .cloned()
            .collect())
    }
    async fn get(&self, id: LinkId) -> AppResult<Option<ServiceLink>> {
        Ok(lock(&self.links).get(&id).cloned())
    }
    async fn save(&self, l: &ServiceLink) -> AppResult<()> {
        let mut links = lock(&self.links);
        if links
            .values()
            .any(|x| x.id != l.id && x.consumer_service_id == l.consumer_service_id && x.env_var == l.env_var)
        {
            return Err(AppError::conflict("duplicate link"));
        }
        links.insert(l.id, l.clone());
        Ok(())
    }
    async fn delete(&self, id: LinkId) -> AppResult<()> {
        lock(&self.links).remove(&id);
        Ok(())
    }
}

#[async_trait]
impl RunRepository for MemStore {
    async fn create(&self, run: &RunRecord) -> AppResult<()> {
        lock(&self.runs).push(run.clone());
        Ok(())
    }
    async fn finish(
        &self,
        id: RunId,
        at: OffsetDateTime,
        code: Option<i32>,
        reason: EndReason,
    ) -> AppResult<()> {
        if let Some(r) = lock(&self.runs).iter_mut().find(|r| r.id == id) {
            r.ended_at = Some(at);
            r.exit_code = code;
            r.end_reason = Some(reason);
        }
        Ok(())
    }
    async fn open_runs(&self) -> AppResult<Vec<RunRecord>> {
        Ok(lock(&self.runs)
            .iter()
            .filter(|r| r.ended_at.is_none())
            .cloned()
            .collect())
    }
    async fn list_by_service(&self, sid: ServiceId, limit: u32) -> AppResult<Vec<RunRecord>> {
        Ok(lock(&self.runs)
            .iter()
            .rev()
            .filter(|r| r.service_id == sid)
            .take(limit as usize)
            .cloned()
            .collect())
    }
    async fn get(&self, id: RunId) -> AppResult<Option<RunRecord>> {
        Ok(lock(&self.runs).iter().find(|r| r.id == id).cloned())
    }
}

#[async_trait]
impl SettingsRepository for MemStore {
    async fn load(&self) -> AppResult<Option<Settings>> {
        Ok(lock(&self.settings).clone())
    }
    async fn store(&self, s: &Settings) -> AppResult<()> {
        *lock(&self.settings) = Some(s.clone());
        Ok(())
    }
    async fn list_roots(&self) -> AppResult<Vec<WorkspaceRoot>> {
        Ok(lock(&self.roots).clone())
    }
    async fn add_root(&self, r: &WorkspaceRoot) -> AppResult<()> {
        let mut roots = lock(&self.roots);
        if roots.iter().any(|x| path_key(&x.path) == path_key(&r.path)) {
            return Err(AppError::conflict("root exists"));
        }
        roots.push(r.clone());
        Ok(())
    }
    async fn remove_root(&self, id: WorkspaceRootId) -> AppResult<bool> {
        let mut roots = lock(&self.roots);
        let n = roots.len();
        roots.retain(|r| r.id != id);
        Ok(roots.len() != n)
    }
}

#[async_trait]
impl ConfigChangeRepository for MemStore {
    async fn create(&self, c: &ConfigChange) -> AppResult<()> {
        lock(&self.changes).push(c.clone());
        Ok(())
    }
    async fn get(&self, id: ConfigChangeId) -> AppResult<Option<ConfigChange>> {
        Ok(lock(&self.changes).iter().find(|c| c.id == id).cloned())
    }
    async fn list_by_service(&self, sid: ServiceId) -> AppResult<Vec<ConfigChange>> {
        Ok(lock(&self.changes)
            .iter()
            .rev()
            .filter(|c| c.service_id == sid)
            .cloned()
            .collect())
    }
    async fn mark_reverted(&self, id: ConfigChangeId, at: OffsetDateTime) -> AppResult<()> {
        if let Some(c) = lock(&self.changes).iter_mut().find(|c| c.id == id) {
            c.reverted_at = Some(at);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- registry
#[derive(Default)]
pub struct MemRegistry {
    pub allocs: Mutex<Vec<PortAllocation>>,
    pub blocked: Mutex<Vec<BlockedPort>>,
}

#[async_trait]
impl PortRegistry for MemRegistry {
    async fn get_for_service(&self, sid: ServiceId) -> AppResult<Option<PortAllocation>> {
        Ok(lock(&self.allocs).iter().find(|a| a.service_id == sid).cloned())
    }
    async fn get_by_port(&self, port: u16) -> AppResult<Option<PortAllocation>> {
        Ok(lock(&self.allocs).iter().find(|a| a.port == port).cloned())
    }
    async fn list(&self) -> AppResult<Vec<PortAllocation>> {
        Ok(lock(&self.allocs).clone())
    }
    async fn try_reserve(&self, port: u16, sid: ServiceId, pinned: bool) -> AppResult<bool> {
        let mut a = lock(&self.allocs);
        if a.iter().any(|x| x.port == port && x.service_id != sid) {
            return Ok(false);
        }
        a.retain(|x| x.service_id != sid);
        a.push(PortAllocation {
            port,
            service_id: sid,
            pinned,
            allocated_at: lpm_domain::now(),
            last_used_at: None,
        });
        Ok(true)
    }
    async fn release(&self, sid: ServiceId) -> AppResult<Option<u16>> {
        let mut a = lock(&self.allocs);
        let p = a.iter().find(|x| x.service_id == sid).map(|x| x.port);
        a.retain(|x| x.service_id != sid);
        Ok(p)
    }
    async fn touch(&self, _sid: ServiceId) -> AppResult<()> {
        Ok(())
    }
    async fn block(&self, e: &BlockedPort) -> AppResult<()> {
        let mut b = lock(&self.blocked);
        b.retain(|x| x.port != e.port);
        b.push(e.clone());
        Ok(())
    }
    async fn unblock(&self, port: u16) -> AppResult<bool> {
        let mut b = lock(&self.blocked);
        let n = b.len();
        b.retain(|x| x.port != port);
        Ok(n != b.len())
    }
    async fn blocklist(&self) -> AppResult<Vec<BlockedPort>> {
        Ok(lock(&self.blocked).clone())
    }
}

// ---------------------------------------------------------------- runtime
#[derive(Debug, Clone, Copy)]
pub enum Behavior {
    /// Starts listening on its port.
    Listen,
    /// Process runs but never listens.
    NeverListen,
    /// Listens, then exits with `code` after `after_ms`.
    Crash { after_ms: u64, code: i32 },
    /// Spawn fails with a port conflict.
    PortConflict,
}

type Exits = HashMap<RunId, (oneshot::Sender<ProcessExit>, Option<u16>)>;

fn do_exit(exits: &Mutex<Exits>, listening: &Mutex<HashSet<u16>>, run: RunId, code: Option<i32>) {
    if let Some((tx, port)) = lock(exits).remove(&run) {
        if let Some(p) = port {
            lock(listening).remove(&p);
        }
        let _ = tx.send(ProcessExit { code });
    }
}

#[derive(Default)]
pub struct FakeRuntime {
    pub behaviors: Mutex<VecDeque<Behavior>>,
    pub listening: Arc<Mutex<HashSet<u16>>>,
    pub launches: Mutex<Vec<ServiceLaunch>>,
    exits: Arc<Mutex<Exits>>,
    pub stops: AtomicUsize,
}

impl FakeRuntime {
    pub fn push(&self, b: Behavior) {
        lock(&self.behaviors).push_back(b);
    }
    pub fn launches(&self) -> Vec<ServiceLaunch> {
        lock(&self.launches).clone()
    }
}

#[async_trait]
impl ServiceRuntime for FakeRuntime {
    fn kind(&self) -> &'static str {
        "native"
    }
    fn bind_host(&self) -> &'static str {
        "127.0.0.1"
    }
    fn probe_host(&self, _h: &RunHandle) -> String {
        "127.0.0.1".into()
    }
    async fn start(&self, launch: ServiceLaunch) -> Result<StartedProcess, RuntimeError> {
        lock(&self.launches).push(launch.clone());
        let b = lock(&self.behaviors).pop_front().unwrap_or(Behavior::Listen);
        if let Behavior::PortConflict = b {
            return Err(RuntimeError::PortConflict(launch.port.unwrap_or(0)));
        }
        let (otx, orx) = mpsc::channel(16);
        let (etx, erx) = oneshot::channel();
        let _ = otx.try_send(OutputLine {
            stream: LogStream::Stdout,
            text: format!("hello from {}", launch.service_name),
        });
        if !matches!(b, Behavior::NeverListen) {
            if let Some(p) = launch.port {
                lock(&self.listening).insert(p);
            }
        }
        lock(&self.exits).insert(launch.run_id, (etx, launch.port));
        if let Behavior::Crash { after_ms, code } = b {
            let run = launch.run_id;
            let (exits, listening) = (self.exits.clone(), self.listening.clone());
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(after_ms)).await;
                do_exit(&exits, &listening, run, Some(code));
            });
        }
        // keep the output sender alive while the process "runs"
        std::mem::forget(otx);
        Ok(StartedProcess {
            handle: RunHandle {
                run_id: launch.run_id,
                service_id: launch.service_id,
                pid: Some(4242),
                process_start_time: Some(1),
                container_id: None,
            },
            resolved_command: launch.command.clone(),
            output: orx,
            exit: erx,
        })
    }
    async fn stop(&self, h: &RunHandle, _grace: Duration) -> Result<(), RuntimeError> {
        self.stops.fetch_add(1, Ordering::SeqCst);
        self.exit(h.run_id, Some(0));
        Ok(())
    }
    async fn is_alive(&self, h: &RunHandle) -> bool {
        lock(&self.exits).contains_key(&h.run_id)
    }
    async fn adopt(&self, _run: &RunRecord) -> Option<RunHandle> {
        None
    }
    async fn usage(&self, _h: &RunHandle) -> Option<ResourceUsage> {
        Some(ResourceUsage {
            cpu_percent: 1.0,
            memory_bytes: 1024,
        })
    }
}

impl FakeRuntime {
    fn exit(&self, run: RunId, code: Option<i32>) {
        do_exit(&self.exits, &self.listening, run, code);
    }
}

pub struct FakeProbe {
    pub runtime: Arc<FakeRuntime>,
    pub external: Mutex<HashSet<u16>>,
}

#[async_trait]
impl PortProbe for FakeProbe {
    async fn probe(&self, port: u16) -> ProbeResult {
        if lock(&self.external).contains(&port) || lock(&self.runtime.listening).contains(&port) {
            ProbeResult::InUse
        } else {
            ProbeResult::Free
        }
    }
}

pub struct FakeHealth {
    pub runtime: Arc<FakeRuntime>,
}

#[async_trait]
impl HealthChecker for FakeHealth {
    async fn check(&self, _host: &str, port: u16, _c: &HealthCheck) -> HealthResult {
        let ok = lock(&self.runtime.listening).contains(&port);
        HealthResult {
            ok,
            latency_ms: 1,
            error: (!ok).then(|| "refused".into()),
        }
    }
}

// ---------------------------------------------------------------- misc
#[derive(Default)]
pub struct FakeDetector {
    pub projects: Mutex<Vec<DetectedProject>>,
}

#[async_trait]
impl ProjectDetector for FakeDetector {
    async fn scan(&self, root: &Path, _depth: u8) -> AppResult<Vec<DetectedProject>> {
        Ok(lock(&self.projects)
            .iter()
            .filter(|p| p.root_path.starts_with(root))
            .cloned()
            .collect())
    }
    async fn detect_at(&self, path: &Path) -> AppResult<Option<DetectedProject>> {
        Ok(lock(&self.projects).iter().find(|p| p.root_path == path).cloned())
    }
    async fn canonicalize_dir(&self, path: &Path) -> AppResult<PathBuf> {
        Ok(path.to_path_buf())
    }
}

#[derive(Default)]
pub struct MemLogs {
    pub lines: Mutex<HashMap<ServiceId, Vec<LogLine>>>,
}

impl LogStore for MemLogs {
    fn push(&self, sid: ServiceId, stream: LogStream, text: String) -> LogLine {
        let mut m = lock(&self.lines);
        let v = m.entry(sid).or_default();
        let line = LogLine {
            seq: v.len() as u64 + 1,
            ts: lpm_domain::now(),
            stream,
            text,
        };
        v.push(line.clone());
        line
    }
    fn tail(&self, sid: ServiceId, n: usize, filter: Option<&str>) -> Vec<LogLine> {
        let m = lock(&self.lines);
        let v: Vec<LogLine> = m
            .get(&sid)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|l| filter.is_none_or(|f| l.text.contains(f)))
            .collect();
        v[v.len().saturating_sub(n)..].to_vec()
    }
    fn begin_run(&self, _sid: ServiceId, _run: RunId) -> Option<String> {
        None
    }
    fn end_run(&self, _sid: ServiceId) {}
    fn read_run_file(&self, _p: &str) -> Option<String> {
        None
    }
    fn set_capacity(&self, _l: usize) {}
}

pub struct Bus(pub broadcast::Sender<DomainEvent>);

impl EventPublisher for Bus {
    fn publish(&self, e: DomainEvent) {
        let _ = self.0.send(e);
    }
    fn subscribe(&self) -> broadcast::Receiver<DomainEvent> {
        self.0.subscribe()
    }
}

#[derive(Default)]
pub struct MemFiles {
    pub files: Mutex<HashMap<PathBuf, String>>,
    pub backups: Mutex<HashMap<PathBuf, String>>,
}

#[async_trait]
impl ConfigFileWriter for MemFiles {
    async fn read(&self, path: &Path) -> AppResult<Option<String>> {
        Ok(lock(&self.files).get(path).cloned())
    }
    fn diff(&self, old: &str, new: &str, _label: &str) -> String {
        format!("-{old}+{new}")
    }
    async fn write(&self, path: &Path, content: &str, backup_dir: &Path) -> AppResult<AppliedWrite> {
        let old = lock(&self.files).insert(path.to_path_buf(), content.to_string());
        let backup = old.map(|o| {
            let b = backup_dir.join("bak");
            lock(&self.backups).insert(b.clone(), o);
            b.display().to_string()
        });
        Ok(AppliedWrite {
            backup_path: backup,
            hash_after: format!("h{}", content.len()),
        })
    }
    async fn restore(&self, path: &Path, backup: Option<&Path>) -> AppResult<()> {
        match backup {
            Some(b) => {
                let c = lock(&self.backups).get(b).cloned().unwrap_or_default();
                lock(&self.files).insert(path.to_path_buf(), c);
            }
            None => {
                lock(&self.files).remove(path);
            }
        }
        Ok(())
    }
    async fn hash(&self, path: &Path) -> AppResult<Option<String>> {
        Ok(lock(&self.files).get(path).map(|c| format!("h{}", c.len())))
    }
}

#[derive(Default)]
pub struct FakeListeners {
    pub items: Mutex<Vec<HostListener>>,
}

#[async_trait]
impl ListenerScanner for FakeListeners {
    async fn scan(&self) -> AppResult<Vec<HostListener>> {
        Ok(lock(&self.items).clone())
    }
}

#[derive(Default)]
pub struct FakeKiller {
    pub killed: Mutex<Vec<u32>>,
}

#[async_trait]
impl ProcessKiller for FakeKiller {
    async fn kill_tree(&self, pid: u32, _force: bool) -> AppResult<KilledProcess> {
        lock(&self.killed).push(pid);
        Ok(KilledProcess {
            pid,
            killed_pids: vec![pid],
        })
    }
}

#[derive(Default)]
pub struct FakeFolders {
    pub found: Mutex<Vec<PathBuf>>,
    pub searched: Mutex<Vec<Vec<PathBuf>>>,
}

#[async_trait]
impl FolderBrowser for FakeFolders {
    async fn places(&self) -> Vec<Place> {
        vec![Place {
            label: "Home".into(),
            path: PathBuf::from("/home/me"),
        }]
    }
    async fn list(&self, dir: &Path) -> AppResult<Vec<FolderEntry>> {
        Ok(vec![FolderEntry {
            name: "app".into(),
            path: dir.join("app"),
            is_project: true,
        }])
    }
    async fn find(&self, _hint: &FolderHint, roots: &[PathBuf], _budget: Duration) -> Vec<PathBuf> {
        lock(&self.searched).push(roots.to_vec());
        lock(&self.found).clone()
    }
}

// ---------------------------------------------------------------- harness
pub struct Harness {
    pub core: Arc<Core>,
    pub store: Arc<MemStore>,
    pub registry: Arc<MemRegistry>,
    pub runtime: Arc<FakeRuntime>,
    pub probe: Arc<FakeProbe>,
    pub detector: Arc<FakeDetector>,
    pub files: Arc<MemFiles>,
    pub bus: Arc<Bus>,
    pub listeners: Arc<FakeListeners>,
    pub killer: Arc<FakeKiller>,
    pub folders: Arc<FakeFolders>,
}

pub async fn harness_with(range: (u32, u32)) -> Harness {
    let folders = Arc::new(FakeFolders::default());
    let store = Arc::new(MemStore::default());
    let registry = Arc::new(MemRegistry::default());
    let runtime = Arc::new(FakeRuntime::default());
    let probe = Arc::new(FakeProbe {
        runtime: runtime.clone(),
        external: Mutex::new(HashSet::new()),
    });
    let detector = Arc::new(FakeDetector::default());
    let files = Arc::new(MemFiles::default());
    let bus = Arc::new(Bus(broadcast::channel(4096).0));
    let listeners = Arc::new(FakeListeners::default());
    let killer = Arc::new(FakeKiller::default());
    let ports = Ports {
        projects: store.clone(),
        services: store.clone(),
        links: store.clone(),
        runs: store.clone(),
        settings: store.clone(),
        config_changes: store.clone(),
        registry: registry.clone(),
        probe: probe.clone(),
        detector: detector.clone(),
        runtime: runtime.clone(),
        logs: Arc::new(MemLogs::default()),
        health: Arc::new(FakeHealth {
            runtime: runtime.clone(),
        }),
        config_writer: files.clone(),
        events: bus.clone(),
        listeners: listeners.clone(),
        killer: killer.clone(),
        folders: folders.clone(),
    };
    let mut settings = Settings::default();
    settings.port_range = PortRange::new(range.0, range.1).unwrap();
    settings.default_health_check = HealthCheck {
        kind: HealthKind::Tcp,
        path: None,
        interval_secs: 1,
        timeout_secs: 1,
        startup_timeout_secs: 5,
    };
    let opts = CoreOptions {
        default_settings: settings,
        stop_grace: Duration::from_millis(100),
        ..CoreOptions::default()
    };
    let core = Core::new(ports, opts).await.unwrap();
    Harness {
        folders,
        listeners,
        killer,
        core,
        store,
        registry,
        runtime,
        probe,
        detector,
        files,
        bus,
    }
}

pub async fn harness() -> Harness {
    harness_with((3100, 3199)).await
}

use lpm_application::Ports;

pub fn detected_service(
    name: &str,
    kind: ServiceKind,
    framework: Framework,
    wd: &str,
    default_port: u16,
) -> DetectedService {
    DetectedService {
        name: name.into(),
        kind,
        framework,
        working_dir: RelativePath::new(wd).unwrap(),
        command: CommandSpec::new("npm", ["run", "dev"]),
        install_command: None,
        package_manager: Some(PackageManager::Npm),
        port_strategy: PortStrategy::Env { var: "PORT".into() },
        default_port: Some(default_port),
        health_check: None,
        confidence: 0.9,
    }
}

/// Registers a project with `web` (frontend) + `api` (backend) and a proposed link.
pub async fn fullstack(h: &Harness, root: &str) -> lpm_application::views::ProjectView {
    let dp = DetectedProject {
        root_path: PathBuf::from(root),
        name: "shop".into(),
        services: vec![
            detected_service("web", ServiceKind::Frontend, Framework::Vite, "web", 3150),
            detected_service("api", ServiceKind::Backend, Framework::Express, "api", 3160),
        ],
        links: vec![DetectedLink {
            consumer: "web".into(),
            provider: "api".into(),
            env_var: "VITE_API_URL".into(),
            url_template: "http://localhost:{port}/api".into(),
        }],
    };
    lock(&h.detector.projects).push(dp);
    h.core
        .register_project(lpm_application::usecases::RegisterProjectInput {
            root_path: root.into(),
            name: None,
            allow_empty: false,
        })
        .await
        .unwrap()
}

pub fn svc_id(p: &lpm_application::views::ProjectView, name: &str) -> ServiceId {
    p.services
        .iter()
        .find(|s| s.service.name == name)
        .unwrap()
        .service
        .id
}

/// Waits (in paused virtual time) until the service reaches `state`.
pub async fn wait_state(h: &Harness, id: ServiceId, state: lpm_domain::state::RuntimeState) {
    for _ in 0..2000 {
        if h.core.supervisor().info(id).state == state {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!(
        "service never reached {state:?}; now {:?}",
        h.core.supervisor().info(id)
    );
}
