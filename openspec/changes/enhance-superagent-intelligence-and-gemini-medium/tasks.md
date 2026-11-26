# Tasks

- [x] 1. 在 `anthropic_upstream.rs`、`catalog.rs`、`dispatch.rs` 与 `cost_calculator.rs` 中补齐 `gemini-3.8-flash-medium` 支持及 Anthropic `thinking` 块提取/透传，并补充单元测试。
- [x] 2. 在 `executor.rs` 修复并行只读调用的 `StuckDetector` 参数指纹传递，在 `ALLOWED_CORE_TOOLS` 纳入 `multi_replace_file_content`，并完善 `write_tools.rs` 投影与 `tool_execution_gateway.rs` 参数归一化。
- [x] 3. 为 `AgentLoop` 增加动态模型切换能力并升级 `superagent.rs` `chat` 交互指令；将本地配置 `~/.superagent/settings/llm.json` 接入 `gemini-3.8-flash-medium`。
- [x] 4. 运行 OpenSpec 严格校验、`cargo test` 与编译检查，并通过真实对话验证 SuperAgent 接入 `gemini-3.8-flash-medium` 后的运行表现与实际能力边界。
