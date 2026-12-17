use super::task_plan_revision::PlanRevision;
use super::task_progress::{
    ProgressUpdate, QuestionResolutionItem, StepCompletionItem, TaskProgress,
};
use super::task_understanding::TaskContract;
use super::tool_execution_gateway::{ToolExecutionReceipt, ToolExecutionStatus};
use super::tool_policy::ToolRisk;
use serde_json::json;

#[test]
fn critical_review_requires_actual_clean_reanalysis_not_success_text_or_unrelated_test() {
    let mut p = TaskProgress::default();
    let mut review = receipt("reject", "code_review", ToolRisk::ReadOnly, false);
    review.result =
        json!({"stats":{"critical_count":1},"total_files_analyzed":1,"review_scope":["source.js"]});
    p.observe(&review);
    assert!(p.completion_gap().unwrap().contains("code_review"));
    p.observe(&receipt(
        "test",
        "run_command",
        ToolRisk::ProcessControl,
        true,
    ));
    assert!(p.completion_gap().is_some());
    review.result = json!({"stats":{"critical_count":0},"total_files_analyzed":0});
    p.observe(&review);
    assert!(
        p.completion_gap().is_some(),
        "empty review cannot dismiss findings"
    );
    review.call_id = "unrelated".into();
    review.result =
        json!({"stats":{"critical_count":0},"total_files_analyzed":1,"review_scope":["other.js"]});
    p.observe(&review);
    assert!(
        p.completion_gap().is_some(),
        "reviewing an unrelated file cannot clear rejection"
    );
    review.call_id = "clean".into();
    review.result =
        json!({"stats":{"critical_count":0},"total_files_analyzed":1,"review_scope":["source.js"]});
    p.observe(&review);
    assert!(p.completion_gap().is_none());
}

#[test]
fn run_bound_planning_rejects_weakened_delivery_before_acknowledgement() {
    use crate::domains::agent_cognitive::executor::ToolExecutor;
    use crate::services::brain::tools::plan_task::RunBoundPlanTaskTool;
    use std::sync::{Arc, Mutex};
    let dir = tempfile::tempdir().unwrap();
    let mut progress = TaskProgress::default();
    progress.configure_delivery(dir.path(), "s", "r").unwrap();
    let mut original = plan();
    original.delivery = Some(
        serde_json::from_value(
            json!({"version":1,"scope":"implementation", "target":"target",
        "artifacts":[{"id":"rule","path":"rule.json","required":true}]}),
        )
        .unwrap(),
    );
    progress.apply_plan(original.clone());
    progress.observe(&receipt(
        "read-source",
        "view_file",
        ToolRisk::ReadOnly,
        false,
    ));
    progress
        .update(ProgressUpdate::CompleteStep {
            step_id: "inspect".into(),
            receipt_ids: vec!["read-source".into()],
        })
        .unwrap();
    let shared = Arc::new(Mutex::new(progress));
    let before = shared.lock().unwrap().snapshot();
    let tool = RunBoundPlanTaskTool(shared.clone());
    let mut weakened = original.clone();
    weakened.delivery.as_mut().unwrap().artifacts[0].required = false;
    assert!(
        tool.execute(serde_json::to_value(weakened).unwrap())
            .unwrap_err()
            .contains("required delivery artifacts")
    );
    assert_eq!(
        shared.lock().unwrap().snapshot(),
        before,
        "rejection must retain existing plan and progress"
    );
    assert_eq!(
        tool.execute(serde_json::to_value(original).unwrap())
            .unwrap()["status"],
        "planned"
    );
}

fn plan() -> TaskContract {
    TaskContract::from_value(json!({
        "interpretation": "Inspect, implement and verify the requested change",
        "success_criteria": ["The original requirements are covered"],
        "steps": [
            {"id": "inspect", "goal": "Find the actual contract", "acceptance": "Relevant source read", "evidence_kind": "observation"},
            {"id": "change", "goal": "Apply the requested change", "acceptance": "Source updated", "depends_on": ["inspect"], "evidence_kind": "mutation"},
            {"id": "verify", "goal": "Check the change", "acceptance": "Checks passed", "depends_on": ["change"], "evidence_kind": "verification"}
        ],
        "open_questions": [{"question": "What does the workspace require?", "source": "workspace"}]
    })).unwrap()
}

fn receipt(id: &str, name: &str, risk: ToolRisk, verification: bool) -> ToolExecutionReceipt {
    ToolExecutionReceipt {
        call_id: id.into(),
        name: name.into(),
        status: ToolExecutionStatus::Succeeded,
        duration_ms: 0,
        result: json!({}),
        original_result_chars: 0,
        truncated: false,
        stored_result_reference: None,
        risk,
        verification,
    }
}

#[test]
fn native_note_does_not_invalidate_code_check_or_create_a_quality_receipt() {
    let mut runtime = TaskProgress::default();
    let contract=TaskContract::from_value(json!({"interpretation":"verify current code","success_criteria":["actual check"],
        "steps":[{"id":"verify","goal":"check code","acceptance":"quality passed","evidence_kind":"verification"}]})).unwrap();
    runtime.apply_plan(contract);
    runtime.observe(&receipt(
        "quality",
        "run_command",
        ToolRisk::ProcessControl,
        true,
    ));
    runtime.observe(&receipt(
        "note",
        "super_memory",
        ToolRisk::WorkspaceMutation,
        false,
    ));
    assert!(complete(&mut runtime, "verify", &["note"]).is_err());
    complete(&mut runtime, "verify", &["quality"]).unwrap();
    assert!(runtime.completion_gap().is_none());
    runtime.observe(&receipt(
        "edit",
        "replace_in_file",
        ToolRisk::WorkspaceMutation,
        false,
    ));
    assert!(runtime.completion_gap().is_some());
}

#[test]
fn completed_plan_and_quality_receipt_do_not_replace_required_physical_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let mut progress = TaskProgress::default();
    progress
        .configure_delivery(dir.path(), "session", "run")
        .unwrap();
    let contract = TaskContract::from_value(json!({"interpretation":"generate report","success_criteria":["real report"],
        "steps":[{"id":"check","goal":"check","acceptance":"check ran","evidence_kind":"verification"}],
        "delivery":{"version":1,"scope":"implementation","target":"original target","artifacts":[{"id":"report","path":"report.md"}]}})).unwrap();
    progress.apply_plan(contract);
    progress.observe(&receipt(
        "quality",
        "run_command",
        ToolRisk::ProcessControl,
        true,
    ));
    progress
        .update(ProgressUpdate::CompleteStep {
            step_id: "check".into(),
            receipt_ids: vec!["quality".into()],
        })
        .unwrap();
    assert!(
        progress
            .completion_gap()
            .unwrap()
            .contains("verify_delivery")
    );
    std::fs::write(dir.path().join("report.md"), "physical report").unwrap();
    progress.verify_delivery(&[]).unwrap();
    assert!(progress.completion_gap().is_none());
    std::fs::write(dir.path().join("report.md"), "changed after validation").unwrap();
    assert!(progress.completion_gap().unwrap().contains("stale"));
}

fn complete(
    runtime: &mut TaskProgress,
    step: &str,
    ids: &[&str],
) -> Result<serde_json::Value, String> {
    runtime.update(ProgressUpdate::CompleteStep {
        step_id: step.into(),
        receipt_ids: ids.iter().map(|s| s.to_string()).collect(),
    })
}

#[test]
fn subgoals_require_real_receipts_of_the_right_kind_and_order() {
    let mut runtime = TaskProgress::default();
    runtime.apply_plan(plan());
    assert!(complete(&mut runtime, "inspect", &["invented"]).is_err());
    runtime.observe(&receipt("read", "view_file", ToolRisk::ReadOnly, false));
    runtime.observe(&receipt(
        "write",
        "replace_in_file",
        ToolRisk::WorkspaceMutation,
        false,
    ));
    assert!(complete(&mut runtime, "change", &["write"]).is_err());
    complete(&mut runtime, "inspect", &["read"]).unwrap();
    assert!(complete(&mut runtime, "change", &["read"]).is_err());
    complete(&mut runtime, "change", &["write"]).unwrap();
    assert!(complete(&mut runtime, "verify", &["read"]).is_err());
    runtime.observe(&receipt(
        "test",
        "run_command",
        ToolRisk::ProcessControl,
        true,
    ));
    complete(&mut runtime, "verify", &["test"]).unwrap();
    assert!(runtime.completion_gap().unwrap().contains("question"));
    runtime
        .update(ProgressUpdate::ResolveQuestion {
            question_index: 0,
            receipt_ids: vec!["read".into()],
        })
        .unwrap();
    assert!(runtime.completion_gap().is_none());
    runtime.observe(&receipt(
        "write-again",
        "replace_in_file",
        ToolRisk::WorkspaceMutation,
        false,
    ));
    assert!(runtime.completion_gap().unwrap().contains("verify"));
    assert!(complete(&mut runtime, "verify", &["test"]).is_err());
}

#[test]
fn failed_tools_plans_todos_and_background_processes_are_not_step_evidence() {
    let mut runtime = TaskProgress::default();
    runtime.apply_plan(plan());
    for (id, name, risk) in [
        ("plan", "plan_task", ToolRisk::ReadOnly),
        ("todo", "manage_task", ToolRisk::WorkspaceMutation),
        ("progress", "update_task_progress", ToolRisk::ReadOnly),
        ("background", "run_command", ToolRisk::ProcessControl),
    ] {
        runtime.observe(&receipt(id, name, risk, false));
        assert!(complete(&mut runtime, "inspect", &[id]).is_err());
    }
    let mut failed = receipt("failed", "view_file", ToolRisk::ReadOnly, false);
    failed.status = ToolExecutionStatus::Failed;
    runtime.observe(&failed);
    assert!(complete(&mut runtime, "inspect", &["failed"]).is_err());
}

#[test]
fn foreground_process_facts_are_citable_observations_but_not_mutation_or_verification() {
    let mut runtime = TaskProgress::default();
    runtime.apply_plan(plan());
    let mut observed = receipt(
        "actual-shell-id",
        "run_command",
        ToolRisk::ProcessControl,
        false,
    );
    observed.result = json!({"exit_code":0,"stdout":"actual directory listing"});
    runtime.observe(&observed);
    complete(&mut runtime, "inspect", &["actual-shell-id"]).unwrap();
    assert!(complete(&mut runtime, "change", &["actual-shell-id"]).is_err());
    assert!(!observed.verification);
    assert!(runtime.snapshot().to_string().contains("actual-shell-id"));

    use super::cognitive_runtime::{CognitiveRuntime, CompletionDecision, ReasoningMode};
    let mut investigation =
        CognitiveRuntime::with_mode("分析本地安装应用的技术栈", ReasoningMode::Adaptive);
    investigation.observe_receipt(&observed);
    assert_eq!(investigation.review_completion("已通过真实的命令执行结果查验安装目录及其技术栈，结论基于实际输出；本轮没有改动安装文件，也不把目录信息当成业务播放验证。"), CompletionDecision::Accept);

    for (id, status, result) in [
        (
            "failed-shell",
            ToolExecutionStatus::Failed,
            json!({"exit_code":1}),
        ),
        (
            "background-shell",
            ToolExecutionStatus::Succeeded,
            json!({"process_id":123}),
        ),
    ] {
        let mut bad = receipt(id, "run_command", ToolRisk::ProcessControl, false);
        bad.status = status;
        bad.result = result;
        runtime.observe(&bad);
        assert!(complete(&mut runtime, "inspect", &[id]).is_err());
    }
}

#[test]
fn conservative_process_risk_cannot_bind_a_structured_mutation_step() {
    let mut progress = TaskProgress::default();
    progress.apply_plan(plan());
    let mut command = receipt(
        "inspect-risk",
        "run_command",
        ToolRisk::WorkspaceMutation,
        false,
    );
    command.result = json!({"exit_code":0,"stdout":"unchanged JSON contents"});
    progress.observe(&command);
    complete(&mut progress, "inspect", &["inspect-risk"]).unwrap();
    assert!(complete(&mut progress, "change", &["inspect-risk"]).is_err());
    progress.observe(&receipt(
        "real-edit",
        "write_to_file",
        ToolRisk::WorkspaceMutation,
        false,
    ));
    complete(&mut progress, "change", &["real-edit"]).unwrap();
}

#[test]
fn context_gap_resolution_checks_source_and_real_user_responses() {
    let mut runtime = TaskProgress::default();
    let mut contract = plan();
    contract.open_questions = serde_json::from_value(json!([
        {"question": "Which local API?", "source": "workspace"},
        {"question": "What does the external specification require?", "source": "external"},
        {"question": "Which incompatible behavior does the user prefer?", "source": "user"}
    ]))
    .unwrap();
    runtime.apply_plan(contract);
    runtime.observe(&receipt("local", "view_file", ToolRisk::ReadOnly, false));
    runtime.observe(&receipt("web", "web_fetch", ToolRisk::Network, false));
    runtime.observe(&receipt(
        "empty-answer",
        "ask_user",
        ToolRisk::ReadOnly,
        false,
    ));
    assert!(
        runtime
            .update(ProgressUpdate::ResolveQuestion {
                question_index: 0,
                receipt_ids: vec!["web".into()]
            })
            .is_err()
    );
    assert!(
        runtime
            .update(ProgressUpdate::ResolveQuestion {
                question_index: 1,
                receipt_ids: vec!["local".into()]
            })
            .is_err()
    );
    assert!(
        runtime
            .update(ProgressUpdate::ResolveQuestion {
                question_index: 2,
                receipt_ids: vec!["empty-answer".into()]
            })
            .is_err()
    );
    let mut answer = receipt("answer", "ask_user", ToolRisk::ReadOnly, false);
    answer.result = json!({"requestId": "request", "response": "Preserve the old API"});
    runtime.observe(&answer);
    for (i, id) in ["local", "web", "answer"].into_iter().enumerate() {
        runtime
            .update(ProgressUpdate::ResolveQuestion {
                question_index: i,
                receipt_ids: vec![id.into()],
            })
            .unwrap();
    }
    assert!(
        runtime.snapshot()["questions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|q| q["resolved"] == true)
    );
}

#[test]
fn revised_plans_clear_bindings_without_losing_observed_facts() {
    let mut runtime = TaskProgress::default();
    runtime.apply_plan(plan());
    runtime.observe(&receipt("read", "view_file", ToolRisk::ReadOnly, false));
    complete(&mut runtime, "inspect", &["read"]).unwrap();
    let mut replacement = plan();
    replacement.interpretation.push_str(" with a revised scope");
    runtime.apply_plan(replacement);
    assert!(runtime.completion_gap().unwrap().contains("inspect"));
    complete(&mut runtime, "inspect", &["read"]).unwrap();
    let mut fresh = TaskProgress::default();
    fresh.apply_plan(plan());
    assert!(complete(&mut fresh, "inspect", &["read"]).is_err());
}

#[test]
fn identical_plan_retransmission_preserves_fresh_evidence_and_revision() {
    let mut runtime = verified();
    let before = runtime.snapshot();
    assert!(runtime.completion_gap().is_none());
    assert!(!runtime.apply_plan(plan()));
    assert_eq!(runtime.snapshot(), before);
    assert!(runtime.completion_gap().is_none());
    // A genuine change still invalidates prior completion bindings.
    let mut changed = plan();
    changed
        .success_criteria
        .push("Additional acceptance".into());
    assert!(runtime.apply_plan(changed));
    assert!(runtime.completion_gap().is_some());
}

#[test]
fn evidence_cache_is_bounded_and_preserves_cited_receipts() {
    let mut runtime = TaskProgress::default();
    runtime.apply_plan(plan());
    runtime.observe(&receipt("pinned", "view_file", ToolRisk::ReadOnly, false));
    complete(&mut runtime, "inspect", &["pinned"]).unwrap();
    for i in 0..300 {
        runtime.observe(&receipt(
            &format!("read-{i}"),
            "view_file",
            ToolRisk::ReadOnly,
            false,
        ));
    }
    complete(&mut runtime, "inspect", &["pinned"]).unwrap();
    assert!(
        runtime.snapshot()["recent_evidence"]
            .as_array()
            .unwrap()
            .len()
            <= 12
    );
}

fn verified() -> TaskProgress {
    let mut runtime = TaskProgress::default();
    runtime.apply_plan(plan());
    runtime.observe(&receipt("read", "view_file", ToolRisk::ReadOnly, false));
    complete(&mut runtime, "inspect", &["read"]).unwrap();
    runtime.observe(&receipt(
        "write",
        "replace_in_file",
        ToolRisk::WorkspaceMutation,
        false,
    ));
    complete(&mut runtime, "change", &["write"]).unwrap();
    runtime.observe(&receipt(
        "test",
        "run_command",
        ToolRisk::ProcessControl,
        true,
    ));
    complete(&mut runtime, "verify", &["test"]).unwrap();
    runtime
        .update(ProgressUpdate::ResolveQuestion {
            question_index: 0,
            receipt_ids: vec!["read".into()],
        })
        .unwrap();
    assert!(runtime.completion_gap().is_none());
    runtime
}

#[test]
fn rollback_preserves_requirements_but_rejects_all_old_receipts() {
    let mut runtime = verified();
    let original = runtime
        .render()
        .unwrap()
        .split("[Subgoal Evidence]")
        .next()
        .unwrap()
        .to_string();
    runtime.invalidate_after_rollback();
    assert!(runtime.render().unwrap().starts_with(&original));
    assert!(complete(&mut runtime, "inspect", &["read"]).is_err());
    assert!(complete(&mut runtime, "change", &["write"]).is_err());
    assert!(complete(&mut runtime, "verify", &["test"]).is_err());
    runtime.observe(&receipt("new-read", "view_file", ToolRisk::ReadOnly, false));
    assert!(complete(&mut runtime, "inspect", &["new-read"]).is_ok());
}

#[test]
fn additive_revision_preserves_requirements_and_unaffected_progress_but_rechecks_new_constraints() {
    let mut runtime = verified();
    let result = runtime
        .revise(
            PlanRevision::from_value(json!({
                "base_revision":1, "append_constraints":["dry-run must not write data"],
                "append_success_criteria":["dry-run behavior is tested"]
            }))
            .unwrap(),
        )
        .unwrap();
    assert_eq!(result["plan_revision"], 2);
    assert_eq!(result["retained_steps"], json!(["inspect", "change"]));
    assert_eq!(result["invalidated_steps"], json!(["verify"]));
    assert_eq!(
        result["task_contract"]["success_criteria"][0],
        "The original requirements are covered"
    );
    assert_eq!(runtime.snapshot()["questions"][0]["resolved"], true);
    assert!(complete(&mut runtime, "verify", &["test"]).is_err());
    runtime.observe(&receipt(
        "fresh-test",
        "run_command",
        ToolRisk::ProcessControl,
        true,
    ));
    complete(&mut runtime, "verify", &["fresh-test"]).unwrap();
    assert!(runtime.completion_gap().is_none());
}

#[test]
fn revised_dependency_graph_keeps_inspection_but_requires_fresh_changed_work() {
    let mut runtime = verified();
    let result = runtime.revise(PlanRevision::from_value(json!({
        "base_revision":1,
        "upsert_steps":[
            {"id":"preview", "goal":"Inspect the added dry-run requirement", "acceptance":"New observation", "evidence_kind":"observation", "depends_on":["inspect"]},
            {"id":"change", "goal":"Implement both original behavior and dry-run", "acceptance":"Updated implementation", "evidence_kind":"mutation", "depends_on":["preview"]}
        ]
    })).unwrap()).unwrap();
    let ids: Vec<_> = result["task_contract"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["inspect", "preview", "change", "verify"]);
    assert_eq!(result["retained_steps"], json!(["inspect"]));
    assert!(complete(&mut runtime, "preview", &["read"]).is_err());
    runtime.observe(&receipt("new-read", "view_file", ToolRisk::ReadOnly, false));
    complete(&mut runtime, "preview", &["new-read"]).unwrap();
    assert!(complete(&mut runtime, "change", &["write"]).is_err());
    runtime.observe(&receipt(
        "new-write",
        "replace_in_file",
        ToolRisk::WorkspaceMutation,
        false,
    ));
    complete(&mut runtime, "change", &["new-write"]).unwrap();
    assert!(runtime.completion_gap().unwrap().contains("verify"));
}

#[test]
fn stale_cyclic_over_budget_and_weakened_revisions_leave_state_unchanged() {
    let mut runtime = verified();
    for value in [
        json!({"base_revision":0,"append_constraints":["stale"]}),
        json!({"base_revision":1,"upsert_steps":[{"id":"inspect","goal":"cycle","acceptance":"source","evidence_kind":"observation","depends_on":["verify"]}]}),
        json!({"base_revision":1,"append_constraints":["知".repeat(241)]}),
        json!({"base_revision":1,"upsert_steps":[{"id":"change","goal":"weaken","acceptance":"just read","evidence_kind":"observation"}]}),
    ] {
        let before = format!("{runtime:?}");
        assert!(
            runtime
                .revise(PlanRevision::from_value(value).unwrap())
                .is_err()
        );
        assert_eq!(format!("{runtime:?}"), before);
        assert!(runtime.completion_gap().is_none());
    }
}

#[test]
fn duplicate_delta_is_a_noop_and_full_replacement_invalidates_old_checks() {
    let mut runtime = verified();
    let result = runtime.revise(PlanRevision::from_value(json!({
        "base_revision":1, "append_success_criteria":["The original requirements are covered"]
    })).unwrap()).unwrap();
    assert_eq!(result["status"], "unchanged");
    assert_eq!(result["plan_revision"], 1);
    assert!(runtime.completion_gap().is_none());
    let mut replacement = plan();
    replacement
        .constraints
        .push("A genuinely new constraint".into());
    runtime.apply_plan(replacement);
    complete(&mut runtime, "inspect", &["read"]).unwrap();
    complete(&mut runtime, "change", &["write"]).unwrap();
    assert!(complete(&mut runtime, "verify", &["test"]).is_err());
}

#[test]
fn partial_step_updates_preserve_omitted_fields_and_prerequisites() {
    let mut runtime = verified();
    let result = runtime.revise(PlanRevision::from_value(json!({
        "base_revision":1, "upsert_steps":[{"id":"change", "goal":"Also implement dry-run", "depends_on":[]}]
    })).unwrap()).unwrap();
    let step = result["task_contract"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "change")
        .unwrap();
    assert_eq!(step["evidence_kind"], "mutation");
    assert_eq!(step["acceptance"], "Source updated");
    assert_eq!(step["depends_on"], json!(["inspect"]));
    assert_eq!(result["retained_steps"], json!(["inspect"]));
}

#[test]
fn batch_update_binds_dependent_steps_and_questions_in_one_call_without_producing_evidence() {
    let mut runtime = TaskProgress::default();
    runtime.apply_plan(plan());
    runtime.observe(&receipt("read", "view_file", ToolRisk::ReadOnly, false));
    runtime.observe(&receipt(
        "write",
        "replace_in_file",
        ToolRisk::WorkspaceMutation,
        false,
    ));
    runtime.observe(&receipt(
        "test",
        "run_command",
        ToolRisk::ProcessControl,
        true,
    ));
    let snapshot = runtime
        .update(ProgressUpdate::BatchUpdate {
            steps: vec![
                StepCompletionItem {
                    step_id: "inspect".into(),
                    receipt_ids: vec!["read".into()],
                },
                StepCompletionItem {
                    step_id: "change".into(),
                    receipt_ids: vec!["write".into()],
                },
                StepCompletionItem {
                    step_id: "verify".into(),
                    receipt_ids: vec!["test".into()],
                },
            ],
            questions: vec![QuestionResolutionItem {
                question_index: 0,
                receipt_ids: vec!["read".into()],
            }],
        })
        .unwrap();
    assert!(runtime.completion_gap().is_none());
    assert!(
        snapshot["steps"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["complete"] == true)
    );
    assert_eq!(snapshot["questions"][0]["resolved"], true);
    // Batch progress receipt itself cannot serve as step evidence.
    runtime.observe(&receipt(
        "batch-call",
        "update_task_progress",
        ToolRisk::ReadOnly,
        false,
    ));
    let mut next = TaskProgress::default();
    next.apply_plan(plan());
    next.observe(&receipt(
        "batch-call",
        "update_task_progress",
        ToolRisk::ReadOnly,
        false,
    ));
    assert!(complete(&mut next, "inspect", &["batch-call"]).is_err());
}

#[test]
fn batch_update_rolls_back_atomically_on_invalid_item_and_enforces_bounds() {
    let mut runtime = TaskProgress::default();
    runtime.apply_plan(plan());
    runtime.observe(&receipt("read", "view_file", ToolRisk::ReadOnly, false));
    runtime.observe(&receipt(
        "write",
        "replace_in_file",
        ToolRisk::WorkspaceMutation,
        false,
    ));
    // Empty batch rejected.
    assert!(
        runtime
            .update(ProgressUpdate::BatchUpdate {
                steps: vec![],
                questions: vec![],
            })
            .is_err()
    );
    // Over-limit batch rejected.
    let too_many = (0..21)
        .map(|_| StepCompletionItem {
            step_id: "inspect".into(),
            receipt_ids: vec!["read".into()],
        })
        .collect();
    assert!(
        runtime
            .update(ProgressUpdate::BatchUpdate {
                steps: too_many,
                questions: vec![],
            })
            .unwrap_err()
            .contains("exceeds limit")
    );
    // Partial failure (second step uses wrong receipt kind) must leave first step unbound.
    let before = runtime.snapshot();
    let err = runtime
        .update(ProgressUpdate::BatchUpdate {
            steps: vec![
                StepCompletionItem {
                    step_id: "inspect".into(),
                    receipt_ids: vec!["read".into()],
                },
                StepCompletionItem {
                    step_id: "change".into(),
                    receipt_ids: vec!["read".into()],
                },
            ],
            questions: vec![],
        })
        .unwrap_err();
    assert!(err.contains("steps[1]") && err.contains("change"), "{err}");
    assert_eq!(runtime.snapshot(), before);
}

#[test]
fn completion_gap_lists_all_missing_items_and_fresh_candidates_excluding_stale_verification() {
    let mut runtime = TaskProgress::default();
    runtime.apply_plan(plan());
    runtime.observe(&receipt("read", "view_file", ToolRisk::ReadOnly, false));
    runtime.observe(&receipt(
        "write",
        "replace_in_file",
        ToolRisk::WorkspaceMutation,
        false,
    ));
    runtime.observe(&receipt(
        "old-test",
        "run_command",
        ToolRisk::ProcessControl,
        true,
    ));
    let gap = runtime.completion_gap().unwrap();
    for needle in [
        "inspect",
        "change",
        "verify",
        "question 0",
        "read",
        "write",
        "old-test",
        "batch_update",
    ] {
        assert!(gap.contains(needle), "missing '{needle}' in: {gap}");
    }
    // Mutating again invalidates old-test so it must not be suggested as fresh candidate.
    runtime.observe(&receipt(
        "write-2",
        "replace_in_file",
        ToolRisk::WorkspaceMutation,
        false,
    ));
    let after_edit = runtime.completion_gap().unwrap();
    assert!(!after_edit.contains("old-test"), "{after_edit}");
    assert!(after_edit.contains("write-2"), "{after_edit}");
}
