use std::time::Duration;

use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Clone)]
pub struct SourceContext {
    client: Client,
}

impl SourceContext {
    pub fn new(user_agent: &str) -> Result<Self, SourceError> {
        let client = Client::builder()
            .user_agent(user_agent)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(25))
            .pool_idle_timeout(Duration::from_secs(90))
            .build()
            .map_err(|error| SourceError::Request(error.to_string()))?;
        Ok(Self { client })
    }

    pub fn client(&self) -> &Client {
        &self.client
    }
}

#[derive(Debug, Error)]
pub enum SourceError {
    #[error("request failed: {0}")]
    Request(String),
    #[error("source returned HTTP {0}")]
    HttpStatus(u16),
    #[error("source rate-limited the request")]
    RateLimited,
    #[error("work or chapter was not found")]
    NotFound,
    #[error("source requires interactive verification")]
    RequiresInteraction,
    #[error("could not parse source response: {0}")]
    Parse(String),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub path: String,
    pub title: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawMetadata {
    pub path: String,
    pub title: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub raw_genres: Vec<String>,
    #[serde(default)]
    pub raw_tags: Vec<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub fandom: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawChapter {
    pub path: String,
    pub title: String,
    #[serde(default)]
    pub chapter_number: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ChapterText {
    pub title: String,
    pub paragraphs: Vec<String>,
}

#[async_trait]
pub trait SourcePlugin: Send + Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn site(&self) -> &'static str;

    async fn search(
        &self,
        context: &SourceContext,
        query: &str,
        page: u32,
    ) -> Result<Vec<SearchResult>, SourceError>;

    async fn metadata(
        &self,
        context: &SourceContext,
        path: &str,
    ) -> Result<RawMetadata, SourceError>;

    async fn chapters(
        &self,
        context: &SourceContext,
        path: &str,
    ) -> Result<Vec<RawChapter>, SourceError>;

    async fn chapter(
        &self,
        context: &SourceContext,
        path: &str,
    ) -> Result<ChapterText, SourceError>;
}
