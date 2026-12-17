# Spec Delta

## Purpose

本能力让 SuperAgent 以明确、可追溯且可扩展的符号知识表示词义、句法组合和领域规则，并由固定解释器在本地生成可检查的推导。它支持逐步增加知识包，但只对包中明确定义且通过校验的范围作出确定性承诺。

## ADDED Requirements

### Requirement: Explicit Contextual Semantic Lexicon
系统 SHALL 将字符、词素、词语和符号映射到有类型的语义概念；一个表面形式 MAY 有多个带上下文条件的词义。每个被识别的语义单元 MUST 能追溯到词条、词义与来源；无法消歧时 MUST 明确弃权。

#### Scenario: Explain the semantic units in a calculation request
- **WHEN** 系统解析“帮我计算一下1+1等于几”
- **THEN** 语义记录 SHALL 展示请求关系、说话者指代、计算动作、语气修饰、数字、加法、等式关系和未知结果，并可追溯“计/算→计算”、“一/下→一下”、“等/于→等于”等构词与各自选中的词义

#### Scenario: Distinguish character meanings by context
- **WHEN** “一”出现在数字表达式与“一下”构式中，或同一字存在多个词义
- **THEN** 语义解析 SHALL 按词项边界和句法上下文选择不同词义，不得把所有位置的同字固定成一个概念

### Requirement: Compositional Semantic Interpretation
系统 SHALL 通过可检查的组合规则把词义和子结构组合为类型明确的语义结构；组合结果 MUST 保留输入片段与概念的对应关系，而非只对整句作不透明分类。

#### Scenario: Compose a request and an arithmetic expression
- **WHEN** 受支持语法中的用户请求包含“帮我计算一下”及表达式 `1+1等于几`
- **THEN** 系统 SHALL 形成包含当前用户、计算意图、`Add(Nat(1), Nat(1))` 和结果查询槽的结构化请求，并能检查该结构由哪些词义和构式组成

#### Scenario: Refuse ambiguous or incomplete composition
- **WHEN** 已知词义无法按现有组合规则组成唯一且类型正确的语义结构
- **THEN** 系统 SHALL 返回歧义或缺失规则状态，不得猜测隐藏意图

### Requirement: Data-Driven Domain Inference with Proofs
固定推理器 SHALL 解释受 schema 限制的类型化领域规则、组合与变量匹配，并为每个结论输出可独立校验的规则应用链；新增规则包不得依赖任意可执行代码。

#### Scenario: Derive arithmetic by reusable rules
- **WHEN** 算术知识包提供自然数与递归加法定义，且输入为 `1+1`、`1+2` 或 `1+1+1`
- **THEN** 系统 SHALL 由同一规则组合推出 `2`、`3` 和 `3`，并返回经过校验的中间推导步骤

#### Scenario: Apply the same interpreter to a non-arithmetic domain
- **WHEN** 一个合法关系知识包包含 `is_a(socrates, human)` 事实及 `is_a(x, human) -> mortal(x)` 规则
- **THEN** 系统 SHALL 在不修改推理器代码的情况下推出 `mortal(socrates)`，并提供规则与变量绑定证据

### Requirement: Provenanced Ground Facts
知识包 SHALL 以受类型检查的 ground facts 提供推理初始事实。每个事实 MUST 有唯一 ID 和有效来源；推理证明 MUST 区分初始事实、规则推出步骤及各自来源。校验器 MUST 确认知识包事实属于当前知识指纹绑定的 registry。

#### Scenario: Use a package fact as a proof premise
- **WHEN** 活动包声明 `is_a(socrates, human)`，且规则为 `is_a(x, human) -> mortal(x)`
- **THEN** 系统 SHALL 推出 `mortal(socrates)`，并展示初始事实来源及应用规则来源

#### Scenario: Reject an ungrounded or unsourced fact
- **WHEN** 候选事实包含变量、谓词类型不匹配、未知 source ID 或重复事实 ID
- **THEN** 系统 MUST 拒绝该包，活动知识指纹保持不变

### Requirement: Natural-Language Relational Queries
本地语义入口 SHALL 能将已登记实体、谓词和问句构式组合为类型明确的关系目标，并调用通用事实推理器。系统 MUST 区分已证明、已反证、未能证明和证据冲突；缺少正向证明本身 MUST NOT 被解释为否定事实。

#### Scenario: Answer a Chinese relational query from a fact and a rule
- **WHEN** 用户询问“苏格拉底会死亡吗”，且知识包含 `is_a(socrates, human)` 与 `is_a(x, human) -> mortal(x)`
- **THEN** 系统 SHALL 解析实体“苏格拉底”、谓词“会死亡”和是非问句构式，推出 `mortal(socrates)`，并返回肯定答案、词义 trace、事实来源和规则证明链

#### Scenario: Report that a relation is unknown
- **WHEN** 关系问句成功解析，但活动知识包没有可证明的事实或规则
- **THEN** 系统 SHALL 表示当前知识不能证明该关系，不得回答关系为假，也不得伪造证明步骤

#### Scenario: Surface contradictory relational evidence
- **WHEN** 当前知识依据显式规则和事实同时推出目标及其互斥结论
- **THEN** 系统 SHALL 将结果标记为冲突，并展示双方证明来源，不得择一伪报确定答案

### Requirement: Governed Knowledge Accumulation
系统 SHALL 允许以不可变、带版本、来源、依赖和指纹的数据包新增或修订概念、词义、组合规则及领域规则。候选包 MUST 通过引用、类型、循环、规则边界及回归校验；候选不得在当前活动 Session 中热切换，且未经显式治理不得自动成为活动知识。

#### Scenario: Validate and stage a new vocabulary or domain package
- **WHEN** 用户通过知识包 CLI 检查并暂存一个只使用受支持 schema/推理原语、声明来源且校验通过的新包
- **THEN** 系统 SHALL 将它列为可显式启用的候选版本，而不要求为其中每条词义或规则重写通用解释器

#### Scenario: Reject an inconsistent knowledge candidate
- **WHEN** 候选存在未解析概念引用、定义环、类型冲突、无来源规则或越过资源上限的推导
- **THEN** 系统 MUST 拒绝暂存或启用并报告具体失败项，活动知识指纹保持不变

#### Scenario: Activate a reviewed package at a stable boundary
- **WHEN** 用户显式启用已校验的候选知识包
- **THEN** 系统 SHALL 原子更新目标知识清单；该版本仅在新 Session / 受控认知进程组启动后生效，既有 Session 继续绑定原知识指纹

### Requirement: Model-Independent Local Semantic Route
认知入口 SHALL 在调用大模型前尝试受支持的符号语义解析。成功且规则完备的请求 MUST 可在 CPU 上返回语义依据和推导，且 MUST NOT 请求大模型或 GPU；未覆盖请求 SHALL 保留原有模型路由，除非用户选择纯本地模式。

#### Scenario: Answer a composed request with models unavailable
- **WHEN** 大模型和 GPU 均不可用，且输入语义与规则均被活动知识包覆盖
- **THEN** 系统 SHALL 经本地符号路径返回答案与已校验依据，并记录零模型请求及知识包指纹

#### Scenario: Preserve general model handling outside the known scope
- **WHEN** 请求中的词义、句法或领域规则未被本地知识覆盖
- **THEN** 本地推理 SHALL 明确弃权；启用模型时继续原有路由，纯本地模式时返回可理解的缺失能力说明

### Requirement: Bounded Interpretation and Inference
语义解析与推导 SHALL 限制输入字节、候选词义、语法节点、变量匹配和推理步数；畸形、歧义未解或超限输入 MUST 有界停止，不得返回部分证明或猜测结论。

#### Scenario: Reject an unsupported operator or malformed phrase
- **WHEN** 输入包含未知运算、无法解析的组合或无效知识引用
- **THEN** 系统 SHALL 返回明确的未覆盖/无效状态，不得把输入强行套入相近规则

#### Scenario: Stop at an inference budget
- **WHEN** 推导达到知识包声明的深度、分支或步数上限
- **THEN** 系统 SHALL 返回资源边界弃权和已尝试的规则链，不得阻塞认知进程
