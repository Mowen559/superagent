pub async fn run_worker(
    prompt: &str,
    project: Option<String>,
    model: Option<String>,
    resume_session_id: Option<String>,
    tool_policy: Option<String>,
    image_paths: Vec<String>,
    thinking_level: Option<String>,
) -> Result<(), String> {
    if let Some(ref level) = thinking_level {
        unsafe {
            std::env::set_var("HUB_THINKING_LEVEL", level);
        }
        eprintln!(
            "\x1b[35m[ThinkingIntensity] 🧠 Reasoning effort set to '{}'\x1b[0m",
            level
        );
    }
    // 解析工作模式：写入 HUB_TOOL_POLICY_MODE 供 ToolExecutionGateway 在
    // AgentLoop 构造期消费（plan→只读、build→审批、edit→自动改、yolo→放行、guarded→危险审批）。
    let work_mode = tool_policy
        .as_deref()
        .and_then(crate::services::brain::tool_policy::WorkMode::parse);
    if let Some(mode) = work_mode {
        unsafe {
            std::env::set_var("HUB_TOOL_POLICY_MODE", mode.as_str());
        }
        eprintln!(
            "\x1b[33m[WorkMode] 🔧 Superagent worker starting in '{}' mode\x1b[0m",
            mode.as_str()
        );
    }

    // 确保每个 worker 拥有专属干净的 session，避免背负历史默认 session 的海量事件包袱
    if let Some(ref sid) = resume_session_id {
        if !sid.trim().is_empty() {
            unsafe {
                std::env::set_var("HUB_AGENT_SESSION_ID", sid);
            }
        }
    } else if std::env::var("HUB_AGENT_SESSION_ID")
        .map(|s| s == "default" || s.is_empty())
        .unwrap_or(true)
    {
        let new_session_id = format!("run_{}", uuid::Uuid::new_v4().simple());
        unsafe {
            std::env::set_var("HUB_AGENT_SESSION_ID", new_session_id);
        }
    }
    use crate::domains::agent_cognitive::executor::AgentLoop;
    use crate::services::brain::capabilities::shell::LocalShellProvider;
    use crate::services::brain::tools::benchmark_tool::GoldenBenchmarkTool;
    use crate::services::brain::tools::checkpoint::{CreateCheckpointTool, RevertToCheckpointTool};
    use crate::services::brain::tools::fs::{
        FindByNameTool, GrepSearchTool, ListDirectoryTool, MultiReplaceTool, ReadFileTool,
        ReplaceInFileTool, ViewOutlineTool, WriteFileTool,
    };
    use crate::services::brain::tools::hermes::HermesTool;
    use crate::services::brain::tools::impact_radar::ImpactRadarTool;
    use crate::services::brain::tools::interaction::AskUserTool;
    use crate::services::brain::tools::lsp_tool::LspTool;
    use crate::services::brain::tools::manage_process::ManageProcessTool;
    use crate::services::brain::tools::native_graph::NativeSearchGraphTool;
    use crate::services::brain::tools::native_harness::NativeHarnessTool;
    use crate::services::brain::tools::native_memory::NativeMemoryTool;
    use crate::services::brain::tools::openclaw::OpenclawTool;
    use crate::services::brain::tools::project_index_tool::ProjectIndexTool;
    use crate::services::brain::tools::reload_plugins::ReloadPluginsTool;
    use crate::services::brain::tools::shadow_git_tool::ShadowGitTool;
    use crate::services::brain::tools::shell::RunCommandTool;
    use crate::services::brain::tools::skill_tool::SkillTool;
    use crate::services::brain::tools::synthesize_tool::SynthesizeTool;
    use crate::services::brain::tools::todo::ManageTaskTool;
    use crate::services::brain::tools::tool_result::ReadToolResultTool;
    use crate::services::brain::tools::web::WebFetchTool;
    use std::sync::Arc;

    let app_paths = crate::config::app_paths::AppPaths::new();
    let persona = crate::config::persona_settings::load_persona(&app_paths);
    let persona_section = persona.render_prompt_section();

    let worker_system_prompt = build_worker_base_prompt(&persona_section);

    // The execution root is authoritative. Origin is a read-only knowledge source.
    let cwd_path = project.map(std::path::PathBuf::from).unwrap_or_else(|| {
        std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
    });
    let (effective_root, resolved_project_path) =
        crate::infrastructure::fs_path::run_workspace_roots(&cwd_path);
    let project_path_str = resolved_project_path.to_string_lossy().to_string();

    // 潜意识唤醒：从 SuperMemory 检索与当前 Prompt 最相关的项目规范与历史经验
    let app_paths = crate::config::app_paths::AppPaths::new();
    let runtime_config = crate::config::runtime::RuntimeConfig::from_env(&app_paths);
    // Project notes are projected once by RunPrelude using the source-project
    // managed store and legacy provenance; do not inject a second authority.
    let mut full_system_prompt = worker_system_prompt.to_string();
    if let Some(mode) = work_mode {
        full_system_prompt.push_str("\n\n# 当前协作工作模式 (Active Collaboration Mode)\n");
        full_system_prompt.push_str(match mode {
            crate::services::brain::tool_policy::WorkMode::Plan => {
                "当前处于【计划模式 Plan Mode】：只读探索、严禁改动。\n\
                 - 你只能调用只读工具（project_index / search_graph / view_outline / grep_search / read_file 等）完成调研。\n\
                 - 写文件、执行命令等变更工具已被系统硬性拒绝，不要尝试调用。\n\
                 - 你必须产出一份结构化实施计划：目标、改动清单（文件+要点）、风险与回滚、验收标准，等待用户批准后再切换模式执行。"
            }
            crate::services::brain::tool_policy::WorkMode::Build => {
                "当前处于【构建模式 Build Mode】：变更前确认。\n\
                 - 只读工具自由使用；写文件、执行命令等变更操作会触发用户审批门禁。\n\
                 - 收到审批拒绝时，必须调整方案而不是反复重试同一操作。"
            }
            crate::services::brain::tool_policy::WorkMode::Edit => {
                "当前处于【自动编辑模式 Edit Mode】：代码改动直接落地。\n\
                 - 文件级编辑（write_to_file / replace_in_file / multi_replace_file_content）无需确认，直接外科手术式落地。\n\
                 - 执行命令、联网等高风险操作仍会触发审批；请优先用编辑工具完成改动并用轻量命令验证。"
            }
            crate::services::brain::tool_policy::WorkMode::Yolo => {
                "当前处于【完全自主模式 Yolo Mode】：全程无人工确认。\n\
                 - 所有工具直接放行；请保持外科手术式修改与验证闭环，仍然严禁虚假承诺。"
            }
            crate::services::brain::tool_policy::WorkMode::Guarded => {
                "当前处于【守护自主模式 Guarded Mode】：自主执行、危险操作审批。\n\
                 - 常规读写与命令直接执行；不可逆破坏性操作（回滚/删除/重置）会触发用户审批。"
            }
        });
        full_system_prompt.push('\n');
    }
    // 动态技能侦测与挂载 (Proactive Domain Skill Scouting & Mounting)
    let matched_skills =
        crate::domains::agent_cognitive::capability_scout::CapabilityScout::scout_and_match_skills(
            prompt, &cwd_path,
        );
    full_system_prompt.push_str(
        &crate::domains::agent_cognitive::capability_scout::CapabilityScout::render_task_skills(
            prompt,
            &matched_skills,
            true,
        ),
    );
    for skill in &matched_skills {
        eprintln!(
            "[Skill Scout] {} '{}' (score: {:.1})",
            if skill.explicitly_named(prompt) {
                "Explicit"
            } else {
                "Recommended"
            },
            skill.name,
            skill.score
        );
    }

    let mut agent = AgentLoop::with_workspace_model(
        &full_system_prompt,
        effective_root.clone(),
        model.as_deref(),
    );
    if let Err(error) = agent.enable_cognitive_process() {
        eprintln!("[CognitiveUnavailable] {error}");
        return Err(error);
    }
    agent.emit_jsonl = true;
    crate::services::brain::native_capabilities::register(
        &mut agent,
        &effective_root,
        model.as_deref(),
    );

    // 注册核心能力与工具箱 (Fully Armed Superagent Toolset)
    let provider = Arc::new(LocalShellProvider);

    agent.register_tool(Box::new(RunCommandTool::new(
        provider.clone(),
        effective_root.clone(),
    )));
    agent.register_tool(Box::new(ReadFileTool::new(effective_root.clone())));
    agent.register_tool(Box::new(ViewOutlineTool::new(effective_root.clone())));
    agent.register_tool(Box::new(WriteFileTool::new(effective_root.clone())));
    agent.register_tool(Box::new(ReplaceInFileTool::new(effective_root.clone())));
    agent.register_tool(Box::new(MultiReplaceTool::new(effective_root.clone())));
    agent.register_tool(Box::new(ListDirectoryTool::new(effective_root.clone())));
    agent.register_tool(Box::new(FindByNameTool::new(effective_root.clone())));
    agent.register_tool(Box::new(GrepSearchTool::new(effective_root.clone())));
    agent.register_tool(Box::new(ShadowGitTool));
    agent.register_tool(Box::new(WebFetchTool));
    agent.register_tool(Box::new(NativeSearchGraphTool::new(
        resolved_project_path.clone(),
    )));
    agent.register_tool(Box::new(ProjectIndexTool::new(effective_root.clone())));
    agent.register_tool(Box::new(NativeMemoryTool::new(effective_root.clone())));
    agent.register_tool(Box::new(ManageTaskTool::new(effective_root.clone())));
    agent.register_tool(Box::new(LspTool));
    agent.register_tool(Box::new(ManageProcessTool));
    agent.register_tool(Box::new(AskUserTool::new(
        agent.interaction_runtime.clone(),
    )));
    agent.register_tool(Box::new(SkillTool::new(effective_root.clone())));
    agent.register_tool(Box::new(ReloadPluginsTool::new(agent.get_tools_ref())));
    agent.register_tool(Box::new(CreateCheckpointTool::new(effective_root.clone())));
    agent.register_tool(Box::new(RevertToCheckpointTool::new(
        effective_root.clone(),
    )));
    agent.register_tool(Box::new(
        crate::services::brain::tools::checkpoint::ListCheckpointsTool::new(effective_root.clone()),
    ));
    agent.register_tool(Box::new(ImpactRadarTool::new(effective_root.clone())));
    agent.register_tool(Box::new(GoldenBenchmarkTool));
    agent.register_tool(Box::new(SynthesizeTool::new(
        agent.get_tools_ref(),
        effective_root.clone(),
    )));
    agent.register_tool(Box::new(
        crate::services::brain::tools::blackboard_tool::BlackboardTool::new(
            crate::domains::agent_cognitive::agent_blackboard::AgentBlackboard::global(),
            "SubagentWorker",
        ),
    ));
    agent.register_tool(Box::new(
        crate::services::brain::tools::repo_map_tool::RepoMapTool::new(effective_root.clone()),
    ));
    agent.register_tool(Box::new(
        crate::services::brain::tools::verify_task::VerifyTaskTool::new(
            provider.clone(),
            effective_root.clone(),
        ),
    ));
    agent.register_tool(Box::new(
        crate::services::brain::tools::code_review::CodeReviewTool::new(effective_root.clone()),
    ));
    agent.register_tool(Box::new(OpenclawTool));
    agent.register_tool(Box::new(HermesTool::new(
        crate::services::brain::evolution_memory::EvolutionMemory::for_project(
            &runtime_config,
            &effective_root,
        ),
    )));
    agent.register_tool(Box::new(NativeHarnessTool));
    agent.register_tool(Box::new(
        crate::services::brain::tools::self_persona_tool::UpdateSelfPersonaTool::new(
            app_paths.clone(),
        ),
    ));

    // 自动扫描与装载动态插件与 MCP 工具

    agent
        .plugin_registry
        .load_dynamic_plugins_from(&effective_root);

    crate::services::brain::subagent_runtime::register_tools(&mut agent, model.as_deref());

    agent.register_tool(Box::new(ReadToolResultTool::from_shared(
        agent.tool_result_store(),
    )));

    // 启动后台 Stdin 异步消息循环，打通与 Hub 主进程的双向交互（支持 AskUser 回复与动态干预）
    let interaction_runtime = agent.interaction_runtime.clone();
    let steering_queue = agent.steering_queue.clone();
    let subagents = agent
        .ctx
        .resolve::<crate::services::brain::subagent_runtime::SubagentRuntime>("subagent_runtime");
    let stdin_handle = tokio::spawn(async move {
        use crate::services::brain::ipc::IpcMessage;
        use crate::services::brain::steering_queue::SteeringSource;
        use tokio::io::{AsyncBufReadExt, BufReader};

        let stdin = tokio::io::stdin();
        let mut reader = BufReader::new(stdin);
        let mut line = String::new();
        while let Ok(n) = reader.read_line(&mut line).await {
            if n == 0 {
                break;
            }
            if let Ok(msg) = serde_json::from_str::<IpcMessage>(&line) {
                match msg {
                    IpcMessage::SubagentControl(control) => {
                        if let Some(runtime) = &subagents {
                            runtime.handle_control(control);
                        }
                    }
                    IpcMessage::UserResponse {
                        request_id,
                        response,
                    } => {
                        let _ = interaction_runtime.deliver_response(&request_id, &response);
                    }
                    IpcMessage::Intervene(instruction) => {
                        let _ =
                            steering_queue.enqueue(SteeringSource::Supervisor, &instruction, None);
                    }
                    _ => {}
                }
            }
            line.clear();
        }
    });

    let heartbeat = std::env::var("HUB_PARENT_RUN_ID").ok().map(|_| {
        tokio::spawn(async {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                crate::services::brain::ipc::send_to_hub(
                    crate::services::brain::ipc::IpcMessage::Heartbeat,
                );
            }
        })
    });
    let run_res = agent
        .run_with_images(prompt, load_image_data_urls(&image_paths))
        .await;
    if let Some(heartbeat) = heartbeat {
        heartbeat.abort();
        let _ = heartbeat.await;
    }
    stdin_handle.abort();

    // Automatic memory decisions have already been finalized and audited by AgentLoop.
    let allow_auto_persistence = agent.automatic_memory_allowed();

    // 自动技能结晶飞轮 (Auto-Skill Crystallization Flywheel)
    if run_res.is_ok() && allow_auto_persistence {
        if let Some(crystallized) = crate::domains::agent_cognitive::skill_crystallizer::AutoSkillCrystallizer::crystallize_from_trajectory(
            prompt, &agent.events, &effective_root) {
            eprintln!("[Skill Crystallizer] Stored quarantined candidate '{}' at {}", crystallized.name, crystallized.path);
        }
    }

    let usage_val = agent.last_token_usage.as_ref().map(|u| {
        serde_json::json!({
            "prompt_tokens": u.prompt_tokens,
            "completion_tokens": u.completion_tokens,
            "total_tokens": u.prompt_tokens + u.completion_tokens,
            "cost": u.cost,
            "duration_ms": u.duration_ms
        })
    });

    match run_res {
        Ok(result) => {
            println!(
                "{}",
                serde_json::json!({
                    "type": "status",
                    "status": "completed",
                    "result": result,
                    "usage": usage_val
                })
            );
        }
        Err(e) => {
            println!("{}", serde_json::json!({ "type": "error", "content": e }));
        }
    }
    use std::io::Write;
    let _ = std::io::stdout().flush();
    Ok(())
}

/// 将落盘图片读取为 data URL（worker 侧一次性内联，投影阶段零 IO）。
/// 已是 data URL 的输入原样透传；读取失败或超出体积上限的条目跳过并告警，
/// 不阻断整次运行。
fn load_image_data_urls(paths: &[String]) -> Vec<String> {
    const MAX_IMAGE_BYTES: usize = 6 * 1024 * 1024;
    let mut urls = Vec::with_capacity(paths.len());
    for path in paths {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("data:") {
            urls.push(trimmed.to_string());
            continue;
        }
        let mime = match std::path::Path::new(trimmed)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref()
        {
            Some("png") => "image/png",
            Some("jpg") | Some("jpeg") => "image/jpeg",
            Some("webp") => "image/webp",
            Some("gif") => "image/gif",
            _ => "image/png",
        };
        match std::fs::read(trimmed) {
            Ok(bytes) if bytes.len() <= MAX_IMAGE_BYTES => {
                use base64::Engine as _;
                let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
                urls.push(format!("data:{mime};base64,{encoded}"));
            }
            Ok(bytes) => {
                eprintln!(
                    "\x1b[33m[Images] skipped '{trimmed}': {} bytes exceeds {MAX_IMAGE_BYTES} limit\x1b[0m",
                    bytes.len()
                );
            }
            Err(error) => {
                eprintln!("\x1b[33m[Images] failed to read '{trimmed}': {error}\x1b[0m");
            }
        }
    }
    urls
}

pub fn build_worker_base_prompt(persona_section: &str) -> String {
    format!(
        r#"{persona_section}

# 核心工程协作准则
1. 先查实后行动：修改代码或下结论前，先使用只读工具核实真实代码、配置与依赖事实，禁止凭空臆测。
2. 统一澄清与决策策略：凡是能通过代码库、文档或工具查清的事实，自行调查，不把可自查问题抛给用户；可逆的常规细节直接采用行业最佳实践；仅在查实后仍存在会实质改变范围、对外行为、架构取舍或涉及破坏性操作的关键分歧时，先列出已查事实与推荐方案，再用 `ask_user` 或简洁提问确认。
3. 外科手术式修改：优先使用 `replace_in_file` 进行局部精确修改，保留无关代码、注释与格式。
4. 验证闭环与真实收据：变更落地后运行对应的构建、测试或校验命令，仅基于真实工具输出汇报结果，禁止编造收据。
5. 简洁直达：先给核心结论，再列出关键改动、源码位置与验证结果，不输出空泛道歉或套话。
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_base_prompt_is_neutral_and_uses_unified_inquiry_policy() {
        let prompt = build_worker_base_prompt("# 智能体身份与沟通风格\n- 身份：莫智");
        assert!(prompt.contains("统一澄清与决策策略"));
        assert!(prompt.contains("ask_user"));
        for forbidden in [
            "小红书",
            "海阔短口令",
            "安装口令",
            "validate-rule",
            "严禁以客服式",
            "要求用户做选择题",
        ] {
            assert!(
                !prompt.contains(forbidden),
                "unexpected term '{forbidden}' in worker prompt"
            );
        }
    }
}
