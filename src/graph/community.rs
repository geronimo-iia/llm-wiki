use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;
use petgraph::graph::NodeIndex;
use serde::{Deserialize, Serialize};

use super::core::{WikiGraph, endpoints};

// ── Community detection (Louvain) ─────────────────────────────────────────────

/// Louvain community detection results for a wiki graph.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommunityStats {
    /// Number of distinct clusters found.
    pub count: usize,
    /// Size (node count) of the largest cluster.
    pub largest: usize,
    /// Size (node count) of the smallest cluster.
    pub smallest: usize,
}

pub(super) type CommunityPair = (Option<CommunityStats>, Option<HashMap<String, usize>>);

/// Cached community detection results for a space.
pub struct CommunityData {
    /// Number of local (non-external) nodes in the graph at cache time.
    pub local_count: usize,
    /// Slug → community id map.
    pub map: Arc<HashMap<String, usize>>,
    /// Aggregated Louvain stats.
    pub stats: CommunityStats,
}

/// Build undirected adjacency by symmetrizing the directed graph. External nodes excluded.
fn build_adjacency(graph: &WikiGraph) -> HashMap<NodeIndex, HashSet<NodeIndex>> {
    let mut adj: HashMap<NodeIndex, HashSet<NodeIndex>> = HashMap::new();
    for idx in graph.node_indices() {
        if !graph[idx].external {
            adj.entry(idx).or_default();
        }
    }
    for edge in graph.edge_indices() {
        // SAFETY: edge index comes from edge_indices() on the same graph; always valid.
        let (a, b) = endpoints(graph, edge);
        if graph[a].external || graph[b].external {
            continue;
        }
        adj.entry(a).or_default().insert(b);
        adj.entry(b).or_default().insert(a);
    }
    adj
}

/// Louvain phase 1: greedy modularity optimisation — each node moves to the neighboring
/// community with the highest modularity gain, applied immediately (in-place).
///
/// Repeats until no node moves in a full pass, capped at `n × 10` passes to prevent
/// oscillation: mid-pass moves alter `sigma_tot` for later nodes, which can cause
/// them to swap back, creating a cycle that never terminates on small or cyclic graphs.
///
/// Returns `true` if any move occurred.
pub(super) fn louvain_phase1(
    adj: &HashMap<NodeIndex, HashSet<NodeIndex>>,
    community: &mut HashMap<NodeIndex, usize>,
    degrees: &HashMap<NodeIndex, usize>,
    m: usize,
) -> Result<bool> {
    if m == 0 {
        return Ok(false);
    }
    debug_assert!(
        community.len() == adj.len(),
        "community map must contain exactly the same nodes as the adjacency map"
    );
    let m_f = m as f64;

    let mut sorted_nodes: Vec<NodeIndex> = adj.keys().copied().collect();
    // Sort by slug for determinism — we need the graph ref here; use NodeIndex raw id as proxy
    // (caller guarantees deterministic ordering via node insertion order from sorted-slug pass)
    sorted_nodes.sort_by_key(|n| n.index());

    let mut moved = false;
    let max_passes = sorted_nodes.len().max(10) * 10;
    let mut pass = 0;
    // Hoisted outside the loop so the heap allocation is reused across passes.
    let mut sigma_tot: HashMap<usize, f64> = HashMap::new();

    loop {
        if pass >= max_passes {
            tracing::warn!(
                passes = pass,
                nodes = sorted_nodes.len(),
                "Louvain phase1 hit max_passes limit — possible oscillation on large graph"
            );
            break;
        }
        pass += 1;
        let mut any_move = false;

        // Precompute sigma_tot once per pass — O(N) instead of O(N) per node.
        // sigma_tot[c] = sum of degrees of all nodes currently in community c.
        // Incremental updates keep it accurate after each move within the pass.
        sigma_tot.clear();
        for (&n2, &c2) in community.iter() {
            let d = *degrees.get(&n2).unwrap_or(&0) as f64;
            *sigma_tot.entry(c2).or_default() += d;
        }

        for &node in &sorted_nodes {
            let current_c = *community.get(&node).ok_or_else(|| {
                anyhow::anyhow!("Louvain: node {:?} absent from community map", node)
            })?;
            let k_i = *degrees.get(&node).unwrap_or(&0) as f64;

            // Gather neighboring communities and k_i_in for each
            let mut neighbor_c_edges: HashMap<usize, usize> = HashMap::new();
            for &nb in adj.get(&node).into_iter().flatten() {
                let nb_c = *community.get(&nb).ok_or_else(|| {
                    anyhow::anyhow!("Louvain: neighbour {:?} absent from community map", nb)
                })?;
                *neighbor_c_edges.entry(nb_c).or_default() += 1;
            }

            // Full ΔQ: gain of joining c minus cost of leaving current_c.
            // Using the full formula guarantees modularity strictly increases on
            // every accepted move, preventing oscillation and ensuring convergence.
            let k_i_in_current = *neighbor_c_edges.get(&current_c).unwrap_or(&0) as f64;
            // sigma_tot[current_c] includes node itself; remove it for leave cost.
            let sigma_s_minus_i = sigma_tot.get(&current_c).unwrap_or(&0.0) - k_i;
            let leave_gain = k_i_in_current / m_f - sigma_s_minus_i * k_i / (2.0 * m_f * m_f);

            // Find best community
            let mut best_c = current_c;
            let mut best_gain = 0.0_f64;

            for (&c, &k_i_in) in &neighbor_c_edges {
                if c == current_c {
                    continue;
                }
                let st = *sigma_tot.get(&c).unwrap_or(&0.0);
                let join_gain = (k_i_in as f64) / m_f - st * k_i / (2.0 * m_f * m_f);
                let gain = join_gain - leave_gain;
                if gain > best_gain {
                    best_gain = gain;
                    best_c = c;
                }
            }

            if best_c != current_c {
                community.insert(node, best_c);
                any_move = true;
                moved = true;
                // Incremental update: node leaves current_c, joins best_c.
                *sigma_tot.entry(current_c).or_default() -= k_i;
                *sigma_tot.entry(best_c).or_default() += k_i;
            }
        }
        if !any_move {
            break;
        }
    }
    Ok(moved)
}

/// Run Louvain community detection on `graph`. Returns `None` when local node count < `min_nodes`.
/// Delegates to `build_community_data` — see its doc for algorithm details.
pub fn compute_communities(graph: &WikiGraph, min_nodes: usize) -> Result<Option<CommunityStats>> {
    Ok(build_community_data(graph, min_nodes)?.0)
}

/// Returns slug → community id map, or `None` when below threshold.
/// Delegates to `build_community_data` — shares the same Louvain run as `compute_communities`.
pub fn node_community_map(
    graph: &WikiGraph,
    min_nodes: usize,
) -> Result<Option<HashMap<String, usize>>> {
    Ok(build_community_data(graph, min_nodes)?.1)
}

// ── build_community_data ─────────────────────────────────────────────────────

/// Run Louvain once and return both community outputs.
/// Returns `(None, None)` when local node count < `min_nodes` (pass 0 to always run).
pub(super) fn build_community_data(graph: &WikiGraph, min_nodes: usize) -> Result<CommunityPair> {
    let local_nodes: Vec<NodeIndex> = {
        let mut v: Vec<NodeIndex> = graph
            .node_indices()
            .filter(|&idx| !graph[idx].external)
            .collect();
        v.sort_by(|&a, &b| graph[a].slug.cmp(&graph[b].slug));
        v
    };

    if local_nodes.len() < min_nodes {
        return Ok((None, None));
    }

    let adj = build_adjacency(graph);
    let degrees: HashMap<NodeIndex, usize> =
        local_nodes.iter().map(|&n| (n, adj[&n].len())).collect();
    let m: usize = adj.values().map(|s| s.len()).sum::<usize>() / 2;

    let mut community: HashMap<NodeIndex, usize> = local_nodes
        .iter()
        .enumerate()
        .map(|(i, &n)| (n, i))
        .collect();

    louvain_phase1(&adj, &mut community, &degrees, m)?;

    // Normalize community ids to contiguous 0..k
    let mut id_remap: HashMap<usize, usize> = HashMap::new();
    let mut next_id = 0usize;
    for &n in &local_nodes {
        let c = *community
            .get(&n)
            .ok_or_else(|| anyhow::anyhow!("Louvain: node {:?} absent after phase1", n))?;
        id_remap.entry(c).or_insert_with(|| {
            let id = next_id;
            next_id += 1;
            id
        });
    }
    for val in community.values_mut() {
        *val = *id_remap
            .get(val)
            .ok_or_else(|| anyhow::anyhow!("Louvain: community id {:?} absent from remap", val))?;
    }

    // Build community_map
    let community_map: HashMap<String, usize> = local_nodes
        .iter()
        .map(|&n| (graph[n].slug.clone(), community[&n]))
        .collect();

    // Build community_stats (mirrors compute_communities logic)
    let count = next_id;
    let mut sizes: HashMap<usize, usize> = HashMap::new();
    for &c in community.values() {
        *sizes.entry(c).or_default() += 1;
    }
    let largest = sizes.values().copied().max().unwrap_or(0);
    let smallest = sizes.values().copied().min().unwrap_or(0);
    let stats = CommunityStats {
        count,
        largest,
        smallest,
    };

    Ok((Some(stats), Some(community_map)))
}
