//! Minimal Model Context Protocol (MCP) server in Rust.
//!
//! Exposes two tools over stdio:
//!   - get_time(timezone):  current datetime in the given IANA timezone (defaults to UTC)
//!   - text_stats(text):    character / word / line counts for an input string

use anyhow::Result;
use chrono::Utc;
use chrono_tz::Tz;
use rmcp::{
    ServerHandler, ServiceExt,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    transport::stdio,
    tool, tool_handler, tool_router,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Arguments for the `get_time` tool.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetTimeArgs {
    /// IANA timezone name (e.g. "America/New_York"). Defaults to UTC when omitted.
    #[serde(default)]
    pub timezone: Option<String>,
}

/// Arguments for the `text_stats` tool.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct TextStatsArgs {
    /// The text to analyze.
    pub text: String,
}

/// Result of `text_stats`.
#[derive(Debug, Serialize)]
pub struct TextStatsOut {
    /// Total character count (Unicode scalar values).
    pub chars: usize,
    /// Whitespace-separated word count.
    pub words: usize,
    /// Line count.
    pub lines: usize,
}

/// Minimal MCP server exposing two tools.
#[derive(Debug, Clone)]
pub struct McpServer {
    tool_router: ToolRouter<Self>,
}

impl McpServer {
    /// Build a new server with the tool router populated.
    pub fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
        }
    }
}

impl Default for McpServer {
    fn default() -> Self {
        Self::new()
    }
}

#[tool_router(router = tool_router)]
impl McpServer {
    /// Return the current date and time in the requested IANA timezone.
    #[tool(description = "Return the current date and time in the requested IANA timezone. Defaults to UTC.")]
    pub async fn get_time(&self, args: Parameters<GetTimeArgs>) -> String {
        let tz_name = args.0.timezone.unwrap_or_else(|| "UTC".to_string());
        let parsed: Result<Tz, _> = tz_name.parse();
        let tz = match parsed {
            Ok(t) => t,
            Err(_) => {
                return json!({ "error": format!("Unknown timezone: {tz_name}") }).to_string();
            }
        };
        let now = Utc::now().with_timezone(&tz);
        json!({
            "timezone": tz_name,
            "datetime": now.to_rfc3339(),
        })
        .to_string()
    }

    /// Return character, word, and line counts for an input string.
    #[tool(description = "Return character, word, and line counts for an input string.")]
    pub async fn text_stats(&self, args: Parameters<TextStatsArgs>) -> String {
        let text = args.0.text;
        let chars = text.chars().count();
        let trimmed = text.trim();
        let words = if trimmed.is_empty() {
            0
        } else {
            trimmed.split_whitespace().count()
        };
        let lines = if text.is_empty() {
            0
        } else {
            text.lines().count().max(1)
        };
        let out = TextStatsOut { chars, words, lines };
        serde_json::to_string(&out).unwrap()
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for McpServer {}

#[tokio::main]
async fn main() -> Result<()> {
    let service = McpServer::new().serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}
