# Proposal

## Why

基于 `super-agent` 真实评测 trace（`eval-natural`、`eval-requirement` 等）与当前运行时源码审计，智能体在执行效率与决策稳定性上存在两类结构性摩擦：一是 `update_task_progress` 每次只能登记单个子目标、门禁打回不展示可绑定收据且不复用被打回的完整回答，导致简单调查或实现任务多消耗 3–5 轮模型调用并重写千字输出；二是系统提示词同时拼接了冗长人设档案（MBTI、生日、座右铭、兴趣爱好）、硬编码的特定业务示例（如小红书免嗅、海阔口令）以及互相矛盾的反问/禁止反问指令，既稀释有效上下文，又造成智能体在需要澄清时行为摇摆。

## What Changes

- 为 `update_task_progress` 新增原子化 `batch_update` 动作，支持单次调用按依赖顺序批量完成多个子目标并解决多个待查问题，同时保持既有 `status`、`complete_step`、`resolve_question` 动作 100% 向后兼容。
- 增强完成门禁的 `TaskContract` 缺口诊断输出：当门禁因未绑定子目标或待查问题打回草稿时，列出所有剩余缺口及当前 Run 已观察到且新鲜可用的候选收据列表，避免模型额外消耗 `status` 查询轮次。
- 在 `AgentLoop` 中增加 Run 级受限待放行草稿复用机制：当完整回答**仅因**任务契约进度未绑定而被 `Revise` 打回，且后续轮次仅执行纯 `update_task_progress` 绑定直至全部门禁缺口归零时，直接经由同一规范化完成门禁复验并放行该草稿，不再触发多余重写轮次；若期间发生任意非进度工具调用、工作区变更、回滚或需求变更，则立即作废待放行草稿。
- 精简 `AgentPersona::render_prompt_section` 的提示词投影：仅保留姓名（及昵称）、沟通风格与用户自定义补充指令，不再将生日、运行天数、MBTI、座右铭、兴趣爱好、生平故事与冗余行动准则塞入 System Prompt；保留 `AgentPersona` 数据结构、磁盘持久化、`GET/PUT/POST /api/settings/persona` 接口与前端人设配置卡片不变。
- 清理 `worker.rs`、`cognitive_runtime.rs`、`executor.rs` 与 `prompt_composer.rs` 中的提示词杂讯、硬编码特定业务示例及冲突指令，统一为“先用工具查实事实、常规可逆细节采用最佳实践、仅对影响范围/行为或破坏性操作的重大分歧主动提问”的单一协作策略。

## Capabilities

### New Capabilities

- `runtime/progress-binding-and-draft-reuse`: 任务契约批量证据绑定、携带候选收据的完成门禁反馈与不绕过门禁的待放行草稿复用。
- `runtime/prompt-hygiene-and-inquiry-policy`: 轻量人设提示词投影、中立去噪的通用工程提示词与统一澄清提问策略。

### Modified Capabilities

无既有主库规范（`openspec/specs/`）的需求变更；本变更保持全部现有证据新鲜度、验证门禁、工作区权限与 HTTP/人设持久化契约不变。

## Impact

- 影响文件集中在 `super-agent` 子模块内部：
  - `src/services/brain/task_progress.rs`、`src/services/brain/tools/task_progress.rs`
  - `src/services/brain/cognitive_runtime.rs`
  - `src/domains/agent_cognitive/executor.rs`
  - `src/config/persona_settings.rs`
  - `src/services/brain/worker.rs`、`src/domains/agent_cognitive/prompt_composer.rs`
  - 相关单元测试文件（`task_progress_tests.rs`、`cognitive_runtime.rs`、`executor.rs`、`persona_settings.rs` 等）
- **兼容性**：
  - 不变更对外 HTTP API 路径与 JSON Schema（`/api/settings/persona` 响应结构不变，仅 `promptPreview` 同步变为精简后的真实注入文本）。
  - 不变更 `AgentPersona` 持久化文件格式与前端 `AgentPersonaSettingsCard.tsx`。
  - 不弱化任何已有安全与证据不变量（`CONTEXT.md` 不变量 #6、#56、#58–#62、#68）。
- **明确不在本轮范围内**：工具按任务动态白名单裁剪、回复模板重构及在线真模型对照基准（可作为后续独立变更推进）。
