## ADDED Requirements

### Requirement: Anthropic Thinking Block Extraction and Passthrough
Anthropic 上游协议适配器 SHALL 在解析非流式响应与 SSE 流事件时提取 `thinking` 内容块与 `thinking_delta` 增量，并将其映射至规范响应消息的 `reasoning_content` 字段，同时在标准请求包含 `thinking` 配置时透传至上游。

#### Scenario: Non-streaming response includes thinking block
- **WHEN** 上游 Anthropic 兼容端点返回的 `content` 数组中包含 `type: "thinking"` 块以及 `text` / `tool_use` 块
- **THEN** `convert_anthropic_response` MUST 将思考文本写入 `choices[0].message.reasoning_content`，同时完整保留正文与 `tool_calls`

#### Scenario: Streaming response emits thinking delta
- **WHEN** 上游 SSE 流推送 `content_block_delta` 且 `delta.type` 为 `"thinking_delta"`
- **THEN** `convert_sse_block` MUST 生成包含 `choices[0].delta.reasoning_content` 的标准 SSE 分片

### Requirement: Gemini 3.8 Flash Medium Catalog and Pricing Recognition
模型目录、网关兜底列表与成本计算器 SHALL 显式识别 `gemini-3.8-flash-medium` 及同系列变体，避免因缺失条目导致模型发现遗漏或计费估算归零。

#### Scenario: Cost calculation for gemini-3.8-flash-medium
- **WHEN** 使用 `gemini-3.8-flash-medium` 完成一次包含输入/输出 Token 的调用
- **THEN** `CostCalculator::calculate_cost` MUST 返回按 Flash 费率计算的合理正数成本
