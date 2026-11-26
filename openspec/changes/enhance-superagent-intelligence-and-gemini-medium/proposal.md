# Proposal

## Why

1. SuperAgent 当前配置默认绑定 `gemini-3.8-flash-high` 与不可用的角色模型（`deepseek-coder` / `gpt-4o`），网关目录、费率估算及代理兜底列表中尚未完整收录 `gemini-3.8-flash-medium`；同时 `AnthropicUpstreamAdapter` 在解析响应和 SSE 流时丢弃了 `thinking` / `thinking_delta` 块，导致思考型模型的推理过程无法进入 `reasoning_content` 与双脑推演事件流。
2. 在运行时认知调度方面，存在三处直接限制 SuperAgent 实际智能表现的瓶颈：
   - 并行只读工具分片向 `StuckDetector` 硬编码传入 `"{}"` 参数指纹，导致模型批量并行读取不同文件时被误判为无进展死循环；
   - `multi_replace_file_content` 已注册但未纳入核心工具暴露白名单及参数归一化，迫使模型对同文件多处改动退化为多次串行 `replace_in_file`；
   - `superagent chat` 原生交互入口缺少 `/model`、`/models`、`/status`、`/clear` 等在线会话控制能力。

## What Changes

- 为 `gemini-3.8-flash-medium` 补齐模型目录（`static_gemini_native_catalog`）、代理兜底列表（`hardcoded_models`）与费率计算（`CostCalculator`）支持，并将运行配置接入 `gemini-3.8-flash-medium`。
- 升级 `AnthropicUpstreamAdapter`，在非流式响应与 SSE 流中保留并映射 `thinking` / `thinking_delta` 为规范 `reasoning_content`，支持按需透传 `thinking` 参数。
- 修复 `AgentLoop` 并行只读分片的 `StuckDetector` 真实参数指纹传递，消除并行探索误报警。
- 将 `multi_replace_file_content` 纳入 `ALLOWED_CORE_TOOLS`、补充 `prompt_projection()` 与参数别名归一化。
- 为 `AgentLoop` 增加安全的模型动态切换方法，并升级 `superagent chat` 交互命令集。

## Capabilities

### Modified Capabilities

- `gateway/canonical-llm-gateway`：扩展 Anthropic 适配器思考块提取与 `gemini-3.8-flash-medium` 模型识别。

### New Capabilities

- `runtime/cognitive-intelligence`：规范并行探索防误报、多区块重构工具暴露与 `superagent chat` 会话控制能力。

## Impact

- `src/domains/model_gateway/protocols/anthropic_upstream.rs`
- `src/domains/model_gateway/capabilities/catalog.rs`
- `src/routes/proxy/dispatch.rs`
- `src/services/cost_calculator.rs`
- `src/domains/agent_cognitive/executor.rs`
- `src/services/brain/tools/fs/write_tools.rs`
- `src/services/brain/tool_execution_gateway.rs`
- `src/bin/superagent.rs`
