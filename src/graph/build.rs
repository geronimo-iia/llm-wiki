use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use petgraph::graph::NodeIndex;
use tantivy::Searcher;
use tantivy::collector::TopDocs;
use tantivy::query::AllQuery;
use tantivy::schema::Value;

use crate::index_schema::IndexSchema;
use crate::links::ParsedLink;
use crate::type_registry::SpaceTypeRegistry;

use super::core::{LabeledEdge, PageNode, WikiGraph, endpoints};
use super::filter::GraphFilter;
use super::render::subgraph;

// ── build_graph ───────────────────────────────────────────────────────────────

/// Build the concept graph from the tantivy index. No file I/O.
/// Edge relations come from `x-graph-edges` declarations in the type registry.
/// Body `[[wikilinks]]` get a generic `links-to` relation.
pub fn build_graph(
    searcher: &Searcher,
    is: &IndexSchema,
    filter: &GraphFilter,
    registry: &SpaceTypeRegistry,
) -> Result<WikiGraph> {
    let f_slug = is.field("slug");
    let f_title = is.field("title");
    let f_type = is.field("type");
    let f_body_links = is.field("body_links");

    let top_docs = searcher.search(
        &AllQuery,
        &TopDocs::with_limit(filter.max_pages).order_by_score(),
    )?;

    if top_docs.len() >= filter.max_pages {
        tracing::warn!(
            count = top_docs.len(),
            limit = filter.max_pages,
            "graph: TopDocs limit reached — index has ≥{} pages; graph may be silently truncated",
            filter.max_pages
        );
    }

    let mut graph = WikiGraph::new();

    struct DocInfo {
        slug: String,
        page_type: String,
        body_links: Vec<String>,
        edge_fields: Vec<(String, Vec<String>)>, // (field_name, target_slugs)
    }
    let mut all_docs: Vec<DocInfo> = Vec::new();

    // First pass: create nodes and collect edge data
    for (_score, doc_addr) in &top_docs {
        let doc: tantivy::TantivyDocument = searcher.doc(*doc_addr)?;

        let slug = doc
            .get_first(f_slug)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let title = doc
            .get_first(f_title)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let page_type = doc
            .get_first(f_type)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        if !filter.types.is_empty() && !filter.types.contains(&page_type) {
            continue;
        }

        let node = PageNode {
            slug: slug.clone(),
            title,
            r#type: page_type.clone(),
            external: false,
        };
        graph.add_node(node);

        // Read body wiki-links
        let body_links: Vec<String> = doc
            .get_all(f_body_links)
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect();

        // Read declared edge fields from the index
        let mut edge_fields = Vec::new();
        for decl in registry.edges(&page_type) {
            if let Some(field_handle) = is.try_field(&decl.field) {
                let targets: Vec<String> = doc
                    .get_all(field_handle)
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect();
                if !targets.is_empty() {
                    edge_fields.push((decl.field.clone(), targets));
                }
            }
        }

        all_docs.push(DocInfo {
            slug,
            page_type,
            body_links,
            edge_fields,
        });
    }

    // Second pass: add edges
    for doc_info in &all_docs {
        let from_idx = match graph.node_for_slug(&doc_info.slug) {
            Some(idx) => idx,
            None => continue,
        };

        // Declared edges (from x-graph-edges)
        let edge_decls = registry.edges(&doc_info.page_type);
        for (field_name, targets) in &doc_info.edge_fields {
            let relation = edge_decls
                .iter()
                .find(|d| d.field == *field_name)
                .map(|d| d.relation.as_str())
                .unwrap_or("links-to");

            if filter.relation.is_some() && filter.relation.as_deref() != Some(relation) {
                continue;
            }

            for target in targets {
                let to_idx = resolve_or_external(target, &mut graph);
                if let Some(to_idx) = to_idx
                    && from_idx != to_idx
                {
                    graph.add_edge(
                        from_idx,
                        to_idx,
                        LabeledEdge {
                            relation: relation.to_string(),
                        },
                    );
                }
            }
        }

        // Body wiki-links → "links-to"
        if filter.relation.is_none() || filter.relation.as_deref() == Some("links-to") {
            for target in &doc_info.body_links {
                let to_idx = resolve_or_external(target, &mut graph);
                if let Some(to_idx) = to_idx
                    && from_idx != to_idx
                {
                    graph.add_edge(
                        from_idx,
                        to_idx,
                        LabeledEdge {
                            relation: "links-to".into(),
                        },
                    );
                }
            }
        }
    }

    // Apply root + depth filter
    if let Some(ref root_slug) = filter.root {
        return Ok(subgraph(&graph, root_slug, filter.depth.unwrap_or(3)));
    }

    Ok(graph)
}

// ── helpers ───────────────────────────────────────────────────────────────────

/// Resolve a target slug to a node index. If the target is a `wiki://` URI,
/// insert an external placeholder node on demand. Returns `None` only for
/// plain local slugs that don't exist in the index.
fn resolve_or_external(target: &str, graph: &mut WikiGraph) -> Option<NodeIndex> {
    if target.starts_with("wiki://") {
        if let Some(idx) = graph.node_for_slug(target) {
            return Some(idx);
        }
        // slug = full URI so slug_to_node key matches node_for_slug(target) above.
        // build_graph_cross_wiki uses node.title (not node.slug) for external resolution,
        // so changing slug from the parsed short form to the full URI is safe.
        let idx = graph.add_node(PageNode {
            slug: target.to_string(),
            title: target.to_string(),
            r#type: "external".to_string(),
            external: true,
        });
        Some(idx)
    } else {
        graph.node_for_slug(target)
    }
}

// ── build_graph_cross_wiki ────────────────────────────────────────────────────

/// Build a unified graph merging all provided wikis. Cross-wiki edges that
/// were external placeholders in single-wiki graphs become resolved connections
/// when both endpoint wikis are present in `wikis`.
pub fn build_graph_cross_wiki(
    wikis: &[(&str, &Searcher, &IndexSchema, &SpaceTypeRegistry)],
    filter: &GraphFilter,
) -> Result<WikiGraph> {
    // Build per-wiki graphs and merge into one, prefixing slugs with wiki name
    let mut merged = WikiGraph::new();
    // Map from "wikiname/slug" -> NodeIndex in merged graph
    let mut global_idx: HashMap<String, NodeIndex> = HashMap::new();

    // Build per-wiki graphs once; reuse in both passes.
    let per_wiki: Vec<(&str, WikiGraph)> = wikis
        .iter()
        .map(|(wiki_name, searcher, is, registry)| {
            build_graph(searcher, is, filter, registry).map(|g| (*wiki_name, g))
        })
        .collect::<Result<_>>()?;

    // First: add all local (non-external) nodes from each wiki
    for (wiki_name, g) in &per_wiki {
        for idx in g.node_indices() {
            let node = &g[idx];
            if node.external {
                continue; // will re-resolve below
            }
            let key = format!("{wiki_name}/{}", node.slug);
            let new_idx = merged.add_node(PageNode {
                slug: key.clone(),
                title: node.title.clone(),
                r#type: node.r#type.clone(),
                external: false,
            });
            global_idx.insert(key, new_idx);
        }
    }

    // Second: add edges, re-resolving cross-wiki targets
    for (wiki_name, g) in &per_wiki {
        for edge_idx in g.edge_indices() {
            // SAFETY: edge index comes from edge_indices() on the same graph; always valid.
            let (from, to) = endpoints(g, edge_idx);
            let from_node = &g[from];
            let to_node = &g[to];

            let from_key = format!("{wiki_name}/{}", from_node.slug);
            let from_merged = match global_idx.get(&from_key) {
                Some(&i) => i,
                None => continue,
            };

            // to_node is external if it has external=true; its title is the wiki:// URI
            let to_key = if to_node.external {
                // title was set to "wiki://otherwiki/slug"
                if let ParsedLink::CrossWiki { wiki, slug } = ParsedLink::parse(&to_node.title) {
                    format!("{wiki}/{slug}")
                } else {
                    continue;
                }
            } else {
                format!("{wiki_name}/{}", to_node.slug)
            };

            let to_merged = match global_idx.get(&to_key) {
                Some(&i) => i,
                None => {
                    // target wiki not mounted — keep as external placeholder
                    *global_idx.entry(to_key.clone()).or_insert_with(|| {
                        merged.add_node(PageNode {
                            slug: to_key.clone(),
                            title: to_node.title.clone(),
                            r#type: "external".to_string(),
                            external: true,
                        })
                    })
                }
            };

            if from_merged != to_merged {
                merged.add_edge(
                    from_merged,
                    to_merged,
                    LabeledEdge {
                        relation: g[edge_idx].relation.clone(),
                    },
                );
            }
        }
    }

    Ok(merged)
}

// ── merge_cached_graphs ──────────────────────────────────────────────────────

/// Merge pre-built per-space graphs into a single cross-wiki graph.
/// Accepts `Arc<WikiGraph>` inputs (from cache) instead of building from index.
/// Matches the slug-prefixing and external-node resolution of `build_graph_cross_wiki`.
///
/// # Precondition
/// Each `Arc<WikiGraph>` in `wikis` should have been built with the same `filter`.
/// The relation and type filters are re-applied here as a safety gate, but if the
/// cached graph was built without a filter, this function is the only gate.
///
/// `filter.root` and `filter.depth` are NOT re-applied — `get_or_build_graph` only
/// caches the full unfiltered graph (it bypasses cache for non-default filters), so
/// subgraph traversal from a root must be done by the caller after merging.
/// In `ops/graph.rs`, the cross-wiki path always calls `get_or_build_graph` with
/// `is_default()` filter, so this precondition holds in practice.
pub fn merge_cached_graphs(
    wikis: &[(&str, Arc<WikiGraph>)],
    filter: &GraphFilter,
) -> Result<WikiGraph> {
    let mut merged = WikiGraph::new();
    let mut global_idx: HashMap<String, NodeIndex> = HashMap::new();

    // First pass: add all local (non-external) nodes with "wikiname/slug" keys
    for (wiki_name, graph) in wikis {
        for idx in graph.node_indices() {
            let node = &graph[idx];
            if node.external {
                continue;
            }
            // Type filter re-applied here — matches build_graph_cross_wiki's first-pass filter.
            // Precondition: input graphs should have been built with matching filter.
            if !filter.types.is_empty() && !filter.types.contains(&node.r#type) {
                continue;
            }
            let key = format!("{wiki_name}/{}", node.slug);
            let new_idx = merged.add_node(PageNode {
                slug: key.clone(),
                title: node.title.clone(),
                r#type: node.r#type.clone(),
                external: false,
            });
            global_idx.insert(key, new_idx);
        }
    }

    // Second pass: add edges, re-resolving cross-wiki external nodes
    for (wiki_name, graph) in wikis {
        for edge_idx in graph.edge_indices() {
            // SAFETY: edge index comes from edge_indices() on the same graph; always valid.
            let (from, to) = endpoints(graph, edge_idx);
            let from_node = &graph[from];
            let to_node = &graph[to];

            if from_node.external {
                continue;
            }

            // Relation filter re-applied here. If graphs were built without this filter,
            // this is the only gate — see precondition in doc comment.
            let relation = graph[edge_idx].relation.clone();
            if let Some(ref rel_filter) = filter.relation
                && &relation != rel_filter
            {
                continue;
            }

            let from_key = format!("{wiki_name}/{}", from_node.slug);
            let from_merged = match global_idx.get(&from_key) {
                Some(&i) => i,
                None => continue,
            };

            // Resolve destination: external nodes have title = "wiki://otherwiki/slug"
            let to_key = if to_node.external {
                if let ParsedLink::CrossWiki { wiki, slug } = ParsedLink::parse(&to_node.title) {
                    format!("{wiki}/{slug}")
                } else {
                    continue;
                }
            } else {
                format!("{wiki_name}/{}", to_node.slug)
            };

            let to_merged = match global_idx.get(&to_key) {
                Some(&i) => i,
                None => {
                    // Target wiki not mounted — keep as external placeholder
                    *global_idx.entry(to_key.clone()).or_insert_with(|| {
                        merged.add_node(PageNode {
                            slug: to_key.clone(),
                            title: to_node.title.clone(),
                            r#type: "external".to_string(),
                            external: true,
                        })
                    })
                }
            };

            if from_merged != to_merged {
                merged.add_edge(from_merged, to_merged, LabeledEdge { relation });
            }
        }
    }

    Ok(merged)
}
