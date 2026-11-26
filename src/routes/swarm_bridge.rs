//! 运行时蜂群桥接层：把 `ruflo_adapter` 蜂群路由与 `TaskManager` / `SubagentRuntime` 真实执行面打通。
use std::collections::BTreeMap;

use axum::{http::StatusCode, Json};
use serde_json::{json, Value};

use crate::domains::project_management::task_manager::TaskControl;
use crate::models::task::{Task, TaskStatus};
use crate::services::agent::AgentMessage;
use crate::services::brain::subagent_runtime::SubagentControl;
use crate::AppState;

pub struct LiveSwarmProjection {
    pub active_parents: Vec<String>,
    pub active_children_count: usize,
    pub live_children: Vec<Value>,
}

pub fn project_task_children(state: &AppState, task: &Task) -> (Value, Vec<Value>, Vec<Value>) {
    let mut parent = Value::Null;
    let mut children = BTreeMap::<String, Value>::new();
    let mut receipts = Vec::new();
    for (_, event) in state.task_manager.get_events(&task.id) {
        let AgentMessage::Log { level, content } = event else {
            continue;
        };
        if level != "subagent" {
            continue;
        }
        let Ok(frame) = serde_json::from_str::<Value>(&content) else {
            continue;
        };
        if frame["type"] != "subagent_runtime" || frame["schemaVersion"] != 1 {
            continue;
        }
        match frame["event"].as_str() {
            Some("bound") => {
                parent = frame["parent"].clone();
                children.clear();
                receipts.clear();
            }
            Some("snapshot")
                if frame["snapshot"]["handle"]["parentRunId"] == parent["parentRunId"]
                    && frame["snapshot"]["handle"]["parentSessionId"]
                        == parent["parentSessionId"] =>
            {
                if let Some(id) = frame["snapshot"]["handle"]["subagentId"].as_str() {
                    children.insert(id.into(), frame["snapshot"].clone());
                }
            }
            Some("control_receipt") => receipts.push(frame),
            _ => {}
        }
    }
    (parent, children.into_values().collect(), receipts)
}

pub fn collect_live_swarm(state: &AppState) -> LiveSwarmProjection {
    let settings = crate::config::llm_settings::read_llm_settings();
    let mut active_parents = Vec::new();
    let mut active_children_count = 0usize;
    let mut live_children = Vec::new();

    for task in state
        .task_manager
        .list_tasks()
        .into_iter()
        .filter(|t| {
            t.task_type == "agent"
                && t.payload
                    .as_ref()
                    .and_then(|p| p["agent"].as_str())
                    == Some("superagent")
        })
        .take(12)
    {
        if task.status == TaskStatus::Running {
            active_parents.push(task.id.clone());
        }
        let (_, children, _) = project_task_children(state, &task);
        for child in children {
            let role = child["handle"]["role"]
                .as_str()
                .unwrap_or("coder")
                .to_string();
            let raw_state = child["state"].as_str().unwrap_or("unknown");
            let is_active = matches!(raw_state, "starting" | "running" | "cancel_requested");
            if is_active && task.status == TaskStatus::Running {
                active_children_count += 1;
            }
            let id = child["handle"]["subagentId"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            live_children.push(json!({
                "id": id,
                "name": format!("{role}-{}", &id[..id.len().min(8)]),
                "type": role,
                "model": settings.resolved_role_model(&role),
                "status": raw_state,
                "executionReady": true,
                "executionState": raw_state,
                "parentTaskId": task.id,
                "workspaceMode": child["handle"]["toolPolicy"],
                "updatedAt": child["updatedAt"],
                "isChildWorker": true
            }));
        }
    }

    LiveSwarmProjection {
        active_parents,
        active_children_count,
        live_children,
    }
}

pub fn find_active_bound_parent(
    state: &AppState,
    task_id: Option<&str>,
) -> Result<(Task, String), (StatusCode, Json<Value>)> {
    let candidates: Vec<Task> = if let Some(id) = task_id.map(str::trim).filter(|s| !s.is_empty()) {
        state.task_manager.get_task(id).into_iter().collect()
    } else {
        state
            .task_manager
            .list_tasks()
            .into_iter()
            .filter(|t| {
                t.status == TaskStatus::Running
                    && t.task_type == "agent"
                    && t.payload
                        .as_ref()
                        .and_then(|p| p["agent"].as_str())
                        == Some("superagent")
            })
            .collect()
    };

    for task in candidates {
        if task.status != TaskStatus::Running || !state.task_manager.owns_active_run(&task.id) {
            continue;
        }
        let (parent, _, _) = project_task_children(state, &task);
        if let Some(parent_run_id) = parent["parentRunId"].as_str() {
            return Ok((task, parent_run_id.to_string()));
        }
    }

    Err((
        StatusCode::CONFLICT,
        Json(json!({
            "ok": false,
            "error_code": "no_active_parent_run",
            "executionStarted": false,
            "executionReady": true,
            "error": "No active bound parent superagent run; start a parent run or specify active taskId"
        })),
    ))
}

pub fn spawn_bridge_child(state: &AppState, payload: Value) -> (StatusCode, Json<Value>) {
    let role = payload["type"]
        .as_str()
        .or_else(|| payload["role"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("coder")
        .to_string();
    let name = payload["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&role)
        .to_string();
    let prompt = payload["prompt"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("Execute swarm task for role {role}: {name}"));
    let task_id = payload["taskId"].as_str();
    let workspace_mode = payload["workspaceMode"]
        .as_str()
        .filter(|m| matches!(*m, "inherit" | "worktree"))
        .map(ToString::to_string);
    let timeout_seconds = payload["timeoutSeconds"]
        .as_u64()
        .filter(|v| (1..=86400).contains(v));

    let (task, parent_run_id) = match find_active_bound_parent(state, task_id) {
        Ok(found) => found,
        Err(resp) => return resp,
    };

    let correlation_id = payload["correlationId"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("swarm-{}-{}", role, &uuid::Uuid::new_v4().to_string()[..8]));

    let sent = state.task_manager.send_control(
        &task.id,
        TaskControl::Subagent(SubagentControl::Launch {
            parent_run_id,
            correlation_id: correlation_id.clone(),
            role,
            prompt,
            workspace_mode,
            timeout_seconds,
        }),
    );

    if !sent {
        return (
            StatusCode::CONFLICT,
            Json(json!({
                "ok": false,
                "error_code": "parent_control_unavailable",
                "executionStarted": false,
                "executionReady": true,
                "error": "Parent control channel is unavailable"
            })),
        );
    }

    (
        StatusCode::ACCEPTED,
        Json(json!({
            "ok": true,
            "taskId": task.id,
            "correlationId": correlation_id,
            "state": "control_queued",
            "executionStarted": true,
            "executionReady": true,
            "statusSource": "worker_events"
        })),
    )
}

pub fn shutdown_bridge_runs(state: &AppState) -> (StatusCode, Json<Value>) {
    let mut cancelled = 0usize;
    for task in state.task_manager.list_tasks() {
        if !task.status.is_terminal()
            && task.task_type == "agent"
            && task
                .payload
                .as_ref()
                .and_then(|p| p["agent"].as_str())
                == Some("superagent")
            && state.task_manager.cancel_task(&task.id)
        {
            cancelled += 1;
        }
    }
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "operation": "shutdown",
            "cancelledTasks": cancelled,
            "executionReady": true
        })),
    )
}
