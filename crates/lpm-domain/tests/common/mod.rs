#![allow(dead_code, missing_docs)]
use lpm_domain::command::CommandSpec;
use lpm_domain::ids::{ProjectId, ServiceId};
use lpm_domain::path::RelativePath;
use lpm_domain::service::*;

pub fn service(name: &str) -> Service {
    Service {
        id: ServiceId::new(),
        project_id: ProjectId::new(),
        name: name.into(),
        kind: ServiceKind::Backend,
        framework: Framework::Express,
        working_dir: RelativePath::root(),
        command: CommandSpec::new("npm", ["run", "dev"]),
        install_command: None,
        package_manager: Some(PackageManager::Npm),
        port_strategy: PortStrategy::Env { var: "PORT".into() },
        default_port: Some(3000),
        preferred_port: None,
        health_check: HealthCheck::default(),
        restart_policy: RestartPolicy::Never,
        env: vec![],
        depends_on: vec![],
        env_file_sync: None,
        docker_image: None,
        auto_start: false,
        protected: false,
        user_modified: false,
        missing: false,
        confidence: 1.0,
        sort_order: 0,
        created_at: lpm_domain::now(),
        updated_at: lpm_domain::now(),
    }
}
