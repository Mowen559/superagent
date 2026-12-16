use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
pub struct TtsRequest {
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TtsResponse {
    pub success: bool,
    pub error: Option<String>,
}

pub fn speak_text(text: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let safe_text = text.replace("'", "''");
        let script = format!(
            "Add-Type -AssemblyName System.Speech; $synth = New-Object System.Speech.Synthesis.SpeechSynthesizer; $synth.Speak('{}');",
            safe_text
        );
        std::thread::spawn(move || {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("powershell")
                .creation_flags(0x08000000) // CREATE_NO_WINDOW
                .arg("-NoProfile")
                .arg("-Command")
                .arg(&script)
                .output();
        });
        Ok(())
    }
    #[cfg(not(windows))]
    {
        // Pass input as one positional argument, including leading dashes.
        #[cfg(target_os = "macos")]
        let program = "/usr/bin/say";
        #[cfg(not(target_os = "macos"))]
        let program = "spd-say";
        let status = std::process::Command::new(program)
            .args(["--", text])
            .status()
            .map_err(|e| format!("Cannot start {program}: {e}"))?;
        if !status.success() {
            return Err(format!("{program} exited with {status}"));
        }
        Ok(())
    }
}
