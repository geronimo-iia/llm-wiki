//! Configuration types, loading, and persistence for llm-wiki-engine.
//!
//! - [`GlobalConfig`] — loaded from `~/.llm-wiki/config.toml`
//! - [`WikiConfig`] — loaded from `<wiki-root>/wiki.toml`
//! - [`ResolvedConfig`] — merged view for one wiki, via [`resolve`]
//! - [`load_global`] / [`save_global`], [`load_wiki`] / [`save_wiki`] — I/O
//! - [`set_global_config_value`] / [`get_config_value`] / [`set_wiki_config_value`] — dot-key accessors

#![allow(unreachable_pub)]

mod composite;
mod io;
mod kinds;
mod resolve;
mod sections;
mod set_get;

pub use composite::{GlobalConfig, ResolvedConfig, TypeEntry, WikiConfig};
pub use io::{load_global, load_wiki, save_global, save_wiki};
pub use kinds::{GraphFormat, OutputFormat, PageMode, Tokenizer, TypeStrictness};
pub use resolve::resolve;
pub use sections::{
    CustomPattern, Defaults, GlobalSection, GraphConfig, HistoryConfig, IndexConfig, IngestConfig,
    LintConfig, LoggingConfig, ReadConfig, RedactConfig, SearchConfig, ServeConfig, SuggestConfig,
    ValidationConfig, WatchConfig, WikiEntry,
};
pub use set_get::{get_config_value, set_global_config_value, set_wiki_config_value};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ingest_config_defaults() {
        let cfg: IngestConfig = toml::from_str("").unwrap();
        assert_eq!(cfg.exclude, Vec::<String>::new());
        assert!(cfg.skip_no_frontmatter);
    }

    #[test]
    fn ingest_config_exclude_roundtrip() {
        let raw = r#"
            exclude = ["drafts/**", "generated/**"]
            skip_no_frontmatter = false
        "#;
        let cfg: IngestConfig = toml::from_str(raw).unwrap();
        assert_eq!(cfg.exclude, vec!["drafts/**", "generated/**"]);
        assert!(!cfg.skip_no_frontmatter);
    }

    #[test]
    fn default_wiki_opt_empty_is_none() {
        let s = GlobalSection::default();
        assert!(s.default_wiki_opt().is_none());
    }

    #[test]
    fn default_wiki_opt_set_is_some() {
        let s = GlobalSection {
            default_wiki: "research".to_string(),
        };
        assert_eq!(s.default_wiki_opt(), Some("research"));
    }

    #[test]
    fn config_defaults_match_serde_helpers() {
        use super::sections::*;

        let d = Defaults::default();
        assert_eq!(d.search_top_k, default_search_top_k());
        assert_eq!(d.search_excerpt, default_true());
        assert_eq!(d.page_mode, default_page_mode());
        assert_eq!(d.list_page_size, default_list_page_size());
        assert_eq!(d.output_format, default_output_format());
        assert_eq!(d.facets_top_tags, default_facets_top_tags());
        assert_eq!(d.max_content_bytes, default_max_content_bytes());

        let idx = IndexConfig::default();
        assert_eq!(idx.auto_recovery, default_true());
        assert_eq!(idx.memory_budget_mb, default_memory_budget_mb());
        assert_eq!(idx.tokenizer, default_tokenizer());

        let g = GraphConfig::default();
        assert_eq!(g.format, default_graph_format());
        assert_eq!(g.depth, default_graph_depth());
        assert_eq!(g.snapshot, default_true());
        assert_eq!(g.snapshot_keep, default_snapshot_keep());
        assert_eq!(g.snapshot_format, default_snapshot_format());
        assert_eq!(g.structural_algorithms, default_true());
        assert_eq!(
            g.min_nodes_for_communities,
            default_min_nodes_for_communities()
        );
        assert_eq!(
            g.community_suggestions_limit,
            default_community_suggestions_limit()
        );
        assert_eq!(g.max_nodes_for_diameter, default_max_nodes_for_diameter());
        assert_eq!(g.max_pages, default_max_pages());

        let srv = ServeConfig::default();
        assert_eq!(srv.http_port, default_http_port());
        assert_eq!(srv.http_allowed_hosts, default_http_allowed_hosts());
        assert_eq!(srv.max_restarts, default_max_restarts());
        assert_eq!(srv.restart_backoff, default_restart_backoff());
        assert_eq!(srv.heartbeat_secs, default_heartbeat_secs());
        assert_eq!(srv.acp_max_sessions, default_acp_max_sessions());
        assert_eq!(srv.mcp_max_param_len, default_mcp_max_param_len());

        let v = ValidationConfig::default();
        assert_eq!(v.type_strictness, default_type_strictness());

        let l = LoggingConfig::default();
        assert_eq!(l.log_rotation, default_log_rotation());
        assert_eq!(l.log_max_files, default_log_max_files());
        assert_eq!(l.log_format, default_log_format());

        let i = IngestConfig::default();
        assert_eq!(i.auto_commit, default_true());
        assert_eq!(i.skip_no_frontmatter, default_true());

        let h = HistoryConfig::default();
        assert_eq!(h.follow, default_true());
        assert_eq!(h.default_limit, default_history_limit());

        let w = WatchConfig::default();
        assert_eq!(w.debounce_ms, default_debounce_ms());

        let s = SuggestConfig::default();
        assert_eq!(s.default_limit, default_suggest_limit());
        assert_eq!(s.min_score, default_suggest_min_score());
        assert_eq!(
            s.graph_neighbor_score,
            default_suggest_graph_neighbor_score()
        );
        assert_eq!(s.bm25_weight, default_suggest_bm25_weight());
        assert_eq!(
            s.community_peer_score,
            default_suggest_community_peer_score()
        );
    }
}
