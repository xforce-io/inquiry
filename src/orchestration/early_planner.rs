//! Keep immutable plan structure in the host and give the model only intent work.
use super::*;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

pub(super) const EXECUTOR: &str = "article.early-planner";
pub(super) const ENTRY: &str = "article-planner@4";
pub(super) const PREPARATION_EXECUTOR: &str = "article.preparation-planner";
pub(super) const PREPARATION_ENTRY: &str = "article-planner@5";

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
    "Call the artifact.write tool in tool_mapping once. Pass one result directly as arguments, as in proposal_examples. ",
    "Those examples are format references; use only the current user's topic. ",
    "Do not wrap it in a slot or envelope. A text reply is discarded. Do not explain the task before calling. ",
    "Distinguish what the user has understood so far from what they want you to explain. ",
    "Read the original question, the explicitly supplied scope and the accepted signal_facts in order. ",
    "Apply the latest explicit correction over earlier interpretations. Public sources, Chinese and preserving unknowns ",
    "are Inquiry defaults; do not paraphrase them as things the user said or wants to learn. ",
    "When you clarify, also submit understanding: a short Chinese paraphrase of the user's question and context. ",
    "For a bare term or name with multiple common meanings, ask where it came up or which meaning they intend. ",
    "Do not assume one field or ask the user to answer the original research question. ",
    "If the first reply to an ambiguous term only says where it was encountered or offers a tentative interpretation, ",
    "it locates the term but does not specify what the user wants to understand. You MUST return kind=clarify again. ",
    "Acknowledge that context and ask one question about the gap the user wants to close in that context. Do not ask ",
    "again which field the term belongs to, or assume they want a general introduction. For example, after someone ",
    "says they saw a term in an architecture review and think it simply groups records, ask which distinction matters ",
    "to them in that system, such as why that concept is needed or how it differs from the simpler approach. ",
    "If the original input or an accepted reply already gives a concrete outcome, comparison or question, submit ",
    "kind=alignment without optional follow-ups. Let the research choose examples when the user did not require specific ones. ",
    "Reflect their exact latest requirements in the outcome, scope, deliverables and completion tests. ",
    "For alignment include all fields in the shape. Use technical_research for explanations, decision_consulting for a choice. ",
    "Map each required result once to actual work_nodes, output article and check semantic. Cite the original question ",
    "with an origin of kind=original, or a reply with kind=signal and its exact signal_id. Use only the fields for that kind. ",
    "Do not introduce new requirements. Apply planning feedback if present. ",
    "For clarify write one brief question, short understanding, short impact and at most three optional choices. ",
    "Do not ask for checklist confirmation; the page will do that."
);

pub(super) struct EarlyPlanner(pub Arc<dyn Executor>, pub &'static str);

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
        let reply: Reply = serde_json::from_value(raw)?;
        match reply {
            Reply::Clarify {
                understanding,
                question,
                choices,
                impact,
            } => {
                let question = question.trim();
                let impact = impact.trim();
                if question.is_empty()
                    || impact.is_empty()
                    || choices.len() > 3
                    || choices.iter().any(|s| s.trim().is_empty())
                {
                    return Err(invalid_reply());
                }
                let reason = if self.preparing() {
                    ClarificationPrompt {
                        understanding: understanding.trim().to_owned(),
                        question: question.to_owned(),
                        choices: choices
                            .iter()
                            .map(|choice| choice.trim().to_owned())
                            .collect(),
                        impact: impact.to_owned(),
                    }
                    .to_wait_reason()?
                } else {
                    let mut lines = vec![question.to_owned()];
                    lines.extend(
                        choices
                            .iter()
                            .enumerate()
                            .map(|(i, choice)| format!("{}. {}", i + 1, choice.trim())),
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

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Reply {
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
        let proposal = if self.frozen.preparing() && args.get("kind").is_some() {
            args
        } else {
            if args.get("slot").and_then(Value::as_str) != Some("proposal") {
                return Err(invalid_reply());
            }
            args.get_mut("value").ok_or_else(invalid_reply)?.take()
        };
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
            _ if replaced => Ok(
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
        json!({"adapter":self.1,"transport":self.0.identity()})
    }
    fn internal_observation(&self) -> bool {
        self.0.internal_observation()
    }
    async fn finish_observations(&self) -> Result<()> {
        self.0.finish_observations().await
    }
    async fn stop_or_confirm(&self, run_id: &str) -> StopState {
        self.0.stop_or_confirm(run_id).await
    }
    async fn cleanup_observation(&self, run_id: &str) -> ObservationCleanup {
        self.0.cleanup_observation(run_id).await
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
                    {"kind":"clarify",
                     "understanding":"你想了解 Atlas，目前名字指向的产品或领域还不明确。",
                     "question":"你在哪里看到 Atlas 这个名字，或者它是哪个领域的？",
                     "impact":"先确认指代才能选择相关资料。"},
                    {"kind":"alignment","value":{
                        "purpose":"technical_research",
                        "basis":{
                            "audience":null,"purpose":"解释自动备份怎样支持恢复。",
                            "deliverables":["带一个恢复例子的说明"],"scope":["自动备份和恢复"],
                            "non_goals":[],"constraints":[],"assumptions":[],"unknowns":[],
                            "requirements":[{"id":"R1","result":"读者理解如何用备份进行恢复","completion":"例子说明备份、恢复和校验三个动作","origins":[{"kind":"original"}]}]
                        },
                        "coverage":{"selection_reason":"用证据支持备份与恢复流程。","requirements":[{"requirement_id":"R1","work_nodes":["scope","collect","revise"],"output":"article","check":"semantic"}]}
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
        self.0
            .execute_observed(
                invocation,
                Arc::new(PlannerBridge {
                    real: tools,
                    frozen,
                    preparation_submitted: Mutex::new(false),
                }),
                cancel,
                observer,
            )
            .await
    }
}
