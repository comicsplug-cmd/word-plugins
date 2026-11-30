use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 2;

fn default_language() -> String {
    "en".to_string()
}

fn default_bundle() -> String {
    "bundle.js".to_string()
}

fn default_enabled() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    A,
    B,
    #[default]
    C,
    D,
}

impl std::fmt::Display for Tier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = match self {
            Tier::A => "a",
            Tier::B => "b",
            Tier::C => "c",
            Tier::D => "d",
        };
        f.write_str(label)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProbeConfig {
    #[serde(default)]
    pub queries: Vec<String>,
    #[serde(default)]
    pub expect_title: Option<String>,
    #[serde(default)]
    pub min_chapter_chars: Option<usize>,
    #[serde(default)]
    pub min_paragraphs: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Attribution {
    pub source: String,
    pub license: String,
    #[serde(default)]
    pub upstream: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceDescriptor {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default = "default_language")]
    pub language: String,
    pub site: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mirrors: Vec<String>,
    #[serde(default = "default_bundle")]
    pub bundle: String,
    #[serde(default)]
    pub tier: Tier,
    #[serde(default = "default_enabled")]
    pub enabled_by_default: bool,
    #[serde(default)]
    pub requires_cookies: bool,
    #[serde(default)]
    pub rate_limit_ms: u64,
    #[serde(default)]
    pub word_metadata: bool,
    #[serde(default)]
    pub needs_verification: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub challenge_markers: Vec<String>,
    #[serde(default)]
    pub probe: ProbeConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<Attribution>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub schema_version: u32,
    pub pack_version: String,
    pub generated_at: String,
    pub taxonomy_version: String,
    pub base_url: String,
    pub taxonomy: ManifestAsset,
    pub sources: Vec<ManifestSource>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestAsset {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestSource {
    pub id: String,
    pub name: String,
    pub version: String,
    pub language: String,
    pub site: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mirrors: Vec<String>,
    pub bundle: String,
    pub bundle_url: String,
    pub sha256: String,
    pub size: u64,
    pub crosswalk_url: String,
    pub crosswalk_sha256: String,
    pub tier: Tier,
    pub enabled_by_default: bool,
    pub requires_cookies: bool,
    pub word_metadata: bool,
    pub rate_limit_ms: u64,
    pub status: String,
    pub status_reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_checked: Option<String>,
    pub needs_verification: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub challenge_markers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpstreamPlugin {
    pub id: String,
    pub name: String,
    pub site: String,
    pub lang: String,
    pub version: String,
    pub url: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub custom_js: Option<String>,
    #[serde(default)]
    pub custom_css: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candidate {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub queries: Vec<String>,
    #[serde(default)]
    pub bundle_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub site: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NetworkEvent {
    pub url: String,
    #[serde(default)]
    pub final_url: Option<String>,
    #[serde(default)]
    pub status: Option<u16>,
    #[serde(default)]
    pub redirected: bool,
    #[serde(default)]
    pub length: usize,
    #[serde(default)]
    pub markers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SiteCheck {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub status: Option<u16>,
    #[serde(default)]
    pub final_url: Option<String>,
    #[serde(default)]
    pub redirected: bool,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub markers: Vec<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub latency_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchQueryResult {
    pub query: String,
    #[serde(default)]
    pub count: usize,
    #[serde(default)]
    pub latency_ms: u64,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NovelRef {
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub cover: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchCheck {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub queries: Vec<SearchQueryResult>,
    #[serde(default)]
    pub results: Vec<NovelRef>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChapterRef {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NovelCheck {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub genres: Option<String>,
    #[serde(default)]
    pub summary_length: usize,
    #[serde(default)]
    pub chapter_count: usize,
    #[serde(default)]
    pub chapters: Vec<ChapterRef>,
    #[serde(default)]
    pub word: Option<serde_json::Value>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChapterCheck {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub html_length: usize,
    #[serde(default)]
    pub text_length: usize,
    #[serde(default)]
    pub paragraphs: usize,
    #[serde(default)]
    pub sample: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TaxonomyCheck {
    pub anchor: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub space: String,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RawProbe {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub site: String,
    #[serde(default)]
    pub bundle_url: String,
    #[serde(default)]
    pub plugin: Option<PluginInfo>,
    #[serde(default)]
    pub site_check: SiteCheck,
    #[serde(default)]
    pub search: SearchCheck,
    #[serde(default)]
    pub novel: NovelCheck,
    #[serde(default)]
    pub chapter: ChapterCheck,
    #[serde(default)]
    pub taxonomy: Option<TaxonomyCheck>,
    #[serde(default)]
    pub network: Vec<NetworkEvent>,
    #[serde(default)]
    pub latency_ms: u64,
    #[serde(default)]
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeStatus {
    Ready,
    Gated,
    Empty,
    Degraded,
    Unreachable,
    Broken,
    Blocked,
}

impl ProbeStatus {
    pub fn label(self) -> &'static str {
        match self {
            ProbeStatus::Ready => "ready",
            ProbeStatus::Gated => "gated",
            ProbeStatus::Empty => "empty",
            ProbeStatus::Degraded => "degraded",
            ProbeStatus::Unreachable => "unreachable",
            ProbeStatus::Broken => "broken",
            ProbeStatus::Blocked => "blocked",
        }
    }

    pub fn rank(self) -> u8 {
        match self {
            ProbeStatus::Ready => 0,
            ProbeStatus::Degraded => 1,
            ProbeStatus::Gated => 2,
            ProbeStatus::Empty => 3,
            ProbeStatus::Blocked => 4,
            ProbeStatus::Unreachable => 5,
            ProbeStatus::Broken => 6,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeReport {
    #[serde(flatten)]
    pub probe: RawProbe,
    pub checked_at: String,
    pub status: ProbeStatus,
    pub status_reason: String,
    #[serde(default)]
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub total: usize,
    pub ready: usize,
    pub gated: usize,
    pub empty: usize,
    pub degraded: usize,
    pub unreachable: usize,
    pub broken: usize,
    pub blocked: usize,
}

impl Summary {
    pub fn from_reports(reports: &[ProbeReport]) -> Self {
        let mut summary = Summary {
            total: reports.len(),
            ..Summary::default()
        };
        for report in reports {
            match report.status {
                ProbeStatus::Ready => summary.ready += 1,
                ProbeStatus::Gated => summary.gated += 1,
                ProbeStatus::Empty => summary.empty += 1,
                ProbeStatus::Degraded => summary.degraded += 1,
                ProbeStatus::Unreachable => summary.unreachable += 1,
                ProbeStatus::Broken => summary.broken += 1,
                ProbeStatus::Blocked => summary.blocked += 1,
            }
        }
        summary
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Matrix {
    pub schema_version: u32,
    pub generated_at: String,
    pub manifest_url: String,
    pub summary: Summary,
    pub results: Vec<ProbeReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DomainCheck {
    pub id: String,
    pub name: String,
    pub site: String,
    pub ok: bool,
    pub status: Option<u16>,
    pub final_url: Option<String>,
    pub redirected: bool,
    pub host_changed: bool,
    pub moved_to: Option<String>,
    pub title: Option<String>,
    pub markers: Vec<String>,
    pub move_candidate: bool,
    pub latency_ms: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomainReport {
    pub schema_version: u32,
    pub checked_at: String,
    pub sources: Vec<DomainCheck>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VerifyAsset {
    pub kind: String,
    pub id: String,
    pub url: String,
    pub expected_sha256: String,
    pub actual_sha256: Option<String>,
    pub ok: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyReport {
    pub checked_at: String,
    pub manifest: String,
    pub ok: bool,
    pub assets: Vec<VerifyAsset>,
}
