//! Registration of the Goal-aligned research method. The previous Profiles remain readable.
use super::*;

const PLAN_SEMANTICS: &str = "goal_alignment_semantics";
const PREPARATION_SEMANTICS: &str = "article-goal_alignment_semantics@2";
const RAPID_PREPARATION_SEMANTICS: &str = "article-goal_alignment_semantics@3";
const CHECK_EVIDENCE: &str = concat!(
    " In both candidate.evidence_refs and each results[].evidence_refs, copy only exact strings ",
    "from CheckInput.evidence_refs. That list is the complete allowlist. Put JSON paths, requirement IDs, ",
    "URLs and excerpt locations in results[].message, never in either evidence_refs list."
);

pub(super) fn register_resources(r: &mut OrchestrationRegistry, root: &Path) -> Result<()> {
    register_goal_clarification(r)?;
    register_plan_coverage(r)?;
    r.register_schema_file(
        alignment::SCHEMA,
        root,
        "resources/article/goal-alignment.json",
    )?;
    r.register_schema(
        "article-alignment-input",
        br#"{"type":"object","properties":{"alignment":{"$ref":"article-goal-alignment"}},"required":["alignment"],"additionalProperties":false}"#,
    )?;
    r.register_skill_root(
        alignment::SKILL,
        &root.join("skills/inquiry-goal-alignment"),
    )?;
    Ok(())
}

pub(super) fn method_stage(id: &str) -> bool {
    matches!(
        id,
        "article-planner"
            | "article-scope"
            | "article-analysis"
            | "article-initial-analysis"
            | "article-draft"
            | "article-revise"
            | "article-semantic"
    )
}

pub(super) fn register_method_entry(
    r: &mut OrchestrationRegistry,
    id: &str,
    mut method: EntryContract,
    mut budget: RunBudgetPolicy,
) -> Result<()> {
    method.skills.push(alignment::SKILL.into());
    match id {
        "article-planner" => {
            method.skills.push(GOAL_CLARIFICATION_SKILL.into());
            method.skills.push(PLAN_COVERAGE_SKILL.into());
            // This replaces the v1 instruction to copy only existing inputs.
            method.instruction = concat!(
                "Preserve the original Goal and recorded signal_facts. Use the registered Goal clarification and Inquiry method. ",
                "If a decisive ambiguity remains, return needs_input with article-clarification and a question explaining its consequence. ",
                "Otherwise copy the frozen Workflow: only the template's permitted entries, exact bindings, planned outputs and checks; ",
                "copy goal_spec_digest, profile_digest, template_digest, planning_mode=workflow and protocol_version=1. ",
                "Fill ONLY the declared align.inputs.alignment port with {kind:literal,value:{purpose,basis,coverage}}. ",
                "Use these exact JSON field names; do not translate keys, rename fields or add properties. ",
                "alignment.value={purpose:'technical_research'|'decision_consulting',basis:{audience:string|null,purpose:string|null,",
                "deliverables:string[],scope:string[],non_goals:string[],constraints:string[],requirements:[{id:string,result:string,",
                "completion:string,origins:[{kind:'original'}|{kind:'input',field:string}|{kind:'signal',signal_id:string}|",
                "{kind:'inference',basis:string}]}],assumptions:string[],unknowns:[{missing:string,impact:string}]},",
                "coverage:{selection_reason:string,requirements:[{requirement_id:string,work_nodes:string[],output:'article',check:'semantic'}]}}. ",
                "Include every key. Empty list is allowed for constraints, non_goals, assumptions and unknowns. ",
                "Scope, deliverables, requirements and origins cannot be empty. Cite scope/seed_urls only by their exact field names, ",
                "and accepted replies by their actual signal ID. Never invent a reply. ",
                "Map every basis requirement ID once, using only the work that materially supports the article. ",
                "Do not pre-decide what the sources will show. Apply planning_feedback to fix rejected proposals within the same goal. ",
                "Submit the PlannerResult to proposal through artifact.write. Never insert an extra node or ask for confirmation when input is sufficient."
            ).into();
        }
        "article-semantic" => {
            method.instruction.push_str(concat!(
                " For the aligned Profile, read CheckInput.subject.targets.alignment.value. ",
                "Independently check the original intent and every locked requirement against the exact current report. ",
                "For rule goal_alignment, report each requirement ID, where the analysis and article address it, relevant source evidence, ",
                "and the impact of any missing item. Cite the alignment, report and relevant source corpus artifact IDs from the allowlist. ",
                "For a missed requirement put its ID in the violation subject. Respect the separate standards for technical research and decision consulting."
            ));
            method.instruction.push_str(CHECK_EVIDENCE);
        }
        _ => {
            if id == "article-scope" {
                method.tools.push("artifact.read".into());
            }
            if matches!(id, "article-analysis" | "article-initial-analysis") {
                method.instruction.push_str(concat!(
                    " Every judgments item must include at least one actual saved-source evidence ID in support. ",
                    "Keep accepted user constraints, missing private evidence and unresolved outcomes in coverage, gaps or limitations. ",
                    "If there are no sourced judgments, return an empty judgments array and decision=need_input. ",
                    "Never use public documentation to stand in for missing private evidence."
                ));
            }
            if matches!(id, "article-draft" | "article-revise") {
                method.instruction.push_str(marked_sentence_clause());
                method.instruction.push_str(concat!(
                    " In report prose, identify saved source locations as the exact source_id ",
                    "followed by p and the saved zero-based coordinate, such as r1s1 p27. ",
                    "Use only coordinates present in the saved source. The reader converts these to ",
                    "clickable, one-based paragraph numbers. Do not print raw coordinates as bare paragraph numbers."
                ));
            }
            method.instruction.push_str(concat!(
                " Before producing the output, read the accepted alignment artifact with artifact.read. ",
                "Use its locked purpose, basis and requirement IDs. Keep requirements stable and distinguish them from conclusions. ",
                "Address every mandatory requirement and explicitly connect the relevant research, evidence and written finding to its ID. ",
                "For missing or contradictory evidence state which requirement is affected and the limit on the result."
            ));
        }
    }
    budget.policy_id = format!("{id}-goal-alignment-v3");
    r.register_entry(format!("{id}@3"), method, budget)
}

pub(super) fn register_work_capability(r: &mut OrchestrationRegistry, cap: Value) -> Result<()> {
    r.register_capability(serde_json::from_value(cap.clone())?)?;
    let mut aligned = capability_version(cap, "3");
    aligned["inputs"][alignment::SLOT] = port(alignment::SCHEMA, true);
    r.register_capability(serde_json::from_value(aligned)?)?;
    Ok(())
}

pub(super) fn register_review_capability(
    r: &mut OrchestrationRegistry,
    mut cap: Value,
) -> Result<()> {
    cap["version"] = json!("3");
    cap["inputs"][alignment::SLOT] = port(alignment::SCHEMA, true);
    cap["members"]["checker"]["entry_ref"] = json!("article-semantic@3");
    cap["evaluation"]["checker_ref"] = json!("article-semantic@3");
    cap["evaluation"]["target_ports"][alignment::SLOT] = json!(alignment::SLOT);
    r.register_capability(serde_json::from_value(cap)?)?;
    Ok(())
}

fn rule_set(r: &mut OrchestrationRegistry, id: &str, rules: Vec<Value>) -> Result<String> {
    r.register_rules(
        id,
        &serde_json::to_vec(&json!({
            "protocol_version":1,"id":id,"version":"1","rules":rules
        }))?,
    )
}

fn check_entry(
    r: &mut OrchestrationRegistry,
    id: &str,
    executor: &str,
    instruction: &str,
    ms: u64,
) -> Result<()> {
    let mut contract = entry(
        executor,
        instruction,
        "_tl.check-input@1",
        &["artifact.write"],
        &[("evaluation", "_tl.evaluation-candidate@1")],
        false,
    );
    if matches!(
        executor,
        "article.agent" | rapid_preparation::CHECK_EXECUTOR
    ) {
        contract.skills.push(alignment::SKILL.into());
        contract.instruction.push_str(CHECK_EVIDENCE);
    }
    r.register_entry(id, contract, policy(id, ms, 4))
}

pub(super) fn register_profile(
    r: &mut OrchestrationRegistry,
    native: bool,
    mut profile: Value,
    mut nodes: BTreeMap<&str, Value>,
    mut outputs: Value,
    mut checks: BTreeMap<&str, Value>,
) -> Result<Vec<String>> {
    r.register_entry(
        "article-align@1",
        entry(
            "article.alignment-publish",
            "Publish the exact locked research alignment.",
            "article-alignment-input",
            &["artifact.write"],
            &[(alignment::SLOT, alignment::SCHEMA)],
            false,
        ),
        policy("article-align", 10000, 2),
    )?;
    let mut align_cap = capability(
        "article-align",
        json!({
            "alignment":{"schema_ref":alignment::SCHEMA,"required":true,"source_policy":{"kind":"constant"}}
        }),
        json!({"alignment":{"schema_ref":alignment::SCHEMA}}),
        false,
    );
    align_cap["members"]["worker"]["input_bindings"][alignment::SLOT] =
        json!({"port":alignment::SLOT,"pointer":""});
    r.register_capability(serde_json::from_value(align_cap)?)?;

    let mut align_node = template_node("article-align", &[], json!({}));
    align_node["fillable_inputs"] = json!([alignment::SLOT]);
    nodes.insert(alignment::NODE, align_node);
    outputs[alignment::SLOT] = json!({"node_id":alignment::NODE,"port":alignment::SLOT});
    profile["outputs"][alignment::SLOT] =
        json!({"schema_ref":alignment::SCHEMA,"allowed_capabilities":["article-align@1"]});
    let mut capabilities = vec!["article-align@1".to_owned(), "article-collect@1".to_owned()];
    for (node, cap) in [
        ("scope", "article-scope"),
        (
            "analyze",
            if native {
                "article-initial-analysis"
            } else {
                "article-analysis"
            },
        ),
        ("synthesize", "article-analysis"),
        ("draft", "article-draft"),
        ("review", "article-review"),
        ("revise", "article-revise"),
    ] {
        let cap = format!("{cap}@3");
        let template = nodes.get_mut(node).expect("known research stage");
        template["capabilities"] = json!([cap]);
        template["inputs"][alignment::SLOT] = from(alignment::NODE, alignment::SLOT);
        template["depends_on"]
            .as_array_mut()
            .expect("typed template")
            .push(json!(alignment::NODE));
        if !capabilities.contains(&cap) {
            capabilities.push(cap.clone());
        }
        for (alias, output) in outputs.as_object().expect("typed outputs") {
            if output["node_id"] == node {
                profile["outputs"][alias]["allowed_capabilities"] = json!([cap]);
            }
        }
    }

    let final_rules: Vec<Value> = semantic_pass_conditions().iter().map(|(id,title,condition)|json!({
        "id":id,"instruction":format!("{title}: inspect actual article sections and saved source paragraphs."),
        "pass_condition":condition,"evidence_required":true
    })).chain([json!({
        "id":"goal_alignment",
        "instruction":"Compare each actual result with the exact locked requirement, research purpose, and saved evidence. Report the requirement ID and its location or gap.",
        "pass_condition":"Every required result meets its own completion conditions. Technical research stays within scope. A decision report supports the actual decision using alternatives, the user's constraints, and source-supported tradeoffs.",
        "evidence_required":true
    })]).collect();
    let digest = rule_set(r, "article-aligned-semantic", final_rules)?;
    r.register_checker(
        "article-semantic@3",
        CheckerContract {
            entry_ref: "article-semantic@3".into(),
            rules_ref: "article-aligned-semantic".into(),
            result_slot: "evaluation".into(),
            fresh_context: true,
            goal_input_fields: vec!["scope".into()],
        },
    )?;
    let requirements = profile["checks"]
        .as_array_mut()
        .expect("typed Profile checks");
    let final_check = requirements
        .iter_mut()
        .find(|item| item["id"] == alignment::FINAL_CHECK)
        .expect("existing final semantic check");
    final_check["checker_ref"] = json!("article-semantic@3");
    final_check["rules_digest"] = json!(digest);
    final_check["target_outputs"]
        .as_array_mut()
        .unwrap()
        .push(json!(alignment::SLOT));
    checks.insert(alignment::FINAL_CHECK, json!({
        "phase":"goal_final","checker_ref":"article-semantic@3","targets":final_check["target_outputs"]
    }));

    for (id, executor, instruction, time, condition) in [
        (
            alignment::PLAN_CHECK,
            "article.alignment-check",
            "Verify required goal origins and that each mapping refers to actual proposal work, output and required check.",
            10000,
            "Every required origin, work node, output and mandatory check is valid.",
        ),
        (
            PLAN_SEMANTICS,
            "article.agent",
            concat!(
                "Compare the original goal, goal_inputs.scope, goal_inputs.seed_urls and runtime planning signals with the proposed alignment literal. ",
                "Use only real user facts, resolve conflicts explicitly, and reject an unapproved new objective, omitted requirement, ",
                "or work that pre-chooses the research conclusion. Check whether the planned evidence could meet each requirement. ",
                "Return one result per supplied rule. Explain the judgment in the result message with the relevant requirement IDs and original user facts."
            ),
            90000,
            "The proposed goal is faithful to the original user intent and the planned work can satisfy all required outcomes.",
        ),
    ] {
        let entry_ref = format!("article-{id}@1");
        let rules_ref = format!("article-{id}");
        check_entry(r, &entry_ref, executor, instruction, time)?;
        let digest = rule_set(
            r,
            &rules_ref,
            vec![json!({
                "id":id,"instruction":instruction,"pass_condition":condition,"evidence_required":true
            })],
        )?;
        let checker = CheckerContract {
            entry_ref: entry_ref.clone(),
            rules_ref,
            result_slot: "evaluation".into(),
            fresh_context: true,
            goal_input_fields: vec![
                "scope".into(),
                "seed_urls".into(),
                CHECK_PLANNING_SIGNALS.into(),
            ],
        };
        r.register_checker(&entry_ref, checker.clone())?;
        if id == PLAN_SEMANTICS {
            // Three clarification attempts still share the fixed 9-minute planning deadline.
            check_entry(r, PREPARATION_SEMANTICS, executor, instruction, 180_000)?;
            r.register_checker(
                PREPARATION_SEMANTICS,
                CheckerContract {
                    entry_ref: PREPARATION_SEMANTICS.into(),
                    ..checker.clone()
                },
            )?;
            check_entry(
                r,
                RAPID_PREPARATION_SEMANTICS,
                rapid_preparation::CHECK_EXECUTOR,
                instruction,
                180_000,
            )?;
            r.register_checker(
                RAPID_PREPARATION_SEMANTICS,
                CheckerContract {
                    entry_ref: RAPID_PREPARATION_SEMANTICS.into(),
                    ..checker
                },
            )?;
        }
        requirements.push(json!({
            "id":id,"phase":"plan","checker_ref":entry_ref,"rules_digest":digest,"target_outputs":[],"required":true
        }));
    }
    profile["version"] = json!("3");
    profile["planner_entry_ref"] = json!("article-planner@3");
    profile["templates"] = json!([ALIGNED_PROFILE]);
    profile["capabilities"] = json!(capabilities);
    let template = json!({
        "id":"inquiry-article","version":"3","nodes":nodes,"outputs":outputs,"checks":checks
    });
    r.register_template(serde_json::from_value(template.clone())?)?;
    r.register_profile(serde_json::from_value(profile.clone())?)?;
    r.register_entry(
        early_planner::ENTRY,
        entry(
            early_planner::EXECUTOR,
            early_planner::INSTRUCTION,
            "article-planner-input",
            &["artifact.write"],
            &[("proposal", "_tl.planner-result@1")],
            false,
        ),
        policy("early-planner", 180_000, 8),
    )?;
    profile["version"] = json!("4");
    profile["planner_entry_ref"] = json!(early_planner::ENTRY);
    r.register_profile(serde_json::from_value(profile.clone())?)?;
    register_preparation(r, profile, template)?;
    capabilities.push("article-approve@1".into());
    Ok(capabilities)
}

fn register_preparation(
    r: &mut OrchestrationRegistry,
    mut profile: Value,
    mut template: Value,
) -> Result<()> {
    r.register_entry(
        early_planner::PREPARATION_ENTRY,
        entry(
            early_planner::PREPARATION_EXECUTOR,
            early_planner::PREPARATION_INSTRUCTION,
            "article-planner-input",
            &["artifact.write"],
            &[("proposal", "_tl.planner-result@1")],
            false,
        ),
        policy("preparation-planner", 180_000, 8),
    )?;
    // TaskLoop's input node owns the waiting state and the once-only signal.
    r.register_schema(
        "article-plan-approval",
        br#"{"type":"object","properties":{"plan_digest":{"type":"string","pattern":"^[a-f0-9]{64}$"}},"required":["plan_digest"],"additionalProperties":false}"#,
    )?;
    r.register_capability(serde_json::from_value(json!({
        "protocol_version":1,"id":"article-approve","version":"1","kind":"input",
        "inputs":{},"outputs":{"value":{"schema_ref":"article-plan-approval"}},
        "gate":"_tl.schema@1","max_rule_check_ms":2000,
        "signal_schema_ref":"article-plan-approval","max_wait_ms":540000
    }))?)?;
    let nodes = template["nodes"].as_object_mut().expect("typed template");
    for (id, node) in nodes.iter_mut() {
        if id != alignment::NODE {
            node["depends_on"]
                .as_array_mut()
                .expect("typed dependencies")
                .push(json!(APPROVAL_NODE));
        }
    }
    nodes.insert(
        APPROVAL_NODE.into(),
        template_node("article-approve", &[alignment::NODE], json!({})),
    );
    template["version"] = json!("5");
    profile["version"] = json!("5");
    profile["planner_entry_ref"] = json!(early_planner::PREPARATION_ENTRY);
    let semantics = profile["checks"]
        .as_array_mut()
        .expect("typed checks")
        .iter_mut()
        .find(|check| check["id"] == PLAN_SEMANTICS)
        .expect("semantic plan check");
    semantics["checker_ref"] = json!(PREPARATION_SEMANTICS);
    profile["templates"] = json!([LEGACY_PREPARATION_PROFILE]);
    profile["capabilities"]
        .as_array_mut()
        .expect("typed capabilities")
        .push(json!("article-approve@1"));
    r.register_template(serde_json::from_value(template.clone())?)?;
    r.register_profile(serde_json::from_value(profile.clone())?)?;

    r.register_entry(
        early_planner::RAPID_PREPARATION_ENTRY,
        entry(
            early_planner::RAPID_PREPARATION_EXECUTOR,
            early_planner::PREPARATION_INSTRUCTION,
            "article-planner-input",
            &["artifact.write"],
            &[("proposal", "_tl.planner-result@1")],
            false,
        ),
        policy("rapid-preparation-planner", 180_000, 8),
    )?;
    template["version"] = json!("6");
    profile["version"] = json!("6");
    profile["templates"] = json!([PREPARATION_PROFILE]);
    profile["planner_entry_ref"] = json!(early_planner::RAPID_PREPARATION_ENTRY);
    let semantics = profile["checks"]
        .as_array_mut()
        .expect("typed checks")
        .iter_mut()
        .find(|check| check["id"] == PLAN_SEMANTICS)
        .expect("semantic plan check");
    semantics["checker_ref"] = json!(RAPID_PREPARATION_SEMANTICS);
    r.register_template(serde_json::from_value(template)?)?;
    r.register_profile(serde_json::from_value(profile)?)?;
    Ok(())
}
