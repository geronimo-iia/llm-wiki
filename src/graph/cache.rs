use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use petgraph_live::cache::GenerationCache;
use petgraph_live::live::GraphState;
use tantivy::Searcher;

use crate::index_manager::SpaceIndexManager;
use crate::index_schema::IndexSchema;
use crate::type_registry::SpaceTypeRegistry;

use super::build::build_graph;
use super::community::{CommunityData, CommunityStats, build_community_data};
use super::core::WikiGraph;
use super::filter::GraphFilter;

/// Graph cache abstraction — either in-memory only or snapshot-backed.
///
/// Constructed by `mount_space` based on `GraphConfig.snapshot`.
/// `NoSnapshot` preserves Phase 1 behaviour; `WithSnapshot` adds warm-start.
pub enum WikiGraphCache {
    NoSnapshot(GenerationCache<WikiGraph>),
    WithSnapshot(GraphState<WikiGraph>),
}

impl WikiGraphCache {
    /// Return the current graph, rebuilding if the generation key changed.
    pub fn get_fresh(
        &self,
        current_gen: u64,
        builder: impl FnOnce() -> anyhow::Result<WikiGraph>,
    ) -> anyhow::Result<Arc<WikiGraph>> {
        match self {
            WikiGraphCache::NoSnapshot(cache) => cache.get_or_build(current_gen, builder),
            WikiGraphCache::WithSnapshot(state) => {
                state.get_fresh().map_err(|e| anyhow::anyhow!("{e}"))
            }
        }
    }

    /// Force a full rebuild and (if snapshot-backed) persist a new snapshot.
    pub fn rebuild(
        &self,
        current_gen: u64,
        builder: impl FnOnce() -> anyhow::Result<WikiGraph>,
    ) -> anyhow::Result<Arc<WikiGraph>> {
        match self {
            WikiGraphCache::NoSnapshot(cache) => {
                cache.invalidate();
                cache.get_or_build(current_gen, builder)
            }
            WikiGraphCache::WithSnapshot(state) => {
                state.rebuild().map_err(|e| anyhow::anyhow!("{e}"))
            }
        }
    }
}

// ── Cached graph accessors ───────────────────────────────────────────────────

/// Return cached full graph, or build and cache on miss.
/// Filtered (non-default) requests bypass cache entirely.
pub fn get_or_build_graph(
    index_schema: &IndexSchema,
    type_registry: &SpaceTypeRegistry,
    index_manager: &SpaceIndexManager,
    graph_cache: &WikiGraphCache,
    searcher: &Searcher,
    filter: &GraphFilter,
) -> Result<Arc<WikiGraph>> {
    if !filter.is_default() {
        let g = build_graph(searcher, index_schema, filter, type_registry)?;
        return Ok(Arc::new(g));
    }

    // generation() increments on every reload_reader() call. last_commit() is NOT used
    // because same-commit schema-triggered rebuilds produce a new index without changing
    // the commit hash — those must also invalidate the graph cache.
    let current_gen = index_manager.generation();
    graph_cache.get_fresh(current_gen, || {
        build_graph(
            searcher,
            index_schema,
            &GraphFilter::default(),
            type_registry,
        )
    })
}

fn ensure_community_data(
    index_schema: &IndexSchema,
    type_registry: &SpaceTypeRegistry,
    index_manager: &SpaceIndexManager,
    graph_cache: &WikiGraphCache,
    community_cache: &GenerationCache<CommunityData>,
    searcher: &Searcher,
) -> Result<Arc<CommunityData>> {
    // generation() increments on every reload_reader() call. last_commit() is NOT used
    // because same-commit schema-triggered rebuilds produce a new index without changing
    // the commit hash — those must also invalidate the graph cache.
    let current_gen = index_manager.generation();
    community_cache.get_or_build(current_gen, || -> Result<CommunityData> {
        let graph = graph_cache.get_fresh(current_gen, || {
            build_graph(
                searcher,
                index_schema,
                &GraphFilter::default(),
                type_registry,
            )
        })?;
        let local_count = graph.node_indices().filter(|&i| !graph[i].external).count();
        let (stats_opt, map_opt) = build_community_data(&graph, 0)?;
        let stats = stats_opt.unwrap_or(CommunityStats {
            count: 0,
            largest: 0,
            smallest: 0,
        });
        let map = map_opt.unwrap_or_default();
        Ok(CommunityData {
            local_count,
            map: Arc::new(map),
            stats,
        })
    })
}

/// Return cached community map, or None if graph is below `min_nodes` threshold.
///
/// Hot path (both caches warm): community_cache hits immediately — graph_cache not touched.
/// Cold path (miss): graph built and cached first, community built and cached inside closure.
pub fn get_cached_community_map(
    index_schema: &IndexSchema,
    type_registry: &SpaceTypeRegistry,
    index_manager: &SpaceIndexManager,
    graph_cache: &WikiGraphCache,
    community_cache: &GenerationCache<CommunityData>,
    searcher: &Searcher,
    min_nodes: usize,
) -> Result<Option<Arc<HashMap<String, usize>>>> {
    let community = ensure_community_data(
        index_schema,
        type_registry,
        index_manager,
        graph_cache,
        community_cache,
        searcher,
    )?;
    if community.local_count < min_nodes {
        return Ok(None);
    }
    Ok(Some(Arc::clone(&community.map)))
}

/// Return cached CommunityStats, or None if graph is below threshold.
///
/// Hot path: community_cache hits immediately — graph_cache not touched.
pub fn get_cached_community_stats(
    index_schema: &IndexSchema,
    type_registry: &SpaceTypeRegistry,
    index_manager: &SpaceIndexManager,
    graph_cache: &WikiGraphCache,
    community_cache: &GenerationCache<CommunityData>,
    searcher: &Searcher,
    min_nodes: usize,
) -> Result<Option<CommunityStats>> {
    let community = ensure_community_data(
        index_schema,
        type_registry,
        index_manager,
        graph_cache,
        community_cache,
        searcher,
    )?;
    if community.local_count < min_nodes {
        return Ok(None);
    }
    Ok(Some(community.stats.clone()))
}
