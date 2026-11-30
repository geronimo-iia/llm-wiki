use serde::{Deserialize, Serialize};

use super::kinds::{GraphFormat, OutputFormat, PageMode, Tokenizer, TypeStrictness};

// ── Section structs ───────────────────────────────────────────────────────────

/// The `[global]` section of the global config file.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GlobalSection {
    /// Name of the wiki used when no `--wiki` flag is given.
    #[serde(default)]
    pub default_wiki: String,
}

impl GlobalSection {
    /// Returns `global.default_wiki` as `Some(&str)` when non-empty, or `None` when unset.
    pub fn default_wiki_opt(&self) -> Option<&str> {
        let s = self.default_wiki.as_str();
        if s.is_empty() { None } else { Some(s) }
    }
}

/// A registered wiki entry in the `[[wikis]]` array of the global config.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WikiEntry {
    /// Short identifier used in `wiki://` URIs and the `--wiki` flag.
    pub name: String,
    /// Absolute path to the wiki repository root on disk.
    #[serde(with = "crate::pathutil::path_as_string")]
    pub path: std::path::PathBuf,
    /// Optional one-line description shown in `spaces list`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Optional git remote URL for the wiki repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
}

/// Default values for CLI flags that can be overridden per-wiki via `wiki.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Defaults {
    /// Maximum number of search results returned (default: 10).
    #[serde(default = "default_search_top_k")]
    pub search_top_k: u32,
    /// Whether to include BM25 excerpts in search output (default: true).
    #[serde(default = "default_true")]
    pub search_excerpt: bool,
    /// Whether to include section index pages in search results (default: false).
    #[serde(default)]
    pub search_sections: bool,
    /// Page display mode: `"flat"` or `"hierarchical"` (default: `"flat"`).
    #[serde(default = "default_page_mode")]
    pub page_mode: PageMode,
    /// Number of pages returned per `list` call (default: 20).
    #[serde(default = "default_list_page_size")]
    pub list_page_size: u32,
    /// Default output format: `"text"` or `"json"` (default: `"text"`).
    #[serde(default = "default_output_format")]
    pub output_format: OutputFormat,
    /// Maximum number of tag facet values to return (default: 10).
    #[serde(default = "default_facets_top_tags")]
    pub facets_top_tags: u32,
    /// Maximum byte length accepted by `wiki_content_write` (default: 10 MiB).
    #[serde(default = "default_max_content_bytes")]
    pub max_content_bytes: usize,
}

impl Default for Defaults {
    fn default() -> Self {
        Self {
            search_top_k: default_search_top_k(),
            search_excerpt: default_true(),
            search_sections: false,
            page_mode: default_page_mode(),
            list_page_size: default_list_page_size(),
            output_format: default_output_format(),
            facets_top_tags: default_facets_top_tags(),
            max_content_bytes: default_max_content_bytes(),
        }
    }
}

/// `[read]` section — controls how pages are read back.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ReadConfig {
    /// Strip frontmatter from `content read` output when true (default: false).
    #[serde(default)]
    pub no_frontmatter: bool,
}

/// `[index]` section — Tantivy index configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexConfig {
    /// Automatically rebuild the index on startup when stale (default: false).
    #[serde(default)]
    pub auto_rebuild: bool,
    /// Automatically recover a corrupt index by rebuilding (default: true).
    #[serde(default = "default_true")]
    pub auto_recovery: bool,
    /// Tantivy index writer memory budget in megabytes (default: 50).
    #[serde(default = "default_memory_budget_mb")]
    pub memory_budget_mb: u32,
    /// Tantivy tokenizer name (default: `"en_stem"`).
    #[serde(default = "default_tokenizer")]
    pub tokenizer: Tokenizer,
}

impl Default for IndexConfig {
    fn default() -> Self {
        Self {
            auto_rebuild: false,
            auto_recovery: default_true(),
            memory_budget_mb: default_memory_budget_mb(),
            tokenizer: default_tokenizer(),
        }
    }
}

/// Graph rendering and community detection configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphConfig {
    /// Default graph output format: `"mermaid"`, `"dot"`, or `"llms"` (default: `"mermaid"`).
    #[serde(default = "default_graph_format")]
    pub format: GraphFormat,
    /// Default hop depth for subgraph extraction (default: 3).
    #[serde(default = "default_graph_depth")]
    pub depth: u32,
    /// Page types to include when no `--type` flag is given (empty = all).
    #[serde(default)]
    pub r#type: Vec<String>,
    /// Default output file path for graph commands (empty = stdout).
    #[serde(default)]
    pub output: String,
    /// Minimum local node count before Louvain community detection runs (default 30).
    #[serde(default = "default_min_nodes_for_communities")]
    pub min_nodes_for_communities: usize,
    /// Maximum community-peer suggestions returned by `wiki_suggest` strategy 4 (default 2).
    #[serde(default = "default_community_suggestions_limit")]
    pub community_suggestions_limit: usize,
    /// Enable snapshot warm-start for the graph cache (default: true).
    /// Set false in CI or tests to avoid snapshot files.
    #[serde(default = "default_true")]
    pub snapshot: bool,
    /// Number of snapshots to retain per wiki space (default: 3).
    #[serde(default = "default_snapshot_keep")]
    pub snapshot_keep: u32,
    /// Snapshot format: "bincode+lz4" | "bincode" | "bincode+zstd" (default: "bincode+lz4").
    #[serde(default = "default_snapshot_format")]
    pub snapshot_format: String,
    /// Enable structural topology algorithms in wiki_stats (diameter, radius, center).
    /// Lint rules articulation-point, bridge, periphery are always available via --rules.
    /// Default: true. Set false to skip structural computation in stats entirely.
    #[serde(default = "default_true")]
    pub structural_algorithms: bool,
    /// Maximum local node count before O(n²) diameter/radius/center/periphery algorithms are skipped (default: 2000).
    #[serde(default = "default_max_nodes_for_diameter")]
    pub max_nodes_for_diameter: usize,
    /// Maximum pages fetched per wiki in graph builds, exports, and ingest dedup (default: 100 000).
    /// Raise for wikis exceeding this size; a warning is emitted when the limit is hit.
    #[serde(default = "default_max_pages")]
    pub max_pages: usize,
}

impl Default for GraphConfig {
    fn default() -> Self {
        Self {
            format: default_graph_format(),
            depth: default_graph_depth(),
            r#type: Vec::new(),
            output: String::new(),
            min_nodes_for_communities: default_min_nodes_for_communities(),
            community_suggestions_limit: default_community_suggestions_limit(),
            snapshot: default_true(),
            snapshot_keep: default_snapshot_keep(),
            snapshot_format: default_snapshot_format(),
            structural_algorithms: default_true(),
            max_nodes_for_diameter: default_max_nodes_for_diameter(),
            max_pages: default_max_pages(),
        }
    }
}

/// `[serve]` section — HTTP and ACP server configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServeConfig {
    /// Enable the HTTP transport by default (default: false).
    #[serde(default)]
    pub http: bool,
    /// TCP port for the HTTP server (default: 8080).
    #[serde(default = "default_http_port")]
    pub http_port: u16,
    /// Hostnames accepted by the HTTP server (default: localhost variants).
    #[serde(default = "default_http_allowed_hosts")]
    pub http_allowed_hosts: Vec<String>,
    /// Enable the ACP transport by default (default: false).
    #[serde(default)]
    pub acp: bool,
    /// Maximum automatic restart attempts after a server crash (default: 10).
    #[serde(default = "default_max_restarts")]
    pub max_restarts: u32,
    /// Seconds to wait between restart attempts (default: 1).
    #[serde(default = "default_restart_backoff")]
    pub restart_backoff: u32,
    /// Interval in seconds between ACP heartbeat pings (default: 60).
    #[serde(default = "default_heartbeat_secs")]
    pub heartbeat_secs: u32,
    /// Maximum number of concurrent ACP sessions (default: 20). Rejects NewSession when reached.
    #[serde(default = "default_acp_max_sessions")]
    pub acp_max_sessions: usize,
    /// Maximum byte length of any string parameter accepted by MCP tools (default: 8192).
    #[serde(default = "default_mcp_max_param_len")]
    pub mcp_max_param_len: usize,
}

impl Default for ServeConfig {
    fn default() -> Self {
        Self {
            http: false,
            http_port: default_http_port(),
            http_allowed_hosts: default_http_allowed_hosts(),
            acp: false,
            max_restarts: default_max_restarts(),
            restart_backoff: default_restart_backoff(),
            heartbeat_secs: default_heartbeat_secs(),
            acp_max_sessions: default_acp_max_sessions(),
            mcp_max_param_len: default_mcp_max_param_len(),
        }
    }
}

/// `[validation]` section — frontmatter validation strictness.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationConfig {
    /// How strictly unknown types are treated: `"loose"` (warn) or `"strict"` (error) (default: `"loose"`).
    #[serde(default = "default_type_strictness")]
    pub type_strictness: TypeStrictness,
}

impl Default for ValidationConfig {
    fn default() -> Self {
        Self {
            type_strictness: default_type_strictness(),
        }
    }
}

/// `[logging]` section — structured log file configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggingConfig {
    /// Directory where log files are written (default: `~/.llm-wiki/logs`).
    #[serde(default = "default_log_path")]
    pub log_path: String,
    /// Log rotation policy: `"daily"` or `"never"` (default: `"daily"`).
    #[serde(default = "default_log_rotation")]
    pub log_rotation: String,
    /// Maximum number of log files to retain before pruning (default: 7).
    #[serde(default = "default_log_max_files")]
    pub log_max_files: u32,
    /// Log line format: `"text"` or `"json"` (default: `"text"`).
    #[serde(default = "default_log_format")]
    pub log_format: String,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            log_path: default_log_path(),
            log_rotation: default_log_rotation(),
            log_max_files: default_log_max_files(),
            log_format: default_log_format(),
        }
    }
}

/// `[ingest]` section — controls ingest commit behaviour and file filtering.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestConfig {
    /// Automatically commit ingested files to git after validation (default: true).
    #[serde(default = "default_true")]
    pub auto_commit: bool,
    /// Gitignore-style glob patterns matched against slugs (relative to wiki_root).
    /// Matching files are excluded from the search index. Default: empty (include all).
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Skip `.md` files that have no YAML frontmatter block (default: true).
    /// Set to `false` if you intentionally store bare markdown under wiki_root.
    #[serde(default = "default_true")]
    pub skip_no_frontmatter: bool,
}

impl Default for IngestConfig {
    fn default() -> Self {
        Self {
            auto_commit: default_true(),
            exclude: vec![],
            skip_no_frontmatter: default_true(),
        }
    }
}

/// `[history]` section — git log / history command defaults.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryConfig {
    /// Enable `--follow` rename tracking in git log (default: true).
    #[serde(default = "default_true")]
    pub follow: bool,
    /// Default maximum number of history entries to return (default: 10).
    #[serde(default = "default_history_limit")]
    pub default_limit: u32,
}

impl Default for HistoryConfig {
    fn default() -> Self {
        Self {
            follow: default_true(),
            default_limit: default_history_limit(),
        }
    }
}

/// `[watch]` section — filesystem watcher configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchConfig {
    /// Debounce delay in milliseconds before triggering ingest after a file change (default: 500).
    #[serde(default = "default_debounce_ms")]
    pub debounce_ms: u32,
}

impl Default for WatchConfig {
    fn default() -> Self {
        Self {
            debounce_ms: default_debounce_ms(),
        }
    }
}

/// `[suggest]` section — related-page suggestion defaults.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuggestConfig {
    /// Default maximum number of suggestions to return (default: 5).
    #[serde(default = "default_suggest_limit")]
    pub default_limit: u32,
    /// Minimum relevance score for a suggestion to be included (default: 0.1).
    #[serde(default = "default_suggest_min_score")]
    pub min_score: f32,
    /// Score assigned to 2-hop graph neighbors (default: 0.5).
    #[serde(default = "default_suggest_graph_neighbor_score")]
    pub graph_neighbor_score: f32,
    /// BM25 normalization weight applied to search results (default: 0.7).
    #[serde(default = "default_suggest_bm25_weight")]
    pub bm25_weight: f32,
    /// Score assigned to community peer suggestions (default: 0.4).
    #[serde(default = "default_suggest_community_peer_score")]
    pub community_peer_score: f32,
}

impl Default for SuggestConfig {
    fn default() -> Self {
        Self {
            default_limit: default_suggest_limit(),
            min_score: default_suggest_min_score(),
            graph_neighbor_score: default_suggest_graph_neighbor_score(),
            bm25_weight: default_suggest_bm25_weight(),
            community_peer_score: default_suggest_community_peer_score(),
        }
    }
}

/// `[search]` section — BM25 score multipliers by page status.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchConfig {
    /// Map of status value → score multiplier applied to BM25 results.
    #[serde(default = "default_search_status")]
    pub status: std::collections::HashMap<String, f32>,
}

pub(super) fn default_search_status() -> std::collections::HashMap<String, f32> {
    [
        ("active".into(), 1.0_f32),
        ("draft".into(), 0.8),
        ("archived".into(), 0.3),
        ("unknown".into(), 0.9),
    ]
    .into_iter()
    .collect()
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            status: default_search_status(),
        }
    }
}

/// Configuration for the `stale` lint rule.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintConfig {
    /// Pages not updated within this many days are candidates for the `stale` rule (default 90).
    #[serde(default = "default_stale_days")]
    pub stale_days: u32,
    /// `stale` only fires when `confidence` is also below this threshold (default 0.4).
    #[serde(default = "default_stale_confidence_threshold")]
    pub stale_confidence_threshold: f32,
}

impl Default for LintConfig {
    fn default() -> Self {
        Self {
            stale_days: default_stale_days(),
            stale_confidence_threshold: default_stale_confidence_threshold(),
        }
    }
}

/// A user-defined redaction rule added to the built-in patterns.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CustomPattern {
    /// Unique name used in redaction reports.
    pub name: String,
    /// Regex pattern to match sensitive text.
    pub pattern: String,
    /// Replacement string substituted for matched text (e.g. `"[REDACTED]"`).
    pub replacement: String,
}

/// `[redact]` section — sensitive-data redaction configuration.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RedactConfig {
    /// Built-in pattern names to disable (e.g. `["aws-key"]`).
    #[serde(default)]
    pub disable: Vec<String>,
    /// Additional user-defined redaction patterns.
    #[serde(default)]
    pub patterns: Vec<CustomPattern>,
}

// ── Default value helpers ─────────────────────────────────────────────────────

pub(super) fn default_search_top_k() -> u32 {
    10
}
pub(super) fn default_true() -> bool {
    true
}
pub(super) fn default_page_mode() -> PageMode {
    PageMode::Flat
}
pub(super) fn default_list_page_size() -> u32 {
    20
}
pub(super) fn default_output_format() -> OutputFormat {
    OutputFormat::Text
}
pub(super) fn default_facets_top_tags() -> u32 {
    10
}
pub(super) fn default_max_content_bytes() -> usize {
    10 * 1024 * 1024
}
pub(super) fn default_memory_budget_mb() -> u32 {
    50
}
pub(super) fn default_tokenizer() -> Tokenizer {
    Tokenizer::EnStem
}
pub(super) fn default_graph_format() -> GraphFormat {
    GraphFormat::Mermaid
}
pub(super) fn default_graph_depth() -> u32 {
    3
}
pub(super) fn default_http_port() -> u16 {
    8080
}
pub(super) fn default_http_allowed_hosts() -> Vec<String> {
    vec!["localhost".into(), "127.0.0.1".into(), "::1".into()]
}
pub(super) fn default_max_restarts() -> u32 {
    10
}
pub(super) fn default_restart_backoff() -> u32 {
    1
}
pub(super) fn default_heartbeat_secs() -> u32 {
    60
}
pub(super) fn default_type_strictness() -> TypeStrictness {
    TypeStrictness::Loose
}
pub(super) fn default_log_path() -> String {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| {
            tracing::warn!(
                "HOME/USERPROFILE not set; falling back to current directory for log path"
            );
            ".".into()
        });
    std::path::PathBuf::from(home)
        .join(".llm-wiki")
        .join("logs")
        .to_string_lossy()
        .into()
}
pub(super) fn default_log_rotation() -> String {
    "daily".into()
}
pub(super) fn default_log_max_files() -> u32 {
    7
}
pub(super) fn default_log_format() -> String {
    "text".into()
}
pub(super) fn default_history_limit() -> u32 {
    10
}
pub(super) fn default_debounce_ms() -> u32 {
    500
}
pub(super) fn default_suggest_limit() -> u32 {
    5
}
pub(super) fn default_suggest_min_score() -> f32 {
    0.1
}
pub(super) fn default_suggest_graph_neighbor_score() -> f32 {
    0.5
}
pub(super) fn default_suggest_bm25_weight() -> f32 {
    0.7
}
pub(super) fn default_suggest_community_peer_score() -> f32 {
    0.4
}
pub(super) fn default_stale_days() -> u32 {
    90
}
pub(super) fn default_stale_confidence_threshold() -> f32 {
    0.4
}
pub(super) fn default_wiki_root() -> std::path::PathBuf {
    std::path::PathBuf::from("wiki")
}
pub(super) fn default_min_nodes_for_communities() -> usize {
    30
}
pub(super) fn default_community_suggestions_limit() -> usize {
    2
}
pub(super) fn default_snapshot_keep() -> u32 {
    3
}
pub(super) fn default_snapshot_format() -> String {
    "bincode+lz4".into()
}
pub(super) fn default_max_nodes_for_diameter() -> usize {
    2000
}
pub(super) fn default_max_pages() -> usize {
    100_000
}
pub(super) fn default_acp_max_sessions() -> usize {
    20
}
pub(super) fn default_mcp_max_param_len() -> usize {
    8192
}
