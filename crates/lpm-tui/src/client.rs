//! Blocking HTTP client for the PortPilot daemon's `/api/v1` (loopback only).

use std::time::Duration;

use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::model::{Health, Items, KillResult, ListenersOverview, Logs, Project, StopAllResult};

/// Client error.
#[derive(Debug, Clone, PartialEq)]
pub enum ClientError {
    /// Daemon not reachable.
    Offline(String),
    /// 401: the daemon rejected the install token.
    Unauthorized(String),
    /// Any other non-2xx: `(status, code, message)`.
    Api(u16, String, String),
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Offline(m) => write!(f, "PortPilot daemon not reachable: {m}"),
            Self::Unauthorized(m) => write!(f, "PortPilot rejected the install token: {m}"),
            Self::Api(_, _, m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for ClientError {}

/// Result alias.
pub type ClientResult<T> = Result<T, ClientError>;

/// Connection to one PortPilot daemon. Cheap to clone.
#[derive(Clone)]
pub struct Client {
    base: String,
    token: String,
    agent: ureq::Agent,
}

impl Client {
    /// `base` like `http://127.0.0.1:7878`; `token` from `<data>/token`.
    pub fn new(base: impl Into<String>, token: impl Into<String>) -> Self {
        Self {
            base: base.into().trim_end_matches('/').to_string(),
            token: token.into(),
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(2))
                .timeout(Duration::from_secs(30))
                .build(),
        }
    }

    /// Base URL.
    pub fn base(&self) -> &str {
        &self.base
    }

    /// `GET /healthz` (no token needed).
    pub fn health(base: &str) -> ClientResult<Health> {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_millis(1500))
            .build();
        match agent
            .get(&format!("{}/healthz", base.trim_end_matches('/')))
            .call()
        {
            Ok(r) => r.into_json().map_err(|e| ClientError::Offline(e.to_string())),
            Err(e) => Err(map_err(e)),
        }
    }

    fn request(&self, method: &str, path: &str) -> ureq::Request {
        self.agent
            .request(method, &format!("{}/api/v1{path}", self.base))
            .set("X-LPM-Token", &self.token)
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> ClientResult<T> {
        let resp = self.request("GET", path).call().map_err(map_err)?;
        resp.into_json().map_err(|e| ClientError::Offline(e.to_string()))
    }

    fn post(&self, path: &str, body: Value) -> ClientResult<ureq::Response> {
        self.request("POST", path).send_json(body).map_err(map_err)
    }

    fn post_json<T: DeserializeOwned>(&self, path: &str, body: Value) -> ClientResult<T> {
        self.post(path, body)?
            .into_json()
            .map_err(|e| ClientError::Offline(e.to_string()))
    }

    /// Any JSON call: `method` + `/api/v1` `path` with an optional body.
    /// Returns the response JSON (`null` for an empty body).
    pub fn call(&self, method: &str, path: &str, body: Option<Value>) -> ClientResult<Value> {
        let req = self.request(method, path);
        let resp = match body {
            Some(b) => req.send_json(b),
            None => req.call(),
        }
        .map_err(map_err)?;
        let text = resp
            .into_string()
            .map_err(|e| ClientError::Offline(e.to_string()))?;
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(|e| ClientError::Offline(e.to_string()))
    }

    /// Every listening TCP port on the host.
    pub fn listeners(&self) -> ClientResult<ListenersOverview> {
        self.get("/ports/listeners")
    }

    /// Ends whatever holds `port` (PortPilot services are force-stopped instead).
    pub fn kill(&self, port: u16, force: bool) -> ClientResult<KillResult> {
        self.post_json(&format!("/ports/{port}/kill"), json!({ "force": force }))
    }

    /// Projects with their services.
    pub fn projects(&self) -> ClientResult<Vec<Project>> {
        self.get::<Items<Project>>("/projects").map(|i| i.items)
    }

    /// `start` / `stop` / `restart` a service.
    pub fn service_action(&self, id: &str, action: &str) -> ClientResult<()> {
        let body = if action == "stop" { json!({}) } else { Value::Null };
        let req = self.request("POST", &format!("/services/{id}/{action}"));
        let res = if body.is_null() {
            req.call()
        } else {
            req.send_json(body)
        };
        res.map(|_| ()).map_err(map_err)
    }

    /// `start` / `stop` / `restart` a whole project.
    pub fn project_action(&self, id: &str, action: &str) -> ClientResult<()> {
        self.request("POST", &format!("/projects/{id}/{action}"))
            .call()
            .map(|_| ())
            .map_err(map_err)
    }

    /// Last `tail` log lines of a service.
    pub fn logs(&self, service_id: &str, tail: u32) -> ClientResult<Logs> {
        self.get(&format!("/services/{service_id}/logs?tail={tail}"))
    }

    /// Detects, registers (if new) and starts the project in `path`.
    pub fn run_folder(&self, path: &str) -> ClientResult<Value> {
        self.post_json("/runner/folder", json!({ "path": path }))
    }

    /// Gracefully stops every PortPilot service (except protected ones).
    pub fn stop_all(&self) -> ClientResult<StopAllResult> {
        self.post_json("/system/emergency-stop", json!({ "confirm": "STOP" }))
    }

    /// Asks the daemon to shut down gracefully.
    pub fn shutdown(&self) -> ClientResult<()> {
        self.request("POST", "/system/shutdown")
            .call()
            .map(|_| ())
            .map_err(map_err)
    }
}

fn map_err(e: ureq::Error) -> ClientError {
    match e {
        ureq::Error::Status(status, resp) => {
            let body: Value = resp.into_json().unwrap_or(Value::Null);
            let code = body["error"]["code"].as_str().unwrap_or("").to_string();
            let msg = body["error"]["message"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| format!("HTTP {status}"));
            if status == 401 {
                ClientError::Unauthorized(msg)
            } else {
                ClientError::Api(status, code, msg)
            }
        }
        ureq::Error::Transport(t) => ClientError::Offline(t.to_string()),
    }
}
