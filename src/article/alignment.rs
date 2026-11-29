//! The public research plan and final check share the same admitted goal basis.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use taskloop::*;

pub const SLOT: &str = "alignment";
pub const SCHEMA: &str = "article-goal-alignment";
pub const SKILL: &str = "inquiry-goal-alignment@1";
pub const NODE: &str = "align";
pub const PLAN_CHECK: &str = "goal_alignment";
pub const FINAL_CHECK: &str = "semantic";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResearchPurpose {
    TechnicalResearch,
    DecisionConsulting,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Alignment {
    pub purpose: ResearchPurpose,
    pub basis: GoalBasis,
    pub coverage: PlanCoverage,
}

fn absent(path: &str, reason: &str) -> Error {
    Error::new("plan_invalid", path, reason)
}

impl Alignment {
    pub fn from_proposal(proposal: &PlanProposal) -> Result<Self> {
        let Some(PlanInput::Literal { value }) = proposal
            .nodes
            .get(NODE)
            .and_then(|node| node.inputs.get(SLOT))
        else {
            return Err(absent(
                "/plan/align/alignment",
                "计划没有锁定可供研究和评价共同读取的目标依据",
            ));
        };
        Ok(serde_json::from_value(value.clone())?)
    }

    fn validate(input: &CheckInput) -> Result<()> {
        let CheckSubject::Proposal { proposal, .. } = &input.subject else {
            return Err(absent("/plan", "目标对齐检查需要确切提案"));
        };
        let alignment = Self::from_proposal(proposal)?;
        alignment.basis.validate_origins(input)?;
        if alignment
            .coverage
            .requirements
            .iter()
            .any(|row| row.output != "article")
        {
            return Err(absent(
                "/coverage/requirements/output",
                "每项必需研究结果都应由最终文章回答并接受独立评价",
            ));
        }
        let required = alignment
            .basis
            .requirements
            .iter()
            .map(|requirement| requirement.id.clone())
            .collect();
        alignment
            .coverage
            .validate(proposal, &required, &BTreeSet::from([FINAL_CHECK.into()]))?;
        Ok(())
    }
}

/// Copy the admitted literal without asking the writer to reserialize or restate it.
pub async fn publish(input: &Value, tools: &dyn ToolBridge) -> Result<()> {
    let value = input
        .get(SLOT)
        .ok_or_else(|| absent("/alignment", "无法读取锁定的目标依据"))?;
    tools
        .call("artifact.write", json!({"slot":SLOT,"value":value}))
        .await?;
    Ok(())
}

/// Check machine references before the Runtime can dispatch the research.
pub async fn check_plan(input: &Value, tools: &dyn ToolBridge) -> Result<()> {
    let input: CheckInput = serde_json::from_value(input.clone())?;
    let validation = Alignment::validate(&input);
    let (verdict, message, violations) = match validation {
        Ok(()) => (
            EvaluationVerdict::Pass,
            "目标要求均引用真实输入，工作、产物和必需检查均可定位".into(),
            vec![],
        ),
        Err(error) => (
            EvaluationVerdict::Fail,
            format!("{} · {}", error.path, error.message),
            vec![EvaluationViolation {
                code: error.code,
                subject: error.path,
                message: error.message,
            }],
        ),
    };
    let results = input
        .rules
        .rules
        .iter()
        .map(|rule| EvaluationItem {
            id: rule.id.clone(),
            verdict: verdict.clone(),
            message: message.clone(),
            evidence_refs: input.evidence_refs.clone(),
        })
        .collect();
    let candidate = EvaluationCandidate {
        protocol_version: 1,
        verdict,
        results,
        evidence_refs: input.evidence_refs,
        violations,
    };
    tools
        .call(
            "artifact.write",
            json!({"slot":"evaluation","value":candidate}),
        )
        .await?;
    Ok(())
}
