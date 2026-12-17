//! OpenAPI 3.1 specification & interactive API documentation routes.
//!
//! Exposes:
//! - `GET /api/openapi.json`: The machine-readable OpenAPI 3.1 specification.
//! - `GET /api/docs`: An interactive, modern API documentation page.

use axum::{
    Json, Router,
    extract::Query,
    http::{StatusCode, header::CONTENT_LANGUAGE},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

use crate::AppState;

/// Canonical OpenAPI 3.1 raw specification string embedded from docs/api/openapi.json.
pub const OPENAPI_SPEC_RAW: &str = include_str!("../../docs/api/openapi.json");
const ZH_CN_TEXT: &str = include_str!("../../docs/api/openapi.zh-CN.json");

#[derive(Deserialize)]
struct DocsQuery {
    lang: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DocsLanguage {
    English,
    SimplifiedChinese,
}

impl DocsLanguage {
    fn from_query(query: DocsQuery) -> Self {
        match query.lang.as_deref() {
            Some(lang) if lang.eq_ignore_ascii_case("zh") || lang.eq_ignore_ascii_case("zh-CN") => {
                Self::SimplifiedChinese
            }
            _ => Self::English,
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::SimplifiedChinese => "zh-CN",
        }
    }

    fn spec_url(self) -> &'static str {
        match self {
            Self::English => "/api/openapi.json",
            Self::SimplifiedChinese => "/api/openapi.json?lang=zh-CN",
        }
    }
}

/// Router for OpenAPI specification and interactive documentation.
pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/openapi.json", get(get_openapi_json))
        .route("/api/docs", get(get_docs_html))
}

/// Returns the OpenAPI 3.1 JSON specification.
async fn get_openapi_json(Query(query): Query<DocsQuery>) -> Response {
    let language = DocsLanguage::from_query(query);
    match openapi_spec(language) {
        Ok(json) => ([(CONTENT_LANGUAGE, language.code())], Json(json)).into_response(),
        Err(err) => {
            tracing::error!("Failed to parse embedded OpenAPI documentation: {}", err);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load OpenAPI documentation",
            )
                .into_response()
        }
    }
}

fn openapi_spec(language: DocsLanguage) -> serde_json::Result<Value> {
    let mut spec = serde_json::from_str(OPENAPI_SPEC_RAW)?;
    if language == DocsLanguage::SimplifiedChinese {
        let translations = serde_json::from_str(ZH_CN_TEXT)?;
        translate_text(&mut spec, &translations);
    }
    Ok(spec)
}

/// Look up prose by its English source text. New or revised wording stays readable
/// in English until a translation is available.
fn translate_text(node: &mut Value, translations: &HashMap<String, String>) {
    match node {
        Value::Object(fields) => {
            for (key, value) in fields {
                match key.as_str() {
                    "title" | "summary" | "description" if value.is_string() => {
                        if let Some(translated) =
                            value.as_str().and_then(|text| translations.get(text))
                        {
                            *value = Value::String(translated.clone());
                        }
                    }
                    // Keep literal payloads and schema values as documented.
                    "example" | "examples" | "default" | "enum" | "const" => {}
                    _ => translate_text(value, translations),
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                translate_text(item, translations);
            }
        }
        _ => {}
    }
}

/// Returns an interactive modern API documentation page (using Scalar API Reference).
async fn get_docs_html(Query(query): Query<DocsQuery>) -> Response {
    let language = DocsLanguage::from_query(query);
    (
        [(CONTENT_LANGUAGE, language.code())],
        Html(render_docs_page(language)),
    )
        .into_response()
}

fn render_docs_page(language: DocsLanguage) -> String {
    let (title, language_label, spec_label, no_script) = match language {
        DocsLanguage::English => (
            "SuperAgent Hub API Documentation",
            "Documentation language",
            "OpenAPI JSON",
            "Enable JavaScript for the interactive reference, or read the OpenAPI JSON.",
        ),
        DocsLanguage::SimplifiedChinese => (
            "SuperAgent Hub API 文档",
            "文档语言",
            "OpenAPI JSON（中文）",
            "启用 JavaScript 可查看交互式文档，也可以直接查看 OpenAPI JSON。",
        ),
    };
    let (en_current, zh_current) = match language {
        DocsLanguage::English => (r#" aria-current="page""#, ""),
        DocsLanguage::SimplifiedChinese => ("", r#" aria-current="page""#),
    };
    let lang = language.code();
    let spec_url = language.spec_url();

    format!(
        r#"<!doctype html>
<html lang="{lang}">
  <head>
    <title>{title}</title>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <link rel="icon" href="data:image/svg+xml,<svg xmlns=%22http://www.w3.org/2000/svg%22 viewBox=%220 0 100 100%22><text y=%22.9em%22 font-size=%2290%22>⚡</text></svg>">
    <style>
      body {{
        margin: 0;
        background-color: #0d1117;
        color: #c9d1d9;
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Helvetica, Arial, sans-serif;
      }}
      .docs-bar {{
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px 20px;
        padding: 10px clamp(16px, 4vw, 36px);
        background: #161b22;
        border-bottom: 1px solid #30363d;
      }}
      .docs-bar a {{
        color: #a8cfff;
        text-decoration: none;
      }}
      .docs-bar a:hover {{
        text-decoration: underline;
      }}
      .docs-bar a[aria-current="page"] {{
        color: #f0f6fc;
        font-weight: 600;
        text-decoration: underline;
        text-underline-offset: 4px;
      }}
      .docs-bar .spec-link {{
        margin-inline-start: auto;
      }}
      .fallback {{
        max-width: 800px;
        margin: 24px auto;
        padding-inline: 16px;
      }}
    </style>
  </head>
  <body>
    <nav class="docs-bar" aria-label="{language_label}">
      <a href="/api/docs?lang=en" lang="en" hreflang="en"{en_current}>English</a>
      <a href="/api/docs?lang=zh-CN" lang="zh-CN" hreflang="zh-CN"{zh_current}>简体中文</a>
      <a href="{spec_url}" class="spec-link">{spec_label}</a>
    </nav>
    <div id="scalar-container">
      <script
        id="api-reference"
        data-url="{spec_url}"
        data-configuration='{{
          "theme": "purple",
          "layout": "modern",
          "darkMode": true,
          "showSidebar": true
        }}'
      ></script>
      <script src="https://cdn.jsdelivr.net/npm/@scalar/api-reference"></script>
    </div>
    <noscript>
      <p class="fallback">{no_script}</p>
    </noscript>
  </body>
</html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_embedded_openapi_spec_is_valid_json() {
        let parsed: Result<Value, _> = serde_json::from_str(OPENAPI_SPEC_RAW);
        assert!(
            parsed.is_ok(),
            "docs/api/openapi.json must be valid JSON: {:?}",
            parsed.err()
        );

        let json = parsed.unwrap();
        assert_eq!(json["openapi"], "3.1.0");
        assert!(json["info"]["title"].is_string());

        let paths = json["paths"].as_object().expect("paths must be an object");
        assert!(paths.contains_key("/v1/chat/completions"));
        assert!(paths.contains_key("/v1/models"));
        assert!(paths.contains_key("/api/agents/run"));
        assert!(paths.contains_key("/api/agents/tasks/{task_id}/events"));
        assert!(paths.contains_key("/api/agents/tasks/{task_id}/diff"));
        assert!(paths.contains_key("/api/workspaces/open"));
        assert!(paths.contains_key("/api/health"));
        assert!(paths.contains_key("/api/openapi.json"));
    }

    #[test]
    fn test_render_docs_html_contains_scalar_reference() {
        for language in [DocsLanguage::English, DocsLanguage::SimplifiedChinese] {
            let html = render_docs_page(language);
            assert!(html.contains(&format!(r#"<html lang="{}">"#, language.code())));
            assert!(html.contains(&format!(r#"data-url="{}""#, language.spec_url())));
            assert!(html.contains("scalar/api-reference"));
        }
    }
}
