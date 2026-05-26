//! Minimal Model Context Protocol (MCP) server in Rust.
//!
//! Exposes two tools over stdio:
//!   - get_time(timezone):  current datetime in the given IANA timezone (defaults to UTC)
//!   - text_stats(text):    character / word / line counts for an input string

use std::env;

use anyhow::Result;
use chrono::{Duration, Utc};
use chrono_tz::Tz;
use reqwest::Client;
use rmcp::{
    ServerHandler, ServiceExt,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    transport::stdio,
    tool, tool_handler, tool_router,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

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

/// Arguments for the `get_weather` tool.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetWeatherArgs {
    /// Place name, e.g. "San Francisco" or "Tokyo, Japan".
    pub location: String,
    /// ISO date YYYY-MM-DD. Defaults to today.
    #[serde(default)]
    pub day: Option<String>,
}

/// Arguments for the `get_movies_in_theaters` tool.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetMoviesArgs {
    /// ISO 3166-1 alpha-2 country code (e.g. "US", "GB"). Defaults to US.
    #[serde(default)]
    pub region: Option<String>,
    /// MPAA-style certification filter (e.g. "PG-13"). Defaults to no filter.
    #[serde(default)]
    pub rating: Option<String>,
    /// Max results, 1-20. Defaults to 10.
    #[serde(default)]
    pub limit: Option<u32>,
}

/// Minimal MCP server exposing four tools.
#[derive(Debug, Clone)]
pub struct McpServer {
    tool_router: ToolRouter<Self>,
    http: Client,
}

impl McpServer {
    /// Build a new server with the tool router populated.
    pub fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
            http: Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .expect("reqwest client"),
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

    /// Return the forecast for a location on a day. Uses Open-Meteo (no API key).
    #[tool(description = "Return the forecast for a location on a given day. Uses Open-Meteo (no API key required). Day defaults to today.")]
    pub async fn get_weather(&self, args: Parameters<GetWeatherArgs>) -> String {
        let location = args.0.location;
        let day = args
            .0
            .day
            .unwrap_or_else(|| Utc::now().format("%Y-%m-%d").to_string());

        let geo = match self
            .http
            .get("https://geocoding-api.open-meteo.com/v1/search")
            .query(&[("name", location.as_str()), ("count", "1"), ("format", "json")])
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => return json!({ "error": format!("Geocoding failed: {e}") }).to_string(),
        };
        let geo_json: Value = match geo.json().await {
            Ok(v) => v,
            Err(e) => return json!({ "error": format!("Geocoding decode failed: {e}") }).to_string(),
        };
        let place = match geo_json["results"].as_array().and_then(|a| a.first()) {
            Some(p) => p.clone(),
            None => return json!({ "error": format!("Location not found: {location}") }).to_string(),
        };
        let lat = place["latitude"].as_f64().unwrap_or(0.0);
        let lon = place["longitude"].as_f64().unwrap_or(0.0);

        let forecast = match self
            .http
            .get("https://api.open-meteo.com/v1/forecast")
            .query(&[
                ("latitude", lat.to_string().as_str()),
                ("longitude", lon.to_string().as_str()),
                ("daily", "temperature_2m_max,temperature_2m_min,precipitation_sum,weather_code"),
                ("timezone", "auto"),
                ("start_date", day.as_str()),
                ("end_date", day.as_str()),
            ])
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => return json!({ "error": format!("Forecast fetch failed: {e}") }).to_string(),
        };
        let f_json: Value = match forecast.json().await {
            Ok(v) => v,
            Err(e) => return json!({ "error": format!("Forecast decode failed: {e}") }).to_string(),
        };
        let daily = &f_json["daily"];
        let high = daily["temperature_2m_max"].as_array().and_then(|a| a.first()).cloned();
        if high.is_none() {
            return json!({ "error": format!("No forecast for {day} at {location}") }).to_string();
        }
        let name_parts: Vec<String> = ["name", "admin1", "country"]
            .iter()
            .filter_map(|k| place[k].as_str().map(|s| s.to_string()))
            .collect();

        json!({
            "location": name_parts.join(", "),
            "latitude": lat,
            "longitude": lon,
            "date": day,
            "high_c": high,
            "low_c": daily["temperature_2m_min"].as_array().and_then(|a| a.first()).cloned(),
            "precipitation_mm": daily["precipitation_sum"].as_array().and_then(|a| a.first()).cloned().unwrap_or(json!(0)),
            "weather_code": daily["weather_code"].as_array().and_then(|a| a.first()).cloned(),
        })
        .to_string()
    }

    /// Return movies currently in theaters in a country, optionally filtered by rating.
    #[tool(description = "Return movies currently in theaters in a country, optionally filtered by MPAA rating. Uses TMDB. Requires TMDB_API_KEY env var (free signup at themoviedb.org).")]
    pub async fn get_movies_in_theaters(&self, args: Parameters<GetMoviesArgs>) -> String {
        let api_key = match env::var("TMDB_API_KEY") {
            Ok(k) => k,
            Err(_) => {
                return json!({
                    "error": "TMDB_API_KEY is not set. Free signup at themoviedb.org."
                })
                .to_string();
            }
        };
        let region = args.0.region.unwrap_or_else(|| "US".to_string()).to_uppercase();
        let rating = args.0.rating;
        let limit = args.0.limit.unwrap_or(10).clamp(1, 20) as usize;

        let today = Utc::now().date_naive();
        let six_weeks_ago = today - Duration::days(42);

        let mut query: Vec<(&str, String)> = vec![
            ("with_release_type", "3".to_string()),
            ("region", region.clone()),
            ("sort_by", "popularity.desc".to_string()),
            ("primary_release_date.gte", six_weeks_ago.format("%Y-%m-%d").to_string()),
            ("primary_release_date.lte", today.format("%Y-%m-%d").to_string()),
        ];
        if let Some(ref r) = rating {
            query.push(("certification_country", region.clone()));
            query.push(("certification", r.clone()));
        }

        let res = match self
            .http
            .get("https://api.themoviedb.org/3/discover/movie")
            .query(&query)
            .header("Authorization", format!("Bearer {api_key}"))
            .header("Accept", "application/json")
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => return json!({ "error": format!("TMDB request failed: {e}") }).to_string(),
        };
        if !res.status().is_success() {
            return json!({ "error": format!("TMDB returned status {}", res.status()) }).to_string();
        }
        let data: Value = match res.json().await {
            Ok(v) => v,
            Err(e) => return json!({ "error": format!("TMDB decode failed: {e}") }).to_string(),
        };

        let empty_vec: Vec<Value> = Vec::new();
        let movies: Vec<Value> = data["results"]
            .as_array()
            .unwrap_or(&empty_vec)
            .iter()
            .take(limit)
            .map(|m| {
                json!({
                    "title": m["title"],
                    "release_date": m["release_date"],
                    "rating": rating,
                    "vote_average": m["vote_average"],
                    "overview": m["overview"],
                })
            })
            .collect();

        json!({
            "region": region,
            "filter_rating": rating,
            "results": movies,
        })
        .to_string()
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
