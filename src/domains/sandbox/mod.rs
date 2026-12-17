pub mod docker_sandbox;
pub mod env_bootstrapper;
pub mod local_sandbox;
pub mod reflexion_engine;
pub mod sandbox_runtime;
pub mod spider_assertion;
pub mod spider_runner;

pub use docker_sandbox::DockerSandbox;
pub use env_bootstrapper::{DependencyReport, DetectedRuntime, EnvBootstrapper, RuntimeKind};
pub use local_sandbox::LocalSandbox;
pub use reflexion_engine::{ReflexionFeedback, ReflexionOutcome, SpiderReflexionSession};
pub use sandbox_runtime::{ExecutionResult, SandboxRuntime};
pub use spider_assertion::{AssertionVerdict, SpiderAssertionSpec, evaluate_spider_output};
pub use spider_runner::{SpiderRunConfig, SpiderSandboxRunner};
