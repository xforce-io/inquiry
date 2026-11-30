//! Explicit host configuration; no credential copying or native harness fallback.
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::Arc,
};
use taskloop::*;

const CLARIFICATION_EFFORT: &str = "low";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExecutionConfig {
    node: PathBuf,
    milkie_cli: PathBuf,
    connection_file: PathBuf,
    config_dir: PathBuf,
    session_dir: PathBuf,
    #[serde(default)]
    codex_binary: Option<PathBuf>,
    #[serde(default)]
    reuse_native_login: bool,
    #[serde(default)]
    native_search: bool,
    #[serde(default)]
    article_writing_budget: crate::orchestration::WritingBudget,
    #[serde(default)]
    article_goal_ms: Option<u64>,
    #[serde(default)]
    article_synthesis_ms: Option<u64>,
    #[serde(default)]
    preparation_model: Option<PreparationModel>,
    trace: TraceConfig,
}
/// Optional local analysis transport used only before research is approved.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreparationModel {
    connection_file: PathBuf,
    config_dir: PathBuf,
    session_dir: PathBuf,
}
impl PreparationModel {
    fn connection(
        &self,
        node: &Path,
        cli: &Path,
        data: &Path,
        native_dirs: [&Path; 2],
    ) -> Result<(MilkieConfig, String, url::Url, String)> {
        let config_dir = absolute_directory(&self.config_dir)?;
        let session_dir = absolute_directory(&self.session_dir)?;
        let overlaps = |lhs: &Path, rhs: &Path| lhs.starts_with(rhs) || rhs.starts_with(lhs);
        if overlaps(&config_dir, &session_dir)
            || [config_dir.as_path(), session_dir.as_path()]
                .iter()
                .any(|dir| {
                    overlaps(dir, data) || native_dirs.iter().any(|native| overlaps(dir, native))
                })
        {
            return Err(invalid(
                "/execution/preparation_model/storage",
                "准备模型需要独立的配置和会话目录",
            ));
        }
        let connection = absolute_file(&self.connection_file)?;
        let bytes = read_bounded(&connection, 65536)?;
        let conn: Connection = serde_json::from_value(parse_unique(&bytes)?).map_err(|_| {
            invalid(
                "/execution/preparation_model/connection",
                "准备模型连接格式不受支持",
            )
        })?;
        let (provider, model) = conn.fields.model.split_once('/').ok_or_else(|| {
            invalid(
                "/execution/preparation_model/connection",
                "准备模型须使用 provider/model 格式",
            )
        })?;
        let models_path = absolute_file(&config_dir.join("models.json"))?;
        if !models_path.starts_with(&config_dir) {
            return Err(invalid(
                "/execution/preparation_model/provider",
                "准备模型的配置必须位于专用配置目录",
            ));
        }
        let model_bytes = read_bounded(&models_path, 65536)?;
        let models = parse_unique(&model_bytes)?;
        let source = &models["providers"][provider];
        let url = source["baseUrl"]
            .as_str()
            .and_then(|url| url::Url::parse(url).ok());
        if conn.contract_version != 1
            || conn.fields.transport != "agent-cli"
            || conn.fields.runtime != "pi"
            || source["api"] != "openai-completions"
            || !url.as_ref().is_some_and(|url| {
                url.scheme() == "http"
                    && url.host_str() == Some("127.0.0.1")
                    && url.port().is_some()
                    && url.path() == "/v1"
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.query().is_none()
                    && url.fragment().is_none()
            })
            || !source["models"]
                .as_array()
                .is_some_and(|items| items.iter().any(|item| item["id"] == model))
        {
            return Err(invalid(
                "/execution/preparation_model/provider",
                "准备模型须为经专用 Pi 配置连接的本机 OpenAI 兼容模型",
            ));
        }
        let config = MilkieConfig::new(
            node,
            connection,
            data.join("milkie-preparation"),
            MilkieStorage {
                config_dir,
                session_dir,
            },
        )?
        .args([cli.as_os_str()])
        .env("NO_PROXY", "127.0.0.1")
        .env("no_proxy", "127.0.0.1");
        let mut endpoint = url.expect("validated local URL");
        endpoint.set_path("/v1/chat/completions");
        Ok((
            config,
            crate::domain::hash(&[bytes, model_bytes].concat()),
            endpoint,
            model.to_owned(),
        ))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TraceConfig {
    policy_id: String,
    max_events_per_run: u64,
    max_bytes_per_run: u64,
    source_max_events: u64,
    source_max_bytes: u64,
    max_total_events: u64,
    max_total_bytes: u64,
    max_runs: u32,
    retention_ms: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Connection {
    contract_version: u32,
    fields: ConnectionFields,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConnectionFields {
    transport: String,
    runtime: String,
    model: String,
}
fn invalid(path: &str, message: &str) -> Error {
    Error::new("input_invalid", path, message)
}
fn admit_tier(
    model: &str,
    effort: Option<&str>,
    codex_binary: bool,
) -> Result<&'static crate::tier::Tier> {
    // The only higher-tier override: the file says medium, the launcher injects high, and the file is not rewritten.
    if codex_binary
        && model == crate::tier::HIGHER.model
        && effort == Some(crate::tier::ROUTINE.effort)
    {
        return Ok(&crate::tier::HIGHER);
    }
    if let Some(tier) = effort.and_then(|effort| crate::tier::by_pair(model, effort)) {
        return Ok(tier);
    }
    if crate::tier::model_known(model) && model == crate::tier::HIGHER.model {
        return Err(invalid(
            "/execution/native",
            "较高档推理强度只能是已登记的 high；提供固定 codex_binary 时文件才可以写 medium",
        ));
    }
    Err(invalid(
        "/execution/connection",
        "研究连接的模型与推理强度必须是已登记档位",
    ))
}
fn read_bounded(path: &Path, max: u64) -> Result<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path)
        .map_err(|_| invalid("/execution/config", "无法读取指定配置文件"))?;
    if !file
        .metadata()
        .map_err(|_| invalid("/execution/config", "无法读取配置文件属性"))?
        .is_file()
    {
        return Err(invalid("/execution/config", "配置必须为普通文件"));
    }
    let mut bytes = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid("/execution/config", "无法读取指定配置文件"))?;
    if bytes.len() as u64 > max {
        return Err(invalid("/execution/config", "配置文件超过大小边界"));
    }
    Ok(bytes)
}
fn absolute_file(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() {
        return Err(invalid("/execution/config", "执行配置必须使用绝对路径"));
    }
    let real = path
        .canonicalize()
        .map_err(|_| invalid("/execution/config", "指定文件不存在"))?;
    if !real.is_file() {
        return Err(invalid("/execution/config", "指定路径必须为文件"));
    }
    Ok(real)
}
fn absolute_directory(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() {
        return Err(invalid("/execution/storage", "专用目录必须使用绝对路径"));
    }
    let real = path
        .canonicalize()
        .map_err(|_| invalid("/execution/storage", "专用目录必须由宿主提前准备"))?;
    if !real.is_dir() {
        return Err(invalid("/execution/storage", "专用存储必须为目录"));
    }
    Ok(real)
}
#[cfg(unix)]
fn install_codex_launcher(data: &Path, binary: &Path, effort: &str) -> Result<(PathBuf, Vec<u8>)> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    if effort != crate::tier::HIGHER.effort
        && effort != crate::tier::ROUTINE.effort
        && effort != CLARIFICATION_EFFORT
    {
        return Err(invalid("/execution/codex", "启动器只注入已登记推理强度"));
    }
    let binary = binary
        .to_str()
        .ok_or_else(|| invalid("/execution/codex", "原生路径须为有效UTF-8"))?;
    let quoted = format!("'{}'", binary.replace('\'', "'\"'\"'"));
    let script =
        format!("#!/bin/sh\nexec {quoted} -c 'model_reasoning_effort=\"{effort}\"' \"$@\"\n")
            .into_bytes();
    let directory = data.join(format!("codex-launcher-{}", crate::domain::hash(&script)));
    match std::fs::DirBuilder::new().mode(0o700).create(&directory) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let meta = std::fs::symlink_metadata(&directory)?;
            if !meta.is_dir() || meta.is_symlink() || meta.permissions().mode() & 0o077 != 0 {
                return Err(invalid(
                    "/execution/codex",
                    "原生启动目录必须为私有普通目录",
                ));
            }
        }
        Err(e) => return Err(e.into()),
    }
    let file = directory.join("codex");
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o700)
        .open(&file)
    {
        Ok(mut output) => {
            output.write_all(&script)?;
            output.sync_all()?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let meta = std::fs::symlink_metadata(&file)?;
            if !meta.is_file()
                || meta.is_symlink()
                || meta.permissions().mode() & 0o077 != 0
                || meta.permissions().mode() & 0o100 == 0
                || read_bounded(&file, 65536)? != script
            {
                return Err(invalid(
                    "/execution/codex",
                    "既有原生启动器身份或权限不匹配",
                ));
            }
        }
        Err(e) => return Err(e.into()),
    }
    Ok((directory, script))
}
#[cfg(not(unix))]
fn install_codex_launcher(_: &Path, _: &Path, _: &str) -> Result<(PathBuf, Vec<u8>)> {
    Err(invalid(
        "/execution/codex",
        "显式原生启动器当前仅支持Unix平台",
    ))
}
fn codex_launcher_path(data: &Path, binary: &Path, effort: &str) -> Result<(OsString, Vec<u8>)> {
    let (directory, script) = install_codex_launcher(data, binary, effort)?;
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let paths = [
        directory,
        binary.parent().expect("absolute file parent").to_owned(),
    ]
    .into_iter()
    .chain(std::env::split_paths(&inherited));
    let path = std::env::join_paths(paths)
        .map_err(|_| invalid("/execution/codex", "无法构造原生启动路径"))?;
    Ok((path, script))
}
/// A validated assembly. Only the native adapter reads auth.json.
pub struct ExecutionSetup {
    executor: Arc<MilkieExecutor>,
    early_planner: Option<Arc<MilkieExecutor>>,
    preparation_model: Option<crate::orchestration::RapidPreparation>,
    discovery: Option<Arc<MilkieExecutor>>,
    trace: TraceOptions,
    policy: TracePolicy,
    binding: String,
    writing: crate::orchestration::WritingBudget,
    goal_ms: u64,
    synthesis_ms: Option<u64>,
}
impl ExecutionSetup {
    pub fn load(path: &Path, data: &Path) -> Result<Self> {
        let bytes = read_bounded(&absolute_file(path)?, 65536)?;
        let config: ExecutionConfig = serde_json::from_value(
            parse_unique(&bytes)
                .map_err(|_| invalid("/execution/config", "执行配置不是有效且无重复字段的JSON"))?,
        )
        .map_err(|_| invalid("/execution/config", "执行配置字段缺失或不受支持"))?;
        let goal_ms = config
            .article_goal_ms
            .unwrap_or(crate::orchestration::limits().max_wall_ms);
        if goal_ms <= crate::article::revise::REVISE_FINALIZE_BEFORE_MS || goal_ms > 3_600_000 {
            return Err(invalid(
                "/execution/article_goal_ms",
                "研究时限须大于交卷保留时间且不超过3600000毫秒",
            ));
        }
        let writing = config.article_writing_budget;
        if config.article_synthesis_ms.is_some() && !config.native_search {
            return Err(invalid(
                "/execution/article_synthesis_ms",
                "综合时限覆盖仅支持原生搜索模式；HTTP模式的初析与综合共用入口",
            ));
        }
        if config.article_synthesis_ms.is_some_and(|ms| {
            ms <= crate::article::revise::REVISE_FINALIZE_BEFORE_MS || ms > goal_ms
        }) {
            return Err(invalid(
                "/execution/article_synthesis_ms",
                "综合时限须大于交卷保留时间且不超过Goal活动时间上限",
            ));
        }
        for ms in [writing.draft_ms, writing.revise_ms] {
            if ms <= crate::article::revise::REVISE_FINALIZE_BEFORE_MS || ms > goal_ms {
                return Err(invalid(
                    "/execution/article_writing_budget",
                    "写作时限须大于交卷保留时间且不超过Goal活动时间上限",
                ));
            }
        }
        let node = absolute_file(&config.node)?;
        let cli = absolute_file(&config.milkie_cli)?;
        let connection = absolute_file(&config.connection_file)?;
        let config_dir = absolute_directory(&config.config_dir)?;
        let session_dir = absolute_directory(&config.session_dir)?;
        let codex_binary = config
            .codex_binary
            .as_deref()
            .map(absolute_file)
            .transpose()?;
        if config.reuse_native_login {
            let native_sessions = config_dir.join("sessions").canonicalize().map_err(|_| {
                invalid(
                    "/execution/storage",
                    "复用登录须提供既有config_dir/sessions",
                )
            })?;
            if codex_binary.is_none()
                || native_sessions != session_dir
                || config_dir.starts_with(&session_dir)
            {
                return Err(invalid(
                    "/execution/storage",
                    "复用登录须显式指定codex_binary及其既有sessions目录",
                ));
            }
        } else if config_dir.starts_with(&session_dir) || session_dir.starts_with(&config_dir) {
            return Err(invalid(
                "/execution/storage",
                "配置与会话必须使用互不包含的专用目录",
            ));
        }
        let conn_bytes = read_bounded(&connection, 65536)?;
        let conn: Connection = serde_json::from_value(parse_unique(&conn_bytes).map_err(|_| {
            invalid(
                "/execution/connection",
                "连接文件不是有效且无重复字段的JSON",
            )
        })?)
        .map_err(|_| {
            invalid(
                "/execution/connection",
                "研究连接必须显式指定原生Codex及固定模型",
            )
        })?;
        if conn.contract_version != 1
            || conn.fields.transport != "agent-cli"
            || conn.fields.runtime != "codex"
        {
            return Err(invalid(
                "/execution/connection",
                "研究连接必须显式指定原生Codex及已登记模型",
            ));
        }
        // Never edit the connection file or the dedicated native configuration.
        let native = read_bounded(&absolute_file(&config_dir.join("config.toml"))?, 1_048_576)?;
        let settings: toml::Value = std::str::from_utf8(&native)
            .ok()
            .and_then(|s| toml::from_str(s).ok())
            .ok_or_else(|| {
                invalid(
                    "/execution/native",
                    "专用原生配置不是有效TOML；未输出配置内容",
                )
            })?;
        if settings.get("profile").is_some() {
            return Err(invalid("/execution/native", "所有模式均不允许覆盖profile"));
        }
        let admitted = admit_tier(
            &conn.fields.model,
            settings
                .get("model_reasoning_effort")
                .and_then(toml::Value::as_str),
            codex_binary.is_some(),
        )?;
        std::fs::create_dir_all(data)?;
        let data = data.canonicalize()?;
        // Neither an ancestor nor descendant can be allowed to double as framework storage.
        for store in [data.join("milkie"), data.join("taskloop")] {
            let store = match std::fs::symlink_metadata(&store) {
                Ok(_) => store
                    .canonicalize()
                    .map_err(|_| invalid("/execution/storage", "框架存储路径无法解析"))?,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => store,
                Err(_) => return Err(invalid("/execution/storage", "无法核对框架存储路径")),
            };
            for native_dir in [&config_dir, &session_dir] {
                if store.starts_with(native_dir) || native_dir.starts_with(&store) {
                    return Err(invalid(
                        "/execution/storage",
                        "原生配置/会话不得与框架存储重叠",
                    ));
                }
            }
        }
        let preparation = config
            .preparation_model
            .as_ref()
            .map(|model| model.connection(&node, &cli, &data, [&config_dir, &session_dir]))
            .transpose()?;
        let mut milkie = MilkieConfig::new(
            node,
            connection,
            data.join("milkie"),
            MilkieStorage {
                config_dir,
                session_dir,
            },
        )?
        .args([cli.as_os_str()]);
        let early_planner = if let Some(binary) = &codex_binary {
            let (path, _) = codex_launcher_path(&data, binary, CLARIFICATION_EFFORT)?;
            Some(Arc::new(MilkieExecutor::new(
                milkie.clone().env("PATH", path),
            )?))
        } else {
            None
        };
        let launcher = if let Some(binary) = &codex_binary {
            let (path, script) = codex_launcher_path(&data, binary, admitted.effort)?;
            milkie = milkie.env("PATH", path);
            script
        } else {
            Vec::new()
        };
        // Source settings and generated policy are host facts, never Agent-provided arguments.
        let preparation_digest = preparation
            .as_ref()
            .map_or_else(Vec::new, |(_, digest, _, _)| digest.as_bytes().to_vec());
        let binding = crate::domain::hash(
            &[bytes, native, conn_bytes, launcher, preparation_digest].concat(),
        );
        let preparation_model = preparation
            .map(|(config, _, endpoint, model)| {
                MilkieExecutor::new(config).map(|executor| crate::orchestration::RapidPreparation {
                    endpoint,
                    model,
                    transport: Arc::new(executor),
                })
            })
            .transpose()?;
        let discovery = if config.native_search {
            Some(Arc::new(MilkieExecutor::new(
                milkie.clone().web_search(MilkieWebSearchMode::Live),
            )?))
        } else {
            None
        };
        Ok(Self {
            executor: Arc::new(MilkieExecutor::new(milkie)?),
            early_planner,
            preparation_model,
            discovery,
            trace: TraceOptions {
                max_events_per_run: config.trace.max_events_per_run,
                max_bytes_per_run: config.trace.max_bytes_per_run,
                source_max_events: config.trace.source_max_events,
                source_max_bytes: config.trace.source_max_bytes,
            },
            policy: TracePolicy {
                policy_id: config.trace.policy_id,
                max_total_events: config.trace.max_total_events,
                max_total_bytes: config.trace.max_total_bytes,
                max_runs: config.trace.max_runs,
                retention_ms: config.trace.retention_ms,
                max_content_bytes: 0,
                content_tools: BTreeMap::new(),
                filter_version: None,
                filter: None,
            },
            binding,
            writing,
            goal_ms,
            synthesis_ms: config.article_synthesis_ms,
        })
    }
    pub fn goal_limits(&self) -> GoalLimits {
        GoalLimits {
            max_wall_ms: self.goal_ms,
            max_active_ms: self.goal_ms,
            ..crate::orchestration::limits()
        }
    }
    pub fn search_provider(&self) -> &'static str {
        if self.discovery.is_some() {
            "codex-native"
        } else {
            crate::search::PROVIDER
        }
    }
    pub async fn open(self, root: &Path, data: &Path) -> Result<(Arc<Runtime>, String)> {
        let goal_limits = self.goal_limits();
        let version = format!("inquiry-article@0.4.5:{}", self.binding);
        let preparation_primary = self
            .early_planner
            .as_ref()
            .unwrap_or(&self.executor)
            .clone();
        let mut bindings = if let Some(discovery) = self.discovery {
            crate::orchestration::native_bindings(
                self.executor,
                Arc::new(crate::article::discovery::DiscoveryExecutor(
                    discovery.clone(),
                )),
                discovery,
                version,
            )
        } else {
            crate::orchestration::bindings(self.executor, version)
        };
        if let Some(planner) = self.early_planner.as_ref() {
            crate::orchestration::bind_early_planner(&mut bindings, planner.clone());
        }
        crate::orchestration::bind_preparation_planner(
            &mut bindings,
            preparation_primary,
            self.preparation_model,
        );
        let grant = bindings
            .grants
            .get_mut("local-readonly")
            .expect("local grant");
        grant.limits.max_wall_ms = goal_limits.max_wall_ms;
        grant.limits.max_active_ms = goal_limits.max_active_ms;
        let (registry, mut options) = crate::orchestration::registry_with_stage_budgets(
            root,
            &bindings,
            self.writing,
            self.synthesis_ms,
        )?;
        options.limits = goal_limits.clone();
        options
            .grants
            .get_mut("local-readonly")
            .expect("local goal grant")
            .limits = goal_limits;
        let digest = registry.profile_digest(crate::orchestration::ALIGNED_PROFILE)?;
        let runtime = Runtime::open_orchestrated(
            crate::budget::runtime_options(data.join("taskloop")),
            vec![],
            bindings,
            registry,
            options,
            Some(TraceSetup {
                options: self.trace,
                policy: self.policy,
            }),
        )
        .await?;
        Ok((Arc::new(runtime), digest))
    }
}
