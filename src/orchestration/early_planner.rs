//! Keep immutable plan structure in the host and give the model only intent work.
use super::*;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::process::Stdio;
use tokio::{io::AsyncWriteExt, process::Command, sync::Mutex};
use tokio_util::sync::CancellationToken;

pub(super) const EXECUTOR: &str = "article.early-planner";
pub(super) const ENTRY: &str = "article-planner@4";
pub(super) const PREPARATION_EXECUTOR: &str = "article.preparation-planner";
pub(super) const PREPARATION_ENTRY: &str = "article-planner@5";
pub(super) const RAPID_PREPARATION_EXECUTOR: &str = "article.rapid-preparation-planner";
pub(super) const RAPID_PREPARATION_ENTRY: &str = "article-planner@6";

pub(super) const INSTRUCTION: &str = concat!(
    "First decide if the original question, supplied scope and accepted replies identify the research direction. ",
    "If choosing between genuinely different subjects, purposes or decisive constraints would change the deliverable, ",
    "immediately submit kind=clarify with one brief Chinese question, up to three useful choices and a brief impact. ",
    "For an unqualified term with common meanings in different domains, ask which domain or whether to compare them. ",
    "Allow a free answer. Avoid asking about ordinary details and never treat missing public evidence as missing user input. ",
    "Do not search or generate a plan in the clarify branch. When enough is known, submit kind=alignment. ",
    "Use technical_research for explanation and decision_consulting for an actual choice. Preserve facts, explicit assumptions, ",
    "unknowns and limits. Use every alignment field; give each mandatory requirement an ID, outcome, completion test and origins. ",
    "Use original, input (scope or seed_urls), signal (actual signal_id), or explicit inference (basis) as appropriate. ",
    "In each origin include only fields for that kind. The proposal examples describe the two submission shapes. ",
    "Map each requirement once to material work_nodes from task_input and to article and semantic. ",
    "Apply supplied planning feedback; do not change the goal to pass. Submit once to proposal with artifact.write."
);

pub(super) const PREPARATION_INSTRUCTION: &str = concat!(
    "你负责澄清研究意图。先读 task_input.question、flow_input 和 signal_facts。最后一次明确纠正优先。 ",
    "从 proposal_examples 取结构，用用户当前的话填值。直接调用 artifact.write 一次，不要套 slot。成功后立即结束。 ",
    "只有会改变研究对象、方向或验收的歧义才澄清。术语或名字有多个常见含义时，问用户在哪遇到它或指哪个语境。 ",
    "上一答若只说了出处，或只说了自己目前的猜测，继续问想弄清哪一点。先复述已知语境，别重复问领域。 ",
    "澄清用 kind=clarify。understanding 短句复述当前理解，question 只问用户能提供的那一项，impact 写一句提问理由。 ",
    "choices 可省略，最多三个。不要预设方向，不要让用户回答研究本身。公开资料和中文是系统约定，无需复述。 ",
    "原题或最后的回复若已明确想了解什么、对比哪些对象或交付什么，直接用 kind=alignment，不再追问。 ",
    "原样保留用户限定的对象、数量和交付要求。自行选例子仅限用户未指定时。 ",
    "alignment 填全示例中的键。解释用 technical_research，决策用 decision_consulting。每项要求写明确结果及可核对条件。 ",
    "unknowns 无未决事项时填 []，有未决事项时每项必须是 {missing: 字符串, impact: 字符串}，不可填字符串。 ",
    "来源按原题填 kind=original，用户回复填 kind=signal 和确切 signal_id，范围填 kind=input 与 field=scope。 ",
    "每个要求只映射一次，选实际 work_nodes，使用输出 article 和验证 semantic。应用 planning_feedback。 ",
    "清单确认由页面负责。不要提前回答问题或要求用户确认清单。"
);

pub(super) struct EarlyPlanner(
    pub Arc<dyn Executor>,
    pub &'static str,
    pub Option<RapidPreparation>,
);

#[derive(Clone)]
pub(crate) struct RapidPreparation {
    pub(crate) transport: Arc<dyn Executor>,
    pub(crate) endpoint: url::Url,
    pub(crate) model: String,
}

impl RapidPreparation {
    async fn needs_first_question(&self, inputs: &Value, cancel: &CancellationToken) -> bool {
        let question = inputs["question"].as_str().unwrap_or_default();
        let scope = inputs["scope"]
            .as_str()
            .filter(|scope| *scope != crate::domain::DEFAULT_RESEARCH_SCOPE);
        let probe_polysemy = scope.is_none() && bare_definition_term(question).is_some();
        let mut instruction = concat!(
            "你做分类，只回复可执行或待澄清。可执行：对象和所求明确，现有条件足够写一份针对性的方案，由研究员自己选具体例子和组织内容。待澄清：名字可指不同对象，或用户只陈述了对事物的初步理解但未说想搞懂哪一个具体问题，或评估决策缺必要背景。\n",
            "用户明确说了两项对比对象、举几个例子、为谁解释什么主题、解决哪个技术问题中的任意一项，并且不存在两个不同的研究对象时，一律可执行。用户最后一次补充优先。区分需求与答题细节：是否举历史上的例子不影响对象和交付物，确定不了说的是哪个项目会影响。\n"
        ).to_owned();
        let mut examples: Vec<(&str, &[&str], &str)> = Vec::new();
        if probe_polysemy {
            instruction.push_str("若用户只问某个抽象术语的定义，先考虑其他学科里的专业义项。即使哲学、技术或其他学科中的某个用法更常见，只要另一用法会明显改变报告，选待澄清。术语虽然短但对象单一时可以直接执行。");
            examples.extend([
                ("什么是实体", &[][..], "待澄清"),
                ("什么是归因", &[][..], "待澄清"),
            ]);
        }
        instruction.push_str("不要解释。");
        examples.extend([
            ("理解 Agent", &[][..], "待澄清"),
            (
                "讲讲土地财政，给普通读者两个中国县域的例子",
                &[][..],
                "可执行",
            ),
            ("介绍一下 Mercury", &[][..], "待澄清"),
            ("怎么知道该不该迁移服务器", &[][..], "待澄清"),
            (
                "怎么看微服务",
                &["在架构讨论中看到，我猜是把程序拆小。"][..],
                "待澄清",
            ),
            (
                "了解名为 Graph 的东西",
                &["我想对比图数据库与关系数据库处理好友关系的区别；用同一数据为例。"][..],
                "可执行",
            ),
            (
                "向产品团队解释什么是 OAuth，并举两个授权场景",
                &[][..],
                "可执行",
            ),
            ("什么是光合作用", &[][..], "可执行"),
            ("帮我提高效率", &[][..], "待澄清"),
        ]);
        let prompt = |question: &str, replies: &[&str]| {
            format!(
                r#"{{"研究请求": {}, "用户历次补充": {}}}"#,
                json!(question),
                json!(replies)
            )
        };
        let mut messages = vec![json!({"role":"system","content":instruction})];
        for (example, replies, answer) in examples {
            messages.push(json!({"role":"user","content":prompt(example,replies)}));
            messages.push(json!({"role":"assistant","content":answer}));
        }
        let input = match scope {
            Some(scope) => {
                json!({"研究请求":question,"用户历次补充":[],"明确范围":scope}).to_string()
            }
            None => prompt(question, &[]),
        };
        messages.push(json!({"role":"user","content":input}));
        self.complete_messages(messages, 8, 4, cancel)
            .await
            .is_some_and(|answer| answer.trim() == "待澄清")
    }

    pub(super) async fn complete_messages(
        &self,
        messages: Vec<Value>,
        tokens: u32,
        timeout_seconds: u32,
        cancel: &CancellationToken,
    ) -> Option<String> {
        let timeout = timeout_seconds.to_string();
        let body = json!({"model":self.model,"messages":messages,"temperature":0,"max_tokens":tokens,"stream":false}).to_string();
        let request = async {
            let mut child = Command::new("curl")
                .args([
                    "--disable",
                    "--silent",
                    "--fail",
                    "--noproxy",
                    "*",
                    "--max-time",
                    &timeout,
                    "--max-filesize",
                    "16384",
                    "--header",
                    "Content-Type: application/json",
                    "--data-binary",
                    "@-",
                    self.endpoint.as_str(),
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .spawn()
                .ok()?;
            let mut input = child.stdin.take()?;
            input.write_all(body.as_bytes()).await.ok()?;
            drop(input);
            let response = child.wait_with_output().await.ok()?;
            if !response.status.success() {
                return None;
            }
            let value: Value = serde_json::from_slice(&response.stdout).ok()?;
            Some(
                value["choices"][0]["message"]["content"]
                    .as_str()?
                    .to_owned(),
            )
        };
        tokio::select! {
            _ = cancel.cancelled() => None,
            result = request => result,
        }
    }
}

fn bare_definition_term(question: &str) -> Option<&str> {
    let plain = question.trim().trim_end_matches(['?', '？']).trim_end();
    [
        "什么是",
        "何谓",
        "What is ",
        "what is ",
        "Define ",
        "define ",
    ]
    .into_iter()
    .find_map(|prefix| plain.strip_prefix(prefix))
    .map(str::trim)
    .filter(|term| {
        !term.is_empty()
            && term.chars().count() <= 28
            && !term.contains(['\n', '，', ',', '。', '；', ';', '：', ':'])
    })
}

pub(super) fn first_terminology_question(question: &str) -> Option<Reply> {
    let term = bare_definition_term(question)?;
    Some(Reply::Clarify {
        understanding: format!("你想弄清「{term}」的含义，目前还需要确认使用语境。"),
        question: format!("你是在哪里遇到「{term}」的？也可以直接说它所在的领域。"),
        impact: "使用语境会影响要解释的概念和相关例子。".into(),
        choices: vec![],
    })
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ClarificationPrompt {
    understanding: String,
    question: String,
    choices: Vec<String>,
    impact: String,
}

impl ClarificationPrompt {
    fn to_wait_reason(&self) -> Result<String> {
        let reason = serde_json::to_string(self)?;
        if self.understanding.is_empty() || reason.chars().count() > 600 {
            return Err(invalid_reply());
        }
        Ok(reason)
    }

    pub(crate) fn from_wait_reason(reason: &str) -> Option<Self> {
        serde_json::from_str(reason).ok()
    }
}

#[derive(Deserialize)]
struct FrozenInput {
    goal: String,
    goal_spec_digest: String,
    profile_digest: String,
    template: WorkflowTemplate,
    template_digest: String,
    planning_feedback: Value,
}

impl FrozenInput {
    fn preparing(&self) -> bool {
        self.template.nodes.contains_key(APPROVAL_NODE)
    }

    fn proposal(&self, raw: Value) -> Result<PlannerResult> {
        self.compile(serde_json::from_value(raw)?)
    }

    fn compile(&self, reply: Reply) -> Result<PlannerResult> {
        match reply {
            Reply::Clarify {
                understanding,
                question,
                choices,
                impact,
            } => {
                let question = question.trim();
                let impact = impact.trim();
                if question.is_empty() || impact.is_empty() {
                    return Err(invalid_reply());
                }
                let reason = if self.preparing() {
                    ClarificationPrompt {
                        understanding: understanding.trim().to_owned(),
                        question: question.to_owned(),
                        choices: choices
                            .iter()
                            .map(|choice| choice.trim())
                            .filter(|choice| !choice.is_empty())
                            .take(3)
                            .map(str::to_owned)
                            .collect(),
                        impact: impact.to_owned(),
                    }
                    .to_wait_reason()?
                } else {
                    let mut lines = vec![question.to_owned()];
                    lines.extend(
                        choices
                            .iter()
                            .map(|choice| choice.trim())
                            .filter(|choice| !choice.is_empty())
                            .take(3)
                            .enumerate()
                            .map(|(i, choice)| format!("{}. {}", i + 1, choice)),
                    );
                    lines.push(impact.to_owned());
                    lines.join("\n")
                };
                if reason.chars().count() > 600 {
                    return Err(invalid_reply());
                }
                Ok(PlannerResult::NeedsInput {
                    protocol_version: 1,
                    input_schema_ref: "article-clarification".into(),
                    reason,
                })
            }
            Reply::Alignment { value } => {
                let value = serde_json::to_value(value)?;
                let mut nodes = BTreeMap::new();
                for (id, node) in &self.template.nodes {
                    let [capability_ref] = node.capabilities.as_slice() else {
                        return Err(invalid_template());
                    };
                    let mut inputs = node.inputs.clone();
                    if id == alignment::NODE {
                        if !node.fillable_inputs.iter().any(|s| s == alignment::SLOT) {
                            return Err(invalid_template());
                        }
                        inputs.insert(
                            alignment::SLOT.into(),
                            PlanInput::Literal {
                                value: value.clone(),
                            },
                        );
                    }
                    nodes.insert(
                        id.clone(),
                        PlanNode {
                            capability_ref: capability_ref.clone(),
                            depends_on: node.depends_on.clone(),
                            inputs,
                        },
                    );
                }
                if !nodes.contains_key(alignment::NODE) {
                    return Err(invalid_template());
                }
                Ok(PlannerResult::Proposal {
                    protocol_version: 1,
                    proposal: PlanProposal {
                        protocol_version: 1,
                        goal_spec_digest: self.goal_spec_digest.clone(),
                        profile_digest: self.profile_digest.clone(),
                        planning_mode: PlanningMode::Workflow,
                        template_digest: Some(self.template_digest.clone()),
                        nodes,
                        outputs: self.template.outputs.clone(),
                        checks: self.template.checks.clone(),
                    },
                })
            }
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Reply {
    Clarify {
        #[serde(default)]
        understanding: String,
        question: String,
        #[serde(default)]
        choices: Vec<String>,
        impact: String,
    },
    Alignment {
        value: alignment::Alignment,
    },
}

fn invalid_reply() -> Error {
    Error::new(
        "plan_invalid",
        "/proposal",
        "澄清答复超过长度上限，或缺少当前理解、一个问题和简短影响",
    )
}

fn invalid_template() -> Error {
    Error::new(
        "plan_invalid",
        "/template",
        "研究模板的能力或目标依据端口不明确",
    )
}

struct PlannerBridge {
    real: Arc<dyn ToolBridge>,
    frozen: FrozenInput,
    preparation_submitted: Mutex<bool>,
    clarification_only: bool,
}

impl PlannerBridge {
    fn submission(&self, id: &str, mut args: Value) -> Result<Value> {
        if id != "artifact.write" {
            return Err(Error::new(
                "capability_denied",
                "/tool",
                "只允许提交当前规划产物",
            ));
        }
        let mut proposal = if self.frozen.preparing() && args.get("kind").is_some() {
            args
        } else {
            if args.get("slot").and_then(Value::as_str) != Some("proposal") {
                return Err(invalid_reply());
            }
            args.get_mut("value").ok_or_else(invalid_reply)?.take()
        };
        if self.clarification_only {
            if proposal["kind"] != "clarify" {
                return Err(invalid_reply());
            }
            if let Some(reply) = first_terminology_question(&self.frozen.goal) {
                proposal = serde_json::to_value(reply)?;
            }
        }
        Ok(json!({"slot":"proposal","value":self.frozen.proposal(proposal)?}))
    }
    async fn submit(
        &self,
        id: &str,
        args: Value,
        metadata: Option<ToolCallMetadata>,
    ) -> Result<Value> {
        let mut submitted = self.preparation_submitted.lock().await;
        // Further calls are admitted and counted, but cannot replace the accepted preparation reply.
        let replaced = *submitted;
        let parsed = if replaced {
            Err(invalid_reply())
        } else {
            self.submission(id, args)
        };
        let (value, rejected) = match parsed {
            Ok(value) => (value, None),
            Err(error) => (json!({"slot":"proposal","value":{}}), Some(error)),
        };
        let result = match metadata {
            Some(metadata) => self.real.call_with_metadata(id, value, metadata).await,
            None => self.real.call(id, value).await,
        };
        match result {
            Err(error)
                if matches!(
                    error.code.as_str(),
                    "limit_reached" | "stale_attempt" | "cancelled"
                ) =>
            {
                Err(error)
            }
            Err(error) if replaced && error.code == "input_invalid" => Ok(
                json!({"status":"already_submitted","next":"End this turn. No further tool calls are needed."}),
            ),
            Ok(mut output) if rejected.is_none() && self.frozen.preparing() => {
                *submitted = true;
                if let Some(object) = output.as_object_mut() {
                    object.insert(
                        "next".into(),
                        json!("End this turn. The preparation result is recorded."),
                    );
                }
                Ok(output)
            }
            result => rejected.map_or(result, Err),
        }
    }
}

#[async_trait]
impl ToolBridge for PlannerBridge {
    fn specs(&self) -> Vec<ToolSpec> {
        let mut specs = self.real.specs();
        if self.frozen.preparing() {
            for spec in specs.iter_mut().filter(|spec| spec.id == "artifact.write") {
                spec.description = "Submit the next clarification question or the goal alignment. For clarify pass kind, understanding, question, impact and optional choices. For alignment pass kind and value.".into();
                spec.input_schema = json!({
                    "type":"object","required":["kind"],"additionalProperties":false,
                    "properties":{
                        "kind":{"type":"string"},
                        "understanding":{"type":"string"},
                        "question":{"type":"string"},
                        "impact":{"type":"string"},
                        "choices":{"type":"array","items":{"type":"string"}},
                        "value":{"type":"object","additionalProperties":true}
                    }
                });
            }
        }
        specs
    }
    fn goal_context(&self) -> Option<GoalRunContext> {
        self.real.goal_context()
    }
    fn json_candidate_limit(&self) -> Option<usize> {
        self.real.json_candidate_limit()
    }
    fn budget_hint(&self) -> Option<BudgetHint> {
        self.real.budget_hint()
    }
    async fn reject_json_candidate(&self, bytes: u64, metadata: ToolCallMetadata) -> Result<Value> {
        self.real.reject_json_candidate(bytes, metadata).await
    }
    async fn call(&self, id: &str, args: Value) -> Result<Value> {
        self.submit(id, args, None).await
    }
    async fn call_with_metadata(
        &self,
        id: &str,
        args: Value,
        metadata: ToolCallMetadata,
    ) -> Result<Value> {
        self.submit(id, args, Some(metadata)).await
    }
}

#[async_trait]
impl Executor for EarlyPlanner {
    fn enforces_json_candidate_limit(&self) -> bool {
        self.0.enforces_json_candidate_limit()
    }
    fn capabilities(&self) -> ExecutorCapabilities {
        self.0.capabilities()
    }
    fn budget_limits(&self) -> ExecutorBudgetLimits {
        self.0.budget_limits()
    }
    fn identity(&self) -> Value {
        json!({"adapter":self.1,"transport":self.0.identity(),"rapid_clarification":self.2.as_ref().map(|rapid|rapid.transport.identity())})
    }
    fn internal_observation(&self) -> bool {
        self.0.internal_observation()
    }
    async fn finish_observations(&self) -> Result<()> {
        if let Some(rapid) = &self.2 {
            let (standard, fast) = tokio::join!(
                self.0.finish_observations(),
                rapid.transport.finish_observations(),
            );
            standard?;
            return fast;
        }
        self.0.finish_observations().await
    }
    async fn stop_or_confirm(&self, run_id: &str) -> StopState {
        if let Some(rapid) = &self.2 {
            let (standard, fast) = tokio::join!(
                self.0.stop_or_confirm(run_id),
                rapid.transport.stop_or_confirm(run_id),
            );
            return if standard == StopState::Confirmed || fast == StopState::Confirmed {
                StopState::Confirmed
            } else {
                StopState::Unknown
            };
        }
        self.0.stop_or_confirm(run_id).await
    }
    async fn cleanup_observation(&self, run_id: &str) -> ObservationCleanup {
        let standard = self.0.cleanup_observation(run_id).await;
        if standard == ObservationCleanup::NotApplicable
            && let Some(rapid) = &self.2
        {
            return rapid.transport.cleanup_observation(run_id).await;
        }
        standard
    }
    async fn execute(
        &self,
        invocation: Invocation,
        tools: Arc<dyn ToolBridge>,
        cancel: CancellationToken,
    ) -> ExecutionOutcome {
        self.execute_observed(invocation, tools, cancel, None).await
    }
    async fn execute_observed(
        &self,
        mut invocation: Invocation,
        tools: Arc<dyn ToolBridge>,
        cancel: CancellationToken,
        observer: Option<Arc<dyn MilkieObserver>>,
    ) -> ExecutionOutcome {
        let frozen: FrozenInput = match serde_json::from_value(invocation.stage_input.take()) {
            Ok(frozen) => frozen,
            Err(_) => {
                return ExecutionOutcome::Failed {
                    code: "plan_invalid".into(),
                    message: "无法读取冻结的研究模板".into(),
                };
            }
        };
        let work_nodes = frozen
            .template
            .nodes
            .keys()
            .filter(|id| !matches!(id.as_str(), alignment::NODE | APPROVAL_NODE))
            .collect::<Vec<_>>();
        invocation.stage_input = if frozen.preparing() {
            json!({
                "question": frozen.goal,
                "work_nodes": work_nodes,
                "planning_feedback": frozen.planning_feedback,
                "proposal_examples": [
                    {"kind":"clarify","understanding":"","question":"","impact":"","choices":[]},
                    {"kind":"alignment","value":{
                        "purpose":"technical_research",
                        "basis":{
                            "audience":null,"purpose":"",
                            "deliverables":[],"scope":[],
                            "non_goals":[],"constraints":[],"assumptions":[],"unknowns":[{"missing":"","impact":""}],
                            "requirements":[{"id":"R1","result":"","completion":"","origins":[{"kind":"original"}]}]
                        },
                        "coverage":{"selection_reason":"","requirements":[{"requirement_id":"R1","work_nodes":["scope","collect","revise"],"output":"article","check":"semantic"}]}
                    }}
                ]
            })
        } else {
            json!({
                "question": frozen.goal,
                "work_nodes": work_nodes,
                "planning_feedback": frozen.planning_feedback,
                "proposal_shapes": [
                    {"kind":"clarify","question":"string","choices":"string[]","impact":"string"},
                    {"kind":"alignment","value":{
                        "purpose":"technical_research | decision_consulting",
                        "basis":{"audience":"string|null","purpose":"string|null","deliverables":"string[]","scope":"string[]","non_goals":"string[]","constraints":"string[]","requirements":[{"id":"string","result":"string","completion":"string","origins":[{"kind":"original | input | signal | inference","field":"input only","signal_id":"signal only","basis":"inference only"}]}],"assumptions":"string[]","unknowns":[{"missing":"string","impact":"string"}]},
                        "coverage":{"selection_reason":"string","requirements":[{"requirement_id":"string","work_nodes":"string[]","output":"article","check":"semantic"}]}
                    }}
                ]
            })
        };
        invocation.output_schemas.insert(
            "proposal".into(),
            json!({
                "type":"object",
                "required":["kind"],
                "properties":{"kind":{"enum":["clarify","alignment"]}}
            }),
        );
        let mut transport = &self.0;
        let mut first_question = false;
        if let Some(rapid) = &self.2
            && invocation.signal_facts.is_empty()
            && matches!(
                tools.goal_context().map(|context| context.role),
                Some(GoalRunRole::Planner { attempt: 1 })
            )
        {
            first_question = rapid
                .needs_first_question(&invocation.inputs, &cancel)
                .await;
        }
        let mut clarification_only = false;
        if let Some(rapid) = &self.2
            && self.1 == PREPARATION_ENTRY
            && first_question
        {
            transport = &rapid.transport;
            clarification_only = true;
            invocation.entry.instruction = concat!(
                "当前问题存在影响研究方向的歧义。本轮只做一次澄清。简洁复述已知意图，问用户能回答的最关键问题。 ",
                "不要替用户选领域，不要让用户回答研究本身。直接调用 artifact.write，提交 ",
                "{kind:clarify, understanding, question, impact, choices?}。工具接收后立即结束。"
            ).into();
            invocation.stage_input = json!({"question":invocation.stage_input["question"]});
        }
        if let Some(rapid) = &self.2
            && self.1 == RAPID_PREPARATION_ENTRY
            && !clarification_only
            && frozen.planning_feedback["previous_candidate_sha"].is_null()
            && let Some(reply) = rapid.next_reply(&invocation, &cancel, first_question).await
            && let Ok(value) = frozen.compile(reply)
            && !cancel.is_cancelled()
        {
            match tools
                .call("artifact.write", json!({"slot":"proposal","value":value}))
                .await
            {
                Ok(_) => {
                    return ExecutionOutcome::Completed {
                        usage: json!({"preparation_model":rapid.model,"path":"direct_preparation"}),
                    };
                }
                Err(error) if matches!(error.code.as_str(), "stale_attempt" | "limit_reached") => {
                    return ExecutionOutcome::Failed {
                        code: error.code,
                        message: error.message,
                    };
                }
                Err(error) if error.code == "cancelled" => return ExecutionOutcome::Cancelled,
                Err(_) => {}
            }
        }
        if cancel.is_cancelled() {
            return ExecutionOutcome::Cancelled;
        }
        transport
            .execute_observed(
                invocation,
                Arc::new(PlannerBridge {
                    real: tools,
                    frozen,
                    preparation_submitted: Mutex::new(false),
                    clarification_only,
                }),
                cancel,
                observer,
            )
            .await
    }
}
