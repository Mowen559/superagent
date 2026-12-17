use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::consciousness::{BlackboardFact, ThoughtEntry};

/// 持久化到磁盘的蜂群共享黑板快照
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BlackboardSnapshot {
    #[serde(default)]
    pub stream: Vec<ThoughtEntry>,
    #[serde(default)]
    pub blackboard: HashMap<String, BlackboardFact>,
}

/// 解析黑板持久化文件路径（`~/.superagent/swarm/{run_id}.json` 或 `global.json`）
pub fn default_store_path(run_id: Option<&str>) -> PathBuf {
    let dir = if cfg!(test) {
        std::env::temp_dir().join(format!("superagent-swarm-test-{}", std::process::id()))
    } else {
        crate::config::app_paths::AppPaths::new().ensure_data_dir(&["swarm"])
    };
    let _ = std::fs::create_dir_all(&dir);
    let safe_name = run_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect::<String>()
        })
        .unwrap_or_else(|| "global".to_string());
    dir.join(format!("{safe_name}.json"))
}

/// 从磁盘加载黑板快照；若主文件损坏则回退 `.bak`
pub fn load_snapshot(path: &Path) -> Option<BlackboardSnapshot> {
    let backup = path.with_extension("json.bak");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .or_else(|| {
            std::fs::read_to_string(backup)
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
        })
}

/// 原子写盘（`.tmp` + `.bak` + rename），防止半截 JSON 损坏共享黑板
pub fn save_snapshot(path: &Path, snapshot: &BlackboardSnapshot) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let bak = path.with_extension("json.bak");
    let content = serde_json::to_string_pretty(snapshot)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(&tmp, content)?;
    if path.exists() {
        let _ = std::fs::remove_file(&bak);
        std::fs::rename(path, &bak)?;
        if let Err(err) = std::fs::rename(&tmp, path) {
            let _ = std::fs::rename(&bak, path);
            return Err(err);
        }
        let _ = std::fs::remove_file(&bak);
    } else {
        std::fs::rename(&tmp, path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domains::swarm_intelligence::ThoughtType;
    use crate::domains::swarm_intelligence::consciousness::ConsciousnessEngine;

    #[test]
    fn persists_and_recovers_blackboard_facts_and_thoughts_across_restarts() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("run-swarm-01.json");

        {
            let mut engine = ConsciousnessEngine::with_store_path(file.clone());
            assert!(engine.is_durable());
            engine.record_thought(
                "agent-leader",
                ThoughtType::Decision,
                "Split task into 3 workers",
                vec!["plan".into()],
            );
            engine.set_fact(
                "architecture.decision",
                serde_json::json!({"mode": "worktree"}),
                "agent-leader",
            );
        }

        let recovered = ConsciousnessEngine::with_store_path(file.clone());
        let fact = recovered
            .get_fact("architecture.decision")
            .expect("fact should survive reload");
        assert_eq!(fact.value["mode"], "worktree");
        assert_eq!(fact.version, 1);
        assert!(
            recovered
                .get_recent_stream(10)
                .iter()
                .any(|t| t.content.contains("Split task into 3 workers"))
        );
    }
}
