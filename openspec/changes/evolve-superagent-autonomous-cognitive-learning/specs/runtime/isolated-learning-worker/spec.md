# Spec Delta

## Purpose

定义认知脑子进程如何承载模型推理和 GPU 学习策略，使 GPU 计算能够被验证，并让执行脑与认知脑通过版本化 IPC 协同。GPU 学习器是认知进程内的固定运行时能力，不再额外启动第三个常驻脑进程。

## ADDED Requirements

### Requirement: Cognitive Process Hosts Inference and Local Policy
认知脑 SHALL 作为独立操作系统子进程运行，并通过带协议版本、超时和取消语义的结构化 IPC 接收最小任务上下文。该进程承载模型 Provider、复杂推理和受控的 GPU 本地策略运行时，可返回 PlanProposal、候选行动、置信度、认知/策略版本及实际设备计算证据。认知进程 MUST NOT 获得工具调用、工作区写入、授权变更或 SessionLedger 写权限；GPU 学习运行时 MUST 在认知进程内调度，不得形成第三个常驻脑进程。

#### Scenario: Cognitive process returns a traceable recommendation
- **WHEN** 执行核心向已就绪学习器提交符合当前接口版本的诊断请求
- **THEN** 响应 SHALL 包含模型版本、可读的候选行动、置信度及本次推理的设备与后端标识

#### Scenario: Cognitive process cannot change execution state
- **WHEN** 学习器建议工具操作、任务完成或权限变更
- **THEN** 该内容 MUST 作为候选建议返回，只有 SuperAgent 执行核心可进行权限审查、调用工具及写入账本

#### Scenario: Policy training is scheduled inside the cognitive process
- **WHEN** a GPU policy update or candidate evaluation is requested
- **THEN** the cognitive process MUST schedule it through its bounded internal work queue and MUST preserve the two-process runtime topology

### Requirement: Session-Pinned Learner Versions
每个 Session SHALL 绑定活动认知子进程构建、模型配置、策略数据包和 IPC 协议版本，并在其生命周期内固定使用这些版本。候选晋升、撤回或子进程重启 MUST NOT 改写活动 Session 的绑定；策略/模型变更 MUST 等待双进程组排空并成对重启。

#### Scenario: Candidate promotion does not change an active session
- **WHEN** 新策略版本通过晋升并启用于之后的任务
- **THEN** 活动 Session MUST 继续使用其已绑定版本；新版本只能在成对进程组经过排空/停止和一致性握手后由后续新 Session 使用

#### Scenario: Pinned version is unavailable after process recovery
- **WHEN** Session 恢复时其已绑定学习器不可用或版本指纹不匹配
- **THEN** 系统 MUST 将该 Session 标记为认知依赖受限，保留原绑定并按明示恢复策略处理，禁止静默改用其他版本

### Requirement: Staged Candidate Activation and Rollback
候选策略数据包 SHALL 在认知进程内使用固定运行时代码完成 schema/来源校验、GPU 健康检查、固定留出评测与只读影子运行，不允许动态加载或执行候选代码。只有晋升门禁全部通过且双进程组以匹配指纹成对重启后，候选才可用于新 Session；撤回同样通过新的配对重启恢复最近有效版本。

#### Scenario: Candidate fails evaluation
- **WHEN** 候选接口不兼容、来源无效或独立评测未通过
- **THEN** 系统 MUST 拒绝候选，不改变当前启用版本并保存脱敏失败报告；当前双进程对继续使用原固定版本

#### Scenario: Promoted candidate is rolled back
- **WHEN** 已启用候选出现崩溃或经认证的回归并被撤回
- **THEN** 系统 MUST 停止使用该版本并在双进程组匹配指纹重启后为新 Session 恢复最近有效版本，现有 Session 绑定保持不变

### Requirement: Verifiable GPU Participation and Explicit Degradation
系统 SHALL 报告当前设备发现、GPU 后端、学习器健康状态和每次实际 GPU 策略归纳/更新的设备证据。已 GPU 学习的紧凑策略包可以在普通 CPU 上推理，但必须如实标记推理设备；CPU 推理不得冒称 GPU 推理，也不能取代 GPU 更新证据。GPU 未执行更新或设备不可用时，系统 MUST 标记该次 GPU 学习未发生，不得将 CPU 代跑结果报告为 GPU 学习。

#### Scenario: Policy update records actual GPU work
- **WHEN** 有效 GPU 后端实际参与候选策略归纳或更新
- **THEN** 候选来源清单 MUST 记录设备、后端、策略版本、工作项身份和更新前后指纹

#### Scenario: Compact policy runs on a CPU-only target
- **WHEN** 已晋升的紧凑策略包在无 GPU 的普通电脑上运行
- **THEN** 决策 SHALL 记录 CPU 推理与策略包的 GPU 学习来源，且 MUST NOT 声称本次决策由 GPU 执行

#### Scenario: GPU is unavailable or inference falls back
- **WHEN** 设备探测或 GPU 推理失败
- **THEN** 系统 MUST 明确记录降级原因，继续执行安全内核、确定性守卫或兼容的已晋升 CPU 策略包，并将该次结果排除在 GPU 计算验收之外；若失败发生在训练/更新时，MUST NOT 生成 GPU 学习收据
