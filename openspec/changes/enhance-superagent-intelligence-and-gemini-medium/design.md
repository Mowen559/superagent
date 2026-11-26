# Design

## 1. 模型接入与思考链透传 (`gemini-3.8-flash-medium`)

1. **Anthropic 协议思考块映射**：
   - 上游代理（如本机 `127.0.0.1:8045`）在 `/v1/messages` 响应中对支持思考的 Gemini/Claude 模型返回 `content` 中的 `{"type": "thinking", "thinking": "..."}` 块；SSE 流中对应 `content_block_delta` 的 `delta.type == "thinking_delta"`。
   - `convert_anthropic_response` 收集所有 `thinking` 块文本，若非空则写入规范消息 `choices[0].message.reasoning_content`；`convert_sse_block` 将 `thinking_delta` 映射为 `choices[0].delta.reasoning_content`。
   - `convert_standard_request` 在请求体包含 `thinking` 对象时原样透传，不在未显式请求时强加，以免破坏与普通代理或非思考模型的兼容性。
2. **目录与费率覆盖**：
   - 在 `static_gemini_native_catalog`、`dispatch.rs` 兜底模型列表及 `CostCalculator` 中补充 `gemini-3.8-flash-medium` 等同代型号，消除未知模型回落或 0 费率盲区。

## 2. 认知与执行智能性修复

1. **并行只读工具参数指纹保真**：
   - 在 `executor.rs` 并行只读分片执行前记录每个 `ToolExecutionRequest` 的序列化参数字符串（按 `call_id` 映射），执行完毕后将真实 `args_str` 传入 `stuck_detector.record_call(&receipt.name, &args_str, is_succeeded)`。
   - 保持 `StuckDetector` 本身状态机与阈值不变，避免改动公共契约。
2. **多区块重构工具释放**：
   - 将 `multi_replace_file_content` 加入 `ALLOWED_CORE_TOOLS`（保持单次替换 `replace_in_file` 优先级不变），为其补充简洁的 `prompt_projection()`，并在 `normalize_tool_arguments` 中兼容常见别名（`TargetFile`/`file_path` -> `path`，`edits`/`chunks` -> `replacements`）。
3. **交互式控制台增强 (`superagent chat`)**：
   - 在 `AgentLoop` 增加 `set_model` / `current_model` 与事件清空保护，在 `superagent.rs` `chat` 循环支持 `--model <name>` 启动参数及 `/model`、`/models`、`/status`、`/clear`、`/help` 指令，使开发者可直接以完整工具智能体模式与 `gemini-3.8-flash-medium` 对话。
