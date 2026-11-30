//! Controlled public Goal paths. These tests do not prove real article quality.
use async_trait::async_trait;
use inquiry::{
    article::{self, Citation, Corpus, Report, Source},
    orchestration,
};
use serde_json::{Value, json};
use std::{path::Path, sync::Arc, time::Duration};
use taskloop::*;
use tokio_util::sync::CancellationToken;

struct Agent {
    final_verdict: &'static str,
}
fn package(round: u8) -> Corpus {
    let paragraphs =
        vec!["A saved official statement with a real mechanism and limitation.".to_owned()];
    Corpus {
        version: 1,
        round,
        sources: if round == 1 {
            vec![Source {
                source_id: "r1s1".into(),
                origin: "user-input".into(),
                fact: json!({"usable":true,"final_url":"https://example.com/official","requested_url":"https://example.com/official","title":"Controlled source (synthetic)","reason":"Controlled saved paragraph, not real research","captured_at":"2026-11-12T17:00:00Z","fetch_status":"captured","http_status":200,"truncated":false,"normalized_sha256":inquiry::domain::hash(&serde_json::to_vec(&paragraphs).unwrap())}),
                paragraphs,
            }]
        } else {
            vec![]
        },
        searches: vec![],
        limitations: vec![],
    }
}
fn artifact(value: &Value) -> ArtifactData {
    let bytes = serde_json::to_vec(value).unwrap();
    ArtifactData {
        reference: ArtifactRef {
            id: "saved".into(),
            sha256: inquiry::domain::hash(&bytes),
            slot: "corpus".into(),
            state_id: "collect".into(),
            visit: 1,
        },
        bytes: bytes.into(),
    }
}
fn report_and_analysis(a: &ArtifactData) -> (Report, Value) {
    let citation = Citation {
        artifact_id: a.reference.id.clone(),
        sha256: a.reference.sha256.clone(),
        source_id: "r1s1".into(),
        paragraph: 0,
        quote: "official statement".into(),
    };
    let mut evidence = serde_json::to_value(&citation).unwrap();
    evidence["id"] = json!("e1");
    (
        Report {
            answer_status: "answered".into(),
            conclusion:
                "## Mechanism\nA saved official statement with a real mechanism and limitation [1].\n## Limits\nConditional conclusion.".into(),
            citations: vec![citation],
            limitations: vec![],
        },
        json!({"evidence":[evidence],"judgments":[{"text":"Supported judgment","support":["e1"],"counter":[],"limitations":[]}],"decision":"ready","gaps":[],"coverage":[{"question":"Mechanism","status":"answered","conclusion":"A supported mechanism","evidence_ids":["e1"]}],"search_queries":[]}),
    )
}
#[test]
fn exact_source_versions_and_analysis_lineage_are_required() {
    let a = artifact(&serde_json::to_value(package(1)).unwrap());
    let (report, analysis) = report_and_analysis(&a);
    article::check_report(&report, &analysis, std::slice::from_ref(&a), false).unwrap();
    for kind in [
        "version",
        "source",
        "paragraph",
        "quote",
        "lineage",
        "coverage",
        "gap",
        "decision",
        "unsupported",
    ] {
        let mut r = report.clone();
        let mut an = analysis.clone();
        match kind {
            "version" => r.citations[0].sha256 = "0".repeat(64),
            "source" => r.citations[0].source_id = "r1s9".into(),
            "paragraph" => r.citations[0].paragraph = 7,
            "quote" => r.citations[0].quote = "invented".into(),
            "lineage" => an["judgments"][0]["support"] = json!(["unknown"]),
            "coverage" => an["coverage"][0]["evidence_ids"] = json!(["unknown"]),
            "gap" => an["gaps"] = json!(["Unanswered decisive comparison"]),
            "decision" => an["decision"] = json!("need_input"),
            _ => r.answer_status = "insufficient_evidence".into(),
        }
        assert!(
            article::check_report(&r, &an, std::slice::from_ref(&a), false).is_err(),
            "{kind}"
        );
    }
}
#[test]
fn claim_marker_preserves_source_spacing_before_sentence_punctuation() {
    let paragraph = "Create interactive dashboards in Workshop .";
    for line in [
        "> Create interactive dashboards in Workshop . [15]",
        "Create interactive dashboards in Workshop . [15][16]",
        "Create interactive dashboards in Workshop [15][16] .",
    ] {
        assert!(
            article::paragraph_states_marked_claims(
                line,
                "[15]",
                "interactive dashboards",
                paragraph,
            ),
            "{line}"
        );
    }
    assert!(article::paragraph_states_marked_claims(
        "Create interactive dashboards in Workshop [15] .",
        "[15]",
        "interactive dashboards",
        "Create interactive dashboards in Workshop.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "Create interactive dashboards without Workshop . [15]",
        "[15]",
        "interactive dashboards",
        paragraph,
    ));
}
#[test]
fn claim_marker_fails_when_the_paragraph_states_a_different_fact() {
    let saved = artifact(&serde_json::to_value(package(1)).unwrap());
    let (mut report, mut analysis) = report_and_analysis(&saved);
    let paragraph = "A saved official statement with a real mechanism and limitation.";
    let quote = report.citations[0].quote.clone();
    assert!(paragraph.contains(&quote));
    assert!(article::paragraph_states_marked_claims(
        &report.conclusion,
        "[1]",
        &quote,
        paragraph,
    ));
    article::check_report(&report, &analysis, std::slice::from_ref(&saved), false).unwrap();
    article::check_claim_sentences(&report, std::slice::from_ref(&saved)).unwrap();
    report.conclusion =
        "## Mechanism\nSubmit stores the action in the scenario [1].\n## Limits\nConditional conclusion."
            .into();
    assert!(paragraph.contains(&quote));
    assert!(!article::paragraph_states_marked_claims(
        &report.conclusion,
        "[1]",
        &quote,
        paragraph,
    ));
    article::check_report(&report, &analysis, std::slice::from_ref(&saved), false).unwrap();
    assert!(article::check_claim_sentences(&report, std::slice::from_ref(&saved)).is_err());
    let stated = "A saved official statement with a real mechanism and limitation";
    for conclusion in [
        format!("{stated} [1][2]."),
        "A saved **official statement** with a real mechanism and limitation [1].".to_string(),
    ] {
        assert!(
            article::paragraph_states_marked_claims(&conclusion, "[1]", &quote, paragraph),
            "{conclusion}"
        );
    }
    assert!(article::paragraph_states_marked_claims(
        &format!("{stated} [1][2]."),
        "[2]",
        &quote,
        paragraph,
    ));
    assert!(!article::paragraph_states_marked_claims(
        &format!("{stated} [10]."),
        "[1]",
        &quote,
        paragraph,
    ));
    assert!(!article::paragraph_states_marked_claims(
        "The official statement proves there is no limitation [1].",
        "[1]",
        &quote,
        paragraph,
    ));
    assert!(article::paragraph_states_marked_claims(
        &format!("{paragraph} [1]"),
        "[1]",
        &quote,
        paragraph,
    ));
    assert!(article::paragraph_states_marked_claims(
        &format!("{paragraph} [1] Next sentence."),
        "[1]",
        &quote,
        paragraph,
    ));
    assert!(article::paragraph_states_marked_claims(
        &format!("- {stated} [1]."),
        "[1]",
        &quote,
        paragraph,
    ));
    assert!(article::paragraph_states_marked_claims(
        "A saved [official statement](https://example.com/official) with a real mechanism and limitation [1].",
        "[1]",
        &quote,
        paragraph,
    ));
    assert!(!article::paragraph_states_marked_claims(
        "Treatment X is effective [1].",
        "[1]",
        "Treatment X",
        "The study did not conclude that Treatment X is effective.",
    ));
    assert!(article::paragraph_states_marked_claims(
        &format!("{paragraph}[1]"),
        "[1]",
        &quote,
        paragraph,
    ));
    assert!(article::paragraph_states_marked_claims(
        "Prior work [12] showed X [1].",
        "[1]",
        "showed X",
        "Prior work [12] showed X.",
    ));
    report.conclusion =
        "A saved official\nstatement with a real mechanism and limitation [1].".into();
    assert!(article::paragraph_states_marked_claims(
        &report.conclusion,
        "[1]",
        &quote,
        paragraph,
    ));
    article::check_claim_sentences(&report, std::slice::from_ref(&saved)).unwrap();
    assert!(article::paragraph_states_marked_claims(
        &format!("- {stated}\n  [1]."),
        "[1]",
        &quote,
        paragraph,
    ));
    assert!(article::paragraph_states_marked_claims(
        &format!("{stated} [1]."),
        "[1]",
        "real mechanism",
        "A saved official\nstatement with a real mechanism and limitation.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "A saved official\n\nstatement [1].",
        "[1]",
        &quote,
        paragraph,
    ));
    assert!(article::paragraph_states_marked_claims(
        &format!("## Mechanism\n{stated} [1]."),
        "[1]",
        &quote,
        paragraph,
    ));
    assert!(!article::paragraph_states_marked_claims(
        "U.K. policy is restricted [1].",
        "[1]",
        "policy",
        "U.S. policy is restricted.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "U.S. policy is restricted [1].",
        "[1]",
        "policy",
        "U.S. policy is restricted.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "U.K. Government policy is restricted [1].",
        "[1]",
        "policy",
        "U.S. Government policy is restricted.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "U.K. Government policy is restricted [1].",
        "[1]",
        "policy",
        "U.K. Government policy is restricted.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "U.S. Government policy is restricted [1].",
        "[1]",
        "policy",
        "U.S. Government policy is restricted.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "The U.K. Government policy is restricted [1].",
        "[1]",
        "policy",
        "The U.S. Government policy is restricted.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "Officials said the U.K. Government is restricted [1].",
        "[1]",
        "restricted",
        "Officials said the U.S. Government is restricted.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Officials said the U.S. Government is restricted [1].",
        "[1]",
        "restricted",
        "Officials said the U.S. Government is restricted.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "The policy changed [1].",
        "[1]",
        "policy",
        "We operate in the U.S. The policy changed.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "The policy changed [1].",
        "[1]",
        "policy",
        "U.S. The policy changed.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "The result is significant! [1]",
        "[1]",
        "significant",
        "The result is significant!",
    ));
    assert!(article::paragraph_states_marked_claims(
        "The result is significant? [1]",
        "[1]",
        "significant",
        "The result is significant?",
    ));
    assert!(article::paragraph_states_marked_claims(
        "The result is *significant* [1].",
        "[1]",
        "significant",
        "The result is significant.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "The result is _significant_ [1].",
        "[1]",
        "significant",
        "The result is significant.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "The file_name is saved [1].",
        "[1]",
        "file_name",
        "The file_name is saved.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "Prof. Smith found it [1].",
        "[1]",
        "found",
        "Dr. Smith found it.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Dr. Smith found it [1].",
        "[1]",
        "found",
        "Dr. Smith found it.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "Other Inc. reported a loss [1].",
        "[1]",
        "reported",
        "Acme Inc. reported a loss.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Acme Inc. reported a loss [1].",
        "[1]",
        "reported",
        "Acme Inc. reported a loss.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Revenue rose [1].",
        "[1]",
        "Revenue",
        "Acme Inc. Revenue rose.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "Costs rose [1].",
        "[1]",
        "rose",
        "Acme Inc. Revenue rose.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Customers responded [1].",
        "[1]",
        "responded",
        "Acme Inc. Customers responded.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Customers adopted it [1].",
        "[1]",
        "adopted",
        "We operate in the U.S. Customers adopted it.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "Clients adopted it [1].",
        "[1]",
        "adopted",
        "We operate in the U.S. Customers adopted it.",
    ));
    for suffix in ["Ltd", "Co", "Corp", "Plc"] {
        assert!(
            !article::paragraph_states_marked_claims(
                &format!("Other {suffix}. reported a loss [1]."),
                "[1]",
                "reported",
                &format!("Acme {suffix}. reported a loss."),
            ),
            "{suffix}"
        );
    }
    assert!(article::paragraph_states_marked_claims(
        "| --- |\n| The system stores events. [1] |",
        "[1]",
        "stores",
        "The system stores events.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "The system [1] stores events.",
        "[1]",
        "stores",
        "The system stores events.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Prior work [1] showed X [1].",
        "[1]",
        "showed",
        "Prior work [1] showed X.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "2 shows a decrease [1].",
        "[1]",
        "decrease",
        "Eq. 2 shows a decrease.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Eq. 2 shows a decrease [1].",
        "[1]",
        "decrease",
        "Eq. 2 shows a decrease.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "完整主张。\n\n[1]",
        "[1]",
        "主张",
        "完整主张。",
    ));
    assert!(article::paragraph_states_marked_claims(
        "完整主张。\n[1]",
        "[1]",
        "主张",
        "完整主张。",
    ));
    assert!(article::paragraph_states_marked_claims(
        "This is true. [1] Next sentence.",
        "[1]",
        "true",
        "This is true. Next sentence.",
    ));
    for paragraph in [
        "Released in 2024. It works.",
        "This uses an API. It works.",
        "This is v2. It works.",
        "Pick it up. It works.",
        "This is normal. It works.",
    ] {
        assert!(
            article::paragraph_states_marked_claims("It works [1].", "[1]", "works", paragraph),
            "{paragraph}"
        );
    }
    assert!(!article::paragraph_states_marked_claims(
        "Smith found it [1].",
        "[1]",
        "found",
        "Dr. Smith found it.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "Smith found it [1].",
        "[1]",
        "found",
        "Prof. Smith found it.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "2024 was stronger [1].",
        "[1]",
        "stronger",
        "Revenue grew. 2024 was stronger.",
    ));
    for paragraph in [
        "The launch was in May. Sales rose.",
        "The launch used Rust. Sales rose.",
        "The buyer was Acme. Sales rose.",
    ] {
        assert!(
            article::paragraph_states_marked_claims("Sales rose [1].", "[1]", "Sales", paragraph),
            "{paragraph}"
        );
    }
    assert!(article::paragraph_states_marked_claims(
        "## The system stores events [1].",
        "[1]",
        "stores",
        "The system stores events.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "> The system stores events [1].",
        "[1]",
        "stores",
        "The system stores events.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "0 improves performance [1].",
        "[1]",
        "improves",
        "Version 2.0 improves performance.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Version 2.0 improves performance [1].",
        "[1]",
        "improves",
        "Version 2.0 improves performance.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Dr. [1] Smith found it.",
        "[1]",
        "found",
        "Dr. Smith found it.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "eBay grew [1].",
        "[1]",
        "grew",
        "First sentence. eBay grew.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "#Growth accelerated [1].",
        "[1]",
        "accelerated",
        "Growth accelerated.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "## Growth accelerated [1].",
        "[1]",
        "accelerated",
        "Growth accelerated.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "研究称“完全无效。” [1]",
        "[1]",
        "研究称",
        "研究称“该方法有效。”",
    ));
    assert!(article::paragraph_states_marked_claims(
        "研究称“该方法有效。” [1]",
        "[1]",
        "研究称",
        "研究称“该方法有效。”",
    ));
    assert!(article::paragraph_states_marked_claims(
        "[Rust](https://example.com/Rust_(language)) is fast [1].",
        "[1]",
        "fast",
        "Rust is fast.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "First sentence. **Second sentence** [1].",
        "[1]",
        "Second",
        "First sentence. Second sentence.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "First sentence. école grew [1].",
        "[1]",
        "grew",
        "First sentence. école grew.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "> A whole sentence\n> continued [1].",
        "[1]",
        "continued",
        "A whole sentence continued.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "He said \"It works.\" [1]",
        "[1]",
        "works",
        "He said \"It works.\" Next sentence.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "> 主张。\n>\n> [1]",
        "[1]",
        "主张",
        "主张。",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Use a | b [1].",
        "[1]",
        "Use",
        "Use a | b.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Run `cmd` now [1].",
        "[1]",
        "cmd",
        "Run cmd now.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "See [docs](https://example.com/query?x=1) now [1].",
        "[1]",
        "docs",
        "See docs now.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "| 项 | 主张 |\n| --- | --- |\n| 前缀 | Unsupported prefix \\| Exact tail [1]. |",
        "[1]",
        "Exact",
        "Exact tail.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "| 项 | 主张 |\n| --- | --- |\n| 前缀 | Unsupported prefix \\| Exact tail [1]. |",
        "[1]",
        "Exact",
        "Unsupported prefix | Exact tail.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "The result is 2 * 3 [1].",
        "[1]",
        "result",
        "The result is 2 3.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "The result is 2 * 3 [1].",
        "[1]",
        "result",
        "The result is 2 * 3.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Use `items[1]` in the query. Exact source sentence [1].",
        "[1]",
        "Exact",
        "Exact source sentence.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "Use `items[1]` in the query [1].",
        "[1]",
        "query",
        "Use items in the query.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Use `items[1]` in the query [1].",
        "[1]",
        "items",
        "Use items[1] in the query.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "See [section](https://example.test/[1]) for details. Exact source sentence [1].",
        "[1]",
        "Exact",
        "Exact source sentence.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "The field is foo_bar_baz [1].",
        "[1]",
        "field",
        "The field is foobarbaz.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "The field is foo_bar_baz [1].",
        "[1]",
        "field",
        "The field is foo_bar_baz.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "Unsupported prefix | middle | Exact tail [1].",
        "[1]",
        "Exact",
        "Exact tail.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Unsupported prefix | middle | Exact tail [1].",
        "[1]",
        "Exact",
        "Unsupported prefix | middle | Exact tail.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Sales rose [1].",
        "[1]",
        "Sales",
        "We operate in the U.S. Sales rose.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "policy is restricted [1].",
        "[1]",
        "policy",
        "U.S. policy is restricted.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "A. Smith found it [1].",
        "[1]",
        "found",
        "A. Smith found it.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Results improved [1].",
        "[1]",
        "improved",
        "Plan A. Results improved.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "Smith found it [1].",
        "[1]",
        "found",
        "Meet A. Smith found it.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Meet A. Smith found it [1].",
        "[1]",
        "found",
        "Meet A. Smith found it.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Exact source\n#hashtag continues [1].",
        "[1]",
        "hashtag",
        "Exact source #hashtag continues.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "A. B. Smith found it [1].",
        "[1]",
        "found",
        "A. B. Smith found it.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "B. Smith found it [1].",
        "[1]",
        "found",
        "A. B. Smith found it.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "Smith found it [1].",
        "[1]",
        "found",
        "A. Smith found it.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "名称 | 主张\n--- | ---\n其它 | Exact sentence [1].",
        "[1]",
        "Exact",
        "Exact sentence.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "名称 | 主张\n--- | ---\n其它 | Exact sentence [1].",
        "[1]",
        "Exact",
        "其它 | Exact sentence.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "其它 | Exact sentence [1].",
        "[1]",
        "Exact",
        "Exact sentence.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "Use `*x*` now [1].",
        "[1]",
        "now",
        "Use *x* now.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "Use `*x*` now [1].",
        "[1]",
        "now",
        "Use x now.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "He said \"It works. [1]\"",
        "[1]",
        "works",
        "He said \"It works.\"",
    ));
    assert!(article::paragraph_states_marked_claims(
        "He said \"It works. [1]\" Next sentence.",
        "[1]",
        "works",
        "He said \"It works.\" Next sentence.",
    ));
    assert!(!article::paragraph_states_marked_claims(
        "He said \"It fails. [1]\"",
        "[1]",
        "works",
        "He said \"It works.\"",
    ));
    assert!(article::paragraph_states_marked_claims(
        "The result (see note [1]).",
        "[1]",
        "note",
        "The result (see note).",
    ));
    assert!(article::paragraph_states_marked_claims(
        "**First sentence.** Second sentence [1].",
        "[1]",
        "Second",
        "First sentence. Second sentence.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "*First sentence.* Second sentence [1].",
        "[1]",
        "Second",
        "First sentence. Second sentence.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "_First sentence._ Second sentence [1].",
        "[1]",
        "Second",
        "First sentence. Second sentence.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "**U.S.** Government policy is restricted [1].",
        "[1]",
        "policy",
        "U.S. Government policy is restricted.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "We operate in the **U.S.** Sales rose [1].",
        "[1]",
        "rose",
        "We operate in the U.S. Sales rose.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "[First sentence.](https://example.com) Second sentence [1].",
        "[1]",
        "Second",
        "First sentence. Second sentence.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "[First sentence.](https://example.com) [1]",
        "[1]",
        "First",
        "First sentence.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "See [Rust](https://example.com/a.b) is fast [1].",
        "[1]",
        "fast",
        "See Rust is fast.",
    ));
    let mut padded = report.clone();
    padded.conclusion = format!("{paragraph} [1]. Fabricated claim [01].");
    assert!(article::paragraph_states_marked_claims(
        &padded.conclusion,
        "[1]",
        &quote,
        paragraph,
    ));
    assert!(article::check_claim_sentences(&padded, std::slice::from_ref(&saved)).is_err());
    assert!(
        article::check_report(&padded, &analysis, std::slice::from_ref(&saved), false).is_err()
    );
    padded.conclusion = format!("{paragraph} [1]. See the [note].");
    assert!(article::check_claim_sentences(&padded, std::slice::from_ref(&saved)).is_ok());
    assert!(article::check_report(&padded, &analysis, std::slice::from_ref(&saved), false).is_ok());
    assert!(article::paragraph_states_marked_claims(
        "| 存储 | 其它 |\n| --- | --- |\n| The system stores events. [1] | 未引用 |",
        "[1]",
        "stores",
        "The system stores events.",
    ));
    assert!(article::paragraph_states_marked_claims(
        "| 项 | 主张 |\n| --- | --- |\n| 存储 | The system stores events. [1] |",
        "[1]",
        "stores",
        "The system stores events.",
    ));
    let mut second = report.citations[0].clone();
    second.quote = "real mechanism".into();
    report.citations.push(second.clone());
    report.conclusion =
        format!("## Mechanism\n{stated} [1][2].\n## Limits\nConditional conclusion.");
    let mut evidence = serde_json::to_value(&second).unwrap();
    evidence["id"] = json!("e2");
    analysis["evidence"].as_array_mut().unwrap().push(evidence);
    article::check_report(&report, &analysis, std::slice::from_ref(&saved), false).unwrap();
    article::check_claim_sentences(&report, std::slice::from_ref(&saved)).unwrap();
}
#[test]
fn copied_sentence_counts_toward_the_quote_budget() {
    fn fixture(
        paragraph: &str,
        quotes: &[&str],
        conclusion: &str,
    ) -> (ArtifactData, Report, Value) {
        let paragraphs = vec![paragraph.to_owned()];
        let corpus = Corpus {
            version: 1,
            round: 1,
            sources: vec![Source {
                source_id: "r1s1".into(),
                origin: "user-input".into(),
                fact: json!({
                    "usable": true,
                    "final_url": "https://example.com/official",
                    "requested_url": "https://example.com/official",
                    "title": "Controlled source (synthetic)",
                    "reason": "Controlled saved paragraph, not real research",
                    "captured_at": "2026-11-12T17:00:00Z",
                    "fetch_status": "captured",
                    "http_status": 200,
                    "truncated": false,
                    "normalized_sha256": inquiry::domain::hash(&serde_json::to_vec(&paragraphs).unwrap())
                }),
                paragraphs,
            }],
            searches: vec![],
            limitations: vec![],
        };
        let saved = artifact(&serde_json::to_value(&corpus).unwrap());
        let citations: Vec<Citation> = quotes
            .iter()
            .map(|quote| Citation {
                artifact_id: saved.reference.id.clone(),
                sha256: saved.reference.sha256.clone(),
                source_id: "r1s1".into(),
                paragraph: 0,
                quote: (*quote).to_owned(),
            })
            .collect();
        let evidence: Vec<_> = citations
            .iter()
            .enumerate()
            .map(|(index, citation)| {
                let mut item = serde_json::to_value(citation).unwrap();
                item["id"] = json!(format!("e{}", index + 1));
                item
            })
            .collect();
        let ids: Vec<_> = (1..=citations.len()).map(|n| format!("e{n}")).collect();
        let report = Report {
            answer_status: "answered".into(),
            conclusion: conclusion.to_owned(),
            citations,
            limitations: vec![],
        };
        let analysis = json!({
            "evidence": evidence,
            "judgments": [{"text": "Supported judgment", "support": ids, "counter": [], "limitations": []}],
            "decision": "ready",
            "gaps": [],
            "coverage": [{"question": "Mechanism", "status": "answered", "conclusion": "A supported mechanism", "evidence_ids": ids}],
            "search_queries": []
        });
        (saved, report, analysis)
    }
    fn within_budget(paragraph: &str, quotes: &[&str], conclusion: &str) -> bool {
        let (saved, report, analysis) = fixture(paragraph, quotes, conclusion);
        article::check_claim_sentences(&report, std::slice::from_ref(&saved)).is_ok()
            && article::check_report(&report, &analysis, std::slice::from_ref(&saved), true).is_ok()
    }
    fn over_budget(paragraph: &str, quotes: &[&str], conclusion: &str) -> bool {
        let (saved, report, analysis) = fixture(paragraph, quotes, conclusion);
        article::check_claim_sentences(&report, std::slice::from_ref(&saved)).is_ok()
            && article::check_report(&report, &analysis, std::slice::from_ref(&saved), true)
                .is_err()
    }

    let long = "Alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo lima mike november oscar papa quebec romeo sierra tango uniform victor whiskey xray yankee zulu";
    assert_eq!(long.split_whitespace().count(), 26);
    assert!(over_budget(
        &format!("{long}."),
        &["Alpha"],
        &format!("{long} [1]."),
    ));
    let (saved, report, analysis) =
        fixture(&format!("{long}."), &["Alpha"], &format!("{long} [1]."));
    assert!(article::check_report(&report, &analysis, std::slice::from_ref(&saved), false).is_ok());
    let fitted = "One two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty";
    assert_eq!(fitted.split_whitespace().count(), 20);
    let quote = "One two three four five six seven eight nine ten";
    assert_eq!(quote.split_whitespace().count(), 10);
    assert!(within_budget(
        &format!("{fitted}."),
        &[quote],
        &format!("{fitted} [1]."),
    ));
    let first = "One two three four five six seven eight nine ten eleven twelve thirteen";
    let second = "Fourteen fifteen sixteen seventeen eighteen nineteen twenty twentyone twentytwo twentythree twentyfour twentyfive twentysix";
    assert_eq!(first.split_whitespace().count(), 13);
    assert_eq!(second.split_whitespace().count(), 13);
    assert!(over_budget(
        &format!("{first}. {second}."),
        &["One", "Fourteen"],
        &format!("{first} [1]. {second} [2]."),
    ));
    assert!(within_budget(
        &format!("{first}. {second}."),
        &["One"],
        &format!("{first} [1]."),
    ));
    assert!(over_budget(
        &format!("{first}."),
        &["One"],
        &format!("{first} [1]. {first} [1]."),
    ));
    assert!(within_budget(
        &format!("{first}."),
        &["One", "two"],
        &format!("{first} [1][2]."),
    ));
    let han = "一二三四五六七八九十一二三四五六七八九十一二三四五六";
    assert_eq!(han.chars().count(), 26);
    assert!(over_budget(
        &format!("{han}。"),
        &["一二"],
        &format!("{han} [1]。")
    ));
    let shared = "fifteen sixteen seventeen eighteen nineteen twenty";
    assert_eq!(shared.split_whitespace().count(), 6);
    let host = format!(
        "One two three four five six seven eight nine ten eleven twelve thirteen fourteen {shared}"
    );
    assert_eq!(host.split_whitespace().count(), 20);
    let tail = "Alpha beta gamma";
    assert_eq!(tail.split_whitespace().count(), 3);
    assert!(!tail.contains("fifteen"));
    assert!(within_budget(
        &format!("{host}. {tail}."),
        &["One", shared],
        &format!("{host} [1]. {tail} [2]."),
    ));
    let other = "alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo lima mike november oscar papa quebec romeo sierra tango";
    assert_eq!(other.split_whitespace().count(), 20);
    assert!(!other.contains("fifteen"));
    let paragraph_b = format!("{other}. {shared}.");
    let paragraphs_a = vec![format!("{host}.")];
    let paragraphs_b = vec![paragraph_b];
    let corpus = Corpus {
        version: 1,
        round: 1,
        sources: vec![
            Source {
                source_id: "r1s1".into(),
                origin: "user-input".into(),
                fact: json!({
                    "usable": true,
                    "final_url": "https://example.com/official",
                    "requested_url": "https://example.com/official",
                    "title": "Controlled source (synthetic)",
                    "reason": "Controlled saved paragraph, not real research",
                    "captured_at": "2026-11-12T17:00:00Z",
                    "fetch_status": "captured",
                    "http_status": 200,
                    "truncated": false,
                    "normalized_sha256": inquiry::domain::hash(&serde_json::to_vec(&paragraphs_a).unwrap())
                }),
                paragraphs: paragraphs_a,
            },
            Source {
                source_id: "r1s2".into(),
                origin: "user-input".into(),
                fact: json!({
                    "usable": true,
                    "final_url": "https://example.com/other",
                    "requested_url": "https://example.com/other",
                    "title": "Controlled source (synthetic)",
                    "reason": "Controlled saved paragraph, not real research",
                    "captured_at": "2026-11-12T17:00:00Z",
                    "fetch_status": "captured",
                    "http_status": 200,
                    "truncated": false,
                    "normalized_sha256": inquiry::domain::hash(&serde_json::to_vec(&paragraphs_b).unwrap())
                }),
                paragraphs: paragraphs_b,
            },
        ],
        searches: vec![],
        limitations: vec![],
    };
    let saved = artifact(&serde_json::to_value(&corpus).unwrap());
    let quotes = ["One", shared];
    let sources = ["r1s1", "r1s2"];
    let citations: Vec<Citation> = quotes
        .iter()
        .zip(sources)
        .map(|(quote, source_id)| Citation {
            artifact_id: saved.reference.id.clone(),
            sha256: saved.reference.sha256.clone(),
            source_id: source_id.into(),
            paragraph: 0,
            quote: (*quote).to_owned(),
        })
        .collect();
    let evidence: Vec<_> = citations
        .iter()
        .enumerate()
        .map(|(index, citation)| {
            let mut item = serde_json::to_value(citation).unwrap();
            item["id"] = json!(format!("e{}", index + 1));
            item
        })
        .collect();
    let ids = vec!["e1".to_string(), "e2".to_string()];
    let report = Report {
        answer_status: "answered".into(),
        conclusion: format!("{host} [1]. {other} [2]."),
        citations,
        limitations: vec![],
    };
    let analysis = json!({
        "evidence": evidence,
        "judgments": [{"text": "Supported judgment", "support": ids, "counter": [], "limitations": []}],
        "decision": "ready",
        "gaps": [],
        "coverage": [{"question": "Mechanism", "status": "answered", "conclusion": "A supported mechanism", "evidence_ids": ids}],
        "search_queries": []
    });
    assert!(article::check_claim_sentences(&report, std::slice::from_ref(&saved)).is_ok());
    assert!(article::check_report(&report, &analysis, std::slice::from_ref(&saved), true).is_err());
}
#[test]
fn many_marked_sentences_are_checked_without_reparsing_each_citation() {
    let sentence = "Alpha sentence is saved exactly";
    let paragraphs = vec![format!("{sentence}.")];
    let corpus = Corpus {
        version: 1,
        round: 1,
        sources: vec![Source {
            source_id: "r1s1".into(),
            origin: "user-input".into(),
            fact: json!({
                "usable": true,
                "final_url": "https://example.com/official",
                "requested_url": "https://example.com/official",
                "title": "Controlled source (synthetic)",
                "reason": "Controlled saved paragraph, not real research",
                "captured_at": "2026-11-12T17:00:00Z",
                "fetch_status": "captured",
                "http_status": 200,
                "truncated": false,
                "normalized_sha256": inquiry::domain::hash(&serde_json::to_vec(&paragraphs).unwrap())
            }),
            paragraphs,
        }],
        searches: vec![],
        limitations: vec![],
    };
    let saved = artifact(&serde_json::to_value(&corpus).unwrap());
    let mut conclusion = format!("{}.", "background ".repeat(20_000).trim());
    let citations = (1..=100)
        .map(|n| {
            conclusion.push_str(&format!(" {sentence} [{n}]."));
            Citation {
                artifact_id: saved.reference.id.clone(),
                sha256: saved.reference.sha256.clone(),
                source_id: "r1s1".into(),
                paragraph: 0,
                quote: "Alpha".into(),
            }
        })
        .collect();
    let report = Report {
        answer_status: "answered".into(),
        conclusion,
        citations,
        limitations: vec![],
    };
    let started = std::time::Instant::now();
    article::check_claim_sentences(&report, std::slice::from_ref(&saved)).unwrap();
    assert!(started.elapsed() < Duration::from_secs(2));
}
#[async_trait]
impl Executor for Agent {
    fn capabilities(&self) -> ExecutorCapabilities {
        ExecutorCapabilities::MANAGED
    }
    fn enforces_json_candidate_limit(&self) -> bool {
        true
    }
    async fn execute(
        &self,
        inv: Invocation,
        tools: Arc<dyn ToolBridge>,
        _: CancellationToken,
    ) -> ExecutionOutcome {
        let role = tools.goal_context().unwrap().role;
        let (slot, value) = match role {
            GoalRunRole::Planner { attempt } => {
                let t = &inv.stage_input["template"];
                let early = matches!(
                    inv.entry.executor.as_str(),
                    "article.early-planner"
                        | "article.preparation-planner"
                        | "article.rapid-preparation-planner"
                );
                let mut nodes = serde_json::Map::new();
                if !early {
                    nodes = t["nodes"].as_object().unwrap().iter().map(|(id,n)| (id.clone(),json!({"capability_ref":n["capabilities"][0],"depends_on":n["depends_on"],"inputs":n["inputs"]}))).collect();
                }
                if early || nodes.contains_key("align") {
                    let question = inv.stage_input[if early { "question" } else { "goal" }]
                        .as_str()
                        .unwrap();
                    let mut alignment = json!({
                        "purpose":if question.starts_with("Decide") {"decision_consulting"} else {"technical_research"},
                        "basis":{
                            "audience":null,"purpose":question,"deliverables":["Report"],
                            "scope":["Mechanism and its applicability"],"non_goals":[],"constraints":[],
                            "requirements":[{"id":"R1","result":"Meet the original purpose",
                                "completion":"Address the question using saved evidence","origins":[{"kind":"original"}]}],
                            "assumptions":[],"unknowns":[]
                        },
                        "coverage":{"selection_reason":"The report links to saved evidence and is independently reviewed.",
                            "requirements":[{"requirement_id":"R1","work_nodes":["scope","synthesize","revise"],
                                "output":"article","check":"semantic"}]}
                    });
                    let repair = question.starts_with("Repair");
                    if question.starts_with("Omit") || repair {
                        alignment["basis"]["requirements"].as_array_mut().unwrap().push(json!({
                            "id":"R2","result":"No unmeasured implementation claims",
                            "completion":"Use documented facts only","origins":[{"kind":"original"}]
                        }));
                        if repair && attempt > 1 {
                            assert!(
                                inv.stage_input["planning_feedback"]["check_results"]
                                    .to_string()
                                    .contains("R2")
                            );
                            alignment["coverage"]["requirements"]
                                .as_array_mut()
                                .unwrap()
                                .push(json!({
                                    "requirement_id":"R2","work_nodes":["synthesize","revise"],
                                    "output":"article","check":"semantic"
                                }));
                        }
                    }
                    if early {
                        assert!(
                            t.is_null(),
                            "the model must not receive the frozen template"
                        );
                        tools.call("artifact.write", json!({"slot":"proposal","value":{"kind":"alignment","value":alignment}})).await.unwrap();
                        return ExecutionOutcome::Completed {
                            usage: json!({"controlled_fixture":true}),
                        };
                    }
                    nodes.get_mut("align").unwrap()["inputs"]["alignment"] =
                        json!({"kind":"literal","value":alignment});
                }

                (
                    "proposal",
                    json!({"protocol_version":1,"kind":"proposal","proposal":{"protocol_version":1,"goal_spec_digest":inv.stage_input["goal_spec_digest"],"profile_digest":inv.stage_input["profile_digest"],"planning_mode":"workflow","template_digest":inv.stage_input["template_digest"],"nodes":nodes,"outputs":t["outputs"],"checks":t["checks"]}}),
                )
            }
            GoalRunRole::NodeMember { node_id, .. } if node_id == "scope" => (
                "plan",
                json!({"subquestions":["Explain the mechanism and boundaries"],"search_queries":["official mechanism"],"stop_reason":"Full question with evidence"}),
            ),
            GoalRunRole::NodeMember { node_id, .. }
                if node_id == "collect" || node_id == "supplement" =>
            {
                let round = if node_id == "collect" { 1 } else { 2 };
                tools
                    .call(
                        "artifact.write",
                        json!({"slot":"corpus","value":package(round)}),
                    )
                    .await
                    .unwrap();
                ("archive", json!({}))
            }
            GoalRunRole::NodeMember { node_id, .. }
                if node_id == "analyze" || node_id == "synthesize" =>
            {
                let reference = inv
                    .artifacts
                    .iter()
                    .find(|a| a.slot == "corpus" && a.state_id.contains("collect"))
                    .unwrap();
                if node_id == "synthesize" {
                    tools
                        .call(
                            "inquiry.article_source",
                            json!({"artifact_id":reference.id,"keyword":"mechanism"}),
                        )
                        .await
                        .unwrap();
                }
                let response = tools
                    .call(
                        "inquiry.article_source",
                        json!({"artifact_id":reference.id,"source_id":"r1s1"}),
                    )
                    .await
                    .unwrap();
                assert!(
                    !response["result"]["paragraphs"]
                        .as_array()
                        .unwrap()
                        .is_empty()
                );
                let a = ArtifactData {
                    reference: reference.clone(),
                    bytes: Arc::from([]),
                };
                ("analysis", report_and_analysis(&a).1)
            }
            GoalRunRole::NodeMember { node_id, .. }
                if node_id == "draft" || node_id == "revise" =>
            {
                let a = inv
                    .artifacts
                    .iter()
                    .find(|a| a.slot == "analysis" && a.state_id.contains("synthesize"))
                    .unwrap();
                let read = tools
                    .call("artifact.read", json!({"id":a.id}))
                    .await
                    .unwrap();
                let mut evidence: Value =
                    serde_json::from_str(read["text"].as_str().unwrap()).unwrap();
                let mut c = evidence["evidence"][0].take();
                c.as_object_mut().unwrap().remove("id");
                (
                    "report",
                    json!({"answer_status":"answered","conclusion":"## Mechanism\nA saved official statement with a real mechanism and limitation [1].\n## Boundary\nA conditional conclusion.","citations":[c],"limitations":[]}),
                )
            }
            GoalRunRole::NodeMember { node_id, .. } if node_id == "review" => {
                let input: CheckInput = serde_json::from_value(inv.stage_input).unwrap();
                // A data fail must reach revision rather than terminating the graph.
                ("evaluation", evaluation(&input, "fail"))
            }
            GoalRunRole::PlanCheck { .. } => {
                let input: CheckInput = serde_json::from_value(inv.stage_input).unwrap();
                assert_eq!(input.phase, CheckInputPhase::Plan);
                ("evaluation", evaluation(&input, "pass"))
            }
            GoalRunRole::FinalCheck { .. } => {
                let input: CheckInput = serde_json::from_value(inv.stage_input).unwrap();
                ("evaluation", evaluation(&input, self.final_verdict))
            }
            other => panic!("Unexpected controlled role {other:?}"),
        };
        tools
            .call("artifact.write", json!({"slot":slot,"value":value}))
            .await
            .unwrap();
        ExecutionOutcome::Completed {
            usage: json!({"controlled_fixture":true}),
        }
    }
}
fn evaluation(input: &CheckInput, verdict: &str) -> Value {
    json!({"protocol_version":1,"verdict":verdict,"results":input.rules.rules.iter().map(|r|json!({"id":r.id,"verdict":verdict,"message":"Controlled evaluation, not real semantic quality proof.","evidence_refs":input.evidence_refs})).collect::<Vec<_>>(),"evidence_refs":input.evidence_refs,"violations":[]})
}
#[test]
fn article_registry_freezes_without_running_a_model() {
    let bindings = orchestration::bindings(
        Arc::new(Agent {
            final_verdict: "pass",
        }),
        "test".into(),
    );
    let (mut registry, _) =
        orchestration::registry(Path::new(env!("CARGO_MANIFEST_DIR")), &bindings).unwrap();
    let receipt = registry.validate_and_freeze(&bindings).unwrap();
    for capability in [
        "article-scope@1",
        "article-collect@1",
        "article-analysis@1",
        "article-draft@1",
        "article-review@1",
        "article-revise@1",
        "article-draft@2",
        "article-revise@2",
        "article-align@1",
        "article-scope@3",
        "article-analysis@3",
        "article-draft@3",
        "article-review@3",
        "article-revise@3",
    ] {
        assert!(
            receipt.capabilities.iter().any(|id| id == capability),
            "{capability}"
        );
    }
    assert!(receipt.profiles.contains_key("inquiry-article@1"));
    assert_ne!(
        receipt.profiles[orchestration::PROFILE],
        receipt.profiles[orchestration::ALIGNED_PROFILE],
    );
}
#[tokio::test]
async fn data_review_failure_reaches_revision_and_final_goal_verdict_is_independent() {
    for (verdict, outcome) in [
        ("pass", GoalOutcome::Achieved),
        ("fail", GoalOutcome::NotMet),
        ("error", GoalOutcome::Failed),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let agent = Arc::new(Agent {
            final_verdict: verdict,
        });
        let bindings = orchestration::bindings(agent.clone(), "controlled-goal-test".into())
            .executor("article.collect", agent);
        let (registry, options) =
            orchestration::registry(Path::new(env!("CARGO_MANIFEST_DIR")), &bindings).unwrap();
        let runtime = Runtime::open_orchestrated(
            inquiry::budget::runtime_options(dir.path().join("store")),
            vec![],
            bindings,
            registry,
            options,
            None,
        )
        .await
        .unwrap();
        let goals = runtime.goals().unwrap();
        let id=goals.submit(GoalRequest{protocol_version:1,request_key:"first".into(),grant_ref:"local-readonly".into(),spec:GoalSpec{goal:"Explain a mechanism with evidence and boundaries".into(),inputs:json!({"question":"Explain a mechanism with evidence and boundaries","scope":"fixture","seed_urls":[]}),profile_ref:orchestration::PROFILE.into(),planning:GoalPlanning{mode:PlanningMode::Workflow,max_revisions:2,max_planning_ms:180000,template_ref:Some(orchestration::TEMPLATE.into())},limits:orchestration::limits(),parent_goal_id:None,imports:vec![]}},&Caller::local()).await.unwrap().goal_id;
        let final_state = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                let s = goals.get(&id, &Caller::local()).await.unwrap();
                if s.status == GoalStatus::Finished {
                    break s;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            final_state.outcome,
            Some(outcome),
            "goal error: {:?}; plan issues: {:?}",
            final_state.error,
            final_state
                .runs
                .values()
                .filter_map(|r| r.plan_validation_failure.as_ref())
                .collect::<Vec<_>>()
        );
        assert!(
            final_state
                .nodes
                .values()
                .all(|n| n.status == GoalNodeStatus::Succeeded)
        );
        assert!(final_state.nodes["revise"].outputs.contains_key("report"));
        let revise = final_state
            .runs
            .values()
            .find(|run| run.entry_ref == "article-revise@2")
            .unwrap();
        let policy = &revise.budget.as_ref().unwrap().policy;
        assert_eq!(policy.max_run_ms, Some(300_000));
        assert_eq!(policy.finalize_before_ms, 0);
        assert_eq!(
            policy.finalize_before_ms,
            article::revise::REVISE_ENTRY_FINALIZE_BEFORE_MS
        );
        assert!(policy.finalize_before_ms < article::revise::REVISE_FINALIZE_BEFORE_MS);
        assert!(policy.finalize_before_ms < policy.max_run_ms.unwrap());
        assert_eq!(final_state.limits.max_active_ms, 1_800_000);
        assert_eq!(final_state.budget.runs_used, 11);
        assert!(final_state.budget.reserved.is_empty());
        let evaluations = goals.evaluations(&id, &Caller::local()).await.unwrap();
        assert!(
            evaluations
                .iter()
                .any(|e| e.phase == CheckInputPhase::NodeEvaluation
                    && e.verdict == EvaluationVerdict::Fail)
        );
        runtime.shutdown().await.unwrap();
    }
}

struct Clarifying;
#[async_trait]
impl Executor for Clarifying {
    fn capabilities(&self) -> ExecutorCapabilities {
        ExecutorCapabilities::MANAGED
    }
    fn enforces_json_candidate_limit(&self) -> bool {
        true
    }
    async fn execute(
        &self,
        inv: Invocation,
        tools: Arc<dyn ToolBridge>,
        cancel: CancellationToken,
    ) -> ExecutionOutcome {
        const ONTOLOGY: &str = "什么是本体论";
        let question = inv.inputs["question"].as_str().unwrap_or_default();
        let replies = &inv.signal_facts;
        let sample = question == ONTOLOGY;
        let clarify_twice = question.contains("澄清两轮") || sample;
        if matches!(
            tools.goal_context().unwrap().role,
            GoalRunRole::Planner { .. }
        ) {
            let value = if sample && replies.len() >= 2 {
                let correction = replies.last().unwrap();
                assert!(
                    correction.payload["clarification"]
                        .as_str()
                        .unwrap()
                        .contains("普通数据模型")
                );
                json!({"kind":"alignment","value":{
                    "purpose":"technical_research",
                    "basis":{"audience":null,"purpose":"理解 Palantir Ontology 与普通数据模型有什么不同",
                        "deliverables":["一份比较说明和一个业务例子"],
                        "scope":["Palantir Ontology 和普通数据模型的区别"],
                        "non_goals":["哲学本体论的历史"],"constraints":[],
                        "requirements":[{"id":"R1","result":"说明 Palantir Ontology 与普通数据模型的区别",
                            "completion":"用同一个业务对象对照数据结构、对象关系和可以执行的操作",
                            "origins":[{"kind":"original"},{"kind":"signal","signal_id":correction.id}]}],
                        "assumptions":[],"unknowns":[]},
                    "coverage":{"selection_reason":"以同一业务对象核对差异",
                        "requirements":[{"requirement_id":"R1","work_nodes":["scope","synthesize","revise"],
                            "output":"article","check":"semantic"}]}
                }})
            } else if replies.is_empty() || clarify_twice && replies.len() < 2 {
                if !matches!(
                    inv.entry.executor.as_str(),
                    "article.early-planner"
                        | "article.preparation-planner"
                        | "article.rapid-preparation-planner"
                ) {
                    json!({"protocol_version":1,"kind":"needs_input","input_schema_ref":"article-clarification","reason":"Which object is intended?"})
                } else if replies.is_empty() && !sample {
                    json!({"kind":"clarify","understanding":"The research subject is open.",
                        "question":"Which domain?","choices":["Philosophy","Knowledge engineering"],"impact":"The choice determines the subject."})
                } else if replies.is_empty() {
                    json!({"kind":"clarify","understanding":"你想弄清楚本体论的含义，目前还不知道你在哪个语境遇到它。",
                        "question":"你是在哪里遇到「本体论」这个词的？",
                        "impact":"这个词在不同语境指向不同的问题。"})
                } else {
                    let context = replies[0].payload["clarification"].as_str().unwrap();
                    json!({"kind":"clarify","understanding":format!("你想理解「本体论」在这个语境的含义：{context}"),
                        "question":"你想理解这个术语为何这么叫，还是想知道它和普通数据模型的区别？",
                        "choices":["为何这么叫","与数据模型的区别","适用边界","第四项建议"],"impact":"这个选择会决定例子和对比对象。"})
                }
            } else {
                return Agent {
                    final_verdict: "pass",
                }
                .execute(inv, tools, cancel)
                .await;
            };
            let args = if matches!(
                inv.entry.executor.as_str(),
                "article.preparation-planner" | "article.rapid-preparation-planner"
            ) {
                value
            } else {
                json!({"slot":"proposal","value":value})
            };
            tools.call("artifact.write", args).await.unwrap();
            if sample && replies.is_empty() {
                let later = tools
                    .call(
                        "artifact.write",
                        json!({"kind":"clarify","understanding":"第二个候选",
                            "question":"这条不应替换已经接纳的首问","impact":"核对同一轮只有一个结果"}),
                    )
                    .await
                    .unwrap();
                assert_eq!(later["status"], "already_submitted");
            }
            ExecutionOutcome::Completed {
                usage: json!({"controlled_fixture":true}),
            }
        } else {
            Agent {
                final_verdict: "pass",
            }
            .execute(inv, tools, cancel)
            .await
        }
    }
}
struct HttpFixture {
    _dir: tempfile::TempDir,
    runtime: Arc<Runtime>,
    app: axum::Router,
}
impl HttpFixture {
    async fn new(agent: Arc<dyn Executor>) -> Self {
        Self::with_collection(agent, false).await
    }
    async fn with_collection(agent: Arc<dyn Executor>, native: bool) -> Self {
        let bindings = orchestration::bindings(agent.clone(), "http-goal-test".into());
        let bindings = if native {
            bindings
        } else {
            bindings.executor("article.collect", agent)
        };
        Self::with_bindings(bindings).await
    }
    async fn with_bindings(bindings: HostBindings) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (registry, options) =
            orchestration::registry(Path::new(env!("CARGO_MANIFEST_DIR")), &bindings).unwrap();
        let runtime = Arc::new(
            Runtime::open_orchestrated(
                inquiry::budget::runtime_options(dir.path().join("store")),
                vec![],
                bindings,
                registry,
                options,
                None,
            )
            .await
            .unwrap(),
        );
        let app = inquiry::web::router(inquiry::web::Host {
            runtime: runtime.clone(),
            definition_digest: String::new(),
            port: 3410,
            session: "goal-test".into(),
            web_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("web/dist"),
            search_provider: "duckduckgo-html",
            goal_limits: inquiry::orchestration::limits(),
        });
        Self {
            _dir: dir,
            runtime,
            app,
        }
    }
    async fn request(&self, method: &str, path: &str, value: Option<Value>) -> (u16, Value) {
        use axum::{
            body::{Body, to_bytes},
            http::Request,
        };
        use tower::ServiceExt;
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header("Host", "127.0.0.1:3410")
            .header("Cookie", "inquiry_session=goal-test");
        if method == "POST" {
            request = request
                .header("Origin", "http://127.0.0.1:3410")
                .header("Content-Type", "application/json");
        }
        let response = self
            .app
            .clone()
            .oneshot(
                request
                    .body(
                        value
                            .map(|v| Body::from(serde_json::to_vec(&v).unwrap()))
                            .unwrap_or(Body::empty()),
                    )
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), 4_194_304).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }
    async fn create(&self, key: &str) -> String {
        let (status,result)=self.request("POST","/api/research",Some(json!({"question":"Explain the mechanism and boundaries","scope":"fixture","seed_urls":[],"request_key":key}))).await;
        assert_eq!(status, 200, "{result}");
        result["id"].as_str().unwrap().into()
    }
    async fn wait(&self, id: &str, status: &str) -> Value {
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                let (code, data) = self
                    .request("GET", &format!("/api/research/{id}"), None)
                    .await;
                assert_eq!(code, 200, "{data}");
                if data["snapshot"]["status"] == status {
                    break data;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap()
    }
}
#[tokio::test]
async fn goal_aligned_http_binds_the_final_evaluation_to_the_locked_goal_and_final_report() {
    let app = HttpFixture::new(Arc::new(Agent {
        final_verdict: "pass",
    }))
    .await;
    let question = "Explain the mechanism and boundaries";
    let (status, created) = app.request("POST", "/api/research", Some(json!({
        "question":question,"scope":"Technical research for internal design","request_key":"aligned-web","goal_aligned":true
    }))).await;
    assert_eq!(status, 200, "{created}");
    let id = created["id"].as_str().unwrap();
    let view = app.wait(id, "completed").await;
    assert_eq!(view["goal"]["spec"]["goal"], question);
    assert_eq!(
        view["goal"]["spec"]["profile_ref"],
        orchestration::EARLY_ALIGNED_PROFILE
    );
    let outputs = view["outputs"].as_array().unwrap();
    let alignment = outputs
        .iter()
        .find(|row| row["artifact"]["slot"] == "alignment")
        .unwrap();
    let article = outputs
        .iter()
        .find(|row| row["stage"] == "revise" && row["artifact"]["slot"] == "report")
        .unwrap();
    let plan = app
        .runtime
        .goals()
        .unwrap()
        .plan(id, &Caller::local())
        .await
        .unwrap();
    let from_plan = article::alignment::Alignment::from_proposal(&plan.proposal).unwrap();
    assert_eq!(serde_json::to_value(from_plan).unwrap(), alignment["value"]);
    let receipts = view["evaluations"].as_array().unwrap();
    assert_eq!(receipts.iter().filter(|r| r["phase"] == "plan").count(), 2);
    let final_semantic = receipts
        .iter()
        .find(|r| r["phase"] == "goal_final" && r["check_id"] == "semantic")
        .unwrap();
    assert_eq!(
        final_semantic["subject"]["targets"]["alignment"]["sha256"],
        alignment["artifact"]["sha256"]
    );
    assert_eq!(
        final_semantic["subject"]["targets"]["article"]["sha256"],
        article["artifact"]["sha256"]
    );
    assert!(
        final_semantic["evaluation"]["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == "goal_alignment")
    );
    app.runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn confirmed_preparation_gates_all_research_and_reuses_the_exact_plan() {
    let fixture = HttpFixture::new(Arc::new(Agent {
        final_verdict: "pass",
    }))
    .await;
    let original = "Explain ontology in philosophy for beginners";
    let (code, result) = fixture
        .request(
            "POST",
            "/api/research",
            Some(json!({
                "question":original,"request_key":"prepare-clear","prepare":true
            })),
        )
        .await;
    assert_eq!(code, 200, "{result}");
    let id = result["id"].as_str().unwrap();
    let pending = fixture.wait(id, "waiting").await;
    assert_eq!(pending["snapshot"]["current_state"], "await_approval");
    assert_eq!(pending["goal"]["spec"]["goal"], original);
    let plan: LockedPlan = serde_json::from_value(pending["task_list"].clone()).unwrap();
    let wait = &pending["goal"]["waiting"][0];
    assert_eq!(wait["node_id"], orchestration::APPROVAL_NODE);
    for (node, spec) in &plan.proposal.nodes {
        if node != "align" && node != orchestration::APPROVAL_NODE {
            assert!(
                spec.depends_on
                    .iter()
                    .any(|dep| dep == orchestration::APPROVAL_NODE),
                "{node}"
            );
            assert_eq!(pending["goal"]["nodes"][node]["status"], "pending");
        }
    }
    let mut input = json!({"plan_digest":plan.plan_digest,"wait_id":wait["wait_id"],"nonce":wait["nonce"],"request_key":"approval-once","expected_revision":pending["snapshot"]["revision"]});
    let path = format!("/api/research/{id}/approve");
    let mut wrong = input.clone();
    wrong["plan_digest"] = json!("0".repeat(64));
    assert_eq!(fixture.request("POST", &path, Some(wrong)).await.0, 409);
    let mut old = input.clone();
    old["expected_revision"] = json!(0);
    old["request_key"] = json!("stale-approval");
    assert_eq!(fixture.request("POST", &path, Some(old)).await.0, 409);
    let again = fixture.wait(id, "waiting").await;
    assert_eq!(again["task_list"], pending["task_list"]);
    assert_eq!(again["goal"]["nodes"]["scope"]["status"], "pending");
    input["expected_revision"] = again["snapshot"]["revision"].clone();
    let (code, receipt) = fixture.request("POST", &path, Some(input.clone())).await;
    assert_eq!(code, 200, "{receipt}");
    let finished = fixture.wait(id, "completed").await;
    let (code, replay) = fixture.request("POST", &path, Some(input)).await;
    assert_eq!(code, 200, "{replay}");
    assert_eq!(receipt, replay);
    assert_eq!(finished["task_list"], pending["task_list"]);
    assert_eq!(finished["goal"]["nodes"]["approve"]["status"], "succeeded");
    fixture.runtime.shutdown().await.unwrap();
}

struct DeferredPreparationCheck(Arc<tokio::sync::Semaphore>);

#[async_trait]
impl Executor for DeferredPreparationCheck {
    fn capabilities(&self) -> ExecutorCapabilities {
        ExecutorCapabilities::MANAGED
    }
    fn enforces_json_candidate_limit(&self) -> bool {
        true
    }
    async fn execute(
        &self,
        invocation: Invocation,
        tools: Arc<dyn ToolBridge>,
        cancel: CancellationToken,
    ) -> ExecutionOutcome {
        if matches!(tools.goal_context().unwrap().role, GoalRunRole::PlanCheck { ref check_id, .. } if check_id == "goal_alignment_semantics")
        {
            tokio::select! {
                _ = cancel.cancelled() => return ExecutionOutcome::Cancelled,
                result = self.0.acquire() => result.unwrap().forget(),
            }
            if invocation.stage_input["goal"]
                .as_str()
                .unwrap()
                .starts_with("Reject")
            {
                let input: CheckInput = serde_json::from_value(invocation.stage_input).unwrap();
                tools
                    .call(
                        "artifact.write",
                        json!({"slot":"evaluation","value":evaluation(&input,"fail")}),
                    )
                    .await
                    .unwrap();
                return ExecutionOutcome::Completed {
                    usage: json!({"controlled_fixture":true}),
                };
            }
        }
        Agent {
            final_verdict: "pass",
        }
        .execute(invocation, tools, cancel)
        .await
    }
}

#[tokio::test]
async fn current_preparation_draft_is_readable_but_cannot_confirm_until_locked() {
    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    let fixture = HttpFixture::new(Arc::new(DeferredPreparationCheck(gate.clone()))).await;
    let (code, created) = fixture.request("POST", "/api/research", Some(json!({
        "question":"Explain the mechanism and boundaries","request_key":"draft-visibility","prepare":true
    }))).await;
    assert_eq!(code, 200, "{created}");
    let id = created["id"].as_str().unwrap();
    let url = format!("/api/research/{id}");
    let view = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let (code, snapshot) = fixture.request("GET", &url, None).await;
            assert_eq!(code, 200, "{snapshot}");
            if snapshot["task_list_draft"].is_object() {
                break snapshot;
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .unwrap();
    let draft = &view["task_list_draft"];
    assert_eq!(view["snapshot"]["current_state"], "planning");
    assert!(view["task_list"].is_null());
    assert!(view["goal"]["nodes"].as_object().unwrap().is_empty());
    assert_eq!(
        draft["alignment"]["basis"]["purpose"],
        "Explain the mechanism and boundaries"
    );
    let (status, _) = fixture.request("POST", &format!("{url}/approve"), Some(json!({
        "plan_digest":draft["proposal_digest"],"wait_id":"not-issued","nonce":"not-issued",
        "request_key":"cannot-confirm-draft","expected_revision":view["snapshot"]["revision"]
    }))).await;
    assert_eq!(status, 409);
    gate.add_permits(1);
    let locked = fixture.wait(id, "waiting").await;
    assert!(locked["task_list_draft"].is_null());
    assert_eq!(locked["task_list"]["plan_digest"], draft["proposal_digest"]);
    assert_eq!(locked["task_list"]["proposal"], draft["proposal"]);
    assert_eq!(locked["goal"]["nodes"]["scope"]["status"], "pending");

    gate.add_permits(8);
    let (code, created) = fixture.request("POST", "/api/research", Some(json!({
        "question":"Reject the proposed goal alignment","request_key":"reject-preparation-draft","prepare":true
    }))).await;
    assert_eq!(code, 200, "{created}");
    let failed = fixture
        .wait(created["id"].as_str().unwrap(), "failed")
        .await;
    assert!(failed["task_list_draft"].is_null());
    assert!(failed["task_list"].is_null());
    assert!(failed["goal"]["nodes"].as_object().unwrap().is_empty());
    assert!(
        failed["evaluations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|check| check["check_id"] == "goal_alignment_semantics"
                && check["verdict"] == "fail")
    );
    fixture.runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn preparation_accepts_two_clarifications_before_it_can_be_approved() {
    let fixture = HttpFixture::new(Arc::new(Clarifying)).await;
    let question = "什么是本体论";
    let (code, created) = fixture
        .request(
            "POST",
            "/api/research",
            Some(json!({
                "question":question,"request_key":"prepare-two-rounds","prepare":true
            })),
        )
        .await;
    assert_eq!(code, 200, "{created}");
    let id = created["id"].as_str().unwrap();
    let mut last_wait = None;
    for (i, answer) in [
        "我在 Palantir 报告里遇到这个词",
        "请按这条说明纠正对我的问题的理解：\n我想知道 Palantir Ontology 与普通数据模型有什么不同",
    ]
    .into_iter()
    .enumerate()
    {
        let view = fixture.wait(id, "waiting").await;
        assert_eq!(view["snapshot"]["current_state"], "await_clarification");
        assert!(view["task_list"].is_null());
        assert!(view["goal"]["nodes"].as_object().unwrap().is_empty());
        let wait = view["goal"]["waiting"]
            .as_array()
            .unwrap()
            .iter()
            .find(|wait| wait["node_id"].is_null() && wait["consumed"] == false)
            .unwrap();
        let wait_id = wait["wait_id"].as_str().unwrap();
        let prompt = &view["clarification_prompts"][wait_id];
        assert!(prompt["understanding"].is_string());
        assert!(prompt["question"].is_string());
        if i == 0 {
            assert!(prompt["question"].as_str().unwrap().contains("在哪里遇到"));
        }
        if let Some(previous) = last_wait.replace(wait_id.to_owned()) {
            assert_ne!(previous, wait_id);
            assert!(
                prompt["understanding"]
                    .as_str()
                    .unwrap()
                    .contains("Palantir")
            );
        }
        let answer = json!({"clarification":answer,"urls":[],"wait_id":wait["wait_id"],"nonce":wait["nonce"],"request_key":format!("reply-{i}"),"expected_revision":view["snapshot"]["revision"]});
        let (code, receipt) = fixture
            .request("POST", &format!("/api/research/{id}/sources"), Some(answer))
            .await;
        assert_eq!(code, 200, "{receipt}");
    }
    let review = fixture.wait(id, "waiting").await;
    assert_eq!(review["snapshot"]["current_state"], "await_approval");
    assert_eq!(review["goal"]["spec"]["goal"], question);
    assert_eq!(review["goal"]["nodes"]["scope"]["status"], "pending");
    let plan: LockedPlan = serde_json::from_value(review["task_list"].clone()).unwrap();
    let alignment = article::alignment::Alignment::from_proposal(&plan.proposal).unwrap();
    assert!(alignment.basis.scope[0].contains("普通数据模型"));
    assert!(
        review["clarification_prompts"]
            .as_object()
            .unwrap()
            .is_empty()
    );
    fixture.runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn goal_aligned_http_blocks_a_well_formed_plan_that_omits_a_mandatory_requirement() {
    let app = HttpFixture::new(Arc::new(Agent {
        final_verdict: "pass",
    }))
    .await;
    let (status, created) = app.request("POST", "/api/research", Some(json!({
        "question":"Omit unsupported implementation claims while explaining the mechanism",
        "scope":"Technical research for internal design","request_key":"aligned-omission","goal_aligned":true
    }))).await;
    assert_eq!(status, 200, "{created}");
    let id = created["id"].as_str().unwrap();
    let view = app.wait(id, "failed").await;
    assert!(view["goal"]["plan_digest"].is_null());
    let runs = view["goal"]["runs"].as_object().unwrap();
    assert!(!runs.values().any(|r| r["role"]["kind"] == "node_member"));
    let receipts = view["evaluations"].as_array().unwrap();
    assert!(receipts.iter().any(|r| {
        r["check_id"] == "goal_alignment"
            && r["verdict"] == "fail"
            && r["evaluation"]["results"][0]["message"]
                .as_str()
                .is_some_and(|m| m.contains("R2"))
    }));
    app.runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn goal_aligned_http_repairs_missing_coverage_in_the_same_goal() {
    let app = HttpFixture::new(Arc::new(Agent {
        final_verdict: "pass",
    }))
    .await;
    let question = "Repair coverage while retaining all requirements";
    let (status, created) = app.request("POST", "/api/research", Some(json!({
        "question":question,"scope":"Technical research for internal design","request_key":"aligned-repair","goal_aligned":true
    }))).await;
    assert_eq!(status, 200, "{created}");
    let id = created["id"].as_str().unwrap();
    let view = app.wait(id, "completed").await;
    assert_eq!(view["goal"]["spec"]["goal"], question);
    let receipts = view["evaluations"].as_array().unwrap();
    for verdict in ["fail", "pass"] {
        assert!(receipts.iter().any(|receipt| {
            receipt["check_id"] == "goal_alignment" && receipt["verdict"] == verdict
        }));
    }
    let plan = app
        .runtime
        .goals()
        .unwrap()
        .plan(id, &Caller::local())
        .await
        .unwrap();
    let alignment = article::alignment::Alignment::from_proposal(&plan.proposal).unwrap();
    assert!(
        alignment
            .coverage
            .requirements
            .iter()
            .any(|row| row.requirement_id == "R2")
    );
    let runs = view["goal"]["runs"].as_object().unwrap();
    assert_eq!(
        runs.values()
            .filter(|run| run["role"]["kind"] == "planner")
            .count(),
        2
    );
    app.runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn goal_http_preserves_versions_and_denies_cross_research_artifacts() {
    let fixture = HttpFixture::new(Arc::new(Agent {
        final_verdict: "pass",
    }))
    .await;
    let (code, _) = fixture
        .request(
            "POST",
            "/api/research",
            Some(json!({"question":"  ","request_key":"empty"})),
        )
        .await;
    assert_eq!(code, 400);
    let id = fixture.create("same").await;
    let replay = fixture.create("same").await;
    assert_eq!(id, replay);
    let (code, _) = fixture
        .request(
            "POST",
            "/api/research",
            Some(json!({"question":"Different","request_key":"same"})),
        )
        .await;
    assert_eq!(code, 409);
    let view = fixture.wait(&id, "completed").await;
    assert_eq!(view["engine"], "goal");
    assert!(
        view["outputs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["stage"] == "draft")
    );
    assert!(
        view["outputs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["stage"] == "revise")
    );
    let corpus = &view["outputs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["stage"] == "collect" && o["artifact"]["slot"] == "corpus")
        .unwrap()["artifact"];
    let artifact = corpus["id"].as_str().unwrap();
    let (code, source) = fixture
        .request(
            "GET",
            &format!("/api/research/{id}/artifacts/{artifact}?source_id=r1s1"),
            None,
        )
        .await;
    assert_eq!(code, 200);
    assert_eq!(source["artifact"]["sha256"], corpus["sha256"]);
    assert!(
        source["value"]["paragraphs"][0]
            .as_str()
            .unwrap()
            .contains("official statement")
    );
    let other = fixture.create("other").await;
    let (code, _) = fixture
        .request(
            "GET",
            &format!("/api/research/{other}/artifacts/{artifact}?source_id=r1s1"),
            None,
        )
        .await;
    assert_eq!(code, 404);
    let (code, _) = fixture
        .request(
            "GET",
            &format!("/api/research/{id}/artifacts/{artifact}?source_id=missing"),
            None,
        )
        .await;
    assert_eq!(code, 404);
    fixture.runtime.shutdown().await.unwrap();
}
#[tokio::test]
async fn goal_clarification_replay_keeps_original_wait_identity_after_completion() {
    let fixture = HttpFixture::new(Arc::new(Clarifying)).await;
    let (code, created) = fixture
        .request(
            "POST",
            "/api/research",
            Some(json!({
                "question":"What is ontology?", "request_key":"clarify", "goal_aligned":true
            })),
        )
        .await;
    assert_eq!(code, 200, "{created}");
    let id = created["id"].as_str().unwrap();
    let view = fixture.wait(id, "waiting").await;
    assert_eq!(view["snapshot"]["current_state"], "await_clarification");
    assert!(view["goal"]["nodes"].as_object().unwrap().is_empty());
    assert!(view["goal"]["plan_digest"].is_null());
    let wait = &view["goal"]["waiting"][0];
    assert!(wait["reason"].as_str().unwrap().contains("1. Philosophy"));
    let input = json!({"urls":[],"clarification":"The official object and original scope","wait_id":wait["wait_id"],"nonce":wait["nonce"],"request_key":"clarification-once","expected_revision":view["snapshot"]["revision"]});
    let mut blank = input.clone();
    blank["clarification"] = json!("  ");
    let (code, _) = fixture
        .request("POST", &format!("/api/research/{id}/sources"), Some(blank))
        .await;
    assert_eq!(code, 400);
    let refreshed = fixture.wait(id, "waiting").await;
    assert_eq!(
        refreshed["snapshot"]["revision"],
        view["snapshot"]["revision"]
    );
    let (code, receipt) = fixture
        .request(
            "POST",
            &format!("/api/research/{id}/sources"),
            Some(input.clone()),
        )
        .await;
    assert_eq!(code, 200, "{receipt}");
    let finished = fixture.wait(id, "completed").await;
    assert_eq!(finished["goal"]["spec"]["goal"], "What is ontology?");
    let (code, replay) = fixture
        .request("POST", &format!("/api/research/{id}/sources"), Some(input))
        .await;
    assert_eq!(code, 200, "{replay}");
    assert_eq!(receipt, replay);
    let (_, again) = fixture
        .request("GET", &format!("/api/research/{id}"), None)
        .await;
    assert_eq!(
        again["goal"]["budget"]["runs_used"],
        finished["goal"]["budget"]["runs_used"]
    );
    fixture.runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn early_clarification_expires_before_any_research_node_is_created() {
    let fixture = HttpFixture::new(Arc::new(Clarifying)).await;
    let question = "What is ontology?";
    for (profile, template) in [
        (
            orchestration::EARLY_ALIGNED_PROFILE,
            orchestration::ALIGNED_PROFILE,
        ),
        ("inquiry-article@5", "inquiry-article@5"),
        (
            orchestration::PREPARATION_PROFILE,
            orchestration::PREPARATION_PROFILE,
        ),
    ] {
        let receipt = fixture
            .runtime
            .goals()
            .unwrap()
            .submit(
                GoalRequest {
                    protocol_version: 1,
                    request_key: format!("expire-clarification-{profile}"),
                    grant_ref: "local-readonly".into(),
                    spec: GoalSpec {
                        goal: question.into(),
                        inputs: json!({"question":question,"scope":"fixture","seed_urls":[]}),
                        profile_ref: profile.into(),
                        planning: GoalPlanning {
                            mode: PlanningMode::Workflow,
                            max_revisions: 2,
                            max_planning_ms: 2_500,
                            template_ref: Some(template.into()),
                        },
                        limits: orchestration::limits(),
                        parent_goal_id: None,
                        imports: vec![],
                    },
                },
                &Caller::local(),
            )
            .await
            .unwrap();
        let id = &receipt.goal_id;
        let waiting = fixture.wait(id, "waiting").await;
        assert_eq!(waiting["snapshot"]["current_state"], "await_clarification");
        let expired = fixture.wait(id, "failed").await;
        assert_eq!(expired["snapshot"]["error"]["code"], "planning_timeout");
        assert_eq!(expired["goal"]["spec"]["goal"], question);
        assert!(expired["goal"]["plan_digest"].is_null());
        assert!(expired["goal"]["nodes"].as_object().unwrap().is_empty());
    }
    fixture.runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn goal_http_cancel_is_idempotent_and_other_research_stays_readable() {
    let fixture = HttpFixture::new(Arc::new(Clarifying)).await;
    let a = fixture.create("cancel-a").await;
    let b = fixture.create("unrelated-b").await;
    let saved = fixture.wait(&a, "waiting").await;
    let other = fixture.wait(&b, "waiting").await;
    let input =
        json!({"request_key":"cancel-once","expected_revision":saved["snapshot"]["revision"]});
    let (code, receipt) = fixture
        .request(
            "POST",
            &format!("/api/research/{a}/cancel"),
            Some(input.clone()),
        )
        .await;
    assert_eq!(code, 200, "{receipt}");
    let final_state = fixture.wait(&a, "cancelled").await;
    assert!(
        final_state["goal"]["budget"]["reserved"]
            .as_object()
            .unwrap()
            .is_empty()
    );
    let (code, replay) = fixture
        .request("POST", &format!("/api/research/{a}/cancel"), Some(input))
        .await;
    assert_eq!(code, 200, "{replay}");
    assert_eq!(receipt, replay);
    let (_, unchanged) = fixture
        .request("GET", &format!("/api/research/{b}"), None)
        .await;
    assert_eq!(
        unchanged["snapshot"]["revision"],
        other["snapshot"]["revision"]
    );
    assert_eq!(unchanged["snapshot"]["status"], "waiting");
    fixture.runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn goal_http_resume_replays_exact_revision_and_preserves_wait_nonce() {
    let fixture = HttpFixture::new(Arc::new(Clarifying)).await;
    let id = fixture.create("resume").await;
    let before = fixture.wait(&id, "waiting").await;
    // Public stop models the state retained by an orderly host shutdown.
    fixture
        .runtime
        .goals()
        .unwrap()
        .stop(
            &id,
            "host-pause",
            before["snapshot"]["revision"].as_u64().unwrap(),
            &Caller::local(),
        )
        .await
        .unwrap();
    let stopped = fixture.wait(&id, "stopped").await;
    let input =
        json!({"request_key":"resume-once","expected_revision":stopped["snapshot"]["revision"]});
    let (code, receipt) = fixture
        .request(
            "POST",
            &format!("/api/research/{id}/resume"),
            Some(input.clone()),
        )
        .await;
    assert_eq!(code, 200, "{receipt}");
    let resumed = fixture.wait(&id, "waiting").await;
    assert_eq!(
        resumed["goal"]["waiting"][0]["nonce"],
        before["goal"]["waiting"][0]["nonce"]
    );
    assert_eq!(
        resumed["goal"]["budget"]["runs_used"],
        before["goal"]["budget"]["runs_used"]
    );
    let (code, replay) = fixture
        .request("POST", &format!("/api/research/{id}/resume"), Some(input))
        .await;
    assert_eq!(code, 200, "{replay}");
    assert_eq!(receipt, replay);
    fixture.runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn insufficient_goal_run_budget_rejects_plan_without_implicit_revision_or_new_goal() {
    let fixture = HttpFixture::new(Arc::new(Agent {
        final_verdict: "pass",
    }))
    .await;
    let mut limits = orchestration::limits();
    limits.max_runs = 3;
    let goals = fixture.runtime.goals().unwrap();
    let id = goals.submit(GoalRequest {
        protocol_version: 1, request_key: "bounded".into(), grant_ref: "local-readonly".into(),
        spec: GoalSpec {
            goal: "Explain the mechanism and boundaries".into(),
            inputs: json!({"question":"Explain the mechanism and boundaries","scope":"fixture","seed_urls":[]}),
            profile_ref: orchestration::PROFILE.into(),
            planning: GoalPlanning { mode: PlanningMode::Workflow, max_revisions: 2, max_planning_ms: 180000, template_ref: Some(orchestration::TEMPLATE.into()) },
            limits, parent_goal_id: None, imports: vec![],
        },
    }, &Caller::local()).await.unwrap().goal_id;
    let view = fixture.wait(&id, "failed").await;
    // The whole graph cannot fit: admission fails before executing workers.
    assert_eq!(view["goal"]["budget"]["runs_used"], 1);
    assert!(view["goal"]["plan_digest"].is_null());
    assert_eq!(view["goal"]["limits"]["max_runs"], 3);
    assert!(
        view["goal"]["budget"]["reserved"]
            .as_object()
            .unwrap()
            .is_empty()
    );
    assert!(
        view["outputs"]
            .as_array()
            .unwrap()
            .iter()
            .all(|o| o["stage"] != "revise")
    );
    let replay = goals
        .submit(
            GoalRequest {
                protocol_version: 1,
                request_key: "bounded".into(),
                grant_ref: "local-readonly".into(),
                spec: serde_json::from_value(view["goal"]["spec"].clone()).unwrap(),
            },
            &Caller::local(),
        )
        .await
        .unwrap();
    assert_eq!(replay.goal_id, id);
    fixture.runtime.shutdown().await.unwrap();
}

struct CollectorProbe;
#[async_trait]
impl Executor for CollectorProbe {
    fn capabilities(&self) -> ExecutorCapabilities {
        ExecutorCapabilities::MANAGED
    }
    fn enforces_json_candidate_limit(&self) -> bool {
        true
    }
    async fn execute(
        &self,
        inv: Invocation,
        tools: Arc<dyn ToolBridge>,
        cancel: CancellationToken,
    ) -> ExecutionOutcome {
        match tools.goal_context().unwrap().role {
            GoalRunRole::Planner { .. } => {
                Agent {
                    final_verdict: "pass",
                }
                .execute(inv, tools, cancel)
                .await
            }
            GoalRunRole::NodeMember { node_id, .. } if node_id == "scope" => {
                tools.call("artifact.write", json!({"slot":"plan","value":{"subquestions":["Identify Palantir Foundry Vertex"],"search_queries":["site:palantir.com/docs/foundry vertex overview"],"stop_reason":"Network collection probe; not article quality"}})).await.unwrap();
                ExecutionOutcome::Completed {
                    usage: json!({"controlled_fixture":true,"model":false}),
                }
            }
            _ => ExecutionOutcome::Failed {
                code: "probe_complete".into(),
                message: "Stop after real native collection; zero models".into(),
            },
        }
    }
}
struct ReceiptReplayProbe(Value);
#[async_trait]
impl Executor for ReceiptReplayProbe {
    fn capabilities(&self) -> ExecutorCapabilities {
        ExecutorCapabilities::MANAGED
    }
    fn enforces_json_candidate_limit(&self) -> bool {
        true
    }
    async fn execute(
        &self,
        inv: Invocation,
        tools: Arc<dyn ToolBridge>,
        cancel: CancellationToken,
    ) -> ExecutionOutcome {
        if matches!(tools.goal_context().map(|c|c.role),Some(GoalRunRole::NodeMember{node_id,..})if node_id=="scope")
        {
            tools.call("artifact.write",json!({"slot":"discoveries","value":article::discovery::project(&self.0,true).unwrap()})).await.unwrap();
        }
        CollectorProbe.execute(inv, tools, cancel).await
    }
}
#[tokio::test]
#[ignore = "External public-network acquisition through production Goal collector; zero models, not article quality"]
async fn native_collection_saves_actual_search_origins_normalized_text_and_raw_bytes() {
    let replay = std::env::var_os("INQUIRY_NATIVE_RECEIPT_FILE");
    let fixture = if let Some(path) = replay.as_ref() {
        let page: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let probe = Arc::new(ReceiptReplayProbe(page));
        HttpFixture::with_bindings(orchestration::native_bindings(
            probe.clone(),
            probe.clone(),
            probe,
            "real-receipt-controlled-replay".into(),
        ))
        .await
    } else {
        HttpFixture::with_collection(Arc::new(CollectorProbe), true).await
    };
    let id = fixture.create("real-collection-probe").await;
    let view = tokio::time::timeout(Duration::from_secs(480), async {
        loop {
            let (_, view) = fixture
                .request("GET", &format!("/api/research/{id}"), None)
                .await;
            if view["snapshot"]["status"] == "failed" {
                break view;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    let corpus = view["outputs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["stage"] == "collect" && o["artifact"]["slot"] == "corpus")
        .unwrap_or_else(|| panic!("collector did not publish: {}", view["snapshot"]));
    let value: Corpus = serde_json::from_value(corpus["value"].clone()).unwrap();
    assert!(!value.searches.is_empty());
    assert!(
        value.sources.iter().any(|s| s.fact["usable"] == true),
        "no saved source: {value:?}"
    );
    println!(
        "{}",
        json!({"probe_sources":value.sources.iter().map(|s|json!({"url":s.fact["requested_url"],"fact":s.fact,"paragraphs":s.paragraphs.len()})).collect::<Vec<_>>(),"searches":value.searches})
    );
    assert!(
        value.sources.iter().any(|s| s.fact["usable"] == true
            && s.fact["requested_url"]
                .as_str()
                .is_some_and(|u| u.starts_with("https://www.palantir.com/docs/foundry/vertex/"))
            && !s.paragraphs.is_empty()),
        "no saved official Vertex-specific source"
    );
    let archive = view["goal"]["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| {
            a["accepted"] == true
                && a["producer_kind"] == "node_projection"
                && a["node_id"] == "collect"
                && a["artifact"]["slot"] == "archive"
        })
        .unwrap();
    let data = fixture
        .runtime
        .goals()
        .unwrap()
        .read_artifact(
            archive["artifact"]["id"].as_str().unwrap(),
            &Caller::local(),
        )
        .await
        .unwrap();
    let raw: Value = serde_json::from_slice(&data.bytes).unwrap();
    for source in value.sources.iter().filter(|s| s.fact["usable"] == true) {
        assert!(source.origin.starts_with(if replay.is_some() {
            "native-search:"
        } else {
            "search:"
        }));
        let entry: article::ArchivedBody =
            serde_json::from_value(raw[&source.source_id].clone()).unwrap();
        let bytes = entry.restore().unwrap();
        assert_eq!(inquiry::domain::hash(&bytes), source.fact["body_sha256"]);
        assert_eq!(
            raw[&source.source_id]["body_sha256"],
            source.fact["body_sha256"]
        );
        assert_eq!(
            inquiry::domain::hash(&serde_json::to_vec(&source.paragraphs).unwrap()),
            source.fact["normalized_sha256"]
        );
    }
    println!(
        "{}",
        json!({"probe":if replay.is_some(){"controlled replay of prior real native receipt through production collector"}else{"production Goal HTTP search collector"},"real_sources":value.sources.len(),"usable":value.sources.iter().filter(|s|s.fact["usable"]==true).count(),"model_calls":0,"article_quality_proven":false})
    );
    fixture.runtime.shutdown().await.unwrap();
}

struct BrowserAgent {
    stop_confirmed: Arc<std::sync::atomic::AtomicBool>,
}
#[async_trait]
impl Executor for BrowserAgent {
    fn capabilities(&self) -> ExecutorCapabilities {
        ExecutorCapabilities::MANAGED
    }
    fn enforces_json_candidate_limit(&self) -> bool {
        true
    }
    async fn stop_or_confirm(&self, _: &str) -> StopState {
        if self
            .stop_confirmed
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            StopState::Confirmed
        } else {
            StopState::Unknown
        }
    }
    async fn execute(
        &self,
        inv: Invocation,
        tools: Arc<dyn ToolBridge>,
        cancel: CancellationToken,
    ) -> ExecutionOutcome {
        let role = tools.goal_context().unwrap().role;
        let question = if matches!(role, GoalRunRole::FinalCheck { .. })
            || inv.stage_input.get("check_id").is_some()
        {
            inv.stage_input["goal"].as_str().unwrap().to_owned()
        } else {
            inv.inputs["question"].as_str().unwrap().to_owned()
        };
        if question.contains("停止未确认") && matches!(role, GoalRunRole::Planner { .. }) {
            return ExecutionOutcome::StopUnknown {
                message: "Controlled unknown stop; no native process exists".into(),
            };
        }
        if question.contains("澄清") || question == "什么是本体论" {
            return Clarifying.execute(inv, tools, cancel).await;
        }
        if matches!(
            inv.entry.executor.as_str(),
            "article.early-planner"
                | "article.preparation-planner"
                | "article.rapid-preparation-planner"
        ) && question == "给零基础读者解释哲学中的本体论，提供两个哲学例子"
        {
            let sample = json!({
                "kind":"alignment","value":{
                    "purpose":"technical_research",
                    "basis":{
                        "audience":"对哲学没有基础的读者", "purpose":"读者能复述哲学本体论的问题，并在两个具体场景中辨认它。",
                        "deliverables":["一份中文入门解释，包含一个定义和两个例子"],
                        "scope":["哲学本体论的核心问题", "两个场景中的存在与类别问题"],
                        "non_goals":["数据建模及知识工程中的本体"], "constraints":["避免未解释的哲学术语"],
                        "requirements":[
                            {"id":"R1","result":"解释哲学本体论研究什么","completion":"用通俗定义说明什么存在、存在者如何分类两个问题，并解释必要术语。","origins":[{"kind":"original"}]},
                            {"id":"R2","result":"用两个场景说明如何提出本体论问题","completion":"给出两个不同的例子，各说明讨论对象、提出的问题，以及它为什么属于本体论。","origins":[{"kind":"original"}]}
                        ],
                        "assumptions":[],"unknowns":[]
                    },
                    "coverage":{"selection_reason":"先建立术语边界，再用保存的来源核对定义和例子。","requirements":[
                        {"requirement_id":"R1","work_nodes":["scope","collect","synthesize","revise"],"output":"article","check":"semantic"},
                        {"requirement_id":"R2","work_nodes":["analyze","synthesize","revise"],"output":"article","check":"semantic"}
                    ]}
                }
            });
            tools
                .call("artifact.write", json!({"slot":"proposal","value":sample}))
                .await
                .unwrap();
            return ExecutionOutcome::Completed {
                usage: json!({"controlled_fixture":true}),
            };
        }
        let verdict = if question.contains("未达标") {
            "fail"
        } else if question.contains("检查错误") {
            "error"
        } else {
            "pass"
        };
        Agent {
            final_verdict: verdict,
        }
        .execute(inv, tools, cancel)
        .await
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Manual controlled Goal browser host; explicit private store/port, zero models; never article-quality acceptance"]
async fn browser_goal_host() {
    let store = std::path::PathBuf::from(
        std::env::var_os("INQUIRY_GOAL_TEST_STORE").expect("explicit private store"),
    );
    assert!(store.is_absolute());
    let port: u16 = std::env::var("INQUIRY_GOAL_TEST_PORT")
        .unwrap()
        .parse()
        .unwrap();
    let confirmed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let agent = Arc::new(BrowserAgent {
        stop_confirmed: confirmed.clone(),
    });
    let bindings = orchestration::bindings(agent.clone(), "controlled-browser-zero-models".into())
        .executor("article.collect", agent);
    let (registry, options) =
        orchestration::registry(Path::new(env!("CARGO_MANIFEST_DIR")), &bindings).unwrap();
    let runtime = Arc::new(
        Runtime::open_orchestrated(
            inquiry::budget::runtime_options(store),
            vec![],
            bindings,
            registry,
            options,
            None,
        )
        .await
        .unwrap(),
    );
    let app = inquiry::web::router(inquiry::web::Host {
        runtime: runtime.clone(),
        definition_digest: String::new(),
        port,
        session: uuid::Uuid::new_v4().to_string(),
        web_dir: std::env::var_os("INQUIRY_GOAL_TEST_WEB")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("web/dist")),
        search_provider: "duckduckgo-html",
        goal_limits: inquiry::orchestration::limits(),
    });
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .unwrap();
    println!(
        "Controlled Goal browser fixture http://127.0.0.1:{port}; zero models. Use questions containing 达标/未达标/检查错误/澄清/停止未确认. Synthetic articles are not quality evidence."
    );
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            tokio::signal::ctrl_c().await.unwrap();
            confirmed.store(true, std::sync::atomic::Ordering::SeqCst);
        })
        .await
        .unwrap();
    runtime.shutdown().await.unwrap();
}

struct RecoveryProbe;
#[async_trait]
impl Executor for RecoveryProbe {
    fn capabilities(&self) -> ExecutorCapabilities {
        ExecutorCapabilities::MANAGED
    }
    fn enforces_json_candidate_limit(&self) -> bool {
        true
    }
    async fn execute(
        &self,
        inv: Invocation,
        tools: Arc<dyn ToolBridge>,
        cancel: CancellationToken,
    ) -> ExecutionOutcome {
        match tools.goal_context().unwrap().role {
            GoalRunRole::Planner { .. } => {
                Agent {
                    final_verdict: "pass",
                }
                .execute(inv, tools, cancel)
                .await
            }
            GoalRunRole::NodeMember { node_id, .. } if node_id == "scope" => {
                tools.call("artifact.write",json!({"slot":"plan","value":{"subquestions":["Recovery fixture"],"search_queries":["q"],"stop_reason":"Controlled test; zero models"}})).await.unwrap();
                ExecutionOutcome::Completed {
                    usage: json!({"model":false}),
                }
            }
            GoalRunRole::NodeMember { node_id, .. } if node_id == "analyze" => {
                tools.call("artifact.write",json!({"slot":"analysis","value":{"evidence":[],"judgments":[],"decision":"need_input","gaps":["Temporary source unavailable"],"coverage":[],"search_queries":["q"]}})).await.unwrap();
                ExecutionOutcome::Completed {
                    usage: json!({"model":false}),
                }
            }
            _ => ExecutionOutcome::Failed {
                code: "probe_complete".into(),
                message: "Stop after both native collection rounds; zero models".into(),
            },
        }
    }
}
#[derive(Default)]
struct RecoveryScript {
    delay_ms: u64,
    supplement_unavailable: bool,
    searches: std::sync::atomic::AtomicUsize,
    fetches: std::sync::Mutex<Vec<(String, String)>>,
}
struct RecoveryTool {
    id: &'static str,
    script: Arc<RecoveryScript>,
}
#[async_trait]
impl DomainTool for RecoveryTool {
    fn spec(&self) -> ToolSpec {
        if self.id == "inquiry.search" {
            inquiry::domain::Search::default().spec()
        } else {
            article::FetchSource.spec()
        }
    }
    async fn call(&self, context: ToolContext, args: Value) -> Result<ToolOutput> {
        if self.id == "inquiry.search" {
            if self.script.supplement_unavailable
                && matches!(context.goal().map(|g| &g.role),Some(GoalRunRole::NodeMember {node_id,..}) if node_id=="supplement")
            {
                self.script
                    .searches
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                return Ok(ToolOutput::json(
                    json!({"query":"q","status":"unavailable","results":[],"retryable":false,"fetch_attempts":0,"upstream_requests":null,"reason":"Controlled search unavailable"}),
                ));
            }
            if self
                .script
                .searches
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                == 0
            {
                return Ok(ToolOutput::json(
                    json!({"query":"q","status":"unavailable","results":[],"retryable":true,"retry_after_ms":self.script.delay_ms.max(1),"fetch_attempts":1,"upstream_requests":null}),
                ));
            }
            return Ok(ToolOutput::json(
                json!({"query":"q","status":"discovered","retryable":false,"fetch_attempts":1,"results":(["transient","saved","denied","not-found","saved","later"].iter().map(|p|json!({"url":format!("https://example.com/{p}")})).collect::<Vec<_>>())}),
            ));
        }
        let GoalRunRole::NodeMember { node_id, .. } = &context.goal().unwrap().role else {
            panic!("non-node fetch")
        };
        let url = args["url"].as_str().unwrap();
        self.script
            .fetches
            .lock()
            .unwrap()
            .push((node_id.clone(), url.into()));
        let usable = url.ends_with("saved")
            || url.ends_with("later")
            || (url.ends_with("transient") && node_id == "supplement");
        let status = if usable {
            "captured"
        } else if url.ends_with("denied") {
            "denied"
        } else {
            "unavailable"
        };
        let http = if usable {
            Some(200)
        } else if url.ends_with("not-found") {
            Some(404)
        } else {
            None
        };
        let raw = if usable {
            use base64::Engine;
            use std::io::Write;
            let body = b"Controlled exact original body";
            let mut gzip =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            gzip.write_all(body).unwrap();
            json!({"encoding":"gzip","body_bytes":body.len(),"body_sha256":inquiry::domain::hash(body),"base64":base64::engine::general_purpose::STANDARD.encode(gzip.finish().unwrap())})
        } else {
            Value::Null
        };
        Ok(ToolOutput::json(
            json!({"fact":{"requested_url":url,"usable":usable,"fetch_status":status,"http_status":http,"reason":"Controlled fixture; not real source"},"paragraphs":if usable {vec!["Controlled saved text"]} else {vec![]},"raw":raw}),
        ))
    }
}
#[tokio::test]
async fn native_goal_recovers_search_and_retries_only_temporary_sources_in_supplement() {
    let script = Arc::new(RecoveryScript::default());
    let mut bindings =
        orchestration::bindings(Arc::new(RecoveryProbe), "native-recovery-fixture".into());
    for id in ["inquiry.search", "inquiry.article_fetch"] {
        bindings = bindings.tool(Arc::new(RecoveryTool {
            id,
            script: script.clone(),
        }));
    }
    let fixture = HttpFixture::with_bindings(bindings).await;
    let id = fixture.create("native-recovery").await;
    let view = fixture.wait(&id, "failed").await;
    let outputs = view["outputs"].as_array().unwrap();
    let corpus = |stage: &str| {
        outputs
            .iter()
            .find(|o| o["stage"] == stage && o["artifact"]["slot"] == "corpus")
            .unwrap()["value"]
            .clone()
    };
    let first = corpus("collect");
    let second = corpus("supplement");
    assert_eq!(first["sources"].as_array().unwrap().len(), 5);
    assert_eq!(first["sources"][0]["fact"]["usable"], false);
    assert_eq!(first["searches"][0]["status"], "discovered");
    assert_eq!(
        first["searches"][0]["recovery"]["previous_results"][0]["status"],
        "unavailable"
    );
    assert_eq!(second["sources"].as_array().unwrap().len(), 1);
    assert_eq!(
        second["sources"][0]["fact"]["requested_url"],
        "https://example.com/transient"
    );
    assert_eq!(second["sources"][0]["fact"]["usable"], true);
    assert_eq!(script.searches.load(std::sync::atomic::Ordering::SeqCst), 3);
    assert_eq!(
        script
            .fetches
            .lock()
            .unwrap()
            .iter()
            .filter(|(node, _)| node == "supplement")
            .count(),
        1
    );
    assert_eq!(view["goal"]["nodes"]["supplement"]["status"], "succeeded");
    fixture.runtime.shutdown().await.unwrap();
}
#[tokio::test]
async fn public_goal_cancel_during_native_search_cooldown_stops_before_retry_or_fetch() {
    let script = Arc::new(RecoveryScript {
        delay_ms: 60000,
        ..Default::default()
    });
    let mut bindings =
        orchestration::bindings(Arc::new(RecoveryProbe), "native-cancel-fixture".into());
    for id in ["inquiry.search", "inquiry.article_fetch"] {
        bindings = bindings.tool(Arc::new(RecoveryTool {
            id,
            script: script.clone(),
        }));
    }
    let fixture = HttpFixture::with_bindings(bindings).await;
    let id = fixture.create("cancel-native-cooldown").await;
    tokio::time::timeout(Duration::from_secs(10), async {
        while script.searches.load(std::sync::atomic::Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let (_, before) = fixture
        .request("GET", &format!("/api/research/{id}"), None)
        .await;
    let (code,result)=fixture.request("POST",&format!("/api/research/{id}/cancel"),Some(json!({"request_key":"stop-cooldown","expected_revision":before["snapshot"]["revision"]}))).await;
    assert_eq!(code, 200, "{result}");
    fixture.wait(&id, "cancelled").await;
    fixture.runtime.shutdown().await.unwrap();
    assert_eq!(script.searches.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(script.fetches.lock().unwrap().is_empty());
}

#[tokio::test]
async fn supplement_uses_prior_actual_discovery_when_new_search_is_unavailable() {
    let script = Arc::new(RecoveryScript {
        supplement_unavailable: true,
        ..Default::default()
    });
    let mut bindings =
        orchestration::bindings(Arc::new(RecoveryProbe), "cached-retry-fixture".into());
    for id in ["inquiry.search", "inquiry.article_fetch"] {
        bindings = bindings.tool(Arc::new(RecoveryTool {
            id,
            script: script.clone(),
        }));
    }
    let fixture = HttpFixture::with_bindings(bindings).await;
    let id = fixture.create("cached-retry").await;
    let view = fixture.wait(&id, "failed").await;
    fixture.runtime.shutdown().await.unwrap();
    let outputs = view["outputs"].as_array().unwrap();
    let first = outputs
        .iter()
        .find(|o| o["stage"] == "collect" && o["artifact"]["slot"] == "corpus")
        .unwrap();
    let second = outputs
        .iter()
        .find(|o| o["stage"] == "supplement" && o["artifact"]["slot"] == "corpus")
        .unwrap();
    assert_eq!(
        second["value"]["sources"].as_array().unwrap().len(),
        1,
        "previous actual discovery was lost when new search failed"
    );
    let source = &second["value"]["sources"][0];
    assert_eq!(
        source["fact"]["requested_url"],
        "https://example.com/transient"
    );
    assert_eq!(source["fact"]["usable"], true);
    assert_eq!(source["origin"], "search:q");
    assert_eq!(
        source["fact"]["retry_of"],
        json!({"artifact_id":first["artifact"]["id"],"sha256":first["artifact"]["sha256"],"source_id":"r1s1"})
    );
    assert_eq!(first["value"]["sources"][0]["fact"]["usable"], false);
    assert_eq!(second["value"]["searches"][0]["status"], "unavailable");
}

struct NumericReportProbe(Arc<std::sync::Mutex<Vec<bool>>>);
#[async_trait]
impl Executor for NumericReportProbe {
    fn capabilities(&self) -> ExecutorCapabilities {
        ExecutorCapabilities::MANAGED
    }
    fn enforces_json_candidate_limit(&self) -> bool {
        true
    }
    async fn execute(
        &self,
        inv: Invocation,
        tools: Arc<dyn ToolBridge>,
        cancel: CancellationToken,
    ) -> ExecutionOutcome {
        if !matches!(tools.goal_context().unwrap().role,GoalRunRole::NodeMember{node_id,..} if node_id=="draft")
        {
            return Agent {
                final_verdict: "pass",
            }
            .execute(inv, tools, cancel)
            .await;
        }
        let analysis = inv
            .artifacts
            .iter()
            .find(|a| a.slot == "analysis" && a.state_id.contains("synthesize"))
            .unwrap();
        let response = tools
            .call("artifact.read", json!({"id":analysis.id}))
            .await
            .unwrap();
        let value: Value = serde_json::from_str(response["text"].as_str().unwrap()).unwrap();
        let mut citation = value["evidence"][0].clone();
        citation.as_object_mut().unwrap().remove("id");
        let bad = json!({"answer_status":"answered","conclusion":"Saved material [E01].","citations":[citation],"limitations":[]});
        let rejected = tools
            .call("artifact.write", json!({"slot":"report","value":bad}))
            .await
            .is_err();
        let partial=tools.call("artifact.write",json!({"slot":"report","value":{"answer_status":"insufficient_evidence","conclusion":"No evidence yet.","citations":[],"limitations":["Controlled fixture"]}})).await.is_ok();
        let mut corrected = bad;
        corrected["conclusion"] = json!("Saved material [1].");
        let good = tools
            .call("artifact.write", json!({"slot":"report","value":corrected}))
            .await
            .is_ok();
        *self.0.lock().unwrap() = vec![rejected, partial, good];
        ExecutionOutcome::Completed {
            usage: json!({"model":false,"controlled_fixture":true}),
        }
    }
}
#[tokio::test]
async fn report_submission_requires_numeric_markers_and_allows_in_run_correction() {
    let results = Arc::new(std::sync::Mutex::new(vec![]));
    let fixture = HttpFixture::new(Arc::new(NumericReportProbe(results.clone()))).await;
    let id = fixture.create("numeric-report-contract").await;
    fixture.wait(&id, "completed").await;
    fixture.runtime.shutdown().await.unwrap();
    assert_eq!(
        *results.lock().unwrap(),
        vec![true, true, true],
        "opaque-only markers must fail before candidate acceptance, empty-source partial and corrected numeric report remain admissible"
    );
}

struct NativeDiscoveryProbe;
#[async_trait]
impl Executor for NativeDiscoveryProbe {
    fn enforces_json_candidate_limit(&self) -> bool {
        true
    }
    fn capabilities(&self) -> ExecutorCapabilities {
        ExecutorCapabilities::MANAGED
    }
    async fn execute(
        &self,
        inv: Invocation,
        tools: Arc<dyn ToolBridge>,
        cancel: CancellationToken,
    ) -> ExecutionOutcome {
        if let Some(GoalRunContext {
            role: GoalRunRole::NodeMember { node_id, .. },
            ..
        }) = tools.goal_context()
            && matches!(node_id.as_str(), "scope" | "analyze")
        {
            // This is explicitly a trusted controlled receipt, never a real model/search claim.
            let value=article::discovery::project(&json!({"version":1,"runId":format!("fixture-{node_id}"),"contextId":"fixture-context","mode":"live","complete":true,"items":[{"nativeItemId":"search-1","phase":"completed","query":"q","action":{"type":"search","query":"q","queries":null},"results":[{"type":"text_result","url":if node_id=="scope" {"https://example.com/transient"}else{"https://example.com/saved"},"title":"Controlled receipt"}]}]}),true).unwrap();
            tools
                .call(
                    "artifact.write",
                    json!({"slot":"discoveries","value":value}),
                )
                .await
                .unwrap();
        }
        RecoveryProbe.execute(inv, tools, cancel).await
    }
}
#[tokio::test]
async fn native_discovery_uses_round_receipts_and_fetches_without_http_search_fallback() {
    let probe = Arc::new(NativeDiscoveryProbe);
    let script = Arc::new(RecoveryScript::default());
    let mut bindings = orchestration::native_bindings(
        probe.clone(),
        probe.clone(),
        probe,
        "native-discovery-fixture".into(),
    );
    for id in ["inquiry.search", "inquiry.article_fetch"] {
        bindings = bindings.tool(Arc::new(RecoveryTool {
            id,
            script: script.clone(),
        }));
    }
    let fixture = HttpFixture::with_bindings(bindings).await;
    let id = fixture.create("controlled-native-discovery").await;
    let view = fixture.wait(&id, "failed").await;
    assert_eq!(
        script.searches.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "HTTP search must never be called"
    );
    let runs = view["goal"]["runs"].as_object().unwrap();
    let scope = runs
        .values()
        .find(|r| r["entry_ref"] == "article-scope@1")
        .unwrap();
    assert_eq!(scope["budget"]["policy"]["max_run_ms"], 300000);
    let initial = runs
        .values()
        .find(|r| r["entry_ref"] == "article-initial-analysis@1")
        .unwrap();
    assert_eq!(initial["budget"]["policy"]["max_run_ms"], 300000);
    assert_eq!(
        initial["budget"]["policy"]["finalize_before_ms"],
        article::discovery::INITIAL_ANALYSIS_FINALIZE_BEFORE_MS
    );
    assert!(
        initial["budget"]["policy"]["finalize_before_ms"]
            .as_u64()
            .unwrap()
            < initial["budget"]["policy"]["max_run_ms"].as_u64().unwrap()
    );
    let synthesis = runs
        .values()
        .find(|r| r["entry_ref"] == "article-analysis@1")
        .unwrap();
    assert_eq!(synthesis["budget"]["policy"]["max_run_ms"], 450000);
    assert_eq!(
        synthesis["budget"]["policy"]["finalize_before_ms"],
        article::revise::REVISE_FINALIZE_BEFORE_MS
    );
    assert!(
        synthesis["budget"]["policy"]["finalize_before_ms"]
            .as_u64()
            .unwrap()
            < synthesis["budget"]["policy"]["max_run_ms"]
                .as_u64()
                .unwrap()
    );
    assert_eq!(view["goal"]["limits"]["max_wall_ms"], 1800000);
    let outputs = view["outputs"].as_array().unwrap();
    for (stage, run) in [
        ("collect", "fixture-scope"),
        ("supplement", "fixture-analyze"),
    ] {
        let corpus = &outputs
            .iter()
            .find(|o| o["stage"] == stage && o["artifact"]["slot"] == "corpus")
            .unwrap()["value"];
        assert!(
            corpus["searches"][0]["origin"]
                .as_str()
                .unwrap()
                .contains(run)
        );
        assert!(
            corpus["sources"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["origin"].as_str().unwrap().starts_with("native-search:"))
        );
    }
    let fetches = script.fetches.lock().unwrap().clone();
    assert!(fetches.contains(&("collect".into(), "https://example.com/transient".into())));
    assert!(fetches.contains(&("supplement".into(), "https://example.com/transient".into())));
    assert!(fetches.contains(&("supplement".into(), "https://example.com/saved".into())));
    fixture.runtime.shutdown().await.unwrap();
}

struct SourceReadProbe(Arc<std::sync::Mutex<Vec<Value>>>);
#[async_trait]
impl Executor for SourceReadProbe {
    fn capabilities(&self) -> ExecutorCapabilities {
        ExecutorCapabilities::MANAGED
    }
    fn enforces_json_candidate_limit(&self) -> bool {
        true
    }
    async fn execute(
        &self,
        inv: Invocation,
        tools: Arc<dyn ToolBridge>,
        cancel: CancellationToken,
    ) -> ExecutionOutcome {
        if matches!(tools.goal_context().map(|c|c.role),Some(GoalRunRole::NodeMember{node_id,..})if node_id=="analyze")
        {
            let a = inv.artifacts.iter().find(|a| a.slot == "corpus").unwrap();
            let index = tools
                .call("inquiry.article_source", json!({"artifact_id":a.id}))
                .await
                .unwrap();
            let mut codes = Vec::new();
            for limit in [10, 20, 30, 50, 60, 100] {
                let result = tools
                    .call(
                        "inquiry.article_source",
                        json!({"artifact_id":a.id,"source_id":"r1s1","start":0,"limit":limit}),
                    )
                    .await;
                codes.push(result.unwrap_err().code);
            }
            let page = tools
                .call(
                    "inquiry.article_source",
                    index["result"]["read_example"].clone(),
                )
                .await
                .unwrap();
            let hits = tools
                .call(
                    "inquiry.article_source",
                    json!({"artifact_id":a.id,"keyword":"mechanism"}),
                )
                .await
                .unwrap();
            let miss = tools
                .call(
                    "inquiry.article_source",
                    json!({"artifact_id":a.id,"keyword":"not-in-the-saved-paragraph"}),
                )
                .await
                .unwrap();
            self.0.lock().unwrap().push(
                json!({"index":index["result"],"page":page["result"],"rejected_codes":codes,"hits":hits["result"],"miss":miss["result"]}),
            );
            return ExecutionOutcome::Failed {
                code: "probe_complete".into(),
                message: "Controlled source reading contract complete; zero models".into(),
            };
        }
        Agent {
            final_verdict: "fail",
        }
        .execute(inv, tools, cancel)
        .await
    }
}
#[tokio::test]
async fn source_index_gives_valid_example_and_historical_oversized_limits_remain_rejected() {
    let results = Arc::new(std::sync::Mutex::new(Vec::new()));
    let probe = Arc::new(SourceReadProbe(results.clone()));
    let b = orchestration::bindings(probe.clone(), "source-reading-contract-fixture".into())
        .executor("article.collect", probe);
    let fixture = HttpFixture::with_bindings(b).await;
    let id = fixture.create("controlled-source-read-contract").await;
    fixture.wait(&id, "failed").await;
    let records = results.lock().unwrap().clone();
    assert_eq!(records.len(), 1);
    let r = &records[0];
    assert_eq!(r["index"]["read_limits"]["max_paragraphs"], 8);
    assert_eq!(r["index"]["read_example"]["limit"], 5);
    assert_eq!(r["rejected_codes"].as_array().unwrap().len(), 6);
    assert_eq!(r["page"]["sha256"], r["index"]["sha256"]);
    assert_eq!(r["page"]["source_id"], "r1s1");
    assert_eq!(r["page"]["paragraphs"][0]["paragraph"], 0);
    assert_eq!(r["hits"]["hits"].as_array().unwrap().len(), 1);
    assert_eq!(r["hits"]["hits"][0]["source_id"], "r1s1");
    assert_eq!(r["hits"]["hits"][0]["paragraph"], 0);
    let excerpt = r["hits"]["hits"][0]["excerpt"].as_str().unwrap();
    assert!(excerpt.chars().count() <= 180);
    assert!(
        "A saved official statement with a real mechanism and limitation.".starts_with(excerpt)
    );
    assert!(r["miss"]["hits"].as_array().unwrap().is_empty());
    assert_eq!(r["page"]["has_more"], false);
    assert!(r["page"]["next_start"].is_null());
    fixture.runtime.shutdown().await.unwrap();
}
