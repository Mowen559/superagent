# Spec Delta

## Purpose

定义 SuperAgent 如何使用可追溯的执行经历学习项目范围内的行动策略，并让通过独立评测的策略实际影响后续任务，同时保留可撤回与能力边界证据。

## ADDED Requirements

### Requirement: Evidence-Grounded Local Policy Training
本地策略学习 SHALL 只使用具有来源项目、任务目标、决策时可选动作集合、实际选择与执行回执、独立验证结果的脱敏轨迹。仅凭模型选择过某动作或任务最终成功/失败，不足以构成该动作优劣的训练标签。缺少必要字段、验证结果来自模型自述或数据跨项目混用时，系统 MUST 拒绝将该轨迹计为训练及晋升证据。

#### Scenario: Independently verified trajectory enters project-scoped candidate
- **WHEN** Run 具有决策时可选动作集合、真实选择与执行回执、独立验证器结果且来源项目身份有效
- **THEN** 系统 SHALL 生成带轨迹身份及来源指纹的项目范围候选训练样本

#### Scenario: Fabricated or unverified result is excluded
- **WHEN** 轨迹只有模型称任务成功、缺少实际验证收据或缺少来源身份
- **THEN** 系统 MUST 排除该轨迹，并以固定原因记录排除结果

#### Scenario: Passive success is not treated as causal action quality
- **WHEN** 轨迹只有旧模型选中的动作和任务最终成败，没有同一冻结任务上的候选动作对照复验
- **THEN** 系统 MUST NOT 将最终成败归因为该动作优劣，也 MUST NOT 将该轨迹单独计为动作质量晋升证据

### Requirement: Learned Policy Participates in Action Decisions
已启用的本地策略 SHALL 作为认知脑的已认证决策能力，根据当前任务状态、带来源的 Observation、已确认事实及历史独立结果，生成或选择可供执行脑/控制脊柱审查的下一行动，并记录策略版本、候选动作、选择依据及置信度。策略决策 MUST 在相同模型配置下能独立影响真实动作选择；它不能直接执行动作或覆盖硬安全反射。

#### Scenario: Policy selects a diagnostic action for a new failure
- **WHEN** 任务出现与历史失败相近、尚未解决的验证错误且项目存在有效策略版本
- **THEN** 系统 SHALL 使用该策略生成或排序诊断行动，执行核心依据当前权限与新鲜证据审查后执行，并记录实际选择

#### Scenario: Policy abstains when evidence is insufficient
- **WHEN** 有效策略置信度低于已认证门槛或输入与训练范围不匹配
- **THEN** 系统 MUST 将该决策标为无法自主判断，不得记录为策略成功或自动扩张任务权限

### Requirement: Comparative Holdout Gate for Policy Promotion
候选策略 SHALL 在固定、独立且未用于训练的任务集上与当前版本进行对照。数据泄漏、评测器失败、关键任务退化或预先登记的提升门槛未达到时，系统 MUST 拒绝晋升。

#### Scenario: Candidate improves on a frozen held-out suite
- **WHEN** 候选策略完成预先登记的留出评测，任务集与评测器指纹有效且达到既定提升门槛
- **THEN** 系统 SHALL 保存逐项结果与版本身份，并将该候选标记为可申请晋升

#### Scenario: Candidate fails to demonstrate transferable improvement
- **WHEN** 候选只在训练任务上改善、留出集失败、样本不足或关键任务发生退化
- **THEN** 系统 MUST 保留失败报告并拒绝晋升

### Requirement: Reversible Project-Scoped Policy Promotion
已晋升策略 SHALL 绑定其来源项目、评测集、认知进程运行时兼容版本及父版本，并提供审计与撤回。策略以不可变数据包表示，由固定运行时校验；候选 MUST NOT 动态加载或执行新代码。启用/撤回只能在双进程运行组排空或安全停止、成对重启并通过版本握手后生效；撤回 SHALL 阻止后续进程组采用该版本，不得改写已结束 Session 的决策记录。

#### Scenario: Revoked policy is excluded from new sessions
- **WHEN** 项目管理员撤回一个已启用策略版本
- **THEN** 系统 MUST 将撤回记入版本清单；只有双进程组以仍有效的上一版本或明确的无策略状态完成重启后，后续 Session 才可启动，并保留撤回记录

#### Scenario: Session decision history survives policy rollback
- **WHEN** 策略版本在某 Session 结束后被撤回
- **THEN** 该 Session 的账本 MUST 保留实际使用的版本、动作与结果证据

### Requirement: Resource-Bounded Policy Representation
Phase B 本地策略 SHALL 使用受固定 schema 约束的紧凑数据表示，例如项目范围的稀疏特征规则、有限动作评分、独立结果统计、置信区间/弃权阈值及来源指纹。候选 MUST 由固定解释器执行，MUST NOT 携带任意可执行代码或依赖大型通用神经网络权重。GPU SHALL 实际参与批量候选策略的评估与更新，并产生可归因的优化记录；已晋升策略包 MUST 能在经实测的普通 CPU 目标设备上运行。策略包大小、检索工作集和推理时延 MUST 在目标最低配置设备上实测后设定预算，不得以未实测的缩小/量化大模型作为资源方案。

#### Scenario: Compact policy runs on a CPU-only desktop
- **WHEN** 兼容的已晋升策略包加载到没有 GPU 的目标普通电脑
- **THEN** 固定解释器 SHALL 在冻结资源预算内执行策略或明确弃权；运行收据 MUST 标记为 CPU 推理，不得标记为 GPU 推理

#### Scenario: GPU updates a bounded policy candidate
- **WHEN** 有合格的脱敏配对轨迹并在认知进程中启动 GPU 归纳任务
- **THEN** GPU SHALL 执行可追溯的候选评分/策略更新工作项，输出有界数据包；若 GPU 未执行更新或候选超出资源预算，系统 MUST 拒绝 GPU 学习声明与候选晋升

#### Scenario: No dataset is available
- **WHEN** 合格轨迹或配对留出数据不足
- **THEN** 系统 MUST 保持 Phase B Disabled/Experimental，不得用扩大网络参数、生成合成标签或大模型自评来伪造训练效果
