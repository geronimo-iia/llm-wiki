use anyhow::{Result, bail};

use crate::engine::EngineState;
use crate::search;

/// Parameters for the `search` operation.
pub struct SearchParams<'a> {
    /// Full-text query string.
    pub query: &'a str,
    /// Restrict results to this frontmatter type.
    pub type_filter: Option<&'a str>,
    /// When true, omit body excerpts from results.
    pub no_excerpt: bool,
    /// Maximum number of results to return.
    pub top_k: Option<usize>,
    /// When true, include section index pages in results.
    pub include_sections: bool,
    /// When true, search across all mounted wikis.
    pub cross_wiki: bool,
    /// Optional frontmatter status filter.
    pub status: Option<&'a str>,
    /// Tag filter list; empty = no filter.
    pub tags: Vec<String>,
    /// Tag match mode: "and" (default) | "or".
    pub tags_mode: Option<&'a str>,
    /// Minimum confidence threshold.
    pub min_confidence: Option<f64>,
}

fn parse_tags_mode(tags_mode: Option<&str>) -> Result<search::TagsMode> {
    match tags_mode {
        None | Some("and") => Ok(search::TagsMode::And),
        Some("or") => Ok(search::TagsMode::Or),
        Some(other) => bail!("invalid tags_mode '{other}': expected 'and' or 'or'"),
    }
}

/// Run a BM25 search against the wiki index.
pub fn search(
    engine: &EngineState,
    wiki_name: &str,
    params: &SearchParams<'_>,
) -> Result<search::SearchResult> {
    let space = engine.space(wiki_name)?;
    let resolved = space.resolved_config();

    let tags_mode = parse_tags_mode(params.tags_mode)?;

    let opts = search::SearchOptions {
        no_excerpt: params.no_excerpt,
        include_sections: params.include_sections,
        top_k: params
            .top_k
            .unwrap_or(resolved.defaults.search_top_k as usize),
        r#type: params.type_filter.map(|s| s.to_string()),
        facets_top_tags: resolved.defaults.facets_top_tags as usize,
        search_config: resolved.search.clone(),
        status: params.status.map(|s| s.to_string()),
        tags: params.tags.clone(),
        tags_mode,
        min_confidence: params.min_confidence,
    };

    if params.cross_wiki {
        let mut wikis = Vec::new();
        for s in engine.spaces.values() {
            let searcher = s.index_manager.searcher()?;
            wikis.push((s.name.clone(), searcher, &s.index_schema));
        }
        return search::search_all(params.query, &opts, &wikis);
    }

    let searcher = space.index_manager.searcher()?;
    search::search(
        params.query,
        &opts,
        &searcher,
        wiki_name,
        &space.index_schema,
    )
}

/// Parameters for the `list` operation.
pub struct ListParams<'a> {
    /// Restrict results to this frontmatter type.
    pub type_filter: Option<&'a str>,
    /// Optional frontmatter status filter.
    pub status: Option<&'a str>,
    /// Tag filter list; empty = no filter.
    pub tags: Vec<String>,
    /// Tag match mode: "and" (default) | "or".
    pub tags_mode: Option<&'a str>,
    /// Minimum confidence threshold.
    pub min_confidence: Option<f64>,
    /// Sort field: "slug" (default) | "confidence" | "status".
    pub sort: Option<&'a str>,
    /// Sort direction: "asc" (default) | "desc".
    pub order: Option<&'a str>,
    /// 1-based page number.
    pub page: usize,
    /// Items per page; None = use config default.
    pub page_size: Option<usize>,
}

/// Return a paginated listing of wiki pages with optional type/status/tags/sort filters.
pub fn list(
    engine: &EngineState,
    wiki_name: &str,
    params: &ListParams<'_>,
) -> Result<search::PageList> {
    let space = engine.space(wiki_name)?;
    let resolved = space.resolved_config();

    let tags_mode = parse_tags_mode(params.tags_mode)?;
    let sort = match params.sort {
        None | Some("slug") => search::SortField::Slug,
        Some("confidence") => search::SortField::Confidence,
        Some("status") => search::SortField::Status,
        Some(other) => bail!("invalid sort '{other}': expected 'slug', 'confidence', or 'status'"),
    };
    let order = match params.order {
        None | Some("asc") => search::SortOrder::Asc,
        Some("desc") => search::SortOrder::Desc,
        Some(other) => bail!("invalid order '{other}': expected 'asc' or 'desc'"),
    };

    let opts = search::ListOptions {
        r#type: params.type_filter.map(|s| s.to_string()),
        status: params.status.map(|s| s.to_string()),
        page: params.page,
        page_size: params
            .page_size
            .unwrap_or(resolved.defaults.list_page_size as usize),
        facets_top_tags: resolved.defaults.facets_top_tags as usize,
        tags: params.tags.clone(),
        tags_mode,
        min_confidence: params.min_confidence,
        sort,
        order,
    };
    let searcher = space.index_manager.searcher()?;
    search::list(&opts, &searcher, wiki_name, &space.index_schema)
}
