use std::collections::{HashMap, HashSet, VecDeque};

use jiff::Timestamp;
use petgraph::Direction;
use petgraph::visit::EdgeRef as _;
use serde::Serialize;

use super::community::CommunityStats;
use super::core::{WikiGraph, endpoints};
use super::filter::GraphFilter;

// ── render_llms ───────────────────────────────────────────────────────────────

/// Natural language description of graph structure for direct LLM consumption.
pub fn render_llms(graph: &WikiGraph) -> String {
    let nodes = graph.node_count();
    let edges = graph.edge_count();

    // Single pass: collect external refs, type groups, hub degrees, and isolated nodes.
    let mut external_refs: Vec<String> = Vec::new();
    let mut by_type: HashMap<String, Vec<String>> = HashMap::new();
    let mut degree: Vec<(usize, String)> = Vec::new();
    let mut isolated: Vec<String> = Vec::new();
    for idx in graph.node_indices() {
        let node = &graph[idx];
        let d = graph.neighbors_directed(idx, Direction::Incoming).count()
            + graph.neighbors_directed(idx, Direction::Outgoing).count();
        if node.external {
            external_refs.push(node.title.clone());
        } else {
            by_type
                .entry(node.r#type.clone())
                .or_default()
                .push(node.title.clone());
        }
        degree.push((d, node.title.clone()));
        if d == 0 {
            isolated.push(node.title.clone());
        }
    }

    // Sort type groups by count descending
    let mut type_groups: Vec<(String, Vec<String>)> = by_type.into_iter().collect();
    type_groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));

    // Count edge relations
    let mut relation_counts: HashMap<String, usize> = HashMap::new();
    for edge in graph.edge_indices() {
        *relation_counts
            .entry(graph[edge].relation.clone())
            .or_default() += 1;
    }
    let mut relations: Vec<(String, usize)> = relation_counts.into_iter().collect();
    relations.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    use std::cmp::Reverse;
    degree.sort_by_key(|a| Reverse(a.0));
    let top_hubs: Vec<String> = degree
        .iter()
        .take(5)
        .filter(|(d, _)| *d > 0)
        .map(|(d, t)| format!("{t} ({d} edges)"))
        .collect();

    let cluster_count = type_groups.len();

    let mut out = String::new();
    out.push_str(&format!(
        "The wiki graph has {nodes} nodes and {edges} edges across {cluster_count} type groups.\n\n"
    ));

    for (type_name, mut titles) in type_groups {
        titles.sort();
        let count = titles.len();
        let sample = if titles.len() > 8 {
            format!("{}, ...", titles[..8].join(", "))
        } else {
            titles.join(", ")
        };
        out.push_str(&format!("**{type_name}** ({count} nodes): {sample}\n"));
    }

    if !top_hubs.is_empty() {
        out.push_str(&format!("\nKey hubs: {}\n", top_hubs.join(", ")));
    }

    if !relations.is_empty() {
        out.push_str("\n**Edges by relation:**\n");
        for (rel, count) in &relations {
            out.push_str(&format!("- `{rel}` ({count})\n"));
        }
    }

    if !isolated.is_empty() {
        let total = isolated.len();
        let listed = if total > 20 {
            format!(
                "{}, … and {} more (use wiki_lint(rules: \"orphan,periphery\") for the full list)",
                isolated[..20].join(", "),
                total - 20
            )
        } else {
            isolated.join(", ")
        };
        out.push_str(&format!("\n**Isolated nodes ({total}):** {listed}\n"));
    }

    if !external_refs.is_empty() {
        let mut external_refs = external_refs;
        external_refs.sort();
        out.push_str(&format!(
            "\n**External references ({}):** {}\n",
            external_refs.len(),
            external_refs.join(", ")
        ));
    }

    out
}

// ── render_summary ────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct HubEntry {
    slug: String,
    degree: usize,
}

#[derive(Serialize)]
struct GraphSummary {
    nodes: usize,
    edges: usize,
    external_refs: usize,
    by_type: HashMap<String, usize>,
    top_hubs: Vec<HubEntry>,
    relation_counts: HashMap<String, usize>,
    isolated_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    communities: Option<CommunityStats>,
}

/// Render context for `render_summary` — passed by the ops layer, which owns the cache.
pub struct RenderContext {
    /// Top-hub count (capped).
    pub top_n: usize,
    /// Pre-fetched from the community cache; `None` for cross-wiki or below threshold.
    pub communities: Option<CommunityStats>,
}

/// Aggregate topology metrics — under 2KB at any scale. No node or edge enumeration.
pub fn render_summary(graph: &WikiGraph, ctx: &RenderContext) -> String {
    let nodes = graph.node_count();
    let edges = graph.edge_count();

    let mut external_refs = 0usize;
    let mut by_type: HashMap<String, usize> = HashMap::new();
    let mut degree: Vec<(usize, String)> = Vec::new();
    let mut isolated_count = 0usize;

    for idx in graph.node_indices() {
        let node = &graph[idx];
        let d = graph.neighbors_directed(idx, Direction::Incoming).count()
            + graph.neighbors_directed(idx, Direction::Outgoing).count();
        if node.external {
            external_refs += 1;
        } else {
            *by_type.entry(node.r#type.clone()).or_default() += 1;
        }
        degree.push((d, node.slug.clone()));
        if d == 0 {
            isolated_count += 1;
        }
    }

    use std::cmp::Reverse;
    degree.sort_by_key(|a| Reverse(a.0));
    let top_hubs: Vec<HubEntry> = degree
        .iter()
        .take(ctx.top_n)
        .filter(|(d, _)| *d > 0)
        .map(|(d, s)| HubEntry {
            slug: s.clone(),
            degree: *d,
        })
        .collect();

    let mut relation_counts: HashMap<String, usize> = HashMap::new();
    for eidx in graph.edge_indices() {
        *relation_counts
            .entry(graph[eidx].relation.clone())
            .or_default() += 1;
    }

    let summary = GraphSummary {
        nodes,
        edges,
        external_refs,
        by_type,
        top_hubs,
        relation_counts,
        isolated_count,
        communities: ctx.communities.clone(),
    };

    serde_json::to_string_pretty(&summary).unwrap_or_else(|e| {
        tracing::error!(error = %e, "render_summary serialization failed");
        "{}".to_string()
    })
}

// ── render_mermaid ────────────────────────────────────────────────────────────

/// Render the wiki graph as a Mermaid `graph LR` diagram.
pub fn render_mermaid(graph: &WikiGraph) -> String {
    let mut out = String::from("graph LR\n");

    // Collect unique types for classDef
    let mut types_seen: HashSet<&str> = HashSet::new();

    let mut has_external = false;

    // Declare nodes with titles and type classes
    for idx in graph.node_indices() {
        let node = &graph[idx];
        let safe_id = format!("N{}", idx.index());
        if node.external {
            out.push_str(&format!("  {safe_id}[\"{}\"]:::external\n", node.title));
            has_external = true;
        } else {
            out.push_str(&format!(
                "  {safe_id}[\"{}\"]:::{}\n",
                node.title, node.r#type
            ));
            types_seen.insert(&node.r#type);
        }
    }

    out.push('\n');

    // Edges with relation labels
    for edge in graph.edge_indices() {
        // SAFETY: edge index comes from edge_indices() on the same graph; always valid.
        let (from, to) = endpoints(graph, edge);
        let from_id = format!("N{}", from.index());
        let to_id = format!("N{}", to.index());
        let relation = &graph[edge].relation;
        out.push_str(&format!("  {from_id} -->|{relation}| {to_id}\n"));
    }

    // classDef for known types + external
    out.push('\n');
    if has_external {
        out.push_str("  classDef external fill:#eee,stroke:#999,stroke-dasharray:5 5\n");
    }
    let type_colors = [
        ("concept", "#cce5ff"),
        ("query-result", "#cce5ff"),
        ("paper", "#d4edda"),
        ("article", "#d4edda"),
        ("documentation", "#d4edda"),
        ("skill", "#ffeeba"),
        ("doc", "#e2e3e5"),
        ("section", "#f8f9fa"),
    ];
    for (t, color) in &type_colors {
        if types_seen.contains(*t) {
            out.push_str(&format!("  classDef {t} fill:{color}\n"));
        }
    }

    out
}

// ── render_dot ────────────────────────────────────────────────────────────────

/// Render the wiki graph as a Graphviz DOT `digraph`.
pub fn render_dot(graph: &WikiGraph) -> String {
    let mut out = String::from("digraph wiki {\n");

    for idx in graph.node_indices() {
        let node = &graph[idx];
        if node.external {
            out.push_str(&format!(
                "  \"{}\" [label=\"{}\" type=\"external\" style=\"dashed\"];\n",
                node.title, node.title
            ));
        } else {
            out.push_str(&format!(
                "  \"{}\" [label=\"{}\" type=\"{}\"];\n",
                node.slug, node.title, node.r#type
            ));
        }
    }

    for edge in graph.edge_indices() {
        // SAFETY: edge index comes from edge_indices() on the same graph; always valid.
        let (from, to) = endpoints(graph, edge);
        let relation = &graph[edge].relation;
        let from_id = if graph[from].external {
            &graph[from].title
        } else {
            &graph[from].slug
        };
        let to_id = if graph[to].external {
            &graph[to].title
        } else {
            &graph[to].slug
        };
        out.push_str(&format!(
            "  \"{from_id}\" -> \"{to_id}\" [label=\"{relation}\"];\n"
        ));
    }

    out.push_str("}\n");
    out
}

// ── wrap_graph_md ─────────────────────────────────────────────────────────────

/// Wrap rendered graph content in a YAML frontmatter + code-fence Markdown document.
pub fn wrap_graph_md(rendered: &str, format: &str, filter: &GraphFilter) -> String {
    let now = Timestamp::now().to_string();
    let root = filter.root.as_deref().unwrap_or("");
    let depth = filter.depth.unwrap_or(0);
    let types = if filter.types.is_empty() {
        "[]".to_string()
    } else {
        format!("[{}]", filter.types.join(", "))
    };

    let mut out = String::new();
    out.push_str("---\n");
    out.push_str("title: \"Wiki Graph\"\n");
    out.push_str(&format!("generated: \"{now}\"\n"));
    out.push_str(&format!("format: {format}\n"));
    out.push_str(&format!("root: {root}\n"));
    out.push_str(&format!("depth: {depth}\n"));
    out.push_str(&format!("types: {types}\n"));
    out.push_str("status: generated\n");
    out.push_str("---\n\n");
    out.push_str(&format!("```{format}\n"));
    out.push_str(rendered);
    out.push_str("```\n");
    out
}

// ── subgraph ──────────────────────────────────────────────────────────────────

/// Extract a BFS subgraph rooted at `root_slug` up to `depth` hops in both directions.
pub fn subgraph(graph: &WikiGraph, root_slug: &str, depth: usize) -> WikiGraph {
    let root_idx = match graph.node_for_slug(root_slug) {
        Some(idx) => idx,
        None => return WikiGraph::new(),
    };

    let mut visited: HashSet<petgraph::graph::NodeIndex> = HashSet::new();
    let mut queue: VecDeque<(petgraph::graph::NodeIndex, usize)> = VecDeque::new();
    queue.push_back((root_idx, 0));
    visited.insert(root_idx);

    while let Some((node, d)) = queue.pop_front() {
        if d >= depth {
            continue;
        }
        for neighbor in graph.neighbors_directed(node, Direction::Outgoing) {
            if visited.insert(neighbor) {
                queue.push_back((neighbor, d + 1));
            }
        }
        for neighbor in graph.neighbors_directed(node, Direction::Incoming) {
            if visited.insert(neighbor) {
                queue.push_back((neighbor, d + 1));
            }
        }
    }

    let mut new_graph = WikiGraph::new();
    let mut old_to_new: HashMap<petgraph::graph::NodeIndex, petgraph::graph::NodeIndex> =
        HashMap::new();

    for &old_idx in &visited {
        let new_idx = new_graph.add_node(graph[old_idx].clone());
        old_to_new.insert(old_idx, new_idx);
    }

    for &old_from in &visited {
        for edge_ref in graph.edges_directed(old_from, Direction::Outgoing) {
            let old_to = edge_ref.target();
            if let (Some(&new_from), Some(&new_to)) =
                (old_to_new.get(&old_from), old_to_new.get(&old_to))
            {
                new_graph.add_edge(new_from, new_to, edge_ref.weight().clone());
            }
        }
    }

    new_graph
}
