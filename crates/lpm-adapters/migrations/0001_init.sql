-- LPM initial schema (docs/DATABASE_SCHEMA.md §2)
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL CHECK (json_valid(value)),
  updated_at TEXT NOT NULL
);

CREATE TABLE workspace_roots (
  id TEXT PRIMARY KEY,
  path TEXT NOT NULL,
  path_key TEXT NOT NULL UNIQUE,
  created_at TEXT NOT NULL
);

CREATE TABLE projects (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  root_path TEXT NOT NULL,
  root_path_key TEXT NOT NULL UNIQUE,
  workspace_root_id TEXT REFERENCES workspace_roots(id) ON DELETE SET NULL,
  tags TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(tags)),
  auto_detected INTEGER NOT NULL DEFAULT 1 CHECK (auto_detected IN (0,1)),
  missing INTEGER NOT NULL DEFAULT 0 CHECK (missing IN (0,1)),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  last_scanned_at TEXT
);

CREATE TABLE services (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 50 AND name NOT GLOB '*[^a-z0-9-]*'),
  kind TEXT NOT NULL CHECK (kind IN ('frontend','backend','worker','other')),
  framework TEXT NOT NULL,
  working_dir TEXT NOT NULL DEFAULT '',
  command TEXT NOT NULL CHECK (json_valid(command)),
  install_command TEXT CHECK (install_command IS NULL OR json_valid(install_command)),
  package_manager TEXT,
  port_strategy TEXT NOT NULL CHECK (json_valid(port_strategy)),
  default_port INTEGER CHECK (default_port BETWEEN 1 AND 65535),
  preferred_port INTEGER CHECK (preferred_port BETWEEN 1024 AND 65535),
  health_check TEXT NOT NULL CHECK (json_valid(health_check)),
  restart_policy TEXT NOT NULL DEFAULT '{"type":"never"}' CHECK (json_valid(restart_policy)),
  env TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(env)),
  env_file_sync TEXT CHECK (env_file_sync IS NULL OR json_valid(env_file_sync)),
  docker_image TEXT,
  auto_start INTEGER NOT NULL DEFAULT 0 CHECK (auto_start IN (0,1)),
  user_modified INTEGER NOT NULL DEFAULT 0 CHECK (user_modified IN (0,1)),
  missing INTEGER NOT NULL DEFAULT 0 CHECK (missing IN (0,1)),
  confidence REAL NOT NULL DEFAULT 1.0 CHECK (confidence BETWEEN 0 AND 1),
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE (project_id, name)
);
CREATE INDEX idx_services_project ON services(project_id);

CREATE TABLE service_dependencies (
  service_id TEXT NOT NULL REFERENCES services(id) ON DELETE CASCADE,
  depends_on_service_id TEXT NOT NULL REFERENCES services(id) ON DELETE CASCADE,
  PRIMARY KEY (service_id, depends_on_service_id),
  CHECK (service_id <> depends_on_service_id)
);

CREATE TABLE service_links (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  consumer_service_id TEXT NOT NULL REFERENCES services(id) ON DELETE CASCADE,
  provider_service_id TEXT NOT NULL REFERENCES services(id) ON DELETE CASCADE,
  env_var TEXT NOT NULL CHECK (length(env_var) BETWEEN 1 AND 128 AND env_var NOT GLOB '*[^A-Z0-9_]*'),
  url_template TEXT NOT NULL DEFAULT 'http://localhost:{port}',
  status TEXT NOT NULL DEFAULT 'proposed' CHECK (status IN ('proposed','active','ignored')),
  created_at TEXT NOT NULL,
  UNIQUE (consumer_service_id, env_var),
  CHECK (consumer_service_id <> provider_service_id)
);
CREATE INDEX idx_links_project ON service_links(project_id);

CREATE TABLE port_allocations (
  port INTEGER PRIMARY KEY CHECK (port BETWEEN 1024 AND 65535),
  service_id TEXT NOT NULL UNIQUE REFERENCES services(id) ON DELETE CASCADE,
  pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0,1)),
  allocated_at TEXT NOT NULL,
  last_used_at TEXT
);

CREATE TABLE port_blocklist (
  port INTEGER PRIMARY KEY CHECK (port BETWEEN 1 AND 65535),
  reason TEXT NOT NULL,
  expires_at TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE runs (
  id TEXT PRIMARY KEY,
  service_id TEXT NOT NULL REFERENCES services(id) ON DELETE CASCADE,
  runtime TEXT NOT NULL CHECK (runtime IN ('native','docker')),
  port INTEGER NOT NULL,
  pid INTEGER,
  process_start_time INTEGER,
  container_id TEXT,
  command TEXT NOT NULL CHECK (json_valid(command)),
  log_path TEXT,
  started_at TEXT NOT NULL,
  ended_at TEXT,
  exit_code INTEGER,
  end_reason TEXT CHECK (end_reason IS NULL OR end_reason IN ('stopped','crashed','lpm_restart','start_failed'))
);
CREATE INDEX idx_runs_service_started ON runs(service_id, started_at DESC);
CREATE INDEX idx_runs_open ON runs(ended_at) WHERE ended_at IS NULL;

CREATE TABLE config_changes (
  id TEXT PRIMARY KEY,
  service_id TEXT NOT NULL REFERENCES services(id) ON DELETE CASCADE,
  file_path TEXT NOT NULL,
  backup_path TEXT,
  content_hash_after TEXT NOT NULL,
  diff TEXT NOT NULL,
  applied_at TEXT NOT NULL,
  reverted_at TEXT
);
CREATE INDEX idx_config_changes_service ON config_changes(service_id, applied_at DESC);
