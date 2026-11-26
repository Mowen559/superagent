# prompt-hygiene-and-inquiry-policy Specification

## Purpose

精简并统一 SuperAgent 运行时系统提示词与人设投影，消除冗余身份信息、硬编码特定业务示例以及相互矛盾的提问指令，使模型将注意力集中在工程事实、工具证据与清晰协作策略上。

## Requirements

### Requirement: Minimal Persona Prompt Projection
系统 SHALL 仅将智能体人设配置中的身份标识（姓名与可选昵称）、沟通风格及用户自定义补充指令投影到模型 System Prompt，同时 MUST 保持完整人设配置的持久化、HTTP 配置接口与前端编辑能力向后兼容。

#### Scenario: Default persona projection excludes biographical noise
- **WHEN** 系统渲染默认人设用于构建模型 System Prompt 或设置页预览
- **THEN** 输出 MUST 包含智能体姓名与沟通风格，且 SHALL NOT 注入出生日期、已运行天数、心理年龄、诞生地、MBTI、座右铭、兴趣爱好、生平故事或硬编码的“严禁反问”行动准则

#### Scenario: Custom instructions preserved in projection
- **WHEN** 用户在人设配置中填写了非空的自定义补充指令
- **THEN** 系统 MUST 将该补充指令原样包含在渲染后的提示词片段中

#### Scenario: Persona storage and API remain backward-compatible
- **WHEN** 客户端通过既有人设接口读取、保存或恢复出厂人设配置
- **THEN** 全部人设字段（含 MBTI、生日、爱好、座右铭等）仍被正常序列化与持久化，返回结构保持不变，仅 `promptPreview` 同步反映精简后的投影内容

### Requirement: Neutral Core System Prompt Without Hardcoded Domain Examples
通用智能体执行入口（Worker、AgentLoop 与 PromptComposer）的基础系统提示词 SHALL 保持领域中立与精简，SHALL NOT 混入特定第三方业务示例，也 SHALL NOT 与工具 Schema 重复罗列冗余说明。

#### Scenario: Worker system prompt contains no hardcoded domain examples
- **WHEN** 运行时组装通用 Worker 的基础系统提示词
- **THEN** 提示词中 SHALL NOT 出现与具体站点或单一插件强绑定的硬编码业务规则示例（如特定社交平台抓图策略、特定规则校验命令名或安装口令话术）；具体领域规约应由按需匹配的 Skill 提供

#### Scenario: PromptComposer respects configured persona and structured progress tools
- **WHEN** `PromptComposer` 在传入外部人设片段的情况下组装系统提示词
- **THEN** 系统 SHALL NOT 在 `<role>` 中重复硬编码冲突的默认姓名，且通用协作指引应与结构化任务规划及证据绑定机制保持一致

### Requirement: Unified Fact-First Inquiry Policy
运行时的基础提示词与认知引导 MUST 在澄清与主动提问策略上保持一致，消除“严禁反问/严禁让用户做选择题”与“边查边问/主动对齐”之间的直接冲突。

#### Scenario: Unified inquiry guidance in worker and cognitive runtime
- **WHEN** 系统为执行类或调研类任务生成系统提示词与每轮认知引导
- **THEN** 所有相关指令 MUST 统一表达同一原则：优先使用只读工具查实工作区与环境事实，对常规可逆细节采用合理默认实践，仅在查实后仍存在会实质改变范围、对外行为或涉及破坏性操作的关键分歧时，基于已查事实向用户提出简洁明确的确认

#### Scenario: Read-only scope suppresses action-first execution directive
- **WHEN** 当前 Run 处于只读调研或仅规划范围
- **THEN** 认知引导 SHALL NOT 注入面向实施落地的 `[ACTION-FIRST DIRECTIVE]` 块，避免诱导模型越权修改工作区
