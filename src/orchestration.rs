//! Inquiry-owned finite research graph, registered through public TaskLoop contracts.
use crate::article::{self, alignment};
mod early_planner;
mod goal_alignment;
mod rapid_preparation;
pub(crate) use early_planner::{ClarificationPrompt, RapidPreparation};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path, sync::Arc};
use taskloop::*;

pub const PROFILE: &str = "inquiry-article@2";
pub const TEMPLATE: &str = "inquiry-article@2";
pub const ALIGNED_PROFILE: &str = "inquiry-article@3";
pub const EARLY_ALIGNED_PROFILE: &str = "inquiry-article@4";
const LEGACY_PREPARATION_PROFILE: &str = "inquiry-article@5";
pub const PREPARATION_PROFILE: &str = "inquiry-article@6";
pub(crate) fn is_preparation_profile(profile: &str) -> bool {
    matches!(profile, PREPARATION_PROFILE | LEGACY_PREPARATION_PROFILE)
}
pub const APPROVAL_NODE: &str = "approve";
/// Explicit writing time allocation within the existing Goal budget.
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WritingBudget {
    pub draft_ms: u64,
    pub revise_ms: u64,
}
impl Default for WritingBudget {
    fn default() -> Self {
        Self {
            draft_ms: 300_000,
            revise_ms: 300_000,
        }
    }
}
pub fn limits() -> GoalLimits {
    GoalLimits {
        max_wall_ms: 1_800_000,
        max_active_ms: 1_800_000,
        max_runs: 16,
        max_transitions: 2000,
        max_tool_calls: 300,
        max_total_candidate_bytes: 67_108_864,
        max_concurrent_runs: 2,
    }
}
pub fn bindings(agent: Arc<dyn Executor>, version: String) -> HostBindings {
    let planner = agent.clone();
    let agent: Arc<dyn Executor> = Arc::new(article::revise::ReviseGuard(agent));
    let search = Arc::new(crate::domain::Search::default());
    let mut b = HostBindings::default()
        .configuration_version(version)
        .executor("article.agent", agent)
        .executor("article.collect", Arc::new(article::Native::Collect))
        .executor("article.integrity", Arc::new(article::Native::Integrity))
        .executor(
            "article.alignment-publish",
            Arc::new(article::Native::PublishAlignment),
        )
        .executor(
            "article.alignment-check",
            Arc::new(article::Native::CheckAlignment),
        )
        .tool(search.clone())
        .tool(Arc::new(article::FetchSource))
        .tool(Arc::new(article::ReadSource));
    bind_early_planner(&mut b, planner.clone());
    bind_preparation_planner(&mut b, planner, None);
    b.grants.insert(
        "local-readonly".into(),
        Grant {
            definitions: vec![],
            tools: tools(),
            limits: ResourceLimits {
                max_active_ms: limits().max_active_ms,
                max_wall_ms: limits().max_wall_ms,
                max_runs: limits().max_runs,
                max_transitions: limits().max_transitions,
            },
        },
    );
    b
}
pub(crate) fn bind_early_planner(bindings: &mut HostBindings, transport: Arc<dyn Executor>) {
    bindings.executors.insert(
        early_planner::EXECUTOR.into(),
        Arc::new(early_planner::EarlyPlanner(
            transport,
            early_planner::ENTRY,
            None,
        )),
    );
}
pub(crate) fn bind_preparation_planner(
    bindings: &mut HostBindings,
    transport: Arc<dyn Executor>,
    rapid: Option<RapidPreparation>,
) {
    bindings.executors.insert(
        early_planner::PREPARATION_EXECUTOR.into(),
        Arc::new(early_planner::EarlyPlanner(
            transport.clone(),
            early_planner::PREPARATION_ENTRY,
            rapid.clone(),
        )),
    );
    bindings.executors.insert(
        early_planner::RAPID_PREPARATION_EXECUTOR.into(),
        Arc::new(early_planner::EarlyPlanner(
            transport,
            early_planner::RAPID_PREPARATION_ENTRY,
            rapid.clone(),
        )),
    );
    let independent = bindings.executors["article.agent"].clone();
    bindings.executors.insert(
        rapid_preparation::CHECK_EXECUTOR.into(),
        match rapid {
            Some(rapid) => Arc::new(rapid_preparation::PlanCheck { rapid, independent }),
            None => independent,
        },
    );
}
pub fn native_bindings(
    agent: Arc<dyn Executor>,
    discovery: Arc<dyn Executor>,
    planner: Arc<dyn Executor>,
    version: String,
) -> HostBindings {
    let mut b = bindings(agent, version);
    b.executors.insert("article.discovery".into(), discovery);
    b.executors.insert("article.native-planner".into(), planner);
    b.executors.insert(
        "article.collect".into(),
        Arc::new(article::Native::CollectNative),
    );
    b
}
fn tools() -> Vec<String> {
    [
        "artifact.read",
        "artifact.write",
        "inquiry.search",
        "inquiry.article_fetch",
        "inquiry.article_source",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}
fn policy(id: &str, ms: u64, calls: u64) -> RunBudgetPolicy {
    RunBudgetPolicy {
        policy_id: format!("article-{id}-v1"),
        max_run_ms: Some(ms),
        max_check_ms: Some(2000),
        max_tool_calls: calls,
        submission_reserve: 2,
        finalize_before_ms: match id {
            "article-initial-analysis" => article::discovery::INITIAL_ANALYSIS_FINALIZE_BEFORE_MS,
            // Taskloop refuses every tool except artifact.write while
            // remaining_ms <= finalize_before_ms. Revise still opens source
            // pages for the whole 90s host window, so this entry does not
            // close those reads until time is actually exhausted.
            "article-revise" => article::revise::REVISE_ENTRY_FINALIZE_BEFORE_MS,
            "article-analysis" | "article-draft" | "article-semantic" => {
                article::revise::REVISE_FINALIZE_BEFORE_MS
            }
            _ => 2000,
        },
        max_model_iterations: None,
        max_candidate_bytes: 4_194_304,
    }
}
fn entry(
    executor: &str,
    instruction: &str,
    input: &str,
    tools: &[&str],
    outputs: &[(&str, &str)],
    skill: bool,
) -> EntryContract {
    EntryContract {
        instruction: instruction.into(),
        executor: executor.into(),
        skills: if skill {
            vec!["inquiry-deep-article@0.4.5".into()]
        } else {
            vec![]
        },
        tools: tools.iter().map(|v| (*v).into()).collect(),
        input_schema: input.into(),
        requires: vec![],
        outputs: outputs
            .iter()
            .map(|(slot, schema)| {
                (
                    (*slot).into(),
                    OutputSlot {
                        schema: (*schema).into(),
                        required: true,
                    },
                )
            })
            .collect(),
        attachments: None,
        gate: "_tl.schema@1".into(),
        outcomes: vec!["completed".into()],
    }
}
fn port(schema: &str, required: bool) -> Value {
    json!({"schema_ref":schema,"required":required,"source_policy":{"kind":"artifact"}})
}
fn capability_version(mut value: Value, version: &str) -> Value {
    let id = value["id"].as_str().unwrap_or("article").to_owned();
    value["version"] = json!(version);
    value["members"]["worker"]["entry_ref"] = json!(format!("{id}@{version}"));
    value
}
fn capability(id: &str, inputs: Value, outputs: Value, question: bool) -> Value {
    let projections = outputs
        .as_object()
        .expect("output object")
        .keys()
        .map(|slot| {
            (
                slot.clone(),
                json!({"kind":"member","member_id":"worker","slot":slot}),
            )
        })
        .collect::<BTreeMap<_, _>>();
    json!({"protocol_version":1,"id":id,"version":"1","kind":"work","inputs":inputs,"outputs":outputs,"gate":"_tl.schema@1","max_rule_check_ms":2000,"members":{"worker":{"input_mode":"node_ports","entry_ref":format!("{id}@1"),"input_bindings":if question {json!({"question":{"port":"question","pointer":""}})} else {json!({})}}},"join":{"kind":"object-by-worker","outputs":projections}})
}
fn question_port() -> Value {
    json!({"schema_ref":"article-text","required":true,"source_policy":{"kind":"goal","pointer":"/goal"}})
}
fn from(node: &str, port: &str) -> Value {
    json!({"kind":"node","node_id":node,"port":port,"pointer":""})
}
fn template_node(cap: &str, deps: &[&str], inputs: Value) -> Value {
    let mut dependencies = deps
        .iter()
        .map(|s| (*s).to_owned())
        .collect::<std::collections::BTreeSet<_>>();
    for binding in inputs.as_object().expect("typed template inputs").values() {
        if binding["kind"] == "node" {
            dependencies.insert(
                binding["node_id"]
                    .as_str()
                    .expect("typed node reference")
                    .to_owned(),
            );
        }
    }
    json!({"capabilities":[format!("{cap}@1")],"depends_on":dependencies,"inputs":inputs,"fillable_inputs":[]})
}

pub(crate) fn opened_comparison_clause(id: &str) -> Option<&'static str> {
    match id {
        "article-analysis" => Some(
            " An opened saved comparison is evidence, not a gap. A capture after the question cutoff, a missing local measurement, or a license or version date absent from the saved pages is a limitation, not a decisive gap and not a search query. When opened paragraphs support a comparison and a pilot, write decision=ready with empty gaps and those limitations. Do not invent a license, a version date, or a measurement.",
        ),
        "article-draft" | "article-revise" => Some(
            " When the accepted analysis has decision=ready and empty gaps, set answer_status=answered. Put a capture after the question cutoff, a missing local measurement, and a license or version date absent from the saved pages into limitations. Do not invent those facts.",
        ),
        "article-semantic" => Some(
            " Do not fail an article that states a comparison from an opened saved paragraph solely because of a capture after the question cutoff, a missing local measurement, or a license or version date absent from the saved pages. Still fail a comparison the article did not state.",
        ),
        _ => None,
    }
}
fn marked_sentence_clause() -> &'static str {
    " A sentence carrying a numeric citation marker must equal one whole sentence of that citation's saved paragraph after the marker and article syntax are removed. Copy that sentence only when the copied sentences and short quotes for the same URL stay within 25 words; a Chinese character counts as one word, and a short quote already inside a copied sentence is not counted again. Otherwise do not paste the sentence. Do not paraphrase a sentence you paste. Unmarked synthesis may stand beside it."
}
fn semantic_pass_conditions() -> [(&'static str, &'static str, &'static str); 6] {
    [
        (
            "Q1",
            "问题覆盖",
            "Original question and every substantive required subquestion are answered, with honest supported limits; no substitution or deferred essential comparison.",
        ),
        (
            "Q2",
            "机制解释",
            "Evidence-based explanation of how the object works and its key relationships; not marketing labels or invented internals.",
        ),
        (
            "Q3",
            "跨源综合",
            "Key judgments explain source relationships, independence, conditions, differences and conflicts; not citation stacking.",
        ),
        (
            "Q4",
            "论证与证据",
            "Key claims are actually supported by saved source content, with traceable reasoning and conditions; no major unsupported claim.",
        ),
        (
            "Q5",
            "反证与边界",
            "Credible counterevidence, alternatives and conditions that could change the conclusion are substantively addressed.",
        ),
        (
            "Q6",
            "成稿与结论",
            "A coherent complete article develops and resolves the original research question, rather than snippets, repetition or a future to-do list.",
        ),
    ]
}
#[cfg(test)]
thread_local! {
    static REGISTERED_STAGES: std::cell::RefCell<Vec<(String, String, u64)>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static REGISTERED_BUDGETS: std::cell::RefCell<Vec<(String, RunBudgetPolicy)>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static SEMANTIC_RULES: std::cell::RefCell<Vec<Value>> =
        const { std::cell::RefCell::new(Vec::new()) };
}
#[cfg(test)]
fn note_registered_stage(id: &str, instruction: &str, ms: u64) {
    REGISTERED_STAGES.with(|slot| {
        slot.borrow_mut()
            .push((id.to_owned(), instruction.to_owned(), ms));
    });
}
#[cfg(test)]
fn note_registered_budget(id: &str, policy: &RunBudgetPolicy) {
    REGISTERED_BUDGETS.with(|slot| {
        slot.borrow_mut().push((id.to_owned(), policy.clone()));
    });
}
#[cfg(test)]
pub(crate) fn registered_entry_budget(id: &str) -> RunBudgetPolicy {
    REGISTERED_BUDGETS.with(|slot| {
        slot.borrow()
            .iter()
            .rev()
            .find(|(stage, _)| stage == id)
            .map(|(_, policy)| policy.clone())
            .unwrap_or_else(|| panic!("missing {id}"))
    })
}
#[cfg(test)]
fn note_semantic_rules(rules: &[Value]) {
    SEMANTIC_RULES.with(|slot| slot.borrow_mut().clone_from(&rules.to_vec()));
}
pub fn registry(
    root: &Path,
    bindings: &HostBindings,
) -> Result<(OrchestrationRegistry, OrchestrationOptions)> {
    registry_with_writing_budget(root, bindings, WritingBudget::default())
}
pub fn registry_with_writing_budget(
    root: &Path,
    bindings: &HostBindings,
    writing: WritingBudget,
) -> Result<(OrchestrationRegistry, OrchestrationOptions)> {
    registry_with_stage_budgets(root, bindings, writing, None)
}
pub fn registry_with_stage_budgets(
    root: &Path,
    bindings: &HostBindings,
    writing: WritingBudget,
    synthesis_ms: Option<u64>,
) -> Result<(OrchestrationRegistry, OrchestrationOptions)> {
    let native = bindings.executors.contains_key("article.discovery");
    if synthesis_ms.is_some() && !native {
        return Err(Error::new(
            "input_invalid",
            "/orchestration/synthesis_ms",
            "HTTP初析与综合共用入口，不能单独覆盖综合时限",
        ));
    }
    let mut r = OrchestrationRegistry::new();
    for name in [
        "text",
        "input",
        "question",
        "empty",
        "planner-input",
        "clarification",
        "plan",
        "report",
        "analysis",
        "corpus",
        "archive",
        "discoveries",
    ] {
        r.register_schema_file(
            format!("article-{name}"),
            root,
            &format!("resources/article/{name}.json"),
        )?;
    }
    r.register_skill_root(
        "inquiry-deep-article@0.4.5",
        &root.join("skills/inquiry-deep-article"),
    )?;
    goal_alignment::register_resources(&mut r, root)?;
    let planner = "Plan ONLY the supplied frozen Workflow template. The original goal, flow_input.scope and signal_facts are authoritative. If the object is ambiguous or a decisive clarification is missing, use a focused inquiry.search query to check its identity; submit PlannerResult kind=needs_input,input_schema_ref=article-clarification,reason explaining exactly what the user must clarify. Never substitute another similarly named object. Search transport failure alone does not mean the user must provide URLs; preserve it as a service limitation rather than inventing missing user input. When clear, copy task_input.template into a PlanProposal: protocol_version=1, goal_spec_digest/profile_digest from task_input, planning_mode=workflow and EXACT template_digest from task_input. For each template node select its sole capability as capability_ref, copy depends_on/inputs, copy outputs/checks. Do not include capabilities or fillable_inputs in a proposal node. Do not add a template_ref field to PlanProposal (it belongs to GoalPlanning only). No extra nodes or execution here. Submit PlannerResult {protocol_version:1,kind:proposal,proposal:...} to proposal through artifact.write. Do not request plan approval when the question is already clear.";
    let planner = if native {
        planner.replace(
            "use a focused inquiry.search query to check its identity",
            "use at most one focused native web search to check its identity",
        )
    } else {
        planner.to_owned()
    };
    let scope = "Execute only research scope. Preserve the full original question and user scope, incorporate explicit signal_facts without overwriting the original. Submit plan with all substantive subquestions, at most eight targeted search_queries (each <=300 characters), and stop_reason defining completion. Cover identity, mechanism, real evidence, alternatives, limitations and counterevidence as applicable. No article or claims of verified facts yet.";
    let analysis = "Analyze the actual saved sources for the full original question. Read the plan and any prior analysis via artifact.read. For every authorized corpus artifact first call inquiry.article_source with artifact_id alone for its source index, then with source_id/keyword/start/limit to read relevant saved paragraphs. limit must be 1..8 (default5), never the total paragraph count. Use the returned read_example and next_start/has_more for targeted pages. Read evidence relevant to all original required parts, not every paragraph; reserve time to synthesize and submit analysis rather than exhausting all available queries. Do not whole-read corpus with artifact.read. Evidence tuples must use actual package artifact_id+sha256+source_id+zero-based paragraph+exact short quote. Give linked support/counter judgments and per-subquestion coverage with an evidence-based conclusion or unknown. Distinguish hypotheses, recommendations and unmeasured results. Initial analysis: declare decisive gaps and up to eight focused follow-up search_queries. If two corpora or prior analysis are present, this is final synthesis: integrate both, resolve source relationships/conflicts, preserve unresolved gaps honestly and set search_queries=[]; do not propose unlimited work. decision=ready only when no decisive gaps remain, otherwise need_input. Empty sources require honest limitations and no fabricated evidence. Submit analysis.";
    let draft = "Write ONLY the initial complete Chinese article for the original question. Read accepted plan/analysis, use inquiry.article_source for relevant saved evidence. Develop mechanisms, cross-source synthesis, evidence-based conclusions, credible counterarguments and limits; do not produce a short summary, source list or process log. Copy citation tuples from analysis, use numeric [1], [2], ... matching YOUR citations array positions, never analysis evidence IDs such as [E01], and ensure every unique tuple is used in body. Cumulative short quotations <=25 words per URL. Answer each required part; label conditional recommendations and unknowns. Insufficient evidence remains an honest partial article, not answered by inventing claims. Submit full report to report slot.";
    let revision = "Make ONLY the one predefined revision. Read initial draft, independent review and final analysis via artifact.read; read saved evidence with inquiry.article_source when needed. Address each decisive review deficiency using existing saved material, retain unresolved gaps honestly, and preserve original scope. No searching, new tasks, repeated revision or self-awarded pass. Submit a complete standalone final report, with exact citation tuples copied from the accepted analysis and <=25 quoted words per URL. Use numeric [1], [2], ... markers matching positions in YOUR report.citations array; never use analysis evidence IDs such as [E01] as citation markers. Every citation must occur in the body and no citation tuple may be duplicated. If no correction is justified, retain the article with explicit rationale in limitations. This is not a chat response: submit report.";
    let semantic = "Independently evaluate the EXACT CheckInput subject article (alias article for final or draft for initial) against the ORIGINAL goal and goal_inputs.scope, plan, analysis, and frozen Q1-Q6 rules. You are isolated from the author; never accept answer_status as proof. Each result message MUST name the relevant article section/claim, actual saved source_id+paragraph and support/conflict or decisive gap. Use inquiry.article_source on authorized corpus1/corpus2 IDs to verify key facts and counterclaims against actual saved paragraphs. Do not just read the citation list or analysis summaries. Check all original subquestions even if the author's plan omitted them. Research quality is distinct from deployment validation: when the question explicitly lacks measurements and asks for a pilot proposal, judge the supported reasoning, measurement/exit plan and resource feasibility; do not demand nonexistent results or invent facts. Unknown essential comparison facts cannot be deferred as if already answered. All six rules are mandatory; output pass/fail/error per rule, error takes precedence then fail. Copy exact rule IDs and allowed evidence_refs only from CheckInput. No article rewriting, extra search or author context. Submit only Core Evaluation candidate to evaluation slot; Runtime owns identity and version binding.";
    let discovery_instruction = format!(
        " Use native web search NOW for the declared queries, with at most eight actual queries in this run (each <=300 characters). Do not use inquiry.search or fabricate source URLs. Search results are discovery hints only; claims require independently saved source paragraphs. Do not write discoveries: the host writes that reserved slot from native receipts. In initial analysis, run that native web search for decisive public gaps the saved pages do not cover. Zero queries is allowed only when the analysis you submit has decision=ready and gaps is empty. After {} inquiry.article_source calls the host refuses further source reads; stop paging, search, and submit. Empty native receipts do not fill a public gap.",
        article::discovery::INITIAL_ANALYSIS_SOURCE_READS
    );
    for (id, executor, instruction, input, allowed, outputs, ms, calls, skill) in [
        (
            "article-planner",
            "article.agent",
            planner.as_str(),
            "article-planner-input",
            vec!["inquiry.search", "artifact.write"],
            vec![("proposal", "_tl.planner-result@1")],
            180000,
            12,
            false,
        ),
        (
            "article-scope",
            "article.agent",
            scope,
            "article-question",
            vec!["artifact.write"],
            vec![("plan", "article-plan")],
            180000,
            6,
            true,
        ),
        (
            "article-collect",
            "article.collect",
            "Collect and preserve real public sources.",
            "article-empty",
            vec![
                "inquiry.search",
                "inquiry.article_fetch",
                "artifact.read",
                "artifact.write",
            ],
            vec![("corpus", "article-corpus"), ("archive", "article-archive")],
            480000,
            40,
            false,
        ),
        (
            "article-analysis",
            "article.agent",
            analysis,
            "article-question",
            vec!["artifact.read", "artifact.write", "inquiry.article_source"],
            vec![("analysis", "article-analysis")],
            300000,
            80,
            true,
        ),
        (
            "article-initial-analysis",
            "article.discovery",
            analysis,
            "article-question",
            vec!["artifact.read", "artifact.write", "inquiry.article_source"],
            vec![
                ("analysis", "article-analysis"),
                ("discoveries", "article-discoveries"),
            ],
            300000,
            80,
            true,
        ),
        (
            "article-draft",
            "article.agent",
            draft,
            "article-question",
            vec!["artifact.read", "artifact.write", "inquiry.article_source"],
            vec![("report", "article-report")],
            300000,
            40,
            true,
        ),
        (
            "article-revise",
            "article.agent",
            revision,
            "article-question",
            vec!["artifact.read", "artifact.write", "inquiry.article_source"],
            vec![("report", "article-report")],
            300000,
            40,
            true,
        ),
        (
            "article-semantic",
            "article.agent",
            semantic,
            "_tl.check-input@1",
            vec!["inquiry.article_source", "artifact.write"],
            vec![("evaluation", "_tl.evaluation-candidate@1")],
            240000,
            60,
            true,
        ),
        (
            "article-integrity",
            "article.integrity",
            "Check exact source versions and citation lineage.",
            "_tl.check-input@1",
            vec!["artifact.write"],
            vec![("evaluation", "_tl.evaluation-candidate@1")],
            30000,
            2,
            false,
        ),
    ] {
        if id == "article-initial-analysis" && !native {
            continue;
        }
        let mut allowed = allowed;
        let mut outputs = outputs;
        let executor = if native && id == "article-planner" {
            "article.native-planner"
        } else if native && id == "article-scope" {
            "article.discovery"
        } else {
            executor
        };
        if native && matches!(id, "article-planner" | "article-collect") {
            allowed.retain(|tool| *tool != "inquiry.search");
        }
        let discovery = native && matches!(id, "article-scope" | "article-initial-analysis");
        if native && id == "article-scope" {
            outputs.push(("discoveries", "article-discoveries"));
        }
        let mut instruction = if discovery {
            format!("{instruction}{discovery_instruction}")
        } else {
            instruction.to_owned()
        };
        if matches!(id, "article-analysis" | "article-initial-analysis") {
            instruction.push_str(" Before spending saved-source reads, use the source index to choose primary mechanism, configuration or API pages for the original required parts and any decisive prior gap. Prioritize those pages over broad release announcements and adjacent-product pages. Reserve distinct-source slots for core cross-layer contracts, concrete examples and state save/reload before spending the remaining slots on background. Broad keyword hits may be tangential: narrow the query to the needed mechanism before opening pages, rather than exhaust source slots on broad matches. An unread saved primary page is unfinished research, not evidence that the mechanism is undocumented; read its relevant paragraphs before declaring that gap.");
        }
        if id == "article-initial-analysis" {
            instruction.push_str(" When the execution budget mode is finalize, or a read is refused because time is reserved, stop reading and artifact.write the analysis before the hard deadline. Submit evidence already read, or decision=need_input with empty evidence and honest gaps. Do not keep reading until the deadline.");
            instruction.push_str(&format!(
                " The read that reaches that cap still returns its paragraphs and includes this sentence: {}. Treat that sentence as the host refusing further source reads. Search the public gaps those pages do not cover, then submit the analysis. Do not wait for another source read.",
                article::discovery::INITIAL_ANALYSIS_SUBMIT
            ));
        }
        if matches!(
            id,
            "article-analysis" | "article-draft" | "article-revise" | "article-semantic"
        ) {
            instruction.push_str(" If the original question requires a concrete API or configuration example, a type declaration or field list alone does not answer it. Use a saved official example to explain a specific invocation or instantiated configuration: inputs and actual parameter or binding values, the corresponding returned or observable result, and the supported permission, failure and version boundaries. Do not invent an executable example when only a declaration is saved. If persistence is required, trace the state being saved through its actual reference source and save bindings to the reload bindings and selected state; saying 'follow the application workflow' is not a result. Read the relevant later saved paragraphs before declaring these mechanisms unknown. Analysis must carry those concrete results forward; authors must explain them in the article; evaluators must check the actual example and save/reload path rather than accept headings or coverage claims.");
            instruction.push_str(" When the execution budget mode is finalize, or a read is refused because time is reserved, stop reading and artifact.write the required output before the hard deadline. For analysis, submit evidence already read or decision=need_input with empty evidence. For a report, do not invent citations; a revision may write the existing draft unchanged. Do not keep reading until the deadline.");
        }
        if id == "article-semantic" {
            instruction.push_str(" For an evaluation, the host refuses inquiry.article_source once remaining time is inside the finalize window. Submit the evaluation from what was already read. Do not invent a pass, and do not keep paging.");
        }
        if id == "article-analysis" {
            instruction.push_str(&format!(
                " Synthesis may open {} distinct saved sources. A source index call does not count. Before opening any saved source, call a keyword index once: non-empty keyword and no source_id. The host refuses a page until that call succeeds. A source index without a keyword does not satisfy it. A keyword index lists matching saved sources and does not count. When a hit names a paragraph, the first open of that source must cover it: no in-page keyword, and start through start+limit must include that paragraph. A refused open does not count as read. Open every still-unread hit paragraph from the latest non-empty keyword result before any new source it did not name; the host refuses the other page. An empty keyword result does not cancel that list. Reading a source again without a fresh keyword hit on an unread paragraph is refused. For a long source, use a targeted keyword index to locate each still-unread mechanism, then open a page covering that exact hit. An index hit on an already returned paragraph does not authorize another read. Do not record a gap for a saved source you have not opened. After the host refuses further sources, submit the analysis from paragraphs already read. The read that reaches the distinct-source cap still returns its paragraphs. After that cap, a fresh keyword hit may only authorize an unread paragraph of an already opened source. Do not open a seventeenth source. Within the time and tool budget, finish targeted checks of the required mechanisms, then submit. The host refuses further reads at the finalize window with: {}. Unmeasured local results are limitations, not gaps.",
                article::revise::SYNTHESIS_SOURCE_READS,
                article::revise::SYNTHESIS_SUBMIT
            ));
        }
        if let Some(clause) = opened_comparison_clause(id) {
            instruction.push_str(clause);
        }
        let ms = match (native, id) {
            (_, "article-draft") => writing.draft_ms,
            (_, "article-revise") => writing.revise_ms,
            (true, "article-scope") => 300000,
            (_, "article-analysis") => synthesis_ms.unwrap_or(if native { 450000 } else { ms }),
            _ => ms,
        };
        let stage_policy = policy(id, ms, calls);
        #[cfg(test)]
        {
            note_registered_stage(id, &instruction, ms);
            note_registered_budget(&format!("{id}@1"), &stage_policy);
        }
        r.register_entry(
            format!("{id}@1"),
            entry(executor, &instruction, input, &allowed, &outputs, skill),
            stage_policy,
        )?;
        if goal_alignment::method_stage(id) {
            goal_alignment::register_method_entry(
                &mut r,
                id,
                entry(executor, &instruction, input, &allowed, &outputs, skill),
                policy(id, ms, calls),
            )?;
        }
        if matches!(id, "article-draft" | "article-revise") {
            let mut claim_instruction = instruction.clone();
            claim_instruction.push_str(marked_sentence_clause());
            let claim_entry = entry(
                executor,
                &claim_instruction,
                input,
                &allowed,
                &outputs,
                true,
            );
            let mut claim_policy = policy(id, ms, calls);
            claim_policy.policy_id = format!("{id}-claim-v2");
            #[cfg(test)]
            {
                note_registered_stage(&format!("{id}@2"), &claim_instruction, ms);
                note_registered_budget(&format!("{id}@2"), &claim_policy);
            }
            r.register_entry(format!("{id}@2"), claim_entry, claim_policy)?;
        }
    }
    let scope_outputs = if native {
        json!({"plan":{"schema_ref":"article-plan"},"discoveries":{"schema_ref":"article-discoveries"}})
    } else {
        json!({"plan":{"schema_ref":"article-plan"}})
    };
    goal_alignment::register_work_capability(
        &mut r,
        capability(
            "article-scope",
            json!({"question":question_port()}),
            scope_outputs,
            true,
        ),
    )?;
    let mut collect_inputs = json!({"plan":port("article-plan",true),"analysis":port("article-analysis",false),"corpus":port("article-corpus",false)});
    if native {
        collect_inputs["discoveries"] = port("article-discoveries", true);
    }
    r.register_capability(serde_json::from_value(capability("article-collect",collect_inputs,json!({"corpus":{"schema_ref":"article-corpus"},"archive":{"schema_ref":"article-archive"}}),false))?)?;
    let common = json!({"question":question_port(),"plan":port("article-plan",true),"corpus1":port("article-corpus",true),"corpus2":port("article-corpus",false),"analysis":port("article-analysis",false)});
    goal_alignment::register_work_capability(
        &mut r,
        capability(
            "article-analysis",
            common.clone(),
            json!({"analysis":{"schema_ref":"article-analysis"}}),
            true,
        ),
    )?;
    if native {
        goal_alignment::register_work_capability(
            &mut r,
            capability(
                "article-initial-analysis",
                common.clone(),
                json!({"analysis":{"schema_ref":"article-analysis"},"discoveries":{"schema_ref":"article-discoveries"}}),
                true,
            ),
        )?;
    }
    let mut writing = common;
    writing["analysis"] = port("article-analysis", true);
    writing["corpus2"] = port("article-corpus", true);
    let draft_cap = capability(
        "article-draft",
        writing.clone(),
        json!({"report":{"schema_ref":"article-report"}}),
        true,
    );
    goal_alignment::register_work_capability(&mut r, draft_cap.clone())?;
    r.register_capability(serde_json::from_value(capability_version(draft_cap, "2"))?)?;
    writing["draft"] = port("article-report", true);
    writing["review"] = port("_tl.evaluation-candidate@1", true);
    let revise_cap = capability(
        "article-revise",
        writing,
        json!({"report":{"schema_ref":"article-report"}}),
        true,
    );
    goal_alignment::register_work_capability(&mut r, revise_cap.clone())?;
    r.register_capability(serde_json::from_value(capability_version(revise_cap, "2"))?)?;
    let review_ports = json!({"draft":port("article-report",true),"plan":port("article-plan",true),"analysis":port("article-analysis",true),"corpus1":port("article-corpus",true),"corpus2":port("article-corpus",true)});
    let review = json!({"protocol_version":1,"id":"article-review","version":"1","kind":"work","inputs":review_ports,"outputs":{"evaluation":{"schema_ref":"_tl.evaluation-candidate@1"}},"gate":"_tl.schema@1","max_rule_check_ms":2000,"members":{"checker":{"entry_ref":"article-semantic@1","input_mode":"check_request"}},"join":{"kind":"object-by-worker","outputs":{"evaluation":{"kind":"member","member_id":"checker","slot":"evaluation"}}},"evaluation":{"purpose":"data","checker_ref":"article-semantic@1","target_ports":{"draft":"draft","plan":"plan","analysis":"analysis","corpus1":"corpus1","corpus2":"corpus2"}}});
    r.register_capability(serde_json::from_value(review.clone())?)?;
    goal_alignment::register_review_capability(&mut r, review)?;

    let mut requirements = Vec::new();
    let mut plan_checks = BTreeMap::new();
    let semantic_rules = semantic_pass_conditions();
    for (name,rules) in [
        ("integrity",vec![json!({"id":"citation_integrity","instruction":"Verify exact saved source bytes, citations and analysis lineage.","pass_condition":"All citation checks pass and report is answered.","evidence_required":true})]),
        ("semantic",semantic_rules.iter().map(|(id,title,condition)|json!({"id":id,"instruction":format!("{title}: inspect actual article sections and saved source paragraphs."),"pass_condition":condition,"evidence_required":true})).collect()),
    ] {
        #[cfg(test)]
        if name == "semantic" {
            note_semantic_rules(&rules);
        }
        let digest=r.register_rules(format!("article-{name}"),&serde_json::to_vec(&json!({"protocol_version":1,"id":format!("article-{name}"),"version":"1","rules":rules}))?)?;
        r.register_checker(format!("article-{name}@1"),CheckerContract{entry_ref:format!("article-{name}@1"),rules_ref:format!("article-{name}"),result_slot:"evaluation".into(),fresh_context:true,goal_input_fields:vec!["scope".into()]})?;
        let targets=vec!["article","analysis","plan","corpus1","corpus2"];
        requirements.push(json!({"id":name,"phase":"goal_final","checker_ref":format!("article-{name}@1"),"rules_digest":digest,"target_outputs":targets,"required":true}));
        plan_checks.insert(name,json!({"phase":"goal_final","checker_ref":format!("article-{name}@1"),"targets":targets}));
    }
    let claim_rules = vec![
        json!({"id":"citation_integrity","instruction":"Verify exact saved source bytes, citations and analysis lineage.","pass_condition":"All citation checks pass and report is answered.","evidence_required":true}),
        json!({"id":"claim_paragraph","instruction":"The cited paragraph must state each marked sentence.","pass_condition":"Each marked sentence equals one whole sentence of its cited paragraph.","evidence_required":true}),
    ];
    let claim_digest = r.register_rules(
        "article-integrity-claim",
        &serde_json::to_vec(&json!({"protocol_version":1,"id":"article-integrity-claim","version":"1","rules":claim_rules}))?,
    )?;
    r.register_entry(
        "article-integrity@2",
        entry(
            "article.integrity",
            "Check exact source versions, citation lineage, and marked sentences.",
            "_tl.check-input@1",
            &["artifact.write"],
            &[("evaluation", "_tl.evaluation-candidate@1")],
            false,
        ),
        policy("integrity-claim", 30000, 2),
    )?;
    r.register_checker(
        "article-integrity@2",
        CheckerContract {
            entry_ref: "article-integrity@2".into(),
            rules_ref: "article-integrity-claim".into(),
            result_slot: "evaluation".into(),
            fresh_context: true,
            goal_input_fields: vec!["scope".into()],
        },
    )?;
    let requirements_v2 = requirements
        .iter()
        .map(|item| {
            let mut item = item.clone();
            if item["id"] == "integrity" {
                item["checker_ref"] = json!("article-integrity@2");
                item["rules_digest"] = json!(claim_digest);
            }
            item
        })
        .collect::<Vec<_>>();
    let mut plan_checks_v2 = plan_checks.clone();
    plan_checks_v2.insert(
        "integrity",
        json!({"phase":"goal_final","checker_ref":"article-integrity@2","targets":["article","analysis","plan","corpus1","corpus2"]}),
    );
    let goal = json!({"kind":"goal","pointer":"/goal"});
    let mut nodes = BTreeMap::new();
    nodes.insert(
        "scope",
        template_node("article-scope", &[], json!({"question":goal})),
    );
    nodes.insert(
        "collect",
        template_node(
            "article-collect",
            &["scope"],
            if native {
                json!({"plan":from("scope","plan"),"discoveries":from("scope","discoveries")})
            } else {
                json!({"plan":from("scope","plan")})
            },
        ),
    );
    nodes.insert(
        "analyze",
        template_node(
            if native {
                "article-initial-analysis"
            } else {
                "article-analysis"
            },
            &["collect"],
            json!({"question":goal,"plan":from("scope","plan"),"corpus1":from("collect","corpus")}),
        ),
    );
    let mut supplement_inputs = json!({"plan":from("scope","plan"),"analysis":from("analyze","analysis"),"corpus":from("collect","corpus")});
    if native {
        supplement_inputs["discoveries"] = from("analyze", "discoveries");
    }
    nodes.insert(
        "supplement",
        template_node("article-collect", &["analyze"], supplement_inputs),
    );
    let analysis_inputs = json!({"question":goal,"plan":from("scope","plan"),"corpus1":from("collect","corpus"),"corpus2":from("supplement","corpus"),"analysis":from("analyze","analysis")});
    nodes.insert(
        "synthesize",
        template_node("article-analysis", &["supplement"], analysis_inputs.clone()),
    );
    let mut draft_inputs = analysis_inputs;
    draft_inputs["analysis"] = from("synthesize", "analysis");
    nodes.insert(
        "draft",
        template_node("article-draft", &["synthesize"], draft_inputs.clone()),
    );
    let review_inputs = json!({"draft":from("draft","report"),"plan":from("scope","plan"),"analysis":from("synthesize","analysis"),"corpus1":from("collect","corpus"),"corpus2":from("supplement","corpus")});
    nodes.insert(
        "review",
        template_node("article-review", &["draft"], review_inputs),
    );
    draft_inputs["draft"] = from("draft", "report");
    draft_inputs["review"] = from("review", "evaluation");
    nodes.insert(
        "revise",
        template_node("article-revise", &["review"], draft_inputs),
    );
    let outputs = json!({"plan":{"node_id":"scope","port":"plan"},"corpus1":{"node_id":"collect","port":"corpus"},"archive1":{"node_id":"collect","port":"archive"},"analysis_initial":{"node_id":"analyze","port":"analysis"},"corpus2":{"node_id":"supplement","port":"corpus"},"archive2":{"node_id":"supplement","port":"archive"},"analysis":{"node_id":"synthesize","port":"analysis"},"draft":{"node_id":"draft","port":"report"},"review":{"node_id":"review","port":"evaluation"},"article":{"node_id":"revise","port":"report"}});
    let mut nodes_v2 = nodes.clone();
    nodes_v2.get_mut("draft").expect("draft")["capabilities"] = json!(["article-draft@2"]);
    nodes_v2.get_mut("revise").expect("revise")["capabilities"] = json!(["article-revise@2"]);
    r.register_template(serde_json::from_value(json!({"id":"inquiry-article","version":"1","nodes":nodes.clone(),"outputs":outputs.clone(),"checks":plan_checks}))?)?;
    r.register_template(serde_json::from_value(json!({"id":"inquiry-article","version":"2","nodes":nodes_v2.clone(),"outputs":outputs,"checks":plan_checks_v2.clone()}))?)?;
    let mut profile_outputs = BTreeMap::new();
    for (alias, schema, cap) in [
        ("plan", "article-plan", "article-scope"),
        ("corpus1", "article-corpus", "article-collect"),
        ("corpus2", "article-corpus", "article-collect"),
        ("archive1", "article-archive", "article-collect"),
        ("archive2", "article-archive", "article-collect"),
        (
            "analysis_initial",
            "article-analysis",
            if native {
                "article-initial-analysis"
            } else {
                "article-analysis"
            },
        ),
        ("analysis", "article-analysis", "article-analysis"),
        ("draft", "article-report", "article-draft"),
        ("article", "article-report", "article-revise"),
        ("review", "_tl.evaluation-candidate@1", "article-review"),
    ] {
        profile_outputs.insert(
            alias,
            json!({"schema_ref":schema,"allowed_capabilities":[format!("{cap}@1")]}),
        );
    }
    let mut capabilities = [
        "article-scope@1",
        "article-collect@1",
        "article-analysis@1",
        "article-draft@1",
        "article-review@1",
        "article-revise@1",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    if native {
        capabilities.push("article-initial-analysis@1".into());
    }
    let profile_v1 = json!({"id":"inquiry-article","version":"1","goal_input_schema":"article-input","goal_selectors":{"/goal":"article-text"},"planner_entry_ref":"article-planner@1","capabilities":capabilities.clone(),"planning_input_schemas":["article-clarification"],"templates":["inquiry-article@1"],"outputs":profile_outputs,"final_outputs":["article"],"checks":requirements,"allowed_tools":tools()});
    let capabilities_v2 = capabilities
        .iter()
        .map(|id| match id.as_str() {
            "article-draft@1" => "article-draft@2".to_owned(),
            "article-revise@1" => "article-revise@2".to_owned(),
            other => other.to_owned(),
        })
        .collect::<Vec<_>>();
    let mut profile_v2 = profile_v1.clone();
    profile_v2["version"] = json!("2");
    profile_v2["templates"] = json!([TEMPLATE]);
    profile_v2["checks"] = json!(requirements_v2);
    profile_v2["capabilities"] = json!(capabilities_v2);
    profile_v2["outputs"]["draft"]["allowed_capabilities"] = json!(["article-draft@2"]);
    profile_v2["outputs"]["article"]["allowed_capabilities"] = json!(["article-revise@2"]);
    r.register_profile(serde_json::from_value(profile_v1)?)?;
    r.register_profile(serde_json::from_value(profile_v2.clone())?)?;
    let aligned = goal_alignment::register_profile(
        &mut r,
        native,
        profile_v2,
        nodes_v2,
        outputs,
        plan_checks_v2,
    )?;
    let receipt = r.validate_and_freeze(bindings)?;
    let options = OrchestrationOptions {
        grants: BTreeMap::from([(
            "local-readonly".into(),
            GoalGrant {
                profile_digests: vec![
                    receipt.profiles["inquiry-article@1"].clone(),
                    receipt.profiles[PROFILE].clone(),
                    receipt.profiles[ALIGNED_PROFILE].clone(),
                    receipt.profiles[EARLY_ALIGNED_PROFILE].clone(),
                    receipt.profiles[LEGACY_PREPARATION_PROFILE].clone(),
                    receipt.profiles[PREPARATION_PROFILE].clone(),
                ],
                capabilities: {
                    let mut granted = capabilities.clone();
                    granted.push("article-draft@2".into());
                    granted.push("article-revise@2".into());
                    granted.extend(aligned);
                    granted
                },
                tools: tools(),
                limits: limits(),
            },
        )]),
        limits: limits(),
        max_admitted_goals: 8,
        max_spec_bytes: 1_048_576,
        max_plan_bytes: 4_194_304,
        max_nodes: 32,
        max_edges: 128,
        max_workers_per_node: 2,
        max_json_candidate_bytes: 4_194_304,
    };
    Ok((r, options))
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use std::sync::Arc;
    use tokio_util::sync::CancellationToken;

    struct Idle;

    #[async_trait]
    impl Executor for Idle {
        fn enforces_json_candidate_limit(&self) -> bool {
            true
        }
        fn capabilities(&self) -> ExecutorCapabilities {
            ExecutorCapabilities::MANAGED
        }
        async fn execute(
            &self,
            _: Invocation,
            _: Arc<dyn ToolBridge>,
            _: CancellationToken,
        ) -> ExecutionOutcome {
            ExecutionOutcome::Cancelled
        }
    }

    fn registered(id: &str) -> (String, u64) {
        REGISTERED_STAGES.with(|slot| {
            slot.borrow()
                .iter()
                .rev()
                .find(|(stage, _, _)| stage == id)
                .map(|(_, instruction, ms)| (instruction.clone(), *ms))
                .unwrap_or_else(|| panic!("missing {id}"))
        })
    }

    #[test]
    fn opened_saved_comparison_is_registered_as_a_limit_without_raising_budgets() {
        REGISTERED_STAGES.with(|slot| slot.borrow_mut().clear());
        SEMANTIC_RULES.with(|slot| slot.borrow_mut().clear());
        let agent = Arc::new(Idle);
        let bindings = native_bindings(agent.clone(), agent.clone(), agent, "issue-36".into());
        registry(Path::new(env!("CARGO_MANIFEST_DIR")), &bindings).unwrap();

        let analysis_clause = opened_comparison_clause("article-analysis").unwrap();
        let (analysis, analysis_ms) = registered("article-analysis");
        assert!(analysis.contains(analysis_clause));
        assert!(analysis_clause.contains("opened saved comparison is evidence, not a gap"));
        assert!(analysis_clause.contains("capture after the question cutoff"));
        assert!(analysis_clause.contains("missing local measurement"));
        assert!(analysis_clause.contains(
            "license or version date absent from the saved pages is a limitation, not a decisive gap and not a search query"
        ));
        assert!(analysis_clause.contains("decision=ready with empty gaps"));
        assert!(
            analysis_clause.contains("Do not invent a license, a version date, or a measurement.")
        );
        assert!(!analysis_clause.contains("450000"));
        assert!(!analysis_clause.contains("1800000"));
        assert!(!analysis_clause.to_ascii_lowercase().contains("raise"));
        assert!(analysis.contains(&format!(
            "Synthesis may open {} distinct saved sources.",
            article::revise::SYNTHESIS_SOURCE_READS
        )));
        assert!(analysis.contains(article::revise::SYNTHESIS_SUBMIT));
        assert!(analysis.contains(
            "The read that reaches the distinct-source cap still returns its paragraphs"
        ));
        assert_eq!(article::revise::SYNTHESIS_SOURCE_READS, 16);
        assert_eq!(analysis_ms, 450_000);
        assert_eq!(limits().max_active_ms, 1_800_000);
        assert_eq!(limits().max_wall_ms, 1_800_000);

        let writing = opened_comparison_clause("article-draft").unwrap();
        assert_eq!(opened_comparison_clause("article-revise"), Some(writing));
        let (draft, draft_ms) = registered("article-draft");
        let (revise, revise_ms) = registered("article-revise");
        assert!(draft.contains(writing));
        assert!(revise.contains(writing));
        assert!(marked_sentence_clause().contains("25 words"));
        assert!(marked_sentence_clause().contains("do not paste the sentence"));
        assert!(!draft.contains(marked_sentence_clause()));
        assert!(!revise.contains(marked_sentence_clause()));
        assert!(
            registered("article-draft@2")
                .0
                .contains(marked_sentence_clause())
        );
        assert!(
            registered("article-revise@2")
                .0
                .contains(marked_sentence_clause())
        );
        assert!(
            !registered("article-analysis")
                .0
                .contains(marked_sentence_clause())
        );
        assert!(writing.contains("set answer_status=answered"));
        assert!(writing.contains("into limitations"));
        assert!(writing.contains("Do not invent those facts."));
        assert_eq!(draft_ms, 300_000);
        assert_eq!(revise_ms, 300_000);

        let review_clause = opened_comparison_clause("article-semantic").unwrap();
        let (semantic, semantic_ms) = registered("article-semantic");
        assert!(semantic.contains(review_clause));
        assert!(review_clause.contains(
            "Do not fail an article that states a comparison from an opened saved paragraph"
        ));
        assert!(review_clause.contains("Still fail a comparison the article did not state."));
        assert_eq!(semantic_ms, 240_000);
        let (initial, initial_ms) = registered("article-initial-analysis");
        assert!(!initial.contains("opened saved comparison is evidence"));
        assert!(initial.contains(article::discovery::INITIAL_ANALYSIS_SUBMIT));
        assert!(initial.contains("The read that reaches that cap still returns its paragraphs"));
        assert_eq!(article::discovery::INITIAL_ANALYSIS_SOURCE_READS, 8);
        assert_eq!(initial_ms, 300_000);

        let rules = SEMANTIC_RULES.with(|slot| slot.borrow().clone());
        let q1 = rules.iter().find(|rule| rule["id"] == "Q1").unwrap();
        assert_eq!(
            q1["pass_condition"],
            "Original question and every substantive required subquestion are answered, with honest supported limits; no substitution or deferred essential comparison."
        );
    }
    #[test]
    fn explicit_writing_budget_changes_only_writing_and_keeps_goal_limits() {
        let agent = Arc::new(Idle);
        let bindings =
            native_bindings(agent.clone(), agent.clone(), agent, "writing-budget".into());
        let (_, options) = registry_with_writing_budget(
            Path::new(env!("CARGO_MANIFEST_DIR")),
            &bindings,
            WritingBudget {
                draft_ms: 600_000,
                revise_ms: 450_000,
            },
        )
        .unwrap();
        assert_eq!(registered("article-draft@2").1, 600_000);
        assert_eq!(registered("article-revise@2").1, 450_000);
        assert_eq!(registered("article-initial-analysis").1, 300_000);
        assert_eq!(registered("article-analysis").1, 450_000);
        assert_eq!(registered("article-semantic").1, 240_000);
        assert_eq!(options.limits.max_wall_ms, 1_800_000);
        assert_eq!(options.limits.max_active_ms, 1_800_000);
    }
    #[test]
    fn explicit_synthesis_budget_keeps_native_initial_and_rejects_http() {
        for native in [false, true] {
            let agent = Arc::new(Idle);
            let host = if native {
                native_bindings(
                    agent.clone(),
                    agent.clone(),
                    agent,
                    "synthesis-budget".into(),
                )
            } else {
                bindings(agent, "synthesis-budget".into())
            };
            let result = registry_with_stage_budgets(
                Path::new(env!("CARGO_MANIFEST_DIR")),
                &host,
                WritingBudget::default(),
                Some(900_000),
            );
            if !native {
                assert!(result.is_err());
                continue;
            }
            let (_, options) = result.unwrap();
            assert_eq!(registered("article-analysis").1, 900_000);
            if native {
                assert_eq!(registered("article-initial-analysis").1, 300_000);
            }
            assert_eq!(registered("article-draft@2").1, 300_000);
            assert_eq!(registered("article-revise@2").1, 300_000);
            assert_eq!(registered("article-semantic").1, 240_000);
            assert_eq!(options.limits.max_wall_ms, 1_800_000);
        }
    }
}
