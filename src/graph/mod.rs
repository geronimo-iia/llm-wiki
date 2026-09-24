//! Wiki concept graph — construction, caching, community detection, and rendering.
//!
//! - [`WikiGraph`] — the directed concept graph (nodes = pages, edges = links).
//! - [`build_graph`] / [`build_graph_cross_wiki`] — construct from a Tantivy index.
//! - [`WikiGraphCache`] — snapshot-aware generation cache; [`get_or_build_graph`] is the main entry point.
//! - [`compute_communities`] — Louvain community detection.
//! - [`render_mermaid`] / [`render_dot`] / [`render_llms`] / [`render_json`] — output renderers.
//! - [`subgraph`] — extract a depth-limited subgraph rooted at a slug.

#![allow(unreachable_pub)]

mod build;
mod cache;
mod community;
mod core;
mod filter;
mod metrics;
mod render;
mod wire;

pub use build::{build_graph, build_graph_cross_wiki, merge_cached_graphs};
pub use cache::{
    WikiGraphCache, get_cached_community_map, get_cached_community_stats, get_or_build_graph,
};
pub use community::{CommunityData, CommunityStats, compute_communities, node_community_map};
pub use core::{LabeledEdge, PageNode, WikiGraph};
pub use filter::{GraphFilter, GraphReport};
pub use metrics::{GraphMetrics, compute_metrics};
pub use render::{
    RenderContext, render_dot, render_llms, render_mermaid, render_summary, subgraph, wrap_graph_md,
};
pub use wire::{JsonEdge, JsonNode, WikiGraphJson, render_json};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_json_output_is_valid_json_with_expected_keys() {
        use serde_json::Value;

        let mut g = WikiGraph::new();
        let a = g.add_node(PageNode {
            slug: "concepts/a".into(),
            title: "A".into(),
            r#type: "concept".into(),
            external: false,
        });
        let b = g.add_node(PageNode {
            slug: "concepts/b".into(),
            title: "B".into(),
            r#type: "concept".into(),
            external: false,
        });
        g.add_edge(
            a,
            b,
            LabeledEdge {
                relation: "links-to".into(),
            },
        );

        let json_str = render_json(&g, 3);
        let v: Value =
            serde_json::from_str(&json_str).expect("render_json must produce valid JSON");

        assert!(
            v.get("nodes").and_then(|n| n.as_array()).is_some(),
            "must have nodes array"
        );
        assert!(
            v.get("edges").and_then(|e| e.as_array()).is_some(),
            "must have edges array"
        );
        assert!(v.get("metrics").is_some(), "must have metrics object");
        assert!(v.get("communities").is_some(), "must have communities key");

        let nodes = v["nodes"].as_array().unwrap();
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0]["slug"], "concepts/a");
        assert_eq!(nodes[0]["type"], "concept");
        assert_eq!(nodes[0]["external"], false);

        let edges = v["edges"].as_array().unwrap();
        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0]["from"], "concepts/a");
        assert_eq!(edges[0]["to"], "concepts/b");
        assert_eq!(edges[0]["relation"], "links-to");

        assert_eq!(v["metrics"]["nodes"], 2);
        assert_eq!(v["metrics"]["edges"], 1);
    }

    #[test]
    fn render_json_empty_graph() {
        let g = WikiGraph::new();
        let json_str = render_json(&g, 3);
        let v: serde_json::Value = serde_json::from_str(&json_str).unwrap();
        assert_eq!(v["nodes"].as_array().unwrap().len(), 0);
        assert_eq!(v["edges"].as_array().unwrap().len(), 0);
        assert_eq!(v["metrics"]["nodes"], 0);
    }

    #[test]
    fn labeled_edge_serializes() {
        let e = LabeledEdge {
            relation: "links-to".to_string(),
        };
        let json = serde_json::to_string(&e).unwrap();
        let back: LabeledEdge = serde_json::from_str(&json).unwrap();
        assert_eq!(back.relation, "links-to");
    }

    #[test]
    fn community_data_constructs() {
        use std::collections::HashMap;
        let data = CommunityData {
            local_count: 3,
            map: std::sync::Arc::new(HashMap::from([("slug-a".to_string(), 0usize)])),
            stats: CommunityStats {
                count: 1,
                largest: 1,
                smallest: 1,
            },
        };
        assert_eq!(data.local_count, 3);
        assert_eq!(data.map.get("slug-a"), Some(&0));
        assert_eq!(data.stats.count, 1);
    }

    fn make_node(slug: &str, title: &str, r#type: &str, external: bool) -> PageNode {
        PageNode {
            slug: slug.to_string(),
            title: title.to_string(),
            r#type: r#type.to_string(),
            external,
        }
    }

    #[test]
    fn render_mermaid_node_ids_are_valid_and_unique() {
        let mut g = WikiGraph::new();
        // Titles with spaces, special chars, angle brackets — all would break old mermaid_id
        let a = g.add_node(make_node(
            "concepts/arc-str",
            "Arc<str> for Shared Immutable Strings",
            "concept",
            false,
        ));
        let b = g.add_node(make_node(
            "concepts/send-sync",
            "Send and Sync: Thread Safety in Rust",
            "concept",
            false,
        ));
        let c = g.add_node(make_node(
            "concepts/try-join",
            "try_join! macro",
            "concept",
            false,
        ));
        g.add_edge(
            a,
            b,
            LabeledEdge {
                relation: "links-to".to_string(),
            },
        );
        g.add_edge(
            b,
            c,
            LabeledEdge {
                relation: "links-to".to_string(),
            },
        );

        let output = render_mermaid(&g);

        // Every node declaration must use N{digit} as ID
        assert!(
            output.contains(&format!("N{}[", a.index())),
            "node a ID missing: {output}"
        );
        assert!(
            output.contains(&format!("N{}[", b.index())),
            "node b ID missing: {output}"
        );
        assert!(
            output.contains(&format!("N{}[", c.index())),
            "node c ID missing: {output}"
        );

        // Labels must preserve the original title
        assert!(
            output.contains("Arc<str> for Shared Immutable Strings"),
            "label a missing"
        );
        assert!(
            output.contains("Send and Sync: Thread Safety in Rust"),
            "label b missing"
        );
        assert!(output.contains("try_join! macro"), "label c missing");

        // Edges must reference the correct node IDs
        assert!(
            output.contains(&format!("N{} -->|links-to| N{}", a.index(), b.index())),
            "edge a→b missing: {output}"
        );
    }

    #[test]
    fn render_mermaid_external_node_id_valid() {
        let mut g = WikiGraph::new();
        let local = g.add_node(make_node("concepts/foo", "Foo Concept", "concept", false));
        let ext = g.add_node(make_node("bar", "wiki://otherwiki/bar", "external", true));
        g.add_edge(
            local,
            ext,
            LabeledEdge {
                relation: "links-to".to_string(),
            },
        );

        let output = render_mermaid(&g);

        // External node must also get a valid N{n} ID, not the raw wiki:// URI
        assert!(
            output.contains(&format!("N{}[", ext.index())),
            "external node ID must be N{{n}}, got: {output}"
        );
        // The wiki:// URI must appear only in the label, not as a bare ID
        assert!(
            !output.contains("wiki__"),
            "wiki:// must not appear as sanitized ID fragment: {output}"
        );
    }

    // Helper — free function avoids borrow-checker conflict with closure + loop reborrow.
    fn connect(
        adj: &mut std::collections::HashMap<
            petgraph::graph::NodeIndex,
            std::collections::HashSet<petgraph::graph::NodeIndex>,
        >,
        degrees: &mut std::collections::HashMap<petgraph::graph::NodeIndex, usize>,
        a: petgraph::graph::NodeIndex,
        b: petgraph::graph::NodeIndex,
    ) {
        adj.entry(a).or_default().insert(b);
        adj.entry(b).or_default().insert(a);
        *degrees.entry(a).or_default() += 1;
        *degrees.entry(b).or_default() += 1;
    }

    /// Two clear clusters of 4 nodes each, with one bridge edge.
    /// Louvain should assign all nodes in cluster A the same community id,
    /// and all nodes in cluster B the same community id (different from A).
    #[test]
    fn test_louvain_two_clusters() {
        // Cluster A: nodes 0,1,2,3 — fully connected (6 edges)
        // Cluster B: nodes 4,5,6,7 — fully connected (6 edges)
        // Bridge: 3 -- 4 (1 edge)
        // Total edges m = 13

        use petgraph::graph::NodeIndex;
        use std::collections::{HashMap, HashSet};

        let make = |i: usize| NodeIndex::new(i);

        let cluster_a: Vec<NodeIndex> = (0..4).map(make).collect();
        let cluster_b: Vec<NodeIndex> = (4..8).map(make).collect();

        let mut adj: HashMap<NodeIndex, HashSet<NodeIndex>> = HashMap::new();
        let mut degrees: HashMap<NodeIndex, usize> = HashMap::new();

        // Fully connect cluster A
        for i in 0..4usize {
            for j in (i + 1)..4 {
                connect(&mut adj, &mut degrees, make(i), make(j));
            }
        }
        // Fully connect cluster B
        for i in 4..8usize {
            for j in (i + 1)..8 {
                connect(&mut adj, &mut degrees, make(i), make(j));
            }
        }
        // Bridge edge
        connect(&mut adj, &mut degrees, make(3), make(4));

        // Ensure every node has an adjacency entry (even if empty)
        for i in 0..8usize {
            adj.entry(make(i)).or_default();
            degrees.entry(make(i)).or_insert(0);
        }

        let m: usize = degrees.values().sum::<usize>() / 2;

        // Each node starts in its own community
        let mut community: HashMap<NodeIndex, usize> = (0..8usize).map(|i| (make(i), i)).collect();

        community::louvain_phase1(&adj, &mut community, &degrees, m).unwrap();

        // All cluster A nodes must share one community id
        let ca: std::collections::HashSet<usize> = cluster_a.iter().map(|n| community[n]).collect();
        assert_eq!(
            ca.len(),
            1,
            "cluster A nodes must all share one community, got {:?}",
            ca
        );

        // All cluster B nodes must share one community id
        let cb: std::collections::HashSet<usize> = cluster_b.iter().map(|n| community[n]).collect();
        assert_eq!(
            cb.len(),
            1,
            "cluster B nodes must all share one community, got {:?}",
            cb
        );

        // The two clusters must be in different communities
        assert_ne!(
            ca.iter().next(),
            cb.iter().next(),
            "cluster A and cluster B must be in different communities"
        );
    }

    /// 8-node cycle: 0-1-2-3-4-5-6-7-0.
    /// Symmetric topology is oscillation-prone without incremental sigma_tot updates.
    /// The cycle has multiple valid local optima, so independent runs may produce different
    /// valid partitions — that is not oscillation. The oscillation regression is:
    ///   after phase1 reaches a local optimum, a second pass must make zero moves.
    /// Without the sigma_tot incremental update, the algorithm keeps accepting moves
    /// that were only beneficial due to stale sigma_tot, and never stabilises.
    #[test]
    fn test_louvain_converges_no_oscillation() {
        use petgraph::graph::NodeIndex;
        use std::collections::{HashMap, HashSet};

        let n = 8usize;
        let make = |i: usize| NodeIndex::new(i);

        let mut adj: HashMap<NodeIndex, HashSet<NodeIndex>> = HashMap::new();
        let mut degrees: HashMap<NodeIndex, usize> = HashMap::new();
        for i in 0..n {
            connect(&mut adj, &mut degrees, make(i), make((i + 1) % n));
        }
        for i in 0..n {
            adj.entry(make(i)).or_default();
            degrees.entry(make(i)).or_insert(0);
        }
        let m: usize = degrees.values().sum::<usize>() / 2;

        // Run 12 times; each run must converge (second pass makes no moves).
        for run in 0..12 {
            let mut community: HashMap<NodeIndex, usize> = (0..n).map(|i| (make(i), i)).collect();
            community::louvain_phase1(&adj, &mut community, &degrees, m).unwrap();
            let moved = community::louvain_phase1(&adj, &mut community, &degrees, m).unwrap();
            assert!(
                !moved,
                "run {run}: second louvain_phase1 pass on a converged partition should make no moves — oscillation detected"
            );
        }
    }

    #[test]
    fn wiki_graph_node_for_slug_is_o1() {
        let mut g = WikiGraph::new();
        g.add_node(PageNode {
            slug: "alpha".into(),
            title: "Alpha".into(),
            r#type: "page".into(),
            external: false,
        });
        g.add_node(PageNode {
            slug: "beta".into(),
            title: "Beta".into(),
            r#type: "page".into(),
            external: false,
        });
        assert!(g.node_for_slug("alpha").is_some());
        assert!(g.node_for_slug("beta").is_some());
        assert!(g.node_for_slug("missing").is_none());
    }

    #[test]
    fn subgraph_root_not_found_returns_empty() {
        let g = WikiGraph::new();
        let sub = subgraph(&g, "no-such-slug", 2);
        assert_eq!(sub.node_count(), 0);
        assert_eq!(sub.edge_count(), 0);
    }

    #[test]
    fn subgraph_single_node_depth_zero() {
        let mut g = WikiGraph::new();
        g.add_node(PageNode {
            slug: "root".into(),
            title: "Root".into(),
            r#type: "page".into(),
            external: false,
        });
        g.add_node(PageNode {
            slug: "other".into(),
            title: "Other".into(),
            r#type: "page".into(),
            external: false,
        });
        g.add_edge(
            g.node_for_slug("root").unwrap(),
            g.node_for_slug("other").unwrap(),
            LabeledEdge {
                relation: "links-to".into(),
            },
        );
        let sub = subgraph(&g, "root", 0);
        assert_eq!(sub.node_count(), 1);
    }

    #[test]
    fn compute_metrics_empty_graph_all_zeros() {
        let g = WikiGraph::new();
        let m = compute_metrics(&g);
        assert_eq!(m.nodes, 0);
        assert_eq!(m.edges, 0);
        assert_eq!(m.orphans, 0);
        assert_eq!(m.avg_connections, 0.0);
        assert_eq!(m.density, 0.0);
    }

    #[test]
    fn compute_metrics_triangle_has_correct_values() {
        // 3 nodes, 3 directed edges a→b, b→c, c→a — no orphans
        let mut g = WikiGraph::new();
        let a = g.add_node(make_node("a", "A", "note", false));
        let b = g.add_node(make_node("b", "B", "note", false));
        let c = g.add_node(make_node("c", "C", "note", false));
        let edge = || LabeledEdge {
            relation: "links-to".to_string(),
        };
        g.add_edge(a, b, edge());
        g.add_edge(b, c, edge());
        g.add_edge(c, a, edge());
        let m = compute_metrics(&g);
        assert_eq!(m.nodes, 3);
        assert_eq!(m.edges, 3);
        assert_eq!(m.orphans, 0);
        // avg_connections = edges*2 / nodes = 6/3 = 2.0
        assert!((m.avg_connections - 2.0).abs() < 1e-9);
        // density = edges / (nodes*(nodes-1)) = 3/6 = 0.5
        assert!((m.density - 0.5).abs() < 1e-9);
    }
}
