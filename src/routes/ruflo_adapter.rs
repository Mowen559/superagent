//! RuFloUI 协议全量适配与全景能力可视化路由 (RuFlo Protocol Adapter & Capability Hub)
//! 提供蜂群编排、意识流黑板、工作流管线、智能体池、跨会话记忆以及全量插件透视能力。

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;

use crate::AppState;
use crate::domains::swarm_intelligence::{
    GLOBAL_CONSCIOUSNESS, GLOBAL_SWARM_MANAGER, GLOBAL_WORKFLOW_ENGINE, SwarmNode, SwarmRole,
    SwarmTopology, ThoughtType,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .merge(super::swarm_execution::router())
        // ── 1. 蜂群网络 (Swarm Intelligence) ──
        .route("/api/swarm/status", get(get_swarm_status))
        .route("/api/swarm/health", get(get_swarm_health))
        .route("/api/swarm/init", post(init_swarm))
        .route("/api/swarm/shutdown", post(shutdown_swarm))
        .route("/api/swarm/tasks/enqueue", post(enqueue_swarm_task))
        .route("/api/swarm/tasks/{queue}/stats", get(get_queue_stats))
        .route("/api/swarm/tasks/{queue}/dlq", get(get_queue_dlq))
        // ── 2. 集体意识与共识黑板 (Hive-Mind & Consciousness) ──
        .route("/api/hive-mind/status", get(get_hive_mind_status))
        .route("/api/hive-mind/memory", get(get_hive_mind_memory))
        .route("/api/hive-mind/broadcast", post(broadcast_thought))
        .route("/api/hive-mind/consensus", post(propose_consensus))
        // ── 3. 确定性工作流流水线 (Agentic Workflows) ──
        .route("/api/workflows", get(list_workflows).post(create_workflow))
        .route("/api/workflows/{id}", get(get_workflow))
        .route("/api/workflows/{id}/execute", post(execute_workflow))
        // ── 4. 蜂群智能体全景管理 (Swarm Agents Support) ──
        .route("/api/swarm/agents", get(list_agents))
        .route("/api/swarm/agents/spawn", post(spawn_agent))
        .route("/api/swarm/agents/{id}/status", get(get_agent_status))
        .route("/api/swarm/agents/{id}/health", get(get_agent_health))
        .route("/api/swarm/agents/pool", get(get_agent_pool))
        // ── 5. 跨会话记忆与知识黑板 (Memory Panel Support) ──
        .route("/api/memory", get(list_memory).post(store_memory))
        .route("/api/memory/stats", get(get_memory_stats))
        // ── 6. 透明插件与能力透视 (Plugin & Capability Matrix - Anti-Blackbox) ──
        .route("/api/plugins", get(list_plugins))
        .route("/api/system/capabilities", get(get_system_capabilities))
}

fn registered_node(node: SwarmNode) -> serde_json::Value {
    let settings = crate::config::llm_settings::read_llm_settings();
    let role_str = match &node.role {
        SwarmRole::Leader => "coordinator",
        SwarmRole::Architect => "architect",
        SwarmRole::Coder => "coder",
        SwarmRole::Reviewer => "reviewer",
        SwarmRole::Tester => "tester",
        SwarmRole::Custom(s) => s.as_str(),
    };
    let model = node
        .model_override
        .clone()
        .unwrap_or_else(|| settings.resolved_role_model(role_str));
    let mut view = json!(node);
    view["model"] = json!(model);
    view["executionReady"] = json!(true);
    view["executionState"] = json!("ready");
    view
}

async fn get_swarm_status(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let (report, bus_type) = {
        let mgr = GLOBAL_SWARM_MANAGER.read().unwrap();
        (mgr.status_report(), mgr.message_bus.bus_type())
    };
    let live = super::swarm_bridge::collect_live_swarm(&state);
    let mut nodes: Vec<serde_json::Value> = report.nodes.into_iter().map(registered_node).collect();
    nodes.extend(live.live_children);

    Json(json!({
        "status": if live.active_parents.is_empty() { "ready" } else { "active" },
        "managerReady": true,
        "executionReady": true,
        "topology": report.topology,
        "strategy": report.strategy,
        "messageBus": bus_type,
        "activeAgents": live.active_children_count,
        "activeParentRuns": live.active_parents,
        "registeredAgents": report.total_nodes,
        "totalAgents": nodes.len(),
        "uptime": report.uptime_seconds,
        "nodes": nodes,
        "proposals": report.active_proposals,
    }))
}

async fn get_swarm_health(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let report = GLOBAL_SWARM_MANAGER.read().unwrap().status_report();
    let live = super::swarm_bridge::collect_live_swarm(&state);
    Json(json!({
        "health": "healthy",
        "healthy": true,
        "managerReady": true,
        "executionReady": true,
        "node_count": report.total_nodes + live.live_children.len(),
        "active_count": live.active_children_count,
        "active_parent_runs": live.active_parents.len(),
        "timestamp": chrono::Utc::now().to_rfc3339()
    }))
}

#[derive(Deserialize)]
struct InitSwarmPayload {
    topology: Option<String>,
    strategy: Option<String>,
}

async fn init_swarm(
    State(_state): State<Arc<AppState>>,
    Json(payload): Json<InitSwarmPayload>,
) -> Json<serde_json::Value> {
    let mut mgr = GLOBAL_SWARM_MANAGER.write().unwrap();
    let top = match payload.topology.as_deref() {
        Some("mesh") => Some(SwarmTopology::Mesh),
        Some("star") => Some(SwarmTopology::Star),
        Some("ring") => Some(SwarmTopology::Ring),
        _ => Some(SwarmTopology::Hierarchical),
    };
    mgr.init_swarm(top, payload.strategy);
    Json(json!({
        "ok": true,
        "message": "Swarm reconfigured successfully",
        "operation": "configuration_updated",
        "executionStarted": false,
        "executionReady": true,
        "topology": payload.topology.unwrap_or_else(|| "hierarchical".into())
    }))
}

async fn shutdown_swarm(
    State(state): State<Arc<AppState>>,
) -> (StatusCode, Json<serde_json::Value>) {
    super::swarm_bridge::shutdown_bridge_runs(&state)
}

#[derive(Deserialize)]
struct EnqueueTaskPayload {
    queue: String,
    role: String,
    payload: serde_json::Value,
    priority: Option<u8>,
    #[serde(default, rename = "dispatchToRuntime")]
    dispatch_to_runtime: Option<bool>,
}

async fn enqueue_swarm_task(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<EnqueueTaskPayload>,
) -> Json<serde_json::Value> {
    let bus = GLOBAL_SWARM_MANAGER.read().unwrap().message_bus.clone();
    let mut task = crate::domains::swarm_intelligence::SwarmTaskItem::new(
        &payload.queue,
        &payload.role,
        payload.payload.clone(),
    );
    if let Some(p) = payload.priority {
        task = task.with_priority(p);
    }
    let dispatch = payload.dispatch_to_runtime.unwrap_or(true);
    match bus.enqueue_task(&payload.queue, task).await {
        Ok(task_id) => {
            let mut runtime_receipt = None;
            let mut execution_started = false;
            if dispatch {
                let (code, body) = super::swarm_bridge::spawn_bridge_child(
                    &state,
                    json!({
                        "type": payload.role,
                        "name": payload.queue,
                        "prompt": payload.payload.get("prompt").and_then(|v| v.as_str()).unwrap_or("Execute queued swarm task"),
                        "taskId": payload.payload.get("taskId").and_then(|v| v.as_str()),
                        "workspaceMode": payload.payload.get("workspaceMode").and_then(|v| v.as_str()),
                    }),
                );
                execution_started = code == StatusCode::ACCEPTED;
                runtime_receipt = Some(body.0);
            }
            Json(json!({
                "ok": true,
                "taskId": task_id,
                "state": if execution_started { "dispatched" } else { "queued" },
                "executionStarted": execution_started,
                "runtimeReceipt": runtime_receipt
            }))
        }
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

async fn get_queue_stats(
    State(_state): State<Arc<AppState>>,
    Path(queue): Path<String>,
) -> Json<serde_json::Value> {
    let mgr = GLOBAL_SWARM_MANAGER.read().unwrap();
    let (pending, in_flight, dlq) = mgr.message_bus.queue_stats(&queue);
    Json(
        json!({ "ok": true, "queue": queue, "pending": pending, "inFlight": in_flight, "dlq": dlq }),
    )
}

async fn get_queue_dlq(
    State(_state): State<Arc<AppState>>,
    Path(queue): Path<String>,
) -> Json<serde_json::Value> {
    let bus = GLOBAL_SWARM_MANAGER.read().unwrap().message_bus.clone();
    match bus.get_dlq(&queue).await {
        Ok(items) => Json(json!({ "ok": true, "items": items })),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

async fn get_hive_mind_status(State(_state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let consciousness = GLOBAL_CONSCIOUSNESS.read().unwrap();
    let stream = consciousness.get_recent_stream(20);
    let facts = consciousness.all_facts();
    let durable = consciousness.is_durable();
    Json(json!({
        "status": if durable { "file_backed" } else { "memory_only" },
        "protocol": if durable { "file_backed_swarm_store" } else { "local_in_memory" },
        "durable": durable,
        "storePath": consciousness.store_path_display(),
        "activeStreamSize": stream.len(),
        "blackboardEntries": facts.len(),
        "recentStream": stream
    }))
}

async fn get_hive_mind_memory(State(_state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let consciousness = GLOBAL_CONSCIOUSNESS.read().unwrap();
    Json(json!({
        "stream": consciousness.get_recent_stream(50),
        "blackboard": consciousness.all_facts(),
        "durable": consciousness.is_durable()
    }))
}

#[derive(Deserialize)]
struct BroadcastThoughtPayload {
    source: Option<String>,
    content: String,
    thought_type: Option<String>,
    tags: Option<Vec<String>>,
}

async fn broadcast_thought(
    State(_state): State<Arc<AppState>>,
    Json(payload): Json<BroadcastThoughtPayload>,
) -> Json<serde_json::Value> {
    let mut consciousness = GLOBAL_CONSCIOUSNESS.write().unwrap();
    let ttype = match payload.thought_type.as_deref() {
        Some("hypothesis") => ThoughtType::Hypothesis,
        Some("observation") => ThoughtType::Observation,
        Some("decision") => ThoughtType::Decision,
        Some("warning") => ThoughtType::Warning,
        _ => ThoughtType::Reflection,
    };
    let id = consciousness.record_thought(
        payload.source.as_deref().unwrap_or("agent-coordinator"),
        ttype,
        &payload.content,
        payload.tags.unwrap_or_default(),
    );
    Json(json!({ "ok": true, "thoughtId": id }))
}

#[derive(Deserialize)]
struct ConsensusPayload {
    topic: String,
    options: Vec<String>,
}

async fn propose_consensus(
    State(_state): State<Arc<AppState>>,
    Json(payload): Json<ConsensusPayload>,
) -> Json<serde_json::Value> {
    let mut mgr = GLOBAL_SWARM_MANAGER.write().unwrap();
    let prop_id = mgr.submit_proposal(payload.topic, payload.options);
    Json(json!({ "ok": true, "proposalId": prop_id }))
}

async fn list_workflows(State(_state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let engine = GLOBAL_WORKFLOW_ENGINE.read().unwrap();
    let workflows = engine.list_workflows();
    Json(json!({ "workflows": workflows, "total": workflows.len() }))
}

async fn get_workflow(
    State(_state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let engine = GLOBAL_WORKFLOW_ENGINE.read().unwrap();
    match engine.get_workflow(&id) {
        Some(wf) => Json(json!({ "workflow": wf })),
        None => Json(json!({ "error": "Workflow not found", "workflow": null })),
    }
}

#[derive(Deserialize)]
struct CreateWorkflowPayload {
    name: String,
    description: Option<String>,
}

async fn create_workflow(
    State(_state): State<Arc<AppState>>,
    Json(payload): Json<CreateWorkflowPayload>,
) -> Json<serde_json::Value> {
    let mut engine = GLOBAL_WORKFLOW_ENGINE.write().unwrap();
    let id = engine.create_workflow(
        &payload.name,
        payload
            .description
            .as_deref()
            .unwrap_or("Dynamic Agent Pipeline"),
        vec![],
    );
    Json(json!({ "ok": true, "workflowId": id }))
}

async fn execute_workflow(
    State(_state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    let mut engine = GLOBAL_WORKFLOW_ENGINE.write().unwrap();
    match engine.advance_workflow(&id) {
        Ok(wf) => (StatusCode::OK, Json(json!({ "ok": true, "workflow": wf }))),
        Err(error) => {
            let missing = error == "Workflow not found";
            (
                if missing {
                    StatusCode::NOT_FOUND
                } else {
                    StatusCode::NOT_IMPLEMENTED
                },
                Json(json!({
                    "ok": false,
                    "error": error,
                    "error_code": if missing { "workflow_not_found" } else { "workflow_execution_unavailable" },
                    "executionStarted": false,
                    "executionReady": false
                })),
            )
        }
    }
}

async fn list_agents(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let report = GLOBAL_SWARM_MANAGER.read().unwrap().status_report();
    let live = super::swarm_bridge::collect_live_swarm(&state);
    let mut agents: Vec<serde_json::Value> =
        report.nodes.into_iter().map(registered_node).collect();
    agents.extend(live.live_children);
    Json(json!({ "agents": agents, "total": agents.len() }))
}

async fn spawn_agent(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<serde_json::Value>,
) -> (StatusCode, Json<serde_json::Value>) {
    super::swarm_bridge::spawn_bridge_child(&state, payload)
}

async fn get_agent_status(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let live = super::swarm_bridge::collect_live_swarm(&state);
    if let Some(child) = live
        .live_children
        .into_iter()
        .find(|c| c["id"] == id || c["name"] == id)
    {
        return Json(
            json!({ "agent": child.clone(), "status": child["status"], "executionReady": true }),
        );
    }
    let report = GLOBAL_SWARM_MANAGER.read().unwrap().status_report();
    match report.nodes.into_iter().find(|n| n.id == id) {
        Some(node) => {
            let status = node.status.clone();
            Json(
                json!({ "agent": registered_node(node), "status": status, "executionReady": true }),
            )
        }
        None => Json(json!({ "agent": null, "error": "Agent not found" })),
    }
}

async fn get_agent_health(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let live = super::swarm_bridge::collect_live_swarm(&state);
    if let Some(child) = live
        .live_children
        .into_iter()
        .find(|c| c["id"] == id || c["name"] == id)
    {
        let healthy = child["status"] != "failed" && child["status"] != "timed_out";
        return Json(json!({
            "health": if healthy { "healthy" } else { "degraded" },
            "healthy": healthy,
            "status": child["status"],
            "executionReady": true
        }));
    }
    let report = GLOBAL_SWARM_MANAGER.read().unwrap().status_report();
    match report.nodes.into_iter().find(|n| n.id == id) {
        Some(node) => Json(
            json!({ "health": "healthy", "healthy": true, "status": node.status, "executionReady": true }),
        ),
        None => Json(
            json!({ "health": "unknown", "healthy": false, "status": "offline", "executionReady": false }),
        ),
    }
}

async fn get_agent_pool(State(_state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    Json(json!({
        "pool": [
            { "type": "coordinator", "description": "Swarm lead, strategic task decomposition and consensus orchestrator" },
            { "type": "coder", "description": "High-agency code synthesis and AST refactoring drone" },
            { "type": "reviewer", "description": "Alibaba OpenCodeReview 5-gate noise-filtered static auditor" },
            { "type": "tester", "description": "Test-driven verification and golden benchmark harness" }
        ]
    }))
}

async fn list_memory(State(_state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let consciousness = GLOBAL_CONSCIOUSNESS.read().unwrap();
    let memories: Vec<serde_json::Value> = consciousness
        .all_facts()
        .into_iter()
        .map(|f| {
            json!({
                "key": f.key,
                "value": f.value.to_string(),
                "author": f.author,
                "version": f.version,
                "updatedAt": f.updated_at.to_rfc3339()
            })
        })
        .collect();
    let durable = consciousness.is_durable();
    Json(json!({
        "entries": memories,
        "total": memories.len(),
        "storage": if durable { "file_backed" } else { "process_memory" },
        "durable": durable,
        "storePath": consciousness.store_path_display()
    }))
}

#[derive(Deserialize)]
struct StoreMemoryPayload {
    key: String,
    value: String,
    #[serde(default)]
    author: Option<String>,
}

async fn store_memory(
    State(_state): State<Arc<AppState>>,
    Json(payload): Json<StoreMemoryPayload>,
) -> Json<serde_json::Value> {
    let mut consciousness = GLOBAL_CONSCIOUSNESS.write().unwrap();
    consciousness.set_fact(
        &payload.key,
        serde_json::Value::String(payload.value),
        payload.author.as_deref().unwrap_or("agent-coordinator"),
    );
    Json(json!({ "ok": true, "key": payload.key, "durable": consciousness.is_durable() }))
}

async fn get_memory_stats(State(_state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let consciousness = GLOBAL_CONSCIOUSNESS.read().unwrap();
    let durable = consciousness.is_durable();
    Json(json!({
        "total_facts": consciousness.all_facts().len(),
        "stream_events": consciousness.get_recent_stream(100).len(),
        "status": "ready",
        "storage": if durable { "file_backed" } else { "process_memory" },
        "durable": durable
    }))
}

async fn list_plugins(State(_state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let durable = GLOBAL_CONSCIOUSNESS.read().unwrap().is_durable();
    let core_plugins = vec![
        json!({
            "name": "swarm_orchestrator",
            "category": "Swarm Intelligence",
            "status": "active",
            "executionReady": true,
            "description": "Connected to SubagentRuntime & TaskManager parent-child execution plane."
        }),
        json!({
            "name": "consciousness_stream",
            "category": "Cognitive Reflection",
            "status": "active",
            "storage": if durable { "file_backed" } else { "process_memory" },
            "durable": durable,
            "description": "Hive-mind shared stream of consciousness and durable reactive blackboard."
        }),
        json!({
            "name": "workflow_pipeline",
            "category": "Orchestration",
            "status": "unavailable",
            "executionReady": false,
            "description": "Workflow definitions; real execution receipts are not connected."
        }),
        json!({
            "name": "dynamic_python_tools",
            "category": "Hot-Plugged Extensions",
            "status": "active",
            "description": "Zero-compile Python script tool autoloader (read_file_safe, dynamic_greet)."
        }),
        json!({
            "name": "mcp_server_client",
            "category": "Protocol Bridge",
            "status": "active",
            "description": "Model Context Protocol bridge with stdio & SSE transport."
        }),
    ];
    Json(
        json!({ "plugins": core_plugins, "total": core_plugins.len(), "timestamp": chrono::Utc::now().to_rfc3339() }),
    )
}

async fn get_system_capabilities(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let swarm = GLOBAL_SWARM_MANAGER.read().unwrap().status_report();
    let live = super::swarm_bridge::collect_live_swarm(&state);
    let workflows = GLOBAL_WORKFLOW_ENGINE.read().unwrap().list_workflows();
    let cert = state.certification.list_capabilities();
    Json(json!({
        "version": "0.1.0-superagent",
        "architecture": {
            "dual_brain": true,
            "fast_brain": "Low Latency Triage & Compaction",
            "slow_brain": "Deep Reasoning & Reflection",
            "shell_guard": "PowerShell Alias Sanitization Active",
        },
        "swarm": {
            "topology": swarm.topology,
            "nodes_count": swarm.total_nodes + live.live_children.len(),
            "active_count": live.active_children_count,
            "registered_count": swarm.total_nodes,
            "managerReady": true,
            "executionReady": true
        },
        "workflows_count": workflows.len(),
        "certified_capabilities": cert.len(),
        "transparent_mode": true
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domains::project_management::task_manager::TaskControl;
    use crate::models::task::TaskStatus;
    use crate::services::agent::AgentMessage;
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use tokio::sync::mpsc;
    use tower::ServiceExt;

    async fn request_with_state(
        state: Arc<AppState>,
        method: &str,
        uri: &str,
        body: Option<serde_json::Value>,
    ) -> (StatusCode, serde_json::Value) {
        let app = router().with_state(state);
        let mut builder = Request::builder().method(method).uri(uri);
        let bytes = if let Some(value) = body {
            builder = builder.header("content-type", "application/json");
            Body::from(value.to_string())
        } else {
            Body::empty()
        };
        let response = app.oneshot(builder.body(bytes).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    async fn request(
        method: &str,
        uri: &str,
        body: Option<serde_json::Value>,
    ) -> (StatusCode, serde_json::Value) {
        request_with_state(crate::server::test_state(), method, uri, body).await
    }

    #[tokio::test]
    async fn swarm_bridge_reports_ready_state_and_live_agent_pool() {
        let (status, health) = request("GET", "/api/swarm/health", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(health["health"], "healthy");
        assert_eq!(health["healthy"], true);
        assert_eq!(health["managerReady"], true);
        assert_eq!(health["executionReady"], true);

        let (_, swarm) = request("GET", "/api/swarm/status", None).await;
        assert_eq!(swarm["executionReady"], true);
        assert!(swarm["registeredAgents"].as_u64().unwrap() >= 4);

        let (_, agents) = request("GET", "/api/swarm/agents", None).await;
        assert!(
            agents["agents"]
                .as_array()
                .unwrap()
                .iter()
                .all(|n| n["executionReady"] == true)
        );
        let (_, node_health) = request("GET", "/api/swarm/agents/agent-coder/health", None).await;
        assert_eq!(node_health["healthy"], true);
        let (_, unknown) = request("GET", "/api/swarm/agents/missing/health", None).await;
        assert_eq!(unknown["health"], "unknown");
    }

    #[tokio::test]
    async fn spawn_queues_launch_against_active_parent_and_rejects_when_unbound() {
        let state = crate::server::test_state();
        let (status, missing_parent) = request_with_state(
            state.clone(),
            "POST",
            "/api/swarm/agents/spawn",
            Some(json!({"type":"coder","name":"worker-1"})),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(missing_parent["error_code"], "no_active_parent_run");
        assert_eq!(missing_parent["executionStarted"], false);

        let (parent, _cancel) = state.task_manager.create_task(
            "agent",
            "D:\\deepcloud\\deepcloud",
            Some(json!({"agent": "superagent"})),
        );
        state
            .task_manager
            .update_status(&parent.id, TaskStatus::Running, None);
        let (ctrl_tx, mut ctrl_rx) = mpsc::unbounded_channel();
        assert!(state.task_manager.register_control(&parent.id, ctrl_tx));
        state.task_manager.append_event(
            &parent.id,
            &AgentMessage::Log {
                level: "subagent".into(),
                content: json!({
                    "type": "subagent_runtime",
                    "schemaVersion": 1,
                    "event": "bound",
                    "parent": { "parentRunId": "run-live-1", "parentSessionId": parent.id }
                })
                .to_string(),
            },
        );

        let (status, spawned) = request_with_state(
            state.clone(),
            "POST",
            "/api/swarm/agents/spawn",
            Some(json!({"type":"coder","name":"worker-1","taskId":parent.id,"workspaceMode":"worktree"})),
        ).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(spawned["ok"], true);
        assert_eq!(spawned["executionStarted"], true);
        assert_eq!(spawned["taskId"], parent.id);
        assert!(matches!(
            ctrl_rx.try_recv().unwrap(),
            TaskControl::Subagent(_)
        ));

        let (status, shutdown) = request_with_state(
            state.clone(),
            "POST",
            "/api/swarm/shutdown",
            Some(json!({})),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(shutdown["ok"], true);
        assert_eq!(shutdown["cancelledTasks"], 1);
    }

    #[tokio::test]
    async fn unbound_workflow_execution_preserves_template_and_empty_definition() {
        let (_, before) = request("GET", "/api/workflows/wf-sdd-standard", None).await;
        assert_eq!(before["workflow"]["status"], "pending");
        let (status, execution) =
            request("POST", "/api/workflows/wf-sdd-standard/execute", None).await;
        assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
        assert_eq!(execution["ok"], false);
        assert_eq!(execution["error_code"], "workflow_execution_unavailable");
        let (_, after) = request("GET", "/api/workflows/wf-sdd-standard", None).await;
        assert_eq!(before, after);
        let (status, missing) = request("POST", "/api/workflows/not-present/execute", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(missing["error_code"], "workflow_not_found");
    }

    #[tokio::test]
    async fn blackboard_and_capability_views_report_durable_storage_and_active_orchestrator() {
        let (_, hive) = request("GET", "/api/hive-mind/status", None).await;
        assert_eq!(hive["protocol"], "file_backed_swarm_store");
        assert_eq!(hive["durable"], true);
        let (_, memory) = request("GET", "/api/memory", None).await;
        assert_eq!(memory["storage"], "file_backed");
        assert_eq!(memory["durable"], true);
        let (_, stats) = request("GET", "/api/memory/stats", None).await;
        assert_eq!(stats["durable"], true);
        let (_, plugins) = request("GET", "/api/plugins", None).await;
        let orchestrator = plugins["plugins"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "swarm_orchestrator")
            .unwrap();
        assert_eq!(orchestrator["status"], "active");
        assert_eq!(orchestrator["executionReady"], true);
        let (_, capabilities) = request("GET", "/api/system/capabilities", None).await;
        assert_eq!(capabilities["swarm"]["executionReady"], true);
    }
}
