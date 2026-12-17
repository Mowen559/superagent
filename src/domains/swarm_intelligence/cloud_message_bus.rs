//! 端云协同蜂群消息总线适配器：本地代码与私有凭据任务留端，无状态角色任务经网关卸载云端 RabbitMQ。
use std::collections::HashMap;
use std::sync::Mutex;

use tokio::sync::broadcast;

use super::message_bus::{LocalQueueBus, SwarmMessageBus, SwarmTaskItem};
use super::swarm_channel::ChannelMessage;

const STATELESS_CLOUD_ROLES: &[&str] = &["reviewer", "tester", "spider_copilot", "architect"];

pub struct CloudHybridBus {
    local: LocalQueueBus,
    cloud_base_url: Option<String>,
    auth_token: Option<String>,
    http_client: reqwest::Client,
    cloud_dispatch_ids: Mutex<HashMap<String, String>>,
}

impl CloudHybridBus {
    pub fn new(cloud_base_url: Option<String>, auth_token: Option<String>) -> Self {
        let normalized_url = cloud_base_url
            .map(|u| u.trim().trim_end_matches('/').to_string())
            .filter(|u| !u.is_empty());
        let http_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            local: LocalQueueBus::default(),
            cloud_base_url: normalized_url,
            auth_token,
            http_client,
            cloud_dispatch_ids: Mutex::new(HashMap::new()),
        }
    }

    pub fn from_env() -> Self {
        Self::new(
            std::env::var("DEEPCLOUD_CLOUD_GATEWAY_URL").ok(),
            std::env::var("DEEPCLOUD_CLOUD_JWT").ok(),
        )
    }

    pub fn should_offload_to_cloud(&self, task: &SwarmTaskItem) -> bool {
        if self.cloud_base_url.is_none() {
            return false;
        }
        let target = task
            .payload
            .get("executionTarget")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_uppercase());
        if matches!(target.as_deref(), Some("LOCAL")) {
            return false;
        }
        let role = task.target_role.trim().to_ascii_lowercase();
        if role == "coder" {
            return false;
        }
        matches!(target.as_deref(), Some("CLOUD")) && STATELESS_CLOUD_ROLES.contains(&role.as_str())
    }
}

#[async_trait::async_trait]
impl SwarmMessageBus for CloudHybridBus {
    fn bus_type(&self) -> &'static str {
        if self.cloud_base_url.is_some() {
            "CloudHybridBus(Local+RabbitMQ)"
        } else {
            "CloudHybridBus(LocalOnly)"
        }
    }

    async fn publish(&self, topic: &str, message: ChannelMessage) -> Result<(), String> {
        self.local.publish(topic, message).await
    }

    fn subscribe(&self, topic: &str) -> broadcast::Receiver<ChannelMessage> {
        self.local.subscribe(topic)
    }

    async fn enqueue_task(&self, queue: &str, task: SwarmTaskItem) -> Result<String, String> {
        let offload = self.should_offload_to_cloud(&task);
        let session_key = task
            .payload
            .get("sessionKey")
            .and_then(|v| v.as_str())
            .unwrap_or("default-swarm")
            .to_string();
        let role = task.target_role.clone();
        let payload_json = task.payload.to_string();
        let local_id = self.local.enqueue_task(queue, task).await?;

        if offload {
            if let Some(ref base) = self.cloud_base_url {
                let mut req = self
                    .http_client
                    .post(format!("{base}/api/v1/engine/swarm/dispatch"))
                    .json(&serde_json::json!({
                        "sessionKey": session_key,
                        "targetRole": role,
                        "executionTarget": "CLOUD",
                        "payloadJson": payload_json,
                    }));
                if let Some(ref token) = self.auth_token {
                    req = req.bearer_auth(token);
                }
                if let Ok(resp) = req.send().await {
                    if let Ok(body) = resp.json::<serde_json::Value>().await {
                        if let Some(dispatch_id) =
                            body.pointer("/data/dispatchId").and_then(|v| v.as_str())
                        {
                            self.cloud_dispatch_ids
                                .lock()
                                .unwrap()
                                .insert(local_id.clone(), dispatch_id.to_string());
                        }
                    }
                }
            }
        }
        Ok(local_id)
    }

    async fn poll_task(
        &self,
        queue: &str,
        lease_secs: u64,
    ) -> Result<Option<SwarmTaskItem>, String> {
        self.local.poll_task(queue, lease_secs).await
    }

    async fn ack_task(&self, queue: &str, task_id: &str) -> Result<(), String> {
        self.local.ack_task(queue, task_id).await?;
        let dispatch_id = self.cloud_dispatch_ids.lock().unwrap().remove(task_id);
        if let (Some(base), Some(did)) = (&self.cloud_base_url, dispatch_id) {
            let mut req = self
                .http_client
                .post(format!("{base}/api/v1/engine/swarm/dispatches/{did}/ack"))
                .json(&serde_json::json!({ "succeeded": true, "leaseOwner": "superagent-edge" }));
            if let Some(ref token) = self.auth_token {
                req = req.bearer_auth(token);
            }
            let _ = req.send().await;
        }
        Ok(())
    }

    async fn nack_task(&self, queue: &str, task_id: &str, requeue: bool) -> Result<(), String> {
        self.local.nack_task(queue, task_id, requeue).await?;
        if !requeue {
            let dispatch_id = self.cloud_dispatch_ids.lock().unwrap().remove(task_id);
            if let (Some(base), Some(did)) = (&self.cloud_base_url, dispatch_id) {
                let mut req = self
                    .http_client
                    .post(format!("{base}/api/v1/engine/swarm/dispatches/{did}/ack"))
                    .json(
                        &serde_json::json!({ "succeeded": false, "leaseOwner": "superagent-edge" }),
                    );
                if let Some(ref token) = self.auth_token {
                    req = req.bearer_auth(token);
                }
                let _ = req.send().await;
            }
        }
        Ok(())
    }

    async fn get_dlq(&self, queue: &str) -> Result<Vec<SwarmTaskItem>, String> {
        self.local.get_dlq(queue).await
    }

    fn queue_stats(&self, queue: &str) -> (usize, usize, usize) {
        self.local.queue_stats(queue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn enforces_edge_cloud_boundary_by_role_and_execution_target() {
        let bus = CloudHybridBus::new(Some("http://127.0.0.1:8080".into()), None);
        let local_coder = SwarmTaskItem::new(
            "q",
            "coder",
            serde_json::json!({"executionTarget": "CLOUD"}),
        );
        let local_explicit = SwarmTaskItem::new(
            "q",
            "reviewer",
            serde_json::json!({"executionTarget": "LOCAL"}),
        );
        let cloud_reviewer = SwarmTaskItem::new(
            "q",
            "reviewer",
            serde_json::json!({"executionTarget": "CLOUD"}),
        );

        assert!(!bus.should_offload_to_cloud(&local_coder));
        assert!(!bus.should_offload_to_cloud(&local_explicit));
        assert!(bus.should_offload_to_cloud(&cloud_reviewer));
    }

    #[tokio::test]
    async fn offloads_cloud_task_and_acknowledges_idempotently() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let captured = std::sync::Arc::new(Mutex::new(Vec::<String>::new()));
        let captured_srv = captured.clone();

        tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = vec![0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let first_line = req.lines().next().unwrap_or("").to_string();
                let resp_body = if first_line.contains("/dispatch ") {
                    r#"{"code":"200","data":{"dispatchId":"swd-mock-1"}}"#
                } else {
                    r#"{"code":"200","data":{"updated":true}}"#
                };
                captured_srv.lock().unwrap().push(first_line);
                let http_resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_body.len(),
                    resp_body
                );
                let _ = sock.write_all(http_resp.as_bytes()).await;
            }
        });

        let bus = CloudHybridBus::new(Some(format!("http://{addr}")), Some("jwt-demo".into()));
        let task = SwarmTaskItem::new(
            "review.q",
            "reviewer",
            serde_json::json!({"executionTarget": "CLOUD", "sessionKey": "sess-cloud-1"}),
        );
        let id = bus.enqueue_task("review.q", task).await.unwrap();
        let _polled = bus.poll_task("review.q", 60).await.unwrap();
        bus.ack_task("review.q", &id).await.unwrap();

        let paths = captured.lock().unwrap().clone();
        assert_eq!(paths.len(), 2);
        assert!(paths[0].contains("/api/v1/engine/swarm/dispatch"));
        assert!(paths[1].contains("/api/v1/engine/swarm/dispatches/swd-mock-1/ack"));
    }
}
