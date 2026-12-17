pub mod common;
pub mod ocr;
pub mod screenshot;
pub mod translation;

#[cfg(feature = "vision-paddleocr")]
pub use ocr::PaddleOcrProvider;
#[cfg(feature = "vision-rapidocr")]
pub use ocr::RapidOcrProvider;

#[cfg(all(windows, feature = "vision-snowcapture"))]
pub use screenshot::SnowCaptureScreenshotProvider;
#[cfg(all(
    feature = "vision-xcap",
    any(windows, target_os = "macos", feature = "linux-desktop")
))]
pub use screenshot::XcapScreenshotProvider;

pub use translation::{
    DeepLTranslationProvider, GoogleTranslationProvider, HubLlmTranslationProvider,
};

#[cfg(test)]
pub(crate) use translation::normalize_language;

#[cfg(test)]
mod tests;
