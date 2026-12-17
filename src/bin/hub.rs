//! 大脑 A (Supervisor): 长生守护者
//! 负责维持原来的所有终端命令（CLI）、网络代理以及任务的总派发

fn main() {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--internal-cognitive-brain")
    {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to create cognitive runtime");
        if let Err(error) =
            runtime.block_on(hub_rs::services::brain::cognitive_process::run_child_stdio())
        {
            eprintln!("[CognitiveBrain] {error}");
            std::process::exit(78);
        }
        return;
    }
    // 复用原有的终端调度逻辑，作为大脑A的主控入口
    hub_rs::cli::dispatch();
}
