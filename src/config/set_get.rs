use anyhow::Result;

use super::composite::{GlobalConfig, ResolvedConfig, WikiConfig};
use super::kinds::{GraphFormat, OutputFormat, PageMode, Tokenizer, TypeStrictness};
use super::sections::{
    Defaults, GraphConfig, HistoryConfig, IngestConfig, ReadConfig, SearchConfig, SuggestConfig,
    ValidationConfig,
};

/// Set a dot-notation config key on a `GlobalConfig` in place. Errors on unknown keys.
pub fn set_global_config_value(global: &mut GlobalConfig, key: &str, value: &str) -> Result<()> {
    match key {
        "global.default_wiki" => global.global.default_wiki = value.into(),
        "defaults.search_top_k" => global.defaults.search_top_k = value.parse()?,
        "defaults.search_excerpt" => global.defaults.search_excerpt = value.parse()?,
        "defaults.search_sections" => global.defaults.search_sections = value.parse()?,
        "defaults.page_mode" => {
            global.defaults.page_mode = value.parse::<PageMode>().map_err(anyhow::Error::msg)?
        }
        "defaults.list_page_size" => global.defaults.list_page_size = value.parse()?,
        "defaults.output_format" => {
            global.defaults.output_format =
                value.parse::<OutputFormat>().map_err(anyhow::Error::msg)?
        }
        "defaults.facets_top_tags" => global.defaults.facets_top_tags = value.parse()?,
        "defaults.max_content_bytes" => global.defaults.max_content_bytes = value.parse()?,
        "read.no_frontmatter" => global.read.no_frontmatter = value.parse()?,
        "index.auto_rebuild" => global.index.auto_rebuild = value.parse()?,
        "index.auto_recovery" => global.index.auto_recovery = value.parse()?,
        "index.memory_budget_mb" => global.index.memory_budget_mb = value.parse()?,
        "index.tokenizer" => {
            global.index.tokenizer = value.parse::<Tokenizer>().map_err(anyhow::Error::msg)?
        }
        "graph.format" => {
            global.graph.format = value.parse::<GraphFormat>().map_err(anyhow::Error::msg)?
        }
        "graph.depth" => global.graph.depth = value.parse()?,
        "graph.output" => global.graph.output = value.into(),
        "graph.snapshot" => global.graph.snapshot = value.parse()?,
        "graph.snapshot_keep" => global.graph.snapshot_keep = value.parse()?,
        "graph.snapshot_format" => global.graph.snapshot_format = value.into(),
        "graph.structural_algorithms" => global.graph.structural_algorithms = value.parse()?,
        "graph.max_nodes_for_diameter" => global.graph.max_nodes_for_diameter = value.parse()?,
        "serve.http" => global.serve.http = value.parse()?,
        "serve.http_port" => global.serve.http_port = value.parse()?,
        "serve.http_allowed_hosts" => {
            global.serve.http_allowed_hosts =
                value.split(',').map(|s| s.trim().to_string()).collect();
        }
        "serve.acp" => global.serve.acp = value.parse()?,
        "serve.max_restarts" => global.serve.max_restarts = value.parse()?,
        "serve.restart_backoff" => global.serve.restart_backoff = value.parse()?,
        "serve.heartbeat_secs" => global.serve.heartbeat_secs = value.parse()?,
        "serve.acp_max_sessions" => global.serve.acp_max_sessions = value.parse()?,
        "serve.mcp_max_param_len" => global.serve.mcp_max_param_len = value.parse()?,
        "ingest.auto_commit" => global.ingest.auto_commit = value.parse()?,
        "history.follow" => global.history.follow = value.parse()?,
        "history.default_limit" => global.history.default_limit = value.parse()?,
        "suggest.default_limit" => global.suggest.default_limit = value.parse()?,
        "suggest.min_score" => global.suggest.min_score = value.parse()?,
        "suggest.graph_neighbor_score" => global.suggest.graph_neighbor_score = value.parse()?,
        "suggest.bm25_weight" => global.suggest.bm25_weight = value.parse()?,
        "suggest.community_peer_score" => global.suggest.community_peer_score = value.parse()?,
        "validation.type_strictness" => {
            global.validation.type_strictness = value
                .parse::<TypeStrictness>()
                .map_err(anyhow::Error::msg)?
        }
        "logging.log_path" => global.logging.log_path = value.into(),
        "logging.log_rotation" => {
            check_enum(key, value, &["daily", "hourly", "never"])?;
            global.logging.log_rotation = value.into();
        }
        "logging.log_max_files" => global.logging.log_max_files = value.parse()?,
        "logging.log_format" => {
            check_enum(key, value, &["text", "json"])?;
            global.logging.log_format = value.into();
        }
        "watch.debounce_ms" => global.watch.debounce_ms = value.parse()?,
        _ => {
            if let Some(status_key) = search_status_key(key) {
                global
                    .search
                    .status
                    .insert(status_key.to_string(), value.parse()?);
            } else {
                anyhow::bail!("unknown key: {key}");
            }
        }
    }
    Ok(())
}

fn check_enum(key: &str, value: &str, allowed: &[&str]) -> Result<()> {
    if !allowed.contains(&value) {
        anyhow::bail!(
            "invalid value {:?} for {key}; allowed: {}",
            value,
            allowed.join(", ")
        );
    }
    Ok(())
}

/// Return the `<status>` map key for a `search.status.<status>` dot key, if any.
fn search_status_key(key: &str) -> Option<&str> {
    key.strip_prefix("search.status.").filter(|k| !k.is_empty())
}

/// Read a dot-notation config key from `ResolvedConfig`/`GlobalConfig`. Returns `"unknown key"` for unrecognized keys.
pub fn get_config_value(resolved: &ResolvedConfig, global: &GlobalConfig, key: &str) -> String {
    match key {
        "global.default_wiki" => global.global.default_wiki.clone(),
        "defaults.search_top_k" => resolved.defaults.search_top_k.to_string(),
        "defaults.search_excerpt" => resolved.defaults.search_excerpt.to_string(),
        "defaults.search_sections" => resolved.defaults.search_sections.to_string(),
        "defaults.page_mode" => resolved.defaults.page_mode.to_string(),
        "defaults.list_page_size" => resolved.defaults.list_page_size.to_string(),
        "defaults.output_format" => resolved.defaults.output_format.to_string(),
        "defaults.facets_top_tags" => resolved.defaults.facets_top_tags.to_string(),
        "defaults.max_content_bytes" => resolved.defaults.max_content_bytes.to_string(),
        "read.no_frontmatter" => resolved.read.no_frontmatter.to_string(),
        "index.auto_rebuild" => global.index.auto_rebuild.to_string(),
        "index.auto_recovery" => global.index.auto_recovery.to_string(),
        "index.memory_budget_mb" => global.index.memory_budget_mb.to_string(),
        "index.tokenizer" => global.index.tokenizer.to_string(),
        "graph.format" => resolved.graph.format.to_string(),
        "graph.depth" => resolved.graph.depth.to_string(),
        "graph.output" => resolved.graph.output.clone(),
        "graph.snapshot" => resolved.graph.snapshot.to_string(),
        "graph.snapshot_keep" => resolved.graph.snapshot_keep.to_string(),
        "graph.snapshot_format" => resolved.graph.snapshot_format.clone(),
        "graph.structural_algorithms" => resolved.graph.structural_algorithms.to_string(),
        "graph.max_nodes_for_diameter" => resolved.graph.max_nodes_for_diameter.to_string(),
        "serve.http" => global.serve.http.to_string(),
        "serve.http_port" => global.serve.http_port.to_string(),
        "serve.http_allowed_hosts" => global.serve.http_allowed_hosts.join(","),
        "serve.acp" => global.serve.acp.to_string(),
        "serve.max_restarts" => global.serve.max_restarts.to_string(),
        "serve.restart_backoff" => global.serve.restart_backoff.to_string(),
        "serve.heartbeat_secs" => global.serve.heartbeat_secs.to_string(),
        "serve.acp_max_sessions" => global.serve.acp_max_sessions.to_string(),
        "serve.mcp_max_param_len" => global.serve.mcp_max_param_len.to_string(),
        "validation.type_strictness" => resolved.validation.type_strictness.to_string(),
        "logging.log_path" => global.logging.log_path.clone(),
        "logging.log_rotation" => global.logging.log_rotation.clone(),
        "logging.log_max_files" => global.logging.log_max_files.to_string(),
        "logging.log_format" => global.logging.log_format.clone(),
        "watch.debounce_ms" => global.watch.debounce_ms.to_string(),
        "ingest.auto_commit" => resolved.ingest.auto_commit.to_string(),
        "history.follow" => resolved.history.follow.to_string(),
        "history.default_limit" => resolved.history.default_limit.to_string(),
        "suggest.default_limit" => resolved.suggest.default_limit.to_string(),
        "suggest.min_score" => resolved.suggest.min_score.to_string(),
        "suggest.graph_neighbor_score" => resolved.suggest.graph_neighbor_score.to_string(),
        "suggest.bm25_weight" => resolved.suggest.bm25_weight.to_string(),
        "suggest.community_peer_score" => resolved.suggest.community_peer_score.to_string(),
        _ => match search_status_key(key).and_then(|k| resolved.search.status.get(k)) {
            Some(mult) => mult.to_string(),
            None => format!("unknown key: {key}"),
        },
    }
}

/// Set a dot-notation config key on a `WikiConfig` in place. Errors on global-only or unknown keys.
pub fn set_wiki_config_value(wiki_cfg: &mut WikiConfig, key: &str, value: &str) -> Result<()> {
    match key {
        "defaults.search_top_k" => {
            wiki_cfg
                .defaults
                .get_or_insert_with(Defaults::default)
                .search_top_k = value.parse()?;
        }
        "defaults.search_excerpt" => {
            wiki_cfg
                .defaults
                .get_or_insert_with(Defaults::default)
                .search_excerpt = value.parse()?;
        }
        "defaults.search_sections" => {
            wiki_cfg
                .defaults
                .get_or_insert_with(Defaults::default)
                .search_sections = value.parse()?;
        }
        "defaults.page_mode" => {
            wiki_cfg
                .defaults
                .get_or_insert_with(Defaults::default)
                .page_mode = value.parse::<PageMode>().map_err(anyhow::Error::msg)?;
        }
        "defaults.list_page_size" => {
            wiki_cfg
                .defaults
                .get_or_insert_with(Defaults::default)
                .list_page_size = value.parse()?;
        }
        "defaults.output_format" => {
            wiki_cfg
                .defaults
                .get_or_insert_with(Defaults::default)
                .output_format = value.parse::<OutputFormat>().map_err(anyhow::Error::msg)?;
        }
        "defaults.facets_top_tags" => {
            wiki_cfg
                .defaults
                .get_or_insert_with(Defaults::default)
                .facets_top_tags = value.parse()?;
        }
        "defaults.max_content_bytes" => {
            wiki_cfg
                .defaults
                .get_or_insert_with(Defaults::default)
                .max_content_bytes = value.parse()?;
        }
        "read.no_frontmatter" => {
            wiki_cfg
                .read
                .get_or_insert_with(ReadConfig::default)
                .no_frontmatter = value.parse()?;
        }
        "validation.type_strictness" => {
            wiki_cfg
                .validation
                .get_or_insert_with(ValidationConfig::default)
                .type_strictness = value
                .parse::<TypeStrictness>()
                .map_err(anyhow::Error::msg)?;
        }
        "ingest.auto_commit" => {
            wiki_cfg
                .ingest
                .get_or_insert_with(IngestConfig::default)
                .auto_commit = value.parse()?;
        }
        "history.follow" => {
            wiki_cfg
                .history
                .get_or_insert_with(HistoryConfig::default)
                .follow = value.parse()?;
        }
        "history.default_limit" => {
            wiki_cfg
                .history
                .get_or_insert_with(HistoryConfig::default)
                .default_limit = value.parse()?;
        }
        "suggest.default_limit" => {
            wiki_cfg
                .suggest
                .get_or_insert_with(SuggestConfig::default)
                .default_limit = value.parse()?;
        }
        "suggest.min_score" => {
            wiki_cfg
                .suggest
                .get_or_insert_with(SuggestConfig::default)
                .min_score = value.parse()?;
        }
        "suggest.graph_neighbor_score" => {
            wiki_cfg
                .suggest
                .get_or_insert_with(SuggestConfig::default)
                .graph_neighbor_score = value.parse()?;
        }
        "suggest.bm25_weight" => {
            wiki_cfg
                .suggest
                .get_or_insert_with(SuggestConfig::default)
                .bm25_weight = value.parse()?;
        }
        "suggest.community_peer_score" => {
            wiki_cfg
                .suggest
                .get_or_insert_with(SuggestConfig::default)
                .community_peer_score = value.parse()?;
        }
        "graph.format" => {
            wiki_cfg
                .graph
                .get_or_insert_with(GraphConfig::default)
                .format = value.parse::<GraphFormat>().map_err(anyhow::Error::msg)?;
        }
        "graph.depth" => {
            wiki_cfg
                .graph
                .get_or_insert_with(GraphConfig::default)
                .depth = value.parse()?;
        }
        "graph.output" => {
            wiki_cfg
                .graph
                .get_or_insert_with(GraphConfig::default)
                .output = value.into();
        }
        "graph.snapshot" => {
            wiki_cfg
                .graph
                .get_or_insert_with(GraphConfig::default)
                .snapshot = value.parse()?;
        }
        "graph.snapshot_keep" => {
            wiki_cfg
                .graph
                .get_or_insert_with(GraphConfig::default)
                .snapshot_keep = value.parse()?;
        }
        "graph.snapshot_format" => {
            wiki_cfg
                .graph
                .get_or_insert_with(GraphConfig::default)
                .snapshot_format = value.into();
        }
        "graph.structural_algorithms" => {
            wiki_cfg
                .graph
                .get_or_insert_with(GraphConfig::default)
                .structural_algorithms = value.parse()?;
        }
        "graph.max_nodes_for_diameter" => {
            wiki_cfg
                .graph
                .get_or_insert_with(GraphConfig::default)
                .max_nodes_for_diameter = value.parse()?;
        }
        "global.default_wiki"
        | "index.auto_rebuild"
        | "index.auto_recovery"
        | "index.memory_budget_mb"
        | "index.tokenizer"
        | "serve.http"
        | "serve.http_port"
        | "serve.http_allowed_hosts"
        | "serve.acp"
        | "serve.max_restarts"
        | "serve.restart_backoff"
        | "serve.heartbeat_secs"
        | "serve.acp_max_sessions"
        | "serve.mcp_max_param_len"
        | "logging.log_path"
        | "logging.log_rotation"
        | "logging.log_max_files"
        | "logging.log_format" => {
            anyhow::bail!("{key} is a global-only key \u{2014} use --global");
        }
        "watch.debounce_ms" => {
            anyhow::bail!("{key} is a global-only key \u{2014} use --global");
        }
        _ => {
            if let Some(status_key) = search_status_key(key) {
                wiki_cfg
                    .search
                    .get_or_insert_with(|| SearchConfig {
                        status: std::collections::HashMap::new(),
                    })
                    .status
                    .insert(status_key.to_string(), value.parse()?);
            } else {
                anyhow::bail!("unknown key: {key}");
            }
        }
    }
    Ok(())
}
