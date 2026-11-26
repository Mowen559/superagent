# Tasks

## 1. 任务契约批量进度绑定与可操作完成门禁反馈

- [x] 1.1 在 `src/services/brain/task_progress.rs` 为 `ProgressUpdate` 新增原子化 `BatchUpdate` 变体与 `StepCompletionItem`/`QuestionResolutionItem` 结构，实现先克隆校验、按依赖顺序依次应用、任一失败整体回滚的提交逻辑，并校验空批次与总条目上限；在 `src/services/brain/task_progress_tests.rs` 补充单次批量绑定、同批次依赖传递、部分非法原子回滚、空批次/超限拒绝及批量更新不产生执行证据的单元测试并通过 `cargo test task_progress` 验证。
- [x] 1.2 在 `src/services/brain/tools/task_progress.rs` 将 `update_task_progress` 的 JSON Schema 扩展支持 `batch_update`（含 `steps`、`questions` 字段及边界约束），并更新 `TaskProgress::render()` 引导模型使用单次 `batch_update` 绑定多个子目标与待查问题；验证工具 Schema 解析与 `ToolExecutionGateway` 集成测试通过。
- [x] 1.3 增强 `TaskProgress::completion_gap()` 的任务契约缺口输出：保持交付产物/代码审查等既有阻塞诊断原样优先，在仅缺子目标或待查问题绑定时列出全部剩余缺口及当前 Run 最多 12 条新鲜可用候选收据（排除过期验证收据），并在 `task_progress_tests.rs` 与 `cognitive_runtime.rs` 中补充包含新鲜候选收据与排除过期收据断言的单元测试验证通过。

## 2. 受限待放行草稿复用与统一结题放行

- [x] 2.1 在 `src/services/brain/cognitive_runtime.rs` 新增判定辅助方法，精准识别草稿驳回是否仅由未绑定的任务契约子目标/待查问题引起（排除交付/审查/Claim-Action/主动对齐/RunPlan/DoD 缺口），并编写单元测试覆盖“仅缺进度绑定返回 true”与“缺失验证或代码修改返回 false”两类场景并通过 `cargo test cognitive_runtime` 验证。
- [x] 2.2 在 `src/domains/agent_cognitive/executor.rs` 维护 Run 级 `pending_completion_draft`，仅在纯进度绑定缺口导致 `Revise` 时捕获纯文本草稿；在收到 Steering 注入、发生任意非 `update_task_progress` 工具调用、进度更新失败或工作区回滚时立即作废；在纯 `update_task_progress` 轮次成功后全部缺口归零时，将原草稿再次送入同一 `complete_candidate` 门禁并通过统一结题输出辅助函数（含 JSONL `text` 事件、会话保存与轨迹蒸馏）直接放行；补充单元/集成测试覆盖捕获放行、非进度工具失效、实质缺口不复用与跨 Run 隔离场景并通过 `cargo test executor` 验证。

## 3. 轻量人设投影与系统提示词去噪统一

- [x] 3.1 精简 `src/config/persona_settings.rs` 中的 `AgentPersona::render_prompt_section()` 与 `default_speaking_style()`：仅投影姓名（及非空昵称）、沟通风格与非空自定义补充指令，移除生日/运行天数/心理年龄/诞生地/MBTI/座右铭/特质/爱好/生平与硬编码行动准则；保持 `AgentPersona` 字段、`persona.json` 读写与 `/api/settings/persona` 响应结构不变，更新 `persona_settings::tests` 校验精简输出与全字段序列化兼容性并通过 `cargo test persona_settings` 验证。
- [x] 3.2 清理 `src/services/brain/worker.rs`、`src/services/brain/cognitive_runtime.rs`、`src/domains/agent_cognitive/executor.rs` 与 `src/domains/agent_cognitive/prompt_composer.rs` 的基础系统提示词与认知引导：移除特定业务硬编码示例（如小红书免嗅、海阔口令、`verified rules`）及“严禁反问/选择题”冲突指令，统一“先查实后按需反问”协作策略并消除与工具 Schema 重复的冗长清单；补充断言测试确保无冲突指令、无硬编码业务示例且只读范围仍不注入 `[ACTION-FIRST DIRECTIVE]`。

## 4. 全量集成验证与契约校验

- [x] 4.1 在 `super-agent` 目录下执行 `cargo check` 与全量 `cargo test`，确认全部既有测试与新增单元测试 100% 通过且无新增编译告警；更新受影响的 `CONTEXT.md` 不变量说明（如适用）并执行 `openspec validate --change optimize-cognitive-loop-and-prompts` 校验通过。

## Workflow follow-up

- 实施完成并通过全部测试与审查后，运行 `openspec archive` 归档本次变更。
