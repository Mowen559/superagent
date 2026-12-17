use crate::cli::KnowledgeCommand;
use crate::config::app_paths::AppPaths;
use crate::domains::agent_cognitive::local_symbolic::KnowledgeStore;

pub fn dispatch(command: KnowledgeCommand) {
    let store = KnowledgeStore::from_app_paths(&AppPaths::new());
    match command {
        KnowledgeCommand::Validate { file } => match store.validate_file(&file) {
            Ok((package_id, version, fingerprint)) => {
                println!("valid package: {package_id} {version} fingerprint={fingerprint}")
            }
            Err(error) => fail(error),
        },
        KnowledgeCommand::Stage { file } => match store.stage_file(&file) {
            Ok(candidate) => println!(
                "staged package: {} {} fingerprint={}",
                candidate.package_id,
                candidate.version.as_deref().unwrap_or("unknown"),
                candidate.fingerprint
            ),
            Err(error) => fail(error),
        },
        KnowledgeCommand::List => match store.inventory() {
            Ok(inventory) => {
                println!(
                    "active combined fingerprint: {}",
                    inventory.active_fingerprint
                );
                if inventory.candidates.is_empty() {
                    println!("no staged knowledge candidates");
                }
                for item in inventory.candidates {
                    let state = if !item.valid {
                        format!("invalid: {}", item.error.as_deref().unwrap_or("unknown"))
                    } else if item.active {
                        "active".to_string()
                    } else {
                        "candidate".to_string()
                    };
                    println!(
                        "{} {} fingerprint={} [{}]",
                        item.package_id,
                        item.version.as_deref().unwrap_or("unknown"),
                        item.fingerprint,
                        state
                    );
                }
            }
            Err(error) => fail(error),
        },
        KnowledgeCommand::Activate {
            package_id,
            fingerprint,
        } => match store.activate(&package_id, fingerprint.as_deref()) {
            Ok(combined) => println!(
                "activated {package_id}; combined fingerprint={combined}; applies on the next cognitive process-group start"
            ),
            Err(error) => fail(error),
        },
    }
}

fn fail(error: String) {
    eprintln!("knowledge operation failed: {error}");
    std::process::exit(1);
}
