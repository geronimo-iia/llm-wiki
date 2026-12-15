use serde::Serialize;

use super::community::node_community_map;
use super::core::{WikiGraph, endpoints};
use super::metrics::compute_metrics;

/// A node in the JSON graph output.
#[derive(Debug, Serialize)]
pub struct JsonNode {
    /// Slug identifying this page within its wiki.
    pub slug: String,
    /// Display title.
    pub title: String,
    /// Frontmatter type.
    #[serde(rename = "type")]
    pub page_type: String,
    /// True for cross-wiki placeholder nodes not in the local index.
    pub external: bool,
}

/// A directed edge in the JSON graph output.
#[derive(Debug, Serialize)]
pub struct JsonEdge {
    /// Slug of the source node.
    pub from: String,
    /// Slug of the target node.
    pub to: String,
    /// Relation label.
    pub relation: String,
}

/// Full machine-readable graph output for `wiki_graph --format json`.
#[derive(Debug, Serialize)]
pub struct WikiGraphJson {
    /// All nodes in the graph.
    pub nodes: Vec<JsonNode>,
    /// All directed edges.
    pub edges: Vec<JsonEdge>,
    /// Aggregate graph health metrics.
    pub metrics: super::metrics::GraphMetrics,
    /// Louvain community assignments: slug → community_id.
    /// `null` when the graph is too small for community detection (< 3 nodes per community).
    pub communities: Option<std::collections::HashMap<String, usize>>,
}

/// Render a wiki graph as pretty-printed JSON.
///
/// Produces a `WikiGraphJson` with all nodes, edges, metrics, and community
/// assignments. Edges reference nodes by slug. Community assignments are
/// `null` for very small graphs (Louvain requires ≥ 3 nodes per group).
pub fn render_json(graph: &WikiGraph, min_nodes: usize) -> String {
    let nodes: Vec<JsonNode> = graph
        .node_indices()
        .map(|idx| {
            let n = &graph[idx];
            JsonNode {
                slug: n.slug.clone(),
                title: n.title.clone(),
                page_type: n.r#type.clone(),
                external: n.external,
            }
        })
        .collect();

    let edges: Vec<JsonEdge> = graph
        .edge_indices()
        .map(|eidx| {
            let (src, dst) = endpoints(graph, eidx);
            JsonEdge {
                from: graph[src].slug.clone(),
                to: graph[dst].slug.clone(),
                relation: graph[eidx].relation.clone(),
            }
        })
        .collect();

    let output = WikiGraphJson {
        nodes,
        edges,
        metrics: compute_metrics(graph),
        communities: node_community_map(graph, min_nodes).unwrap_or_else(|e| {
            tracing::error!(error = %e, "community map computation failed; omitting from JSON output");
            None
        }),
    };

    serde_json::to_string_pretty(&output).unwrap_or_else(|e| {
        tracing::error!(error = %e, "render_json serialization failed");
        "{}".to_string()
    })
}
