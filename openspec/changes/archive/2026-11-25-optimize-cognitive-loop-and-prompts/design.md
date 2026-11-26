# Design

## Context

参见 `proposal.md` 的背景与目标。当前 `super-agent` 运行时（`AgentLoop` + `CognitiveRuntime` + `TaskProgress`）已具备较为完备的物理证据与门禁不变量（见 `CONTEXT.md` 不变量 #6、#56、#58–#62、#68），但在高频日常交互与评测场景下暴露出两类明显开销：

1. **进度绑定与完成门禁的回合摩擦**：
   - `TaskProgress::update` 仅支持单次 `CompleteStep` 或 `ResolveQuestion`，在拥有 3–4 个子目标的复杂任务中被迫线性消耗多轮模型请求。
   - `TaskProgress::completion_gap()` 仅返回首个缺失子目标的名称，不展示剩余缺口与本轮可用收据，迫使模型额外调用 `update_task_progress(action="status")`。
   - `AgentLoop` 已有 `all_manage_task` 快捷结题路径，但 `complete_candidate()` 收到 `CompletionDecision::Revise` 后未区分“仅缺进度绑定”与“实体证据缺失”，导致已完成的回答在补齐绑定后被丢弃并重头生成一遍。
2. **系统提示词膨胀与指令冲突**：
   - `AgentPersona::render_prompt_section()` 将 10 余项传记与 MBTI 文本及含“严禁踢皮球反问”的 5 条准则全量注入每轮 System Prompt。
   - `worker.rs`、`cognitive_runtime.rs` 与 `executor.rs` 叠加了重复的环境/工具清单、硬编码业务示例（小红书、海阔口令）以及相互抵触的反问禁令与澄清引导。

## Goals / Non-Goals

**Goals:**
- 在完全遵守既有证据、依赖、新鲜度与门禁不变量的前提下，将“多步骤绑定 + 门禁补齐放行”的额外轮次压缩至最多 1 轮，且避免重复生成最终答案。
- 显著压缩基础系统提示词杂讯，统一提问策略，并保持所有人设持久化结构与 `/api/settings/persona` 契约完全兼容。
- 保持修改面聚焦、代码高内聚且单文件增量克制，所有新行为均由确定性 Rust 单元测试覆盖。

**Non-Goals:**
- 不改造工具白名单裁剪策略（`ALLOWED_CORE_TOOLS` 动态筛选留作后续独立变更）。
- 不修改回复格式模板或新增在线真模型评测脚本。
- 不修改前端 `AgentPersonaSettingsCard.tsx` 或 `AgentPersona` 的 JSON 序列化字段。
- 不允许模型跳过真实工具执行、绕过 `review_completion` 或弱化 `RunPlan` / `DeliveryEvidence` / `VerificationGateGuard`。

## Decisions

### 1. `update_task_progress` 新增原子 `batch_update` 动作
- **设计方案**：在 `ProgressUpdate` 枚举中新增变体：
  ```rust
  BatchUpdate {
      #[serde(default)]
      steps: Vec<StepCompletionItem>,
      #[serde(default)]
      questions: Vec<QuestionResolutionItem>,
  }
  ```
  其中 `StepCompletionItem { step_id: String, receipt_ids: Vec<String> }`，`QuestionResolutionItem { question_index: usize, receipt_ids: Vec<String> }`。
- **原子性实现**：在 `TaskProgress::update` 处理 `BatchUpdate` 时：
  1. 先校验非空且 `steps.len() + questions.len() <= MAX_STEPS + MAX_QUESTIONS`；
  2. 将 `self.completed` 与 `self.resolved` 克隆到局部暂存映射（或在 `TaskProgress` 上使用临时副本/回滚快照，因 `completed` 和 `resolved` 仅是两个小型 `HashMap`，克隆开销极小），按数组顺序依次校验并应用每个 `step` 和 `question`（复用同一依赖检查、收据存在性、证据类型与 `required_epoch`/新鲜度校验逻辑）；
  3. 仅当全部条目合法时一次性替换 `self.completed` 与 `self.resolved`，返回 `self.snapshot()`；任一条目失败即返回具体错误（指明失败的 `step_id` 或 `question_index` 与原因），原状态零改动。
- **工具 Schema 同步**：在 `tools/task_progress.rs` 的 `parameters_schema()` 中将 `action` 枚举扩展为 `["status", "complete_step", "resolve_question", "batch_update"]`，增加 `steps` 与 `questions` 数组定义（保持 `additionalProperties: false`）；同时更新 `task_progress.rs::render()` 中的引导提示，明确推荐使用一次 `batch_update` 完成全部已取证子目标与问题。
- **备选方案与取舍**：曾考虑由服务端自动把成功收据隐式绑定到未完成步骤，但会破坏 `CONTEXT.md` 不变量 #60（要求模型显式将收据绑定到具体子目标并对其验收条件负责），且容易错绑无关读操作。因此保留显式绑定契约，通过 `batch_update` 消除多轮开销。

### 2. 完成门禁返回可操作缺口与新鲜候选收据
- **设计方案**：在 `TaskProgress` 上保留 `completion_gap(&self) -> Option<String>` 的语义，同时提供结构化诊断格式化（或由 `completion_gap()` / `actionable_completion_gap()` 分层返回）：
  - 优先检查 `delivery_gate_gap()` 与 `delivery.completion_gap()`：若有问题则**原样返回**，确保所有交付/审查/过期间隙测试与安全语义丝毫不改。
  - 当阻塞仅来自 `TaskContract` 中未满足的 `steps` 或 `open_questions` 时，收集**全部**未满足步骤（含 `id`、`evidence_kind`、`depends_on`）与未解决问题（含 `index`、`source`），并从 `self.evidence` 中筛选当前仍然有效的候选收据（排除 `kind == Verification && revision != self.revision` 的过期验证收据，以及 `revision < min_required_epoch` 且不再适用于任何未完成步骤的收据，最多展示最近 12 条，格式如 `id (tool, kind)`）。
  - 明确区分两类提示：若存在类型匹配的候选收据，提示可用单次 `update_task_progress(action="batch_update", ...)` 绑定；若缺失某类证据（例如尚无 `Verification` 或 `Mutation` 收据），明确指出该类收据尚不存在，必须先执行真实工具调用。
- **备选方案与取舍**：将逻辑放在 `TaskProgress` 内部而非拼接在 `executor.rs`，使 `CognitiveRuntime::review_completion` 和所有直接调用 `CognitiveRuntime` 的单元测试都能天然受益。

### 3. 待放行草稿的安全捕获、失效与统一门禁放行
- **设计方案**：
  - 在 `CognitiveRuntime` 中新增只读判定方法 `is_progress_binding_only_gap(&self) -> bool`（或扩展内部辅助判定）：仅当以下条件**全部成立**时返回 `true`：
    1. `delivery_gate_gap().is_none()` 且 `delivery.completion_gap().is_none()`（无交付物、审查或委派缺口）；
    2. `!memory_only_scope || memory_operation_verified`；
    3. 非 Claim-Action 违背、非主动对齐拦截、非 `evidence_required && successful_tools == 0 && project_context_observations == 0`；
    4. `self.plan.completion_gap().is_none()`（默认 `RunPlan` 阶段本身已闭合）；
    5. `self.verification_gate` 无挂起的验证拦截；
    6. `self.task_contract_gap().is_some()`（唯一的缺口是 `TaskContract` 子目标/待查问题尚未绑定）。
  - 在 `AgentLoop::run_with_images` 的循环内维护一个 Run 级局部变量 `pending_completion_draft: Option<String>`：
    - **捕获**：当模型返回纯文本回答并在 `complete_candidate` 中触发 `CompletionDecision::Revise` 时，**仅当**本次驳回前（或经由 `review_completion` 判定）属于“纯进度绑定缺口”且文本非空，才将其保存到 `pending_completion_draft`。
    - **严格失效**：以下任意事件发生时立即置 `pending_completion_draft = None`：
      - 收到任意 Steering 注入（如用户纠偏、需求变更、子智能体结果）；
      - 本轮工具调用包含任意**非** `update_task_progress` 工具，或任一 `update_task_progress` 调用失败；
      - 触发工作区回滚或 checkpoint 还原。
    - **统一门禁放行**：当 `pending_completion_draft` 为 `Some(draft)`，且本轮工具调用全为 `update_task_progress`、全部执行成功、且此时 `cognition.has_no_completion_gap()`（`plan` 与 `task_progress` 均无缺口）时：
      - 取出 `draft` 并调用统一的 `self.complete_candidate(&mut cognition, &mut rollback_guard, prompt, &draft)?`（遵循不变量 #68：绝不绕过 `review_completion`）；
      - 若返回 `Some(answer)`，走与正常文本结题完全一致的收尾辅助函数（发出 JSONL `text` 事件、`save_session()`、`ReflectionEngine::distill_and_persist`）后返回 `Ok(answer)`。
      - 顺带将 `all_manage_task` 快捷结题路径也复用同一收尾辅助函数，消除该路径遗漏 `text` JSONL 事件与蒸馏的问题。
- **备选方案与取舍**：曾考虑直接从 `self.events` 中用 `current_run_draft()` 捞最后一条 `ModelThought` 复用，但 `ModelThought` 也会记录 `reasoning_content`（思考过程），直接复用可能把思维链当作最终答复！使用显式的 `pending_completion_draft`（仅在纯文本答复被纯绑定缺口拦截时捕获）可彻底杜绝将 `reasoning_content` 误发给用户的风险。

### 4. 人设轻量化投影与系统提示词去噪统一
- **人设投影（`src/config/persona_settings.rs`）**：
  - 保留 `AgentPersona` 全部字段与持久化逻辑，仅精简 `render_prompt_section(&self)` 输出：
    - 输出身份名（有非空昵称时附带昵称）、沟通风格（`speaking_style`）以及非空的 `custom_instructions`。
    - 不再计算 `running_days`，不再输出性别、年龄、诞生地、MBTI、座右铭、性格特质列表、兴趣爱好列表、生平故事和 5 条硬编码行动准则。
  - 更新 `default_speaking_style()`，去除“绝不踢皮球式空泛反问”等强硬对抗措辞，改为简洁务实的工程沟通风格。
- **通用提示词去噪与提问策略统一**：
  - `src/services/brain/worker.rs`：重写 `# 核心思维与执行契约`，移除“小红书默认展开多图图集并提取免嗅视频流”、“validate-rule/test-rule”、“海阔短口令/安装口令”以及“严禁反问用户或要求用户做选择题”；改为中立、精炼的 5 条工程准则，明确“先查实后按需反问”统一策略。
  - `src/services/brain/cognitive_runtime.rs`：统一 `inquiry_block` 两个分支的措辞，保持 `[ACTION-FIRST DIRECTIVE]` 标识与只读模式豁免逻辑不变，但移除 `"verified rules"` 与 `"Do NOT interrogate... unless destructive"` 的冲突表述，使两分支对“可自查则自查、重大分歧才询问”达成完全一致。
  - `src/domains/agent_cognitive/executor.rs`：精简 `AgentLoop::with_workspace_model` 附加的系统提示词，移除与 `tools_schema` 重复的 8 工具详细清单和过时的别名说明，保留简洁的任务规划/批量进度绑定原则、编译诊断闭环与环境上下文。
  - `src/domains/agent_cognitive/prompt_composer.rs`：当外部传入非空 `persona_section` 时不再在 `<role>` 中硬编码重复的默认姓名；将准则 #5 从单一 `manage_task` 对齐为结构化 `plan_task` / `update_task_progress`。

## Risks / Trade-offs

- **[Risk] 既有测试依赖旧人设投影文案或旧提示词子串** → **Mitigation**：已全面检索 `src/` 与 `tests/`，确认仅 `persona_settings::tests::test_persona_default_and_render` 断言了 `INTJ` / 座右铭 / `自我更新能力`，`cognitive_runtime.rs:1231` 断言了 `!guidance.contains("[ACTION-FIRST DIRECTIVE]")`。实施时同步更新人设渲染测试并运行全量 `cargo test` 验证无回归。
- **[Risk] 模型在被门禁打回后，在调用 `update_task_progress` 的同一轮仍附带重写了完整答复** → **Mitigation**：若模型在纯 `update_task_progress` 轮次本身未输出长文本（常见情况），直接复用 `pending_completion_draft`；即便附带简短工具过渡语（如“正在绑定收据”），依然优先使用被拦截的完整 `pending_completion_draft`，避免把过渡语当最终答复发给用户。
- **[Risk] 候选收据列表过长导致每轮 Prompt 膨胀** → **Mitigation**：候选收据在门禁反馈中最多展示最近 12 条新鲜收据，每条仅含 `id`、`tool`、`kind`（约 30–50 字符），且只在触发门禁驳回时输出一次，不常驻每轮系统提示词。
- **[Risk] `batch_update` 中前后条目顺序错误或依赖未满足** → **Mitigation**：沿用与单条 `CompleteStep` 完全相同的依赖检验规则，并在临时克隆状态上顺序验证，失败时整体回滚并明确指出首个出错条目，确保不留半提交状态。
