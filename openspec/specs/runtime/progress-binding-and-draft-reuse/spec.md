# progress-binding-and-draft-reuse Specification

## Purpose

为多步骤任务提供原子化的批量证据绑定、携带候选收据的完成门禁诊断反馈以及受限待放行草稿复用机制，在不削弱任何事实与验证不变量的前提下减少多余的模型推理与重复输出轮次。

## Requirements

### Requirement: Atomic Batch Progress Binding
系统 SHALL 允许通过单次 `update_task_progress` 工具调用批量完成多个任务契约子目标并解决多个待查问题，且 MUST 以原子方式校验与提交，同时保持既有单条更新与状态查询动作完全兼容。

#### Scenario: Single-turn multi-step binding in dependency order
- **WHEN** 模型通过 `batch_update` 在一次调用中依次提交多个满足依赖顺序的子目标完成项及待查问题解决项，且引用的收据均属于本轮已观察到的匹配新鲜收据
- **THEN** 系统按顺序使前序子目标对同批次后续子目标生效，一次提交全部进度并返回最新快照

#### Scenario: Atomic rollback on invalid item in batch
- **WHEN** `batch_update` 批次中包含未知子目标、未满足依赖、类型不匹配、跨轮次、失败或已过期验证收据的任意条目
- **THEN** 系统 MUST 拒绝整批更新并返回具体错误原因，原有已绑定进度与状态保持完全不变

#### Scenario: Bounded and non-empty batch input
- **WHEN** `batch_update` 提交空的步骤与问题列表，或总条目数超出任务契约允许的上限
- **THEN** 系统 MUST 拒绝该请求并返回明确的边界校验错误

#### Scenario: Batch progress remains non-evidence metadata
- **WHEN** 一次 `batch_update` 调用执行成功
- **THEN** 系统 SHALL NOT 将该调用收据计入工作区观察、代码变更或质量验证证据，也 SHALL NOT 自动推进默认执行阶段

### Requirement: Actionable Completion Gate Diagnostics
当完成门禁因任务契约子目标未绑定或待查问题未解决而要求修订时，系统 SHALL 在反馈信息中一并列出全部剩余缺口与本轮当前新鲜可用的候选收据列表，以便模型一次性完成绑定或补做缺失取证。

#### Scenario: Missing bindings with eligible receipts already observed
- **WHEN** 本轮已观察到符合子目标证据类型或问题来源的新鲜成功收据，但模型尚未完成绑定就尝试交付答案
- **THEN** 完成门禁反馈 MUST 列出所有未满足的子目标标识（含所需证据类型）与未解决的问题索引（含所需来源），以及本轮对应的新鲜可用收据摘要（含收据标识、工具名与证据类型），并提示可通过单次 `batch_update` 完成绑定

#### Scenario: Stale or mismatched receipts excluded from candidates
- **WHEN** 工作区在先前质量检查后又发生变更，或先前检查失败导致旧验证收据过期
- **THEN** 完成门禁的候选收据列表 MUST 排除已过期的验证收据，避免引导模型引用无效证据

#### Scenario: Non-contract blockers keep authoritative diagnostics
- **WHEN** 未满足的是交付产物校验、代码审查驳回、Claim-Action 违背或默认执行阶段缺失
- **THEN** 完成门禁 MUST 继续优先返回对应权威拦截诊断，不因任务契约缺口提示而被覆盖或弱化

### Requirement: Bounded Pending-Draft Reuse After Pure Progress Binding
当模型的完整回答仅因任务契约进度尚未绑定而被完成门禁要求修订，且后续仅执行纯进度绑定即闭合全部门禁缺口时，系统 SHALL 经由同一规范化完成门禁复验并直接放行该待放行草稿，无需额外生成重复回答。

#### Scenario: Draft accepted immediately after pure progress binding closes all gaps
- **WHEN** 模型输出的回答草稿仅因任务契约子目标或待查问题未绑定而被 `Revise` 拦截，且随后轮次仅调用 `update_task_progress` 成功补齐全部绑定使所有完成门禁缺口归零
- **THEN** 运行时 MUST 将原草稿再次送入同一完成门禁核验；核验通过后直接输出最终文本事件并正常结束本轮 Run，不再触发多余的模型重写轮次

#### Scenario: Draft invalidated by any non-progress action or state change
- **WHEN** 待放行草稿产生后，模型调用了任意非 `update_task_progress` 工具（如文件读写、命令执行、计划修改、向用户提问）、触发了工作区回滚或收到了新的需求纠偏消息
- **THEN** 运行时 MUST 立即作废该待放行草稿，后续必须由模型基于最新事实重新生成回复

#### Scenario: Draft rejected for substantive or non-binding gaps is never reused
- **WHEN** 模型回答草稿因缺少真实修改、缺少有效验证、代码审查未通过、交付产物未验或深度复核要求修订内容而被拦截
- **THEN** 运行时 SHALL NOT 将该草稿保存为可自动放行的待放行草稿

#### Scenario: Cross-run isolation of pending draft
- **WHEN** 会话进入新的用户 Run
- **THEN** 上一次 Run 的任何草稿 SHALL NOT 泄漏或被复用于新 Run 的交付
