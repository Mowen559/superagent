# Spec Delta

## ADDED Requirements

### Requirement: Brain, Reflex and Body Decision Lineage
`SessionLedger` SHALL preserve the causal links between relevant Observation references, accepted/rejected PlanProposals, ReflexDecisions, ActionIntents, actual ActionReceipts and independent verification receipts. Records MUST identify the source role and applicable plan/policy/rule versions while keeping sensitive raw sensor data out of general-purpose logs. The ledger remains the only authority for Run facts and terminal state.

#### Scenario: A reflex rejects a proposed action
- **WHEN** a hard safety reflex denies an ActionIntent
- **THEN** the ledger MUST retain the triggering evidence reference, rule version, denial reason and the fact that no side effect was dispatched

#### Scenario: A body adapter reports a result
- **WHEN** a sensor or actuator adapter returns an Observation or ActionReceipt
- **THEN** the ledger MUST link its source identity and fingerprint to the requesting Session/Run/Task without treating an unverified adapter claim as task completion

### Requirement: Session-Bound Cognitive Policy Evidence
每个活动 Session 的 `SessionLedger` SHALL 持久记录认知子进程实例/构建指纹、配对的宿主构建指纹、IPC 协议版本、模型配置和策略数据包指纹。每次被采纳或拒绝的认知建议 SHALL 关联请求 ID、实际候选动作、置信度、设备计算状态、审查原因及后续执行收据；`SessionLedger` 仍是 Run 生命周期及终态的唯一事实源。进程握手、超时、取消、子进程退出和同版本恢复也 MUST 以可追踪事件记录，不得把认知脑的自述当作终态事实。

#### Scenario: Policy recommendation and verified outcome are linked
- **WHEN** 活动策略建议的诊断动作经执行核心审查、实际执行并得到独立验证结果
- **THEN** Run 账本 MUST 将策略建议、版本身份、实际动作和验证收据连到同一 Session 与 Run

#### Scenario: Run resumes with a different active policy
- **WHEN** 某 Session 使用策略版本 A 启动后，项目活动版本已更新为策略版本 B，随后恢复该 Session
- **THEN** 恢复的 Session MUST 保留策略版本 A 的绑定和可见证据，不得将 B 的版本或结果回写到该 Session

#### Scenario: GPU was enumerated but did not execute the recommendation
- **WHEN** 系统已发现 GPU，但本次策略决策由 CPU 完成或没有设备执行收据
- **THEN** Run 账本 MUST 将该决策记录为未发生 GPU 计算，不得由设备发现状态推导 GPU 参与

#### Scenario: Cognitive child exits during an active Run
- **WHEN** 认知子进程在活动 Run 中退出或 IPC 请求超时
- **THEN** `SessionLedger` MUST 记录请求/进程指纹、超时或退出原因及最后一个已持久动作收据；不得把迟到的子进程响应记录为已接受决定
