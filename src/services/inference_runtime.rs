//! Native builds on Unix can run the HTTP service without a local ONNX installation.
//! Check the library before calling model constructors, which otherwise panic inside ort.
pub(crate) fn ensure_available() -> Result<(), String> {
    #[cfg(windows)]
    return Ok(());

    #[cfg(not(windows))]
    {
        static RUNTIME: std::sync::OnceLock<Result<(), String>> = std::sync::OnceLock::new();
        RUNTIME
            .get_or_init(|| {
                let library = std::env::var_os("ORT_DYLIB_PATH")
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| {
                        format!("libonnxruntime{}", std::env::consts::DLL_SUFFIX).into()
                    });
                ort::init_from(library)
                    .map_err(|e| {
                        format!("ONNX Runtime not ready. Set ORT_DYLIB_PATH and restart: {e}")
                    })?
                    .commit();
                Ok(())
            })
            .clone()
    }
}
