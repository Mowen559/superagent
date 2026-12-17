# SuperAgent (hub-rs) / AI-index

SuperAgent (`hub-rs`) is an advanced agentic backend and MCP (Model Context Protocol) server designed to orchestrate LLM workflows, optimize token usage (via RTK), and provide a long-term "Supermemory" for autonomous agents.

## Features

- **LLM Proxy & Token Compression (RTK)**: Intercepts and compresses prompts before sending them to LLMs to save tokens.
- **Supermemory**: Persists user preferences, architecture constraints, and key project context in a local JSON database, making agents smarter over time.
- **Requirement Analysis**: Understands user requirements and calculates the "Blast Radius" of code changes by leveraging a full-project knowledge graph.
- **MCP Server**: Provides a seamless interface for autonomous AI agents (like Antigravity or Claude) to interact with the project context, git history, and supermemory.
- **Shadow Git**: Creates temporary commits/snapshots before destructive operations, allowing safe rollbacks.
- **Cross-Platform**: Written in Rust, extremely fast and lightweight.

## Getting Started

### Linux and macOS

Use current stable Rust, Git and a C/C++ toolchain. Cargo needs read access to
`Mowen559/rtk` at the revision in `Cargo.lock`. On Debian or Ubuntu, install
`build-essential pkg-config libssl-dev cmake perl`. On macOS, install the Xcode
Command Line Tools with `xcode-select --install` and install CMake and pkg-config
(e.g. `brew install cmake pkg-config`).

From the repository root run the following command to build both programs and
start the HTTP service in the foreground. Press Ctrl+C to stop it.

```sh
./start-hub.sh 3001
```

Check the service from a second terminal.

```sh
curl -fsS http://127.0.0.1:3001/api/health
curl -fsS http://127.0.0.1:3001/api/vision/providers
```

The service listens on loopback by default. A fresh profile may report `warning`
until a model provider and project indexes are available. The default data
directory is `~/.superagent`. Set `HUB_APP_DATA_ROOT` to use a different writable
directory.

For a personal Cloud HTTP Preview, add port `3001` under the environment's
**HTTP Previews** settings and apply it to the current chat. Start the service
with `HUB_BIND_ADDRESS=0.0.0.0 ./start-hub.sh 3001`, then open the exact
authenticated preview URL shown by Cloud. Use the preview URL only for personal
access; the service is not configured with public authentication.

For a release build, the CLI and service entry point is `hub`. The
`superagent` executable is a worker started by the supervisor.

```sh
cargo build --locked --release --bins
./target/release/hub config model
./target/release/hub service 3001
```

For an MCP stdio session use `./target/release/hub mcp-server`. Adjust the
binary path if you set `CARGO_TARGET_DIR`.

#### Optional capabilities

- Linux defaults to a server build with no desktop capture dependencies.
  For desktop capture, install the Wayland, PipeWire, XCB, XRandR and Clang
  development packages and run `cargo run --locked --features linux-desktop --bin hub -- service 3001`
  inside a desktop session.
- macOS uses xcap for screen capture. Grant Screen Recording permission to the
  terminal or app that starts Hub. Windows UI Automation, the native region
  picker, desktop recording and the Windows FFmpeg installer return HTTP 501
  on Linux and macOS. Install FFmpeg with your system package manager.
- Speech uses `say` on macOS or `spd-say` with Speech Dispatcher on Linux.
- Browser screenshots use `python3 -m playwright`. Install Playwright in the
  active Python environment and run `python3 -m playwright install chromium`.
- Local vector models and OCR use ONNX Runtime 1.28 on Linux and macOS.
  Set `ORT_DYLIB_PATH` to the full path to the matching architecture's
  `libonnxruntime.so` or `libonnxruntime.dylib` before starting Hub.
  Model files are separate. The server can start without the runtime.
- Use `cargo build --locked --no-default-features --bins` for a smaller build
  without the built-in screenshot and OCR providers.

#### Native checks on Linux or macOS

Run the server and visual pipeline tests in an isolated profile. The two
additional encoder tests require FFmpeg and use synthetic video frames.

```sh
(
  export HUB_APP_DATA_ROOT="$(mktemp -d)"
  export DISABLE_FASTEMBED=1
  cargo test --locked --lib -- server::tests services::visual_pipeline:: --test-threads=1
  if command -v ffmpeg >/dev/null; then
    RECORDING_TEST_FFMPEG="$(command -v ffmpeg)" cargo test --locked --lib -- \
      services::visual_pipeline::ffmpeg_engine::tests --ignored --test-threads=1
  fi
)
```

## Architecture & Testing Benchmark

- Architecture overview and current implementation boundaries: [系统架构设计](系统架构设计.md).
- **Core Capability Benchmark & Multi-Requirement Challenge Ledger**: [SUPERAGENT_BENCHMARK_AND_EVALUATION.md](docs/SUPERAGENT_BENCHMARK_AND_EVALUATION.md)
  - Records real-world testing demands, failure modes, anti-hallucination DoD gates, and cognitive evolution trajectories.

This project is built using Rust and `axum` for HTTP serving, integrating seamlessly with `reqwest` for external LLM API calls and `tree-sitter` for codebase analysis.
