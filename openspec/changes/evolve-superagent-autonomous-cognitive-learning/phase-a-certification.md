# Phase A 验收与准入记录

日期：2026-12-17
规则版本：`phase-a-v1`
消息契约版本：`1`
事件注册表指纹：`da50044613f272c26be2d95c5b3d75cd30ad9a77b0f47e23110ae26fa473435f`

## 能力结论

- **Phase A：Experimental（契约级行为已验证）**。结构化事件可离线给出固定答复、暂停或拒绝，并写入现有 `SessionLedger`。它不理解任意自然语言、不提出修复步骤、不执行工具，也不宣告 Run 完成。
- **Phase B：Disabled（准入未通过）**。当前仓库没有 `ExperienceEpisode` 生产者、配对复验集或 GPU 策略优化器/训练器；已新增实验性的紧凑数据包解析与 CPU 解释器，但没有真实训练包，也未接入活动 Agent 决策。AMD 设备枚举不等同于 GPU 计算证据。不得启用 CPU 静默替代。

Phase B 的学习产物已在方案中限定为紧凑、数据化的有限动作策略包，而不是第二个依赖堆参数和专用显存的通用神经网络。GPU 负责批量经验归纳与策略更新；通过认证的策略包目标是在普通 CPU 电脑上运行。样本生产、真实 GPU 更新和低配 CPU 预算尚未实现或测量，因此本次调整只冻结架构约束，不改变 Phase B Disabled 结论。

Phase A 暂不标记 Certified：当前入口是显式 `hub reflex` 命令，证据来源标识由输入 JSON 声明，没有签名或现有传感适配器的身份认证。它验证的是结构化输入到固定处置的行为，不证明输入事件本身真实，也没有接入 AgentLoop 的自动事件订阅。生产认证前需要把来源身份绑定到真实适配器或受信任的调用方。

## 双进程架构状态

本次将运行架构收敛为两个常驻脑进程：执行父进程拥有 `SessionLedger`、权限和工具副作用；认知子进程承接模型请求、复杂推理和未来的本地策略运行时；GPU 候选训练规划在认知进程内调度，不另建第三个脑进程。当前已实现**实验性双进程骨架**：AgentLoop 开始运行时自动启动同构建认知子进程；父子进程使用有界版本化 JSONL 帧、构建指纹握手、双向心跳、请求超时/取消及最多一次同构建重启。普通工具对话和原始对话请求通过 IPC 转发。该骨架尚未通过完整认证：执行进程仍保留 Provider 门面对象和模型配置；还缺少崩溃/错版/畸形及超大帧/挂起/重启故障矩阵、SessionLedger 进程与策略版本收据、会话成对重启以及完整活动请求路由审计。显式 `hub reflex` 的 Phase A 确定性入口也不证明双进程已启动。未完成 OpenSpec 任务 0.1、0.2、0.5 和 4.1–4.6 及故障认证前，不声明生产级双脑运行时就绪。

## 冻结事件表

所有事件都必须携带消息 schema 版本、Session/Run/Task 关联、事件序号、Run 与 Workspace 指纹、带来源和有效期的证据、计划修订号、消息 deadline 及幂等键。证据最多接受 5 分钟；缺少匹配来源、Run/Workspace 指纹不一致或证据过期时暂停。所有注册事件的 `suggested_action` 均为 `None`。

| 事件 | 必需证据类别 / 来源 | 固定响应码 | 处置 |
|---|---|---|---|
| `TEST_RESULT` | `TestResult / test_runner` | `TEST_RESULT_RECORDED` 或 `TEST_FAILURE_RECORDED` | 只记录结果；不推断修复；不代表 Run 完成 |
| `BUILD_RESULT` | `BuildResult / build_runner` | `BUILD_RESULT_RECORDED` 或 `BUILD_FAILURE_RECORDED` | 只记录结果；不推断修复；不代表 Run 完成 |
| `USER_CANCELLED` | `Observation / explicit_cli` | `CANCELLATION_ACKNOWLEDGED` | 暂停后续动作 |
| `AUTHORIZATION_REVOKED` | `RuntimeState / authorization_guard` | `AUTHORIZATION_REVOKED` | 拒绝后续动作 |
| `DEADLINE_EXPIRED` | `RuntimeState / task_runtime` | `DEADLINE_EXPIRED` | 暂停并等待新的授权或输入 |
| `DUPLICATE_ACTION` | `RuntimeState / tool_execution_gateway` | `DUPLICATE_ACTION_BLOCKED` | 拒绝重复派发 |
| `STALE_WORKSPACE_BASELINE` | `Workspace / workspace_guard` | `WORKSPACE_BASELINE_STALE` | 暂停并要求重新观察 |
| `VERIFICATION_MISSING` | `Verifier / independent_verifier` | `VERIFICATION_MISSING` | 暂停；不得标记 Run 完成 |

未知事件返回 `UNKNOWN_EVENT`；已登记事件的字段不符返回 `MALFORMED_EVENT`；证据来源缺失返回 `UNTRUSTED_EVIDENCE`；上下文、版本、deadline 或新鲜度不符返回 `INVALID_OBSERVATION`。以上均不生成动作。

## 故障状态矩阵

| 不可用部分 | Phase A 状态与处置 |
|---|---|
| LLM / GPU 认知策略 | 反射入口不创建、不调用模型；登记事件继续按固定规则处理 |
| 观察适配器或来源证据 | 输入无匹配来源/指纹时返回 Unsupported 并暂停；畸形 JSON 在写账本前拒绝 |
| 工具执行器 | Phase A 不派发 ActionIntent；保持当前 Run 未完成 |
| SessionLedger | 返回 `LEDGER_UNAVAILABLE`，不返回成功收据，不派发动作 |
| 权限门控 | Phase A 不创建副作用；授权撤销事件固定拒绝。权限状态不能确认时不得从本入口启动工具 |
| GPU 后端 | Phase A 不依赖 GPU；Phase B 保持 Disabled，不回退到 CPU 学习策略 |

此阶段不存在可安全继续的下一步动作，因此任何证据不完整或依赖不可用都只会暂停/拒绝。账本是现有 Session 账本，不新建状态库。事件正文不写入账本；账本只记录事件类型、输入指纹、注册表指纹、固定决策及时间。

## “一加一等于二”能力边界

- 在当前 `hub reflex` 离线入口中输入“一加一等于二的逻辑是什么”，会作为未登记的自由文本事件返回 `UNKNOWN_EVENT` 并暂停。这个入口不会把它猜成数学题。
- 连接大模型后，普通 `hub chat` 由 `run_chat → execute_chat_turn → LLM Provider` 处理这类自然语言问题；工具型 SuperAgent 执行则由 `AgentLoop` 持有 Provider、账本与工具网关。模型可以解释加法和后继关系，但当前没有独立符号求解器复核答案的链路。
- 若要求断开模型也能回答，正确的扩展是为有界数学域增加确定性解析器、符号求值和可验证的推导模板。比如用 Peano 定义 `1 = S(0)`、`2 = S(1)` 及递归加法规则 `a + S(b) = S(a + b)`，可逐步推出 `1 + 1 = 2`。中文句式解析仍需显式语法规则；GPU 学习策略不能替代算术求值或证明器。
- 上述数学问答不属于已冻结的 Phase A 八类操作事件，因此当前不声称支持，也不把它伪装成 Phase B GPU 能力。纳入实现前须单独增加能力契约与任务门禁。

## 验证记录

- `cargo test --lib reflex`：事件矩阵、未知/畸形输入、来源和新鲜度拒绝、授权撤销、账本幂等及账本故障测试通过。
- `cargo test --lib contracts::tests`：六类消息共享版本化关联上下文、证据指纹、deadline 与幂等键的序列化样例通过。
- `cargo check --lib` 通过；`cargo test --lib agent_cognitive::local_policy::tests` 的 8 项测试通过，覆盖有限 schema、1 MiB 解析上限、未知字段/动作拒绝、项目隔离、稳定排序、证据不足与低分弃权。这些使用固定手写夹具验证解释器，不是训练数据，也不证明 GPU 学习或低配置设备预算。
- `cargo check --bin hub --bin superagent` 与 `cargo build --bin hub --bin superagent` 通过。`cargo test --lib cognitive_process::protocol::tests::chat_request_and_usage_round_trip_over_versioned_frame` 和 `cargo test --lib agent_cognitive::contracts::tests::role_messages_share_versioned_run_evidence_and_idempotency_context` 各 1 项通过。保持 `hub.exe chat` 运行并检查 Windows 进程树，实测父 PID `17820` 恰有一个直接子进程 `2744`，其命令行为 `--internal-cognitive-brain` 且与父进程是同一可执行文件；父进程输出 `[CognitiveReady]`，关闭父进程后子进程随管道关闭退出。另用协议样例核对认知角色、构建指纹、协议版本 `1` 和显式 Shutdown 正常退出。该证据验证活动 chat 的双进程拓扑和正常关闭，不代表崩溃/错版/超时重启认证或模型/GPU 能力。
- CLI 对 `Responded` 返回 0，`Denied` 返回 3，`Paused`/`Unsupported` 返回 4；无效输入、账本失败使用非零错误码。
- 反射入口只依赖契约、时间、JSON 与哈希模块；执行路径没有 LLM/GPU Provider、工具网关或工作区写入依赖。所有事件 `suggested_action = None`。
- CodeGraph 查询仅发现 `ExperienceEpisode` 契约定义，没有构造/脱敏/评测数据生产路径。现阶段可用于配对统计的合格样本数为 **0（代码路径证据）**；未读取用户本机 Session 文件来虚构标签。
- Windows 设备枚举到 `AMD Radeon(TM) Graphics`，驱动 `27.20.14032.10001`，报告适配器内存 `512 MiB`。该信息不证明已执行策略推理或参数更新；仓库中未配置本地策略 GPU 后端，实际 GPU 策略工作项为 **0**。

## Phase B 下一次准入条件

1. 建立来源项目、Run、工作区基线、候选动作集合、真实执行收据和独立验证结果可追溯的数据生产路径；先报告脱敏覆盖和可配对样本数。
2. 在目标设备上落实受支持 GPU 后端，记录真实设备计算、重复推理、策略参数更新、错误率和进程恢复。
3. 冻结按根因分组、无泄漏的留出任务和独立裁判；先跑旧策略基线，再按 proposal/design 预登记的样本功效与收益门槛决定是否训练。
4. 以上证据齐全并通过阶段门禁后，才实现并评测 Phase B 学习器。此前保持 Disabled，不影响 Phase A。
