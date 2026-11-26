## ADDED Requirements

### Requirement: Argument-Aware Parallel Stuck Detection
当 `AgentLoop` 并行执行多个只读工具调用时，系统 MUST 将每个调用实际传入的参数指纹提供给 `StuckDetector`，严禁以固定占位符 `"{}"` 替代真实参数。

#### Scenario: Parallel reads of distinct files do not trip NoProgressLoop
- **WHEN** 智能体在一个或多个连续轮次中并行调用 4 次以上 `view_file` 读取不同文件路径
- **THEN** `StuckDetector` MUST 将其识别为不同参数调用，不得触发 `NoProgressLoop` 误报警

### Requirement: Multi-Block Refactoring Tool Exposure and Normalization
`AgentLoop` 的核心工程工具集 MUST 暴露 `multi_replace_file_content` 工具及其引导投影，并在工具执行网关中对常见路径与替换列表字段别名进行归一化。

#### Scenario: Normalized multi-block replacement arguments
- **WHEN** 模型以 `TargetFile` 或 `edits` 等常见别名调用 `multi_replace_file_content`
- **THEN** `normalize_tool_arguments` MUST 将其归一化为标准 `path` 与 `replacements` 字段

### Requirement: Interactive SuperAgent Session Commands
`superagent chat` 原生智能体控制台 MUST 支持在保留完整 `AgentLoop` 工具与认知门禁的前提下使用 `/model`、`/models`、`/status`、`/clear`、`/help` 与 `--model` 覆盖参数。

#### Scenario: Switching model mid-session in superagent chat
- **WHEN** 用户在 `superagent chat` 中执行 `/model gemini-3.8-flash-medium`
- **THEN** 主脑模型实例 MUST 立即切换至 `gemini-3.8-flash-medium` 并在后续轮次生效
