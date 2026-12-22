//! The MCP server: the tools Claude Code, Cursor and Claude Desktop call.

use std::sync::{Arc, Mutex};

use base64::Engine;
use chrono::{Duration, Utc};
use rmcp::{
    ErrorData, ServerHandler, ServiceExt,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig},
    schemars, tool, tool_handler, tool_router,
};
use serde::Deserialize;

use crate::config::Config;
use crate::db::Db;

#[derive(Clone)]
pub struct Eru {
    db: Arc<Mutex<Db>>,
    cfg: Arc<Config>,
    tool_router: ToolRouter<Self>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SearchArgs {
    /// Words to look for in the user's notes, e.g. "dijkstra priority queue".
    pub query: String,
    /// Most results to return (default 8).
    pub limit: Option<i64>,
    /// Also return the page image of the top result so diagrams and handwriting can be seen.
    /// Defaults to true when the top result is a handwritten page.
    pub include_image: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ActivityArgs {
    /// How many days back to look (default 1 = today).
    pub days: Option<i64>,
    /// Notebooks untouched for this many days are listed as not reviewed (default 7).
    pub stale_after_days: Option<i64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct WeakSpotArgs {
    /// Pages revised at least this many times count as weak spots (default 3).
    pub min_revisions: Option<i64>,
    /// Most results to return (default 10).
    pub limit: Option<i64>,
}

fn internal(e: impl std::fmt::Display) -> ErrorData {
    ErrorData::internal_error(e.to_string(), None)
}

#[tool_router]
impl Eru {
    pub fn new(db: Db, cfg: Config) -> Self {
        Self {
            db: Arc::new(Mutex::new(db)),
            cfg: Arc::new(cfg),
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "Search the user's own handwritten and typed notes. Use it to find their \
        definitions, proofs, examples or architecture sketches before explaining or writing code."
    )]
    async fn search_notes(
        &self,
        Parameters(a): Parameters<SearchArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let hits = self
            .db
            .lock()
            .map_err(internal)?
            .search(&a.query, a.limit.unwrap_or(8))
            .map_err(internal)?;
        if hits.is_empty() {
            return Ok(CallToolResult::success(vec![ContentBlock::text(format!(
                "No notes matched \"{}\".",
                a.query
            ))]));
        }
        let mut content = vec![ContentBlock::json(&hits)?];
        if a.include_image.unwrap_or(hits[0].handwritten)
            && let Some(path) = hits[0].image_path.as_deref()
            && let Ok(bytes) = std::fs::read(path)
        {
            let data = base64::engine::general_purpose::STANDARD.encode(bytes);
            content.push(ContentBlock::image(data, "image/png"));
        }
        Ok(CallToolResult::success(content))
    }

    #[tool(
        description = "What the user studied recently: sessions per notebook with times and \
        pages touched, plus notebooks they have not reviewed in a while."
    )]
    async fn get_recent_study_activity(
        &self,
        Parameters(a): Parameters<ActivityArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let now = Utc::now();
        let db = self.db.lock().map_err(internal)?;
        let sessions = db
            .sessions(
                now - Duration::days(a.days.unwrap_or(1)),
                self.cfg.session_gap_minutes,
            )
            .map_err(internal)?;
        let neglected = db
            .neglected(a.stale_after_days.unwrap_or(7), now)
            .map_err(internal)?;
        let total: i64 = sessions.iter().map(|s| s.minutes).sum();
        Ok(CallToolResult::success(vec![ContentBlock::json(
            serde_json::json!({
                "total_minutes": total,
                "sessions": sessions,
                "not_reviewed_recently": neglected,
            }),
        )?]))
    }

    #[tool(
        description = "Pages the user struggled with: revised many times or marked with \
        '??', '#review' or 'review:'. Use these to pitch explanations at their level."
    )]
    async fn get_weak_spots(
        &self,
        Parameters(a): Parameters<WeakSpotArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let spots = self
            .db
            .lock()
            .map_err(internal)?
            .weak_spots(a.min_revisions.unwrap_or(3), a.limit.unwrap_or(10))
            .map_err(internal)?;
        Ok(CallToolResult::success(vec![ContentBlock::json(&spots)?]))
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Eru {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("eru", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "eru gives you the user's own study notes. Search them before explaining a concept \
                 they have studied, and check weak spots to pitch explanations at their level.",
            )
    }
}

/// Serve over stdin/stdout (v1: Claude Code, Cursor, Claude Desktop).
/// Also keeps the index up to date in the background, so connecting an AI app is all it takes.
pub async fn serve_stdio(cfg: Config) -> anyhow::Result<()> {
    let db = Db::open(&cfg.db_path())?;
    let watch_cfg = cfg.clone();
    std::thread::spawn(move || match crate::watch::run_if_first(&watch_cfg) {
        Ok(true) => {}
        Ok(false) => tracing::info!("another eru process is already watching"),
        Err(e) => tracing::warn!(error = %e, "background indexing stopped"),
    });
    let service = Eru::new(db, cfg).serve(rmcp::transport::stdio()).await?;
    service.waiting().await?;
    Ok(())
}
