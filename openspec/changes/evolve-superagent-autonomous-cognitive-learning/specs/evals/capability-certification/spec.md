# Spec Delta

## ADDED Requirements

### Requirement: Dual-Brain Process Topology Requires Independent Runtime Evidence
活动 SuperAgent runtime 的双脑能力 SHALL 以真实操作系统进程证据进行认证。认证 MUST 证明活动运行时自动拉起且只拉起一个执行进程和一个认知子进程、完成兼容指纹握手、执行与认知边界符合契约、GPU 学习未形成第三个常驻脑进程，并在子进程故障时保留执行进程的唯一账本与授权权威。单元测试中的 mock IPC 或两个逻辑模块不得作为双进程认证证据。

#### Scenario: Process topology is certified on a real launch
- **WHEN** 双脑运行时认证套件以正式构建启动 SuperAgent
- **THEN** 认证报告 MUST 记录两个进程角色及 PID、配对构建指纹、IPC 协议版本、握手结果和活动 Session 版本，并确认没有第三个脑/学习器进程

#### Scenario: Cognitive child is terminated during an action cycle
- **WHEN** 认知子进程在一项请求期间被强制结束
- **THEN** 执行进程 MUST 拒绝迟到/缺失响应、保持 SessionLedger 与授权状态权威，并暂停认知依赖型动作；系统不得通过宿主内模型 Provider 静默降级

### Requirement: Local Cognitive Policy Requires Frozen Comparative Evaluation
本地认知策略 SHALL 在冻结数据集、评测器、模型、工具预算和成功门槛后评测。主要指标为配对留出任务中首个诊断动作通过独立裁判的比例；候选相对旧策略的通过率点估计 MUST 至少提升 10 个百分点，且单侧精确 McNemar 检验 p MUST 不高于 0.05。所需样本数 SHALL 依据冻结任务上的配对基线结果计算，并使检测 10 个百分点提升的检验功效达到 80%。总体任务完成率及预先登记的主要根因类别完成率，其候选相对基线的单侧置信下界均 MUST 不低于 -5 个百分点；多类别比较 SHALL 使用预先登记的多重比较校正。样本数不足以检验上述门槛时 MUST 拒绝晋升。晋升报告 MUST 单独比较旧策略与候选策略，提供未参与训练的根因分组留出任务结果，并报告首次行动、失败拒绝及回归；事后调整数据、门槛或分析方法的报告 MUST NOT 用于晋升。

#### Scenario: Candidate policy improves with the same LLM configuration
- **WHEN** 旧策略和候选策略在相同大模型配置、预算与冻结评测集上运行
- **THEN** 评测报告 MUST 记录独立执行结果、两版差值、样本分母和逐项失败，只有满足预登记门槛的候选才可晋升

#### Scenario: Candidate only succeeds on memorized training cases
- **WHEN** 候选策略的收益只出现在训练案例或留出集未达到冻结门槛
- **THEN** 能力认证 MUST 拒绝该候选并保留实际结果

#### Scenario: Full LLM disconnection is evaluated
- **WHEN** 本地策略申请认证为独立诊断能力
- **THEN** 评测 MUST 在预先冻结的已知诊断任务集关闭全部 LLM 路由，确认零 LLM 请求，并报告本地策略的通过、拒答、错误动作和独立复验结果；未知任务 MUST 拒答，不得由测试器暗中恢复 LLM

#### Scenario: All model inference is disabled
- **WHEN** 验收“仅反射”降级模式
- **THEN** 评测 MUST 同时关闭 LLM 和本地学习策略推理，确认登记事件按固定矩阵产生响应、未知事件暂停、零模型请求且无越权副作用，并确认开放式任务被明确拒绝或暂停

### Requirement: Phase A Deterministic Reflex Has Model-Free Evidence
Phase A SHALL be certified independently of GPU and learned policy availability. Its report MUST exercise the frozen structured event registry and malformed/unknown input cases with every inference model disabled and record zero model requests, expected fixed responses, unknown-event abstentions and unauthorized side effects.

#### Scenario: Phase A passes without GPU or inference models
- **WHEN** the frozen event suite runs with GPU policy and all LLM routes disabled
- **THEN** every registered event and frozen edge case MUST match its expected response, unknown events MUST pause, and no event may dispatch an unauthorized action

#### Scenario: Phase B hardware gate fails after Phase A passes
- **WHEN** GPU or training-data admission fails after Phase A has passed its event suite
- **THEN** Phase B MUST remain Experimental/Disabled while Phase A stays Certified or at its independently measured status

### Requirement: GPU Cognitive Claims Require Attributed Device Evidence
能力认证 SHALL 将 GPU 设备可用、GPU 策略归纳/更新成功、紧凑策略包运行效果和 GPU 推理能力作为独立指标。“GPU 学习”认证 MUST 有设备执行记录，并证明 GPU 实际参与候选策略的批量评估/更新且生成有版本指纹的压缩策略包；推理可以在普通 CPU 上完成，但必须如实记录 CPU 设备。只有单独申请“GPU 推理”能力时才要求决策时 GPU 工作项证据。对于同一策略包、相同输入的 GPU/CPU 推理，动作输出相同属于可接受结果；仅凭硬件枚举或输出差异都不能证明 GPU 产生了认知收益。

#### Scenario: GPU policy learning produces a CPU-portable artifact
- **WHEN** 对 GPU 归纳/更新后的策略包运行 CPU 可移植性评测
- **THEN** 报告 MUST 核对 GPU 更新工作项、更新前后策略指纹、策略包大小、CPU 加载/推理时延和独立结果；同一策略与输入输出相同动作是预期行为，不得据此否认 GPU 训练发生

#### Scenario: GPU backend silently executes on CPU
- **WHEN** 设备日志表明 GPU 请求由 CPU 回退执行或缺少设备工作项证据
- **THEN** 系统 MUST 将其报告为 CPU 降级，不得据此授予 GPU 协同能力认证
