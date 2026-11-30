use serde::{Deserialize, Serialize};

/// Filtering parameters for graph construction and subgraph extraction.
#[derive(Debug, Clone)]
pub struct GraphFilter {
    /// Root slug for subgraph extraction (None = full graph).
    pub root: Option<String>,
    /// Maximum hop depth from root (None = use config default).
    pub depth: Option<usize>,
    /// Page types to include (empty = all types).
    pub types: Vec<String>,
    /// Edge relation label to filter on (None = all relations).
    pub relation: Option<String>,
    /// Maximum pages to fetch from the index in one pass (default: 100_000).
    pub max_pages: usize,
}

impl Default for GraphFilter {
    fn default() -> Self {
        Self {
            root: None,
            depth: None,
            types: Vec::new(),
            relation: None,
            max_pages: 100_000,
        }
    }
}

impl GraphFilter {
    /// Returns `true` when the filter represents an unfiltered full-graph request.
    /// `depth` is intentionally excluded: a depth-limited full graph still loads from the full
    /// snapshot cache and applies the hop limit at render time, so the cache key must not vary
    /// by depth.
    /// `max_pages` intentionally excluded — fetch limit, not a graph structure filter;
    /// must not affect snapshot cache key (same as depth).
    pub fn is_default(&self) -> bool {
        self.root.is_none() && self.types.is_empty() && self.relation.is_none()
    }
}

/// Summary of a completed graph build or render operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphReport {
    /// Total number of nodes in the graph.
    pub nodes: usize,
    /// Total number of edges in the graph.
    pub edges: usize,
    /// Rendered graph content (Mermaid, DOT, or LLM text).
    pub output: String,
}
