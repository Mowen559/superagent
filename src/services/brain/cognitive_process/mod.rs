mod child;
mod protocol;
mod supervisor;

pub use supervisor::CognitiveProcessClient;

pub async fn run_child_stdio() -> Result<(), String> {
    child::run_stdio().await
}
