//! Configuration admission tests; never proof of authentication or a real model run.
use inquiry::execution::ExecutionSetup;
use serde_json::{Value, json};
use std::path::PathBuf;
struct ConfigFixture {
    root: tempfile::TempDir,
    path: PathBuf,
    value: Value,
}
impl ConfigFixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        for name in ["native-config", "native-sessions", "data"] {
            std::fs::create_dir(root.path().join(name)).unwrap();
        }
        for name in ["node", "milkie.js"] {
            std::fs::write(root.path().join(name), "fixture-not-executed").unwrap();
        }
        std::fs::write(root.path().join("connection.json"),br#"{"contractVersion":1,"fields":{"transport":"agent-cli","runtime":"codex","model":"gpt-6.1-sol"}}"#).unwrap();
        std::fs::write(
            root.path().join("native-config/config.toml"),
            "model_reasoning_effort = \"high\"\n",
        )
        .unwrap();
        let value = json!({"node":root.path().join("node"),"milkie_cli":root.path().join("milkie.js"),"connection_file":root.path().join("connection.json"),"config_dir":root.path().join("native-config"),"session_dir":root.path().join("native-sessions"),"trace":{"policy_id":"test-explicit-v1","max_events_per_run":1000,"max_bytes_per_run":1048576,"source_max_events":1000,"source_max_bytes":262144,"max_total_events":10000,"max_total_bytes":4194304,"max_runs":16,"retention_ms":60000}});
        let path = root.path().join("execution.json");
        Self { root, path, value }
    }
    fn write(&self) {
        std::fs::write(&self.path, serde_json::to_vec(&self.value).unwrap()).unwrap();
    }
    fn load(&self) -> taskloop::Result<ExecutionSetup> {
        self.write();
        ExecutionSetup::load(&self.path, &self.root.path().join("data"))
    }
    fn error(&self) -> taskloop::Error {
        self.load().err().expect("configuration must be rejected")
    }
}
#[tokio::test]
async fn valid_explicit_configuration_opens_metadata_trace_without_loading_credentials() {
    let f = ConfigFixture::new();
    let setup = f.load().unwrap();
    assert!(!f.root.path().join("native-config/auth.json").exists());
    let (runtime, _) = setup
        .open(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")),
            &f.root.path().join("data"),
        )
        .await
        .unwrap();
    // No task has started and no native executable or account is needed merely to admit config.
    runtime.shutdown().await.unwrap();
    assert!(!f.root.path().join("native-config/auth.json").exists());
    assert!(!f.root.path().join("data/research-audit.ndjson").exists());
}
#[test]
fn missing_or_relative_sources_do_not_fall_back_to_global_settings() {
    let mut f = ConfigFixture::new();
    f.value["node"] = json!("node");
    assert_eq!(f.error().code, "input_invalid");
    f.value["node"] = json!(f.root.path().join("missing"));
    assert_eq!(f.error().code, "input_invalid");
    f.value["node"] = json!(f.root.path().join("node"));
    f.value.as_object_mut().unwrap().remove("trace");
    assert_eq!(f.error().code, "input_invalid");
}
#[test]
fn configuration_and_session_storage_must_be_separate_from_framework_storage() {
    let mut f = ConfigFixture::new();
    f.value["session_dir"] = f.value["config_dir"].clone();
    assert_eq!(f.error().path, "/execution/storage");
    f.value["session_dir"] = json!(f.root.path().join("data/taskloop"));
    std::fs::create_dir(f.root.path().join("data/taskloop")).unwrap();
    assert_eq!(f.error().path, "/execution/storage");
}
#[test]
fn preparation_model_requires_a_separate_loopback_provider() {
    let mut f = ConfigFixture::new();
    let config = f.root.path().join("preparation-config");
    let sessions = f.root.path().join("preparation-sessions");
    let connection = f.root.path().join("preparation-connection.json");
    std::fs::create_dir(&config).unwrap();
    std::fs::create_dir(&sessions).unwrap();
    std::fs::write(
        &connection,
        br#"{"contractVersion":1,"fields":{"transport":"agent-cli","runtime":"pi","model":"local/model"}}"#,
    )
    .unwrap();
    f.value["preparation_model"] =
        json!({"connection_file":connection,"config_dir":config,"session_dir":sessions});
    let write_provider = |url: &str| {
        std::fs::write(
            config.join("models.json"),
            serde_json::to_vec(&json!({
                "providers":{"local":{"api":"openai-completions","baseUrl":url,"models":[{"id":"model"}]}}
            })).unwrap(),
        )
        .unwrap()
    };
    write_provider("http://127.0.0.1:8080/v1");
    f.load().unwrap();
    assert!(!config.join("auth.json").exists());
    for url in [
        "https://example.com/v1",
        "http://127.0.0.1:8080/v1?apikey=CONFIG-SECRET",
    ] {
        write_provider(url);
        let error = f.error();
        assert_eq!(error.path, "/execution/preparation_model/provider");
        assert!(!error.to_string().contains("CONFIG-SECRET"));
    }
    write_provider("http://127.0.0.1:8080/v1");
    f.value["preparation_model"]["session_dir"] = f.value["config_dir"].clone();
    assert_eq!(f.error().path, "/execution/preparation_model/storage");
}

#[test]
fn low_or_profile_overridden_effort_is_rejected_without_disclosing_config_content() {
    let f = ConfigFixture::new();
    for native in [
        "model_reasoning_effort='low'\n",
        "model_reasoning_effort='high'\nprofile='low'\n",
        "api_key='CONFIG-SECRET\n",
    ] {
        std::fs::write(f.root.path().join("native-config/config.toml"), native).unwrap();
        let e = f.error();
        assert_eq!(e.path, "/execution/native");
        assert!(!e.to_string().contains("CONFIG-SECRET"));
    }
}
#[test]
fn connection_does_not_silently_change_model_runtime_or_inherit_environment() {
    let f = ConfigFixture::new();
    for value in [
        json!({"contractVersion":1,"fields":{"transport":"agent-cli","runtime":"codex","model":"gpt-6-astra"}}),
        json!({"contractVersion":1,"fields":{"transport":"agent-cli","runtime":"pi","model":"gpt-6.1-sol"}}),
        json!({"contractVersion":1,"fields":{"transport":"agent-cli","runtime":"codex","model":"gpt-6.1-sol"},"env":{"OPENAI_API_KEY":"CONFIG-SECRET"}}),
    ] {
        std::fs::write(
            f.root.path().join("connection.json"),
            serde_json::to_vec(&value).unwrap(),
        )
        .unwrap();
        let e = f.error();
        assert_eq!(e.path, "/execution/connection");
        assert!(!e.to_string().contains("CONFIG-SECRET"));
    }
}
#[tokio::test]
async fn invalid_trace_policy_cannot_start_the_runtime_or_native_execution() {
    let mut f = ConfigFixture::new();
    f.value["trace"]["retention_ms"] = json!(0);
    let setup = f.load().unwrap();
    let result = setup
        .open(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")),
            &f.root.path().join("data"),
        )
        .await;
    assert_eq!(result.err().unwrap().code, "input_invalid");
    assert!(
        f.root
            .path()
            .join("data/milkie")
            .read_dir()
            .unwrap()
            .next()
            .is_none()
    );
}

#[cfg(unix)]
#[test]
fn framework_storage_symlinks_cannot_alias_native_configuration_or_sessions() {
    for framework in ["milkie", "taskloop"] {
        for native in ["native-config", "native-sessions"] {
            let f = ConfigFixture::new();
            std::os::unix::fs::symlink(
                f.root.path().join(native),
                f.root.path().join("data").join(framework),
            )
            .unwrap();
            assert_eq!(f.error().path, "/execution/storage");
        }
    }
}

#[cfg(unix)]
#[test]
fn explicit_native_binary_enforces_high_without_mutating_shared_configuration() {
    use std::os::unix::fs::PermissionsExt;
    let mut f = ConfigFixture::new();
    let native = f.root.path().join("native's codex");
    std::fs::write(&native, "#!/bin/sh\nprintf '%s\\n' \"$@\"\n").unwrap();
    std::fs::set_permissions(&native, std::fs::Permissions::from_mode(0o700)).unwrap();
    f.value["codex_binary"] = json!(native);
    f.value["reuse_native_login"] = json!(true);
    let sessions = f.root.path().join("native-config/sessions");
    std::fs::create_dir(&sessions).unwrap();
    f.value["session_dir"] = json!(sessions);
    let config = f.root.path().join("native-config/config.toml");
    let before = b"model_reasoning_effort='medium'\n";
    std::fs::write(&config, before).unwrap();
    f.load().unwrap();
    let mut launchers = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(f.root.path().join("data")).unwrap() {
        let path = entry.unwrap().path();
        if !path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("codex-launcher-")
        {
            continue;
        }
        let launcher = path.join("codex");
        let output = std::process::Command::new(&launcher)
            .arg("--version")
            .output()
            .unwrap();
        assert!(output.status.success());
        let argv = String::from_utf8(output.stdout).unwrap();
        let arguments: Vec<_> = argv.lines().collect();
        let ["-c", effort, "--version"] = arguments.as_slice() else {
            panic!("unexpected native launcher arguments: {argv}");
        };
        assert!(launchers.insert((*effort).to_owned(), launcher).is_none());
    }
    assert_eq!(
        launchers.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "model_reasoning_effort=\"high\"",
            "model_reasoning_effort=\"low\""
        ]
    );
    let launcher = &launchers["model_reasoning_effort=\"high\""];
    assert_eq!(std::fs::read(&config).unwrap(), before);
    assert!(!f.root.path().join("native-config/auth.json").exists());
    // A second assembly may reuse identical generated policy, never overwrite a replacement.
    f.load().unwrap();
    std::fs::write(launcher, "replacement").unwrap();
    assert_eq!(f.error().path, "/execution/codex");
}

#[test]
fn registered_tiers_load_and_unregistered_model_or_effort_is_rejected() {
    let higher = ConfigFixture::new();
    let higher_conn = higher.root.path().join("connection.json");
    let higher_native = higher.root.path().join("native-config/config.toml");
    let higher_conn_before = std::fs::read(&higher_conn).unwrap();
    let higher_native_before = std::fs::read(&higher_native).unwrap();
    assert!(
        std::str::from_utf8(&higher_conn_before)
            .unwrap()
            .contains("gpt-6.1-sol")
    );
    assert!(
        std::str::from_utf8(&higher_native_before)
            .unwrap()
            .contains("high")
    );
    higher.load().unwrap();
    assert_eq!(std::fs::read(&higher_conn).unwrap(), higher_conn_before);
    assert_eq!(std::fs::read(&higher_native).unwrap(), higher_native_before);

    let routine = ConfigFixture::new();
    let routine_conn = routine.root.path().join("connection.json");
    let routine_native = routine.root.path().join("native-config/config.toml");
    std::fs::write(
        &routine_conn,
        br#"{"contractVersion":1,"fields":{"transport":"agent-cli","runtime":"codex","model":"gpt-6-astra"}}"#,
    )
    .unwrap();
    std::fs::write(&routine_native, "model_reasoning_effort = \"medium\"\n").unwrap();
    let routine_conn_before = std::fs::read(&routine_conn).unwrap();
    let routine_native_before = std::fs::read(&routine_native).unwrap();
    routine.load().unwrap();
    assert_eq!(std::fs::read(&routine_conn).unwrap(), routine_conn_before);
    assert_eq!(
        std::fs::read(&routine_native).unwrap(),
        routine_native_before
    );

    let unregistered_model = ConfigFixture::new();
    let model_conn = unregistered_model.root.path().join("connection.json");
    let model_native = unregistered_model
        .root
        .path()
        .join("native-config/config.toml");
    std::fs::write(
        &model_conn,
        br#"{"contractVersion":1,"fields":{"transport":"agent-cli","runtime":"codex","model":"grok-4.7"}}"#,
    )
    .unwrap();
    std::fs::write(
        &model_native,
        "model_reasoning_effort = \"high\"\napi_key = \"CONFIG-SECRET\"\n",
    )
    .unwrap();
    let model_conn_before = std::fs::read(&model_conn).unwrap();
    let model_native_before = std::fs::read(&model_native).unwrap();
    let model_error = unregistered_model.error();
    assert_eq!(model_error.path, "/execution/connection");
    assert!(!model_error.to_string().contains("CONFIG-SECRET"));
    assert_eq!(std::fs::read(&model_conn).unwrap(), model_conn_before);
    assert_eq!(std::fs::read(&model_native).unwrap(), model_native_before);

    let unregistered_effort = ConfigFixture::new();
    let effort_conn = unregistered_effort.root.path().join("connection.json");
    let effort_native = unregistered_effort
        .root
        .path()
        .join("native-config/config.toml");
    std::fs::write(
        &effort_native,
        "model_reasoning_effort = \"max\"\napi_key = \"CONFIG-SECRET\"\n",
    )
    .unwrap();
    let effort_conn_before = std::fs::read(&effort_conn).unwrap();
    let effort_native_before = std::fs::read(&effort_native).unwrap();
    let effort_error = unregistered_effort.error();
    assert_eq!(effort_error.path, "/execution/native");
    assert!(!effort_error.to_string().contains("CONFIG-SECRET"));
    assert_eq!(std::fs::read(&effort_conn).unwrap(), effort_conn_before);
    assert_eq!(std::fs::read(&effort_native).unwrap(), effort_native_before);
}

#[test]
fn codex_binary_rejects_unregistered_higher_effort_without_rewriting_files() {
    for effort in ["max", "low"] {
        let mut f = ConfigFixture::new();
        f.value["codex_binary"] = f.value["node"].clone();
        let conn = f.root.path().join("connection.json");
        let native = f.root.path().join("native-config/config.toml");
        std::fs::write(
            &native,
            format!("model_reasoning_effort = \"{effort}\"\napi_key = \"CONFIG-SECRET\"\n"),
        )
        .unwrap();
        let conn_before = std::fs::read(&conn).unwrap();
        let native_before = std::fs::read(&native).unwrap();
        let err = f.error();
        assert_eq!(err.path, "/execution/native", "{effort}");
        assert!(!err.to_string().contains("CONFIG-SECRET"));
        assert!(!err.to_string().contains(effort));
        assert_eq!(std::fs::read(&conn).unwrap(), conn_before);
        assert_eq!(std::fs::read(&native).unwrap(), native_before);
        let wrote_launcher = std::fs::read_dir(f.root.path().join("data"))
            .unwrap()
            .any(|entry| {
                entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with("codex-launcher-")
            });
        assert!(!wrote_launcher, "{effort}");
    }
}

#[test]
fn shared_login_requires_explicit_binary_and_the_existing_native_sessions() {
    let mut f = ConfigFixture::new();
    f.value["reuse_native_login"] = json!(true);
    let sessions = f.root.path().join("native-config/sessions");
    std::fs::create_dir(&sessions).unwrap();
    f.value["session_dir"] = json!(sessions);
    assert_eq!(f.error().path, "/execution/storage");
    f.value["codex_binary"] = f.value["node"].clone();
    f.value["session_dir"] = json!(f.root.path().join("native-sessions"));
    assert_eq!(f.error().path, "/execution/storage");
}

#[tokio::test]
async fn native_search_is_explicit_and_freezes_the_separate_discovery_binding_without_credentials()
{
    let mut f = ConfigFixture::new();
    assert_eq!(f.load().unwrap().search_provider(), "duckduckgo-html");
    f.value["native_search"] = json!(true);
    let setup = f.load().unwrap();
    assert_eq!(setup.search_provider(), "codex-native");
    let (runtime, _) = setup
        .open(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")),
            &f.root.path().join("data"),
        )
        .await
        .unwrap();
    runtime.shutdown().await.unwrap();
    assert!(!f.root.path().join("native-config/auth.json").exists());
}

#[test]
fn writing_budget_is_explicit_and_stays_inside_the_goal_limit() {
    let mut f = ConfigFixture::new();
    f.value["article_writing_budget"] = json!({"draft_ms":600000,"revise_ms":450000});
    f.load().unwrap();
    for invalid in [
        json!({"draft_ms":0,"revise_ms":450000}),
        json!({"draft_ms":90000,"revise_ms":450000}),
        json!({"draft_ms":1800001,"revise_ms":450000}),
        json!({"draft_ms":600000,"revise_ms":1800001}),
        json!({"draft_ms":600000}),
        json!({"draft_ms":600000,"revise_ms":450000,"unknown":true}),
    ] {
        f.value["article_writing_budget"] = invalid;
        assert_eq!(f.error().code, "input_invalid");
    }
}

#[tokio::test]
async fn explicit_goal_time_reaches_the_runtime_and_stays_within_host_bounds() {
    let mut f = ConfigFixture::new();
    assert_eq!(f.load().unwrap().goal_limits().max_wall_ms, 1_800_000);
    f.value["article_goal_ms"] = json!(3_600_000);
    f.value["article_writing_budget"] = json!({"draft_ms":1_200_000,"revise_ms":900_000});
    let setup = f.load().unwrap();
    assert_eq!(setup.goal_limits().max_wall_ms, 3_600_000);
    assert_eq!(setup.goal_limits().max_active_ms, 3_600_000);
    let (runtime, _) = setup
        .open(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")),
            &f.root.path().join("data"),
        )
        .await
        .unwrap();
    runtime.shutdown().await.unwrap();
    for ms in [0, 90_000, 3_600_001] {
        f.value["article_goal_ms"] = json!(ms);
        assert_eq!(f.error().path, "/execution/article_goal_ms");
    }
}

#[test]
fn explicit_synthesis_time_stays_inside_the_goal_limit() {
    let mut f = ConfigFixture::new();
    f.value["native_search"] = json!(true);
    f.value["article_synthesis_ms"] = json!(900000);
    f.load().unwrap();
    for ms in [0, 90000, 1800001] {
        f.value["article_synthesis_ms"] = json!(ms);
        assert_eq!(f.error().path, "/execution/article_synthesis_ms");
    }
    f.value["article_goal_ms"] = json!(3600000);
    f.value["article_synthesis_ms"] = json!(3000000);
    f.load().unwrap();
}

#[test]
fn synthesis_override_rejects_http_shared_analysis() {
    let mut f = ConfigFixture::new();
    f.value["native_search"] = json!(false);
    f.value["article_synthesis_ms"] = json!(900000);
    assert!(f.load().is_err());
}
