#[cfg(windows)]
use playwright::Playwright;
#[cfg(windows)]
use std::sync::Arc;
#[cfg(windows)]
use tokio::sync::Mutex;

pub struct BrowserDriver {
    pub headless: bool,
    #[cfg(windows)]
    playwright: Arc<Mutex<Option<Playwright>>>,
}

impl BrowserDriver {
    pub fn new() -> Self {
        Self {
            headless: true,
            #[cfg(windows)]
            playwright: Arc::new(Mutex::new(None)),
        }
    }
    #[cfg(windows)]
    pub async fn ensure_initialized(&self) -> Result<(), String> {
        let mut pw_lock = self.playwright.lock().await;
        if pw_lock.is_none() {
            let p = Playwright::initialize()
                .await
                .map_err(|e| format!("Failed to init playwright: {}", e))?;
            p.prepare()
                .map_err(|e| format!("Failed to install browsers: {}", e))?;
            *pw_lock = Some(p);
        }
        Ok(())
    }

    #[cfg(windows)]
    pub async fn navigate_and_screenshot(&self, url: &str) -> Result<Vec<u8>, String> {
        self.ensure_initialized().await?;

        let pw_lock = self.playwright.lock().await;
        let p = pw_lock.as_ref().unwrap();

        let chromium = p.chromium();
        let browser = chromium
            .launcher()
            .headless(self.headless)
            .launch()
            .await
            .map_err(|e| format!("Launch error: {}", e))?;

        // Wrap the risky operations in an async block so we can catch any early returns
        // and GUARANTEE the browser process gets killed afterwards.
        let run_task = async {
            let context = browser
                .context_builder()
                .build()
                .await
                .map_err(|e| format!("Context error: {}", e))?;
            let page = context
                .new_page()
                .await
                .map_err(|e| format!("Page error: {}", e))?;
            page.goto_builder(url)
                .goto()
                .await
                .map_err(|e| format!("Navigation error: {}", e))?;
            let bytes = page
                .screenshot_builder()
                .screenshot()
                .await
                .map_err(|e| format!("Screenshot error: {}", e))?;
            // Optional: Close context cleanly
            let _ = context.close().await;
            Ok(bytes)
        };

        let result = run_task.await;

        // --- FIX 1: Prevent Zombie Chrome Leak ---
        // Playwright browsers MUST be explicitly closed to terminate the child process.
        let _ = browser.close().await;

        result
    }
}

#[cfg(not(windows))]
impl BrowserDriver {
    // The Rust Playwright crate bundles a fixed driver at build time.
    // Use a platform-native Playwright installation only when requested.
    fn playwright() -> tokio::process::Command {
        let mut cmd = tokio::process::Command::new("python3");
        cmd.args(["-m", "playwright"]).kill_on_drop(true);
        cmd
    }

    pub async fn ensure_initialized(&self) -> Result<(), String> {
        let output = Self::playwright()
            .arg("--version")
            .output()
            .await
            .map_err(|e| format!("Cannot start Python Playwright: {e}"))?;
        if !output.status.success() {
            return Err("Install Python Playwright and its Chromium browser".into());
        }
        Ok(())
    }

    pub async fn navigate_and_screenshot(&self, url: &str) -> Result<Vec<u8>, String> {
        let url = reqwest::Url::parse(url).map_err(|e| e.to_string())?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err("Browser screenshots require an HTTP or HTTPS URL".into());
        }
        let directory = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = directory.path().join("page.png");
        let output = Self::playwright()
            .current_dir(directory.path())
            .args(["screenshot", "--browser", "chromium", "--timeout", "30000"])
            .arg(url.as_str())
            .arg(&path)
            .output()
            .await
            .map_err(|e| format!("Cannot start Python Playwright: {e}"))?;
        if !output.status.success() {
            return Err(format!(
                "Playwright screenshot failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        tokio::fs::read(path).await.map_err(|e| e.to_string())
    }
}
