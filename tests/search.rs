use std::fs;
use std::path::Path;

use llm_wiki_engine::config::{IngestConfig, SearchConfig, Tokenizer};
use llm_wiki_engine::git;
use llm_wiki_engine::index_manager::SpaceIndexManager;
use llm_wiki_engine::index_schema::IndexSchema;
use llm_wiki_engine::search::*;
use llm_wiki_engine::space_builder;
use llm_wiki_engine::type_registry::SpaceTypeRegistry;

fn schema() -> IndexSchema {
    let (_registry, schema) = space_builder::build_space_from_embedded(&Tokenizer::EnStem).unwrap();
    schema
}

fn registry() -> SpaceTypeRegistry {
    let (registry, _schema) = space_builder::build_space_from_embedded(&Tokenizer::EnStem).unwrap();
    registry
}

fn setup_repo(dir: &Path) -> std::path::PathBuf {
    let wiki_root = dir.join("wiki");
    fs::create_dir_all(&wiki_root).unwrap();
    fs::create_dir_all(dir.join("inbox")).unwrap();
    fs::create_dir_all(dir.join("raw")).unwrap();
    git::init_repo(dir).unwrap();
    fs::write(dir.join("README.md"), "# test\n").unwrap();
    git::commit(dir, "init").unwrap();
    wiki_root
}

fn write_page(wiki_root: &Path, rel_path: &str, content: &str) {
    let path = wiki_root.join(rel_path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn concept_page(title: &str, body: &str) -> String {
    format!(
        "---\ntitle: \"{title}\"\nsummary: \"A concept\"\nstatus: active\ntype: concept\ntags:\n  - scaling\n---\n\n{body}\n"
    )
}

fn paper_page(title: &str, body: &str) -> String {
    format!(
        "---\ntitle: \"{title}\"\nsummary: \"A paper\"\nstatus: active\ntype: paper\n---\n\n{body}\n"
    )
}

fn draft_page(title: &str) -> String {
    format!("---\ntitle: \"{title}\"\nstatus: draft\ntype: concept\n---\n\nDraft content.\n")
}

fn section_page(title: &str) -> String {
    format!("---\ntitle: \"{title}\"\nstatus: active\ntype: section\n---\n\n")
}

fn build_index(dir: &Path, wiki_root: &Path) -> SpaceIndexManager {
    let index_path = dir.join("index-store");
    git::commit(dir, "index pages").unwrap();
    let mgr = SpaceIndexManager::new("test", &index_path, 50_000_000);
    mgr.rebuild(
        wiki_root,
        dir,
        &schema(),
        &registry(),
        &IngestConfig::default(),
    )
    .unwrap();
    mgr.open(&schema(), None).unwrap();
    mgr
}

// ── search ────────────────────────────────────────────────────────────────────

#[test]
fn search_returns_ranked_results() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/moe.md",
        &concept_page("Mixture of Experts", "MoE scaling"),
    );
    write_page(
        &wiki_root,
        "sources/switch.md",
        &paper_page("Switch Transformer", "MoE layers"),
    );
    write_page(
        &wiki_root,
        "concepts/attention.md",
        &concept_page("Attention", "Self-attention"),
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let results = search(
        "MoE scaling",
        &SearchOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert!(!results.results.is_empty());
    for w in results.results.windows(2) {
        assert!(w[0].score >= w[1].score);
    }
}

#[test]
fn search_type_filter() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/moe.md",
        &concept_page("MoE", "MoE scaling"),
    );
    write_page(
        &wiki_root,
        "sources/switch.md",
        &paper_page("Switch", "MoE scaling paper"),
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = SearchOptions {
        r#type: Some("paper".into()),
        ..Default::default()
    };
    let results = search("MoE scaling", &opts, &mgr.searcher().unwrap(), "test", &is).unwrap();

    assert!(!results.results.is_empty());
    for r in &results.results {
        assert_eq!(r.slug, "sources/switch");
    }
}

#[test]
fn search_excludes_sections_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(&wiki_root, "concepts/index.md", &section_page("Concepts"));
    write_page(
        &wiki_root,
        "concepts/foo.md",
        &concept_page("Foo Concepts", "about concepts"),
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let results = search(
        "Concepts",
        &SearchOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    for r in &results.results {
        assert_ne!(r.slug, "concepts");
    }
}

#[test]
fn search_no_excerpt() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(&wiki_root, "concepts/foo.md", &concept_page("Foo", "body"));

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = SearchOptions {
        no_excerpt: true,
        ..Default::default()
    };
    let results = search("Foo", &opts, &mgr.searcher().unwrap(), "test", &is).unwrap();

    assert!(!results.results.is_empty());
    assert!(results.results[0].excerpt.is_none());
}

#[test]
fn search_query_with_colon_does_not_error() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/layer.md",
        &concept_page("Layer 1", "Layer 1: base protocol for blockchain"),
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let results = search(
        "Layer 1: base protocol",
        &SearchOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    );

    assert!(
        results.is_ok(),
        "query with colon should not error: {results:?}"
    );
    assert!(!results.unwrap().results.is_empty());
}

// ── list ──────────────────────────────────────────────────────────────────────

#[test]
fn list_returns_sorted_by_slug() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(&wiki_root, "concepts/zebra.md", &concept_page("Zebra", "z"));
    write_page(&wiki_root, "concepts/alpha.md", &concept_page("Alpha", "a"));

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let result = list(
        &ListOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert_eq!(result.total, 2);
    assert_eq!(result.pages[0].slug, "concepts/alpha");
    assert_eq!(result.pages[1].slug, "concepts/zebra");
}

#[test]
fn list_type_filter() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(&wiki_root, "concepts/foo.md", &concept_page("Foo", "f"));
    write_page(&wiki_root, "sources/bar.md", &paper_page("Bar", "b"));

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = ListOptions {
        r#type: Some("concept".into()),
        ..Default::default()
    };
    let result = list(&opts, &mgr.searcher().unwrap(), "test", &is).unwrap();

    assert_eq!(result.total, 1);
    assert_eq!(result.pages[0].r#type, "concept");
}

#[test]
fn list_status_filter() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/active.md",
        &concept_page("Active", "a"),
    );
    write_page(&wiki_root, "concepts/wip.md", &draft_page("WIP"));

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = ListOptions {
        status: Some("draft".into()),
        ..Default::default()
    };
    let result = list(&opts, &mgr.searcher().unwrap(), "test", &is).unwrap();

    assert_eq!(result.total, 1);
    assert_eq!(result.pages[0].status, "draft");
}

#[test]
fn list_pagination() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    for i in 0..5 {
        write_page(
            &wiki_root,
            &format!("concepts/page-{i:02}.md"),
            &concept_page(&format!("Page {i}"), "body"),
        );
    }

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();

    let result = list(
        &ListOptions {
            page: 1,
            page_size: 2,
            ..Default::default()
        },
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();
    assert_eq!(result.total, 5);
    assert_eq!(result.pages.len(), 2);

    let result = list(
        &ListOptions {
            page: 3,
            page_size: 2,
            ..Default::default()
        },
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();
    assert_eq!(result.pages.len(), 1);
}

// ── list tags round-trip ──────────────────────────────────────────────────────

#[test]
fn list_tags_single_word() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/foo.md",
        "---\ntitle: \"Foo\"\nstatus: active\ntype: concept\ntags:\n  - rust\n---\n\nbody\n",
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let result = list(
        &ListOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert_eq!(result.pages.len(), 1);
    assert_eq!(result.pages[0].tags, vec!["rust"]);
}

#[test]
fn list_tags_multi_word() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/foo.md",
        "---\ntitle: \"Foo\"\nstatus: active\ntype: concept\ntags:\n  - machine learning\n---\n\nbody\n",
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let result = list(
        &ListOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert_eq!(result.pages.len(), 1);
    assert_eq!(
        result.pages[0].tags,
        vec!["machine learning"],
        "multi-word tag must not be split on whitespace"
    );
}

#[test]
fn list_tags_multiple() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/foo.md",
        "---\ntitle: \"Foo\"\nstatus: active\ntype: concept\ntags:\n  - machine learning\n  - nlp\n  - deep learning\n---\n\nbody\n",
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let result = list(
        &ListOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert_eq!(result.pages.len(), 1);
    let mut tags = result.pages[0].tags.clone();
    tags.sort();
    assert_eq!(tags, vec!["deep learning", "machine learning", "nlp"]);
}

#[test]
fn list_tags_facet_counts_multi_value_doc() {
    // One doc with two tags: "ml" and "nlp". Facet counts must show ml:1, nlp:1.
    // This catches a collector that reads only the first term ordinal per doc.
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/a.md",
        "---\ntitle: \"A\"\nstatus: active\ntype: concept\ntags:\n  - ml\n  - nlp\n---\n\nbody\n",
    );
    write_page(
        &wiki_root,
        "concepts/b.md",
        "---\ntitle: \"B\"\nstatus: active\ntype: concept\ntags:\n  - nlp\n---\n\nbody\n",
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let result = list(
        &ListOptions {
            facets_top_tags: 10,
            ..ListOptions::default()
        },
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert_eq!(
        result.facets.tags.get("ml").copied(),
        Some(1),
        "ml must appear in facets with count 1"
    );
    assert_eq!(
        result.facets.tags.get("nlp").copied(),
        Some(2),
        "nlp must appear in both docs — count must be 2"
    );
}

#[test]
fn list_tags_empty() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/foo.md",
        "---\ntitle: \"Foo\"\nstatus: active\ntype: concept\n---\n\nbody\n",
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let result = list(
        &ListOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert_eq!(result.pages.len(), 1);
    assert!(result.pages[0].tags.is_empty());
}

#[test]
fn list_tags_uppercase_normalized() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/foo.md",
        "---\ntitle: \"Foo\"\nstatus: active\ntype: concept\ntags:\n  - Machine Learning\n---\n\nbody\n",
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let result = list(
        &ListOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert_eq!(result.pages.len(), 1);
    assert_eq!(
        result.pages[0].tags,
        vec!["machine learning"],
        "uppercase tag must be lowercased at index time"
    );
}

#[test]
fn list_tags_mixed_case_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/foo.md",
        "---\ntitle: \"Foo\"\nstatus: active\ntype: concept\ntags:\n  - NLP\n---\n\nbody\n",
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let result = list(
        &ListOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert_eq!(result.pages.len(), 1);
    assert_eq!(
        result.pages[0].tags,
        vec!["nlp"],
        "mixed-case tag must be stored as lowercase in PageSummary"
    );
}

#[test]
fn list_tags_facet_case_insensitive() {
    // Verifies that two pages — one tagged "NLP", one tagged "nlp" — produce
    // a single facet bucket "nlp" with count 2, confirming normalization is
    // applied consistently so uppercase and lowercase variants coalesce.
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/a.md",
        "---\ntitle: \"A\"\nstatus: active\ntype: concept\ntags:\n  - nlp\n---\n\nbody\n",
    );
    write_page(
        &wiki_root,
        "concepts/b.md",
        "---\ntitle: \"B\"\nstatus: active\ntype: concept\ntags:\n  - NLP\n---\n\nbody\n",
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let result = list(
        &ListOptions {
            facets_top_tags: 10,
            ..ListOptions::default()
        },
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert_eq!(result.pages.len(), 2);
    assert_eq!(
        result.facets.tags.get("nlp").copied(),
        Some(2),
        "uppercase and lowercase 'nlp' must coalesce into one facet bucket"
    );
    assert!(
        !result.facets.tags.contains_key("NLP"),
        "uppercase variant must not appear as a separate facet bucket"
    );
}

// ── search_all ────────────────────────────────────────────────────────────────

#[test]
fn search_all_merges_wikis() {
    let dir_a = tempfile::tempdir().unwrap();
    let wiki_a = setup_repo(dir_a.path());
    write_page(&wiki_a, "concepts/moe.md", &concept_page("MoE", "MoE body"));
    let mgr_a = build_index(dir_a.path(), &wiki_a);

    let dir_b = tempfile::tempdir().unwrap();
    let wiki_b = setup_repo(dir_b.path());
    write_page(
        &wiki_b,
        "sources/switch.md",
        &paper_page("Switch", "MoE paper"),
    );
    let mgr_b = build_index(dir_b.path(), &wiki_b);

    let is = schema();
    let wikis = vec![
        ("a".into(), mgr_a.searcher().unwrap(), &is),
        ("b".into(), mgr_b.searcher().unwrap(), &is),
    ];
    let results = search_all("MoE", &SearchOptions::default(), &wikis).unwrap();

    assert!(results.results.len() >= 2);
    assert!(
        results
            .results
            .iter()
            .any(|r| r.uri.starts_with("wiki://a/"))
    );
    assert!(
        results
            .results
            .iter()
            .any(|r| r.uri.starts_with("wiki://b/"))
    );
}

#[test]
fn search_all_respects_top_k() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    for i in 0..5 {
        write_page(
            &wiki_root,
            &format!("concepts/topic-{i}.md"),
            &concept_page(&format!("Topic {i}"), "shared keyword body"),
        );
    }
    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();

    let opts = SearchOptions {
        top_k: 2,
        ..Default::default()
    };
    let wikis = vec![("test".into(), mgr.searcher().unwrap(), &is)];
    let results = search_all("keyword", &opts, &wikis).unwrap();
    assert!(results.results.len() <= 2);
}

#[test]
fn search_all_skips_missing_index() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(&wiki_root, "concepts/foo.md", &concept_page("Foo", "body"));
    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();

    // search_all with only the good wiki — bad wiki can't produce a Searcher
    let wikis = vec![("good".into(), mgr.searcher().unwrap(), &is)];
    let results = search_all("Foo", &SearchOptions::default(), &wikis).unwrap();
    assert!(!results.results.is_empty());
}

// ── ranking: status multiplier ────────────────────────────────────────────────

fn status_page(slug_name: &str, status: &str) -> String {
    format!(
        "---\ntitle: \"{slug_name}\"\nstatus: {status}\ntype: concept\n---\n\nidentical ranking body text for testing\n"
    )
}

fn confidence_page(slug_name: &str, conf: f64) -> String {
    format!(
        "---\ntitle: \"{slug_name}\"\nstatus: active\ntype: concept\nconfidence: {conf}\n---\n\nidentical ranking body text for testing\n"
    )
}

#[test]
fn search_ranking_active_above_draft_above_archived() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/archived.md",
        &status_page("Archived", "archived"),
    );
    write_page(
        &wiki_root,
        "concepts/draft.md",
        &status_page("Draft", "draft"),
    );
    write_page(
        &wiki_root,
        "concepts/active.md",
        &status_page("Active", "active"),
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let results = search(
        "identical ranking body",
        &SearchOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert_eq!(results.results.len(), 3);
    let slugs: Vec<&str> = results.results.iter().map(|r| r.slug.as_str()).collect();
    let pos_active = slugs.iter().position(|&s| s == "concepts/active").unwrap();
    let pos_draft = slugs.iter().position(|&s| s == "concepts/draft").unwrap();
    let pos_archived = slugs
        .iter()
        .position(|&s| s == "concepts/archived")
        .unwrap();
    assert!(pos_active < pos_draft, "active should rank above draft");
    assert!(pos_draft < pos_archived, "draft should rank above archived");
}

#[test]
fn search_ranking_high_confidence_above_low() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(&wiki_root, "concepts/low.md", &confidence_page("Low", 0.2));
    write_page(
        &wiki_root,
        "concepts/high.md",
        &confidence_page("High", 0.9),
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let results = search(
        "identical ranking body",
        &SearchOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert_eq!(results.results.len(), 2);
    assert_eq!(results.results[0].slug, "concepts/high");
    assert_eq!(results.results[1].slug, "concepts/low");
}

#[test]
fn search_absent_confidence_is_neutral() {
    // A page with no confidence field must NOT be down-ranked: it scores
    // the same as an equal-relevance page with explicit confidence 1.0.
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/no-confidence.md",
        "---\ntitle: \"No Confidence\"\nstatus: active\ntype: concept\n---\n\nidentical ranking body text for testing\n",
    );
    write_page(
        &wiki_root,
        "concepts/full-confidence.md",
        &confidence_page("Full", 1.0),
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let results = search(
        "identical ranking body",
        &SearchOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert_eq!(results.results.len(), 2);
    let score_absent = results
        .results
        .iter()
        .find(|r| r.slug == "concepts/no-confidence")
        .unwrap()
        .score;
    let score_full = results
        .results
        .iter()
        .find(|r| r.slug == "concepts/full-confidence")
        .unwrap()
        .score;
    assert!(
        (score_absent - score_full).abs() < 1e-5,
        "absent confidence must be neutral (1.0), not penalized; got {score_absent} vs {score_full}"
    );
    // The reported confidence for a confidence-less page is neutral 1.0
    let conf_absent = results
        .results
        .iter()
        .find(|r| r.slug == "concepts/no-confidence")
        .unwrap()
        .confidence;
    assert!((conf_absent - 1.0).abs() < f32::EPSILON);
}

#[test]
fn search_ranking_archived_high_confidence_below_active_medium() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    // archived + 1.0 = 0.3 × 1.0 = 0.3 < active + 0.5 = 1.0 × 0.5 = 0.5
    write_page(
        &wiki_root,
        "concepts/archived-high.md",
        "---\ntitle: \"Archived High\"\nstatus: archived\ntype: concept\nconfidence: 1.0\n---\n\nidentical ranking body text for testing\n",
    );
    write_page(
        &wiki_root,
        "concepts/active-mid.md",
        "---\ntitle: \"Active Mid\"\nstatus: active\ntype: concept\nconfidence: 0.5\n---\n\nidentical ranking body text for testing\n",
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let results = search(
        "identical ranking body",
        &SearchOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert_eq!(results.results.len(), 2);
    assert_eq!(results.results[0].slug, "concepts/active-mid");
}

#[test]
fn search_ranking_custom_config_zero_archived() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/archived.md",
        &status_page("Archived", "archived"),
    );
    write_page(
        &wiki_root,
        "concepts/active.md",
        &status_page("Active", "active"),
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let mut custom_status = llm_wiki_engine::config::SearchConfig::default();
    custom_status.status.insert("archived".into(), 0.0);
    let opts = SearchOptions {
        search_config: custom_status,
        ..SearchOptions::default()
    };
    let results = search(
        "identical ranking body",
        &opts,
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    // archived pages score 0 so should not appear or appear last with score 0
    let slugs: Vec<&str> = results.results.iter().map(|r| r.slug.as_str()).collect();
    let pos_active = slugs.iter().position(|&s| s == "concepts/active").unwrap();
    let pos_archived = slugs
        .iter()
        .position(|&s| s == "concepts/archived")
        .unwrap();
    assert!(pos_active < pos_archived);
}

#[test]
fn search_ranking_custom_status_mapped() {
    // active × 1.0 × 0.5 = 0.5  >  stub × 0.6 × 0.5 = 0.3
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/stub-page.md",
        "---\ntitle: \"Stub\"\nstatus: stub\ntype: concept\nconfidence: 0.5\n---\n\nidentical ranking body text for testing\n",
    );
    write_page(
        &wiki_root,
        "concepts/active-page.md",
        "---\ntitle: \"Active\"\nstatus: active\ntype: concept\nconfidence: 0.5\n---\n\nidentical ranking body text for testing\n",
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let mut custom_sc = SearchConfig::default();
    custom_sc.status.insert("stub".into(), 0.6);
    let opts = SearchOptions {
        search_config: custom_sc,
        ..SearchOptions::default()
    };
    let results = search(
        "identical ranking body",
        &opts,
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert_eq!(results.results.len(), 2);
    let slugs: Vec<&str> = results.results.iter().map(|r| r.slug.as_str()).collect();
    let pos_active = slugs
        .iter()
        .position(|&s| s == "concepts/active-page")
        .unwrap();
    let pos_stub = slugs
        .iter()
        .position(|&s| s == "concepts/stub-page")
        .unwrap();
    assert!(
        pos_active < pos_stub,
        "active (×1.0) should rank above stub (×0.6)"
    );
}

#[test]
fn search_ranking_custom_status_falls_back_to_unknown() {
    // stub has no entry in the map → uses unknown (×0.9)
    // a page with no status also uses unknown (×0.9)
    // both should produce the same multiplier and thus equal scores
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/has-stub.md",
        "---\ntitle: \"Has Stub\"\nstatus: stub\ntype: concept\nconfidence: 0.5\n---\n\nidentical ranking body text for testing\n",
    );
    write_page(
        &wiki_root,
        "concepts/no-status.md",
        "---\ntitle: \"No Status\"\ntype: concept\nconfidence: 0.5\n---\n\nidentical ranking body text for testing\n",
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    // default config: no "stub" entry — falls back to "unknown" = 0.9
    let results = search(
        "identical ranking body",
        &SearchOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert_eq!(results.results.len(), 2);
    let score_stub = results
        .results
        .iter()
        .find(|r| r.slug == "concepts/has-stub")
        .unwrap()
        .score;
    let score_no_status = results
        .results
        .iter()
        .find(|r| r.slug == "concepts/no-status")
        .unwrap()
        .score;
    // Both use unknown multiplier; scores should be equal (same body, same confidence, same multiplier)
    assert!(
        (score_stub - score_no_status).abs() < 1e-5,
        "stub (no map entry) and no-status should score the same; got {score_stub} vs {score_no_status}"
    );
}

// ── list pagination edge cases ────────────────────────────────────────────────

#[test]
fn list_page_size_zero_returns_error() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(&wiki_root, "concepts/foo.md", &concept_page("Foo", "body"));

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let result = list(
        &ListOptions {
            page_size: 0,
            ..Default::default()
        },
        &mgr.searcher().unwrap(),
        "test",
        &is,
    );
    assert!(result.is_err(), "page_size=0 must return Err, not panic");
}

#[test]
fn list_page_size_one_exact() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/solo.md",
        &concept_page("Solo", "body"),
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let result = list(
        &ListOptions {
            page: 1,
            page_size: 1,
            ..Default::default()
        },
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();
    assert_eq!(result.total, 1);
    assert_eq!(result.pages.len(), 1);
}

#[test]
fn list_facet_on_absent_type_returns_empty() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(&wiki_root, "concepts/foo.md", &concept_page("Foo", "body"));

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let result = list(
        &ListOptions {
            r#type: Some("nonexistent_type".into()),
            ..Default::default()
        },
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();
    assert_eq!(result.total, 0);
    assert!(result.pages.is_empty());
}

// ── jieba tokenizer ───────────────────────────────────────────────────────────

fn schema_jieba() -> IndexSchema {
    let (_registry, schema) = space_builder::build_space_from_embedded(&Tokenizer::Jieba).unwrap();
    schema
}

fn registry_jieba() -> SpaceTypeRegistry {
    let (registry, _schema) = space_builder::build_space_from_embedded(&Tokenizer::Jieba).unwrap();
    registry
}

fn build_index_jieba(dir: &Path, wiki_root: &Path) -> SpaceIndexManager {
    let index_path = dir.join("index-store");
    git::commit(dir, "index pages").unwrap();
    let mgr = SpaceIndexManager::new("test", &index_path, 50_000_000);
    mgr.rebuild(
        wiki_root,
        dir,
        &schema_jieba(),
        &registry_jieba(),
        &IngestConfig::default(),
    )
    .unwrap();
    mgr.open(&schema_jieba(), None).unwrap();
    mgr
}

#[test]
fn jieba_tokenizer_finds_chinese_substring() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/airport.md",
        &concept_page(
            "机场机坪多智能体仿真系统设计方案",
            "本文描述机坪运行仿真系统的设计方案。",
        ),
    );

    let mgr = build_index_jieba(dir.path(), &wiki_root);
    let is = schema_jieba();

    let results = search(
        "机坪",
        &SearchOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert!(
        !results.results.is_empty(),
        "jieba tokenizer should segment '机坪' and return the page"
    );
}

#[test]
fn jieba_tokenizer_multi_word_query() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/airport.md",
        &concept_page(
            "机场机坪多智能体仿真系统设计方案",
            "本文描述机坪运行仿真系统的设计方案。机坪仿真是核心模块。",
        ),
    );

    let mgr = build_index_jieba(dir.path(), &wiki_root);
    let is = schema_jieba();

    let results = search(
        "机坪仿真",
        &SearchOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert!(
        !results.results.is_empty(),
        "jieba tokenizer should handle multi-word Chinese query"
    );
}

#[test]
fn jieba_tokenizer_no_regression_english() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/pagerank.md",
        &concept_page("PageRank", "PageRank is a link analysis algorithm."),
    );

    let mgr = build_index_jieba(dir.path(), &wiki_root);
    let is = schema_jieba();

    let results = search(
        "PageRank",
        &SearchOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();

    assert!(
        !results.results.is_empty(),
        "jieba tokenizer must not break English search"
    );
}

// ── tags / confidence / sort filters ─────────────────────────────────────────

#[test]
fn list_tags_filter_and() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/a.md",
        "---\ntitle: \"A\"\nsummary: \"s\"\nstatus: active\ntype: concept\ntags:\n  - rust\n  - async\n---\nbody\n",
    );
    write_page(
        &wiki_root,
        "concepts/b.md",
        "---\ntitle: \"B\"\nsummary: \"s\"\nstatus: active\ntype: concept\ntags:\n  - rust\n---\nbody\n",
    );
    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = ListOptions {
        tags: vec!["rust".into(), "async".into()],
        tags_mode: TagsMode::And,
        ..Default::default()
    };
    let result = list(&opts, &mgr.searcher().unwrap(), "test", &is).unwrap();
    assert_eq!(result.total, 1);
    assert_eq!(result.pages[0].slug.as_ref(), "concepts/a");
}

#[test]
fn list_tags_filter_or() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/rust.md",
        "---\ntitle: \"Rust\"\nsummary: \"s\"\nstatus: active\ntype: concept\ntags:\n  - rust\n---\nbody\n",
    );
    write_page(
        &wiki_root,
        "concepts/python.md",
        "---\ntitle: \"Python\"\nsummary: \"s\"\nstatus: active\ntype: concept\ntags:\n  - python\n---\nbody\n",
    );
    write_page(
        &wiki_root,
        "concepts/java.md",
        "---\ntitle: \"Java\"\nsummary: \"s\"\nstatus: active\ntype: concept\ntags:\n  - java\n---\nbody\n",
    );
    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = ListOptions {
        tags: vec!["rust".into(), "python".into()],
        tags_mode: TagsMode::Or,
        ..Default::default()
    };
    let result = list(&opts, &mgr.searcher().unwrap(), "test", &is).unwrap();
    assert_eq!(result.total, 2);
    let slugs: Vec<&str> = result.pages.iter().map(|p| p.slug.as_ref()).collect();
    assert!(slugs.contains(&"concepts/python"));
    assert!(slugs.contains(&"concepts/rust"));
}

#[test]
fn list_tags_empty_no_op() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/a.md",
        "---\ntitle: \"A\"\nsummary: \"s\"\nstatus: active\ntype: concept\ntags:\n  - rust\n---\nbody\n",
    );
    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let result = list(
        &ListOptions::default(),
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();
    assert_eq!(result.total, 1);
}

#[test]
fn list_min_confidence() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/high.md",
        "---\ntitle: \"High\"\nsummary: \"s\"\nstatus: active\ntype: concept\nconfidence: 0.9\n---\nbody\n",
    );
    write_page(
        &wiki_root,
        "concepts/low.md",
        "---\ntitle: \"Low\"\nsummary: \"s\"\nstatus: active\ntype: concept\nconfidence: 0.4\n---\nbody\n",
    );
    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = ListOptions {
        min_confidence: Some(0.8),
        ..Default::default()
    };
    let result = list(&opts, &mgr.searcher().unwrap(), "test", &is).unwrap();
    assert_eq!(result.pages.len(), 1);
    assert_eq!(result.pages[0].slug.as_ref(), "concepts/high");
}

#[test]
fn list_confidence_absent_passes() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/no_conf.md",
        "---\ntitle: \"NoCo\"\nsummary: \"s\"\nstatus: active\ntype: concept\n---\nbody\n",
    );
    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = ListOptions {
        min_confidence: Some(0.5),
        ..Default::default()
    };
    let result = list(&opts, &mgr.searcher().unwrap(), "test", &is).unwrap();
    assert_eq!(
        result.pages.len(),
        1,
        "page without confidence field should pass min_confidence threshold"
    );
}

#[test]
fn list_sort_confidence_desc() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/low.md",
        "---\ntitle: \"Low\"\nsummary: \"s\"\nstatus: active\ntype: concept\nconfidence: 0.3\n---\nbody\n",
    );
    write_page(
        &wiki_root,
        "concepts/high.md",
        "---\ntitle: \"High\"\nsummary: \"s\"\nstatus: active\ntype: concept\nconfidence: 0.9\n---\nbody\n",
    );
    write_page(
        &wiki_root,
        "concepts/mid.md",
        "---\ntitle: \"Mid\"\nsummary: \"s\"\nstatus: active\ntype: concept\nconfidence: 0.6\n---\nbody\n",
    );
    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = ListOptions {
        sort: SortField::Confidence,
        order: SortOrder::Desc,
        ..Default::default()
    };
    let result = list(&opts, &mgr.searcher().unwrap(), "test", &is).unwrap();
    let confs: Vec<f32> = result.pages.iter().map(|p| p.confidence).collect();
    for w in confs.windows(2) {
        assert!(w[0] >= w[1], "confidence should be descending: {confs:?}");
    }
}

#[test]
fn list_order_desc() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/aaa.md",
        "---\ntitle: \"AAA\"\nsummary: \"s\"\nstatus: active\ntype: concept\n---\nbody\n",
    );
    write_page(
        &wiki_root,
        "concepts/zzz.md",
        "---\ntitle: \"ZZZ\"\nsummary: \"s\"\nstatus: active\ntype: concept\n---\nbody\n",
    );
    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = ListOptions {
        order: SortOrder::Desc,
        ..Default::default()
    };
    let result = list(&opts, &mgr.searcher().unwrap(), "test", &is).unwrap();
    assert_eq!(result.pages[0].slug.as_ref(), "concepts/zzz");
    assert_eq!(result.pages[1].slug.as_ref(), "concepts/aaa");
}

#[test]
fn search_status_filter() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/active.md",
        "---\ntitle: \"Active Page\"\nsummary: \"s\"\nstatus: active\ntype: concept\n---\nrust async content\n",
    );
    write_page(
        &wiki_root,
        "concepts/draft.md",
        "---\ntitle: \"Draft Page\"\nsummary: \"s\"\nstatus: draft\ntype: concept\n---\nrust async content\n",
    );
    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = SearchOptions {
        status: Some("draft".into()),
        ..Default::default()
    };
    let results = search("rust", &opts, &mgr.searcher().unwrap(), "test", &is).unwrap();
    assert!(!results.results.is_empty());
    for r in &results.results {
        assert_eq!(r.slug.as_ref(), "concepts/draft");
    }
}

#[test]
fn search_tags_filter_and() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/both.md",
        "---\ntitle: \"Both\"\nsummary: \"s\"\nstatus: active\ntype: concept\ntags:\n  - rust\n  - async\n---\ntokio content\n",
    );
    write_page(
        &wiki_root,
        "concepts/rust_only.md",
        "---\ntitle: \"RustOnly\"\nsummary: \"s\"\nstatus: active\ntype: concept\ntags:\n  - rust\n---\ntokio content\n",
    );
    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = SearchOptions {
        tags: vec!["rust".into(), "async".into()],
        tags_mode: TagsMode::And,
        ..Default::default()
    };
    let results = search("tokio", &opts, &mgr.searcher().unwrap(), "test", &is).unwrap();
    assert_eq!(results.results.len(), 1);
    assert_eq!(results.results[0].slug.as_ref(), "concepts/both");
}

#[test]
fn search_tags_filter_or() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/rust.md",
        "---\ntitle: \"Rust\"\nsummary: \"s\"\nstatus: active\ntype: concept\ntags:\n  - rust\n---\nasync runtime\n",
    );
    write_page(
        &wiki_root,
        "concepts/python.md",
        "---\ntitle: \"Python\"\nsummary: \"s\"\nstatus: active\ntype: concept\ntags:\n  - python\n---\nasync runtime\n",
    );
    write_page(
        &wiki_root,
        "concepts/java.md",
        "---\ntitle: \"Java\"\nsummary: \"s\"\nstatus: active\ntype: concept\ntags:\n  - java\n---\nasync runtime\n",
    );
    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = SearchOptions {
        tags: vec!["rust".into(), "python".into()],
        tags_mode: TagsMode::Or,
        ..Default::default()
    };
    let results = search("async", &opts, &mgr.searcher().unwrap(), "test", &is).unwrap();
    assert_eq!(results.results.len(), 2);
    let slugs: Vec<&str> = results.results.iter().map(|r| r.slug.as_ref()).collect();
    assert!(slugs.contains(&"concepts/rust"));
    assert!(slugs.contains(&"concepts/python"));
}

#[test]
fn search_min_confidence() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/trusted.md",
        "---\ntitle: \"Trusted\"\nsummary: \"s\"\nstatus: active\ntype: concept\nconfidence: 0.9\n---\nrust async\n",
    );
    write_page(
        &wiki_root,
        "concepts/uncertain.md",
        "---\ntitle: \"Uncertain\"\nsummary: \"s\"\nstatus: active\ntype: concept\nconfidence: 0.3\n---\nrust async\n",
    );
    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = SearchOptions {
        min_confidence: Some(0.7),
        ..Default::default()
    };
    let results = search("rust", &opts, &mgr.searcher().unwrap(), "test", &is).unwrap();
    assert!(!results.results.is_empty());
    for r in &results.results {
        assert!(
            r.confidence as f64 >= 0.7,
            "confidence {} below threshold",
            r.confidence
        );
    }
}

#[test]
fn search_tags_nonexistent_or_returns_empty() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/a.md",
        "---\ntitle: \"A\"\nsummary: \"s\"\nstatus: active\ntype: concept\ntags:\n  - rust\n---\ncontent\n",
    );
    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = SearchOptions {
        tags: vec!["__nonexistent__".into()],
        tags_mode: TagsMode::Or,
        ..Default::default()
    };
    let results = search("content", &opts, &mgr.searcher().unwrap(), "test", &is).unwrap();
    assert!(
        results.results.is_empty(),
        "OR-mode with nonexistent tag must not match all docs"
    );
}

#[test]
fn list_min_confidence_pagination_and_total() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    // Low-confidence slugs sort before high-confidence slugs so post-filtering
    // would fill the first page window with low-confidence hits and inflate total.
    for i in 1..=3 {
        write_page(
            &wiki_root,
            &format!("concepts/a-low-{i}.md"),
            &confidence_page(&format!("Low {i}"), 0.2),
        );
    }
    for i in 1..=2 {
        write_page(
            &wiki_root,
            &format!("concepts/z-high-{i}.md"),
            &confidence_page(&format!("High {i}"), 0.8),
        );
    }

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let opts = ListOptions {
        min_confidence: Some(0.5),
        page: 1,
        page_size: 2,
        ..Default::default()
    };
    let result = list(&opts, &mgr.searcher().unwrap(), "test", &is).unwrap();
    assert_eq!(result.total, 2, "total must reflect min_confidence filter");
    assert_eq!(
        result.pages.len(),
        2,
        "page 1 must be filled with matching pages, not truncated by post-filtering"
    );
    let slugs: Vec<&str> = result.pages.iter().map(|p| p.slug.as_ref()).collect();
    assert_eq!(slugs, vec!["concepts/z-high-1", "concepts/z-high-2"]);

    let page2 = list(
        &ListOptions {
            min_confidence: Some(0.5),
            page: 2,
            page_size: 2,
            ..Default::default()
        },
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();
    assert_eq!(page2.total, 2);
    assert!(page2.pages.is_empty());
}

#[test]
fn search_min_confidence_respects_top_k() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    // Make the low-confidence page the top BM25 hit even after status*confidence weighting.
    write_page(
        &wiki_root,
        "concepts/top-low.md",
        "---\ntitle: \"Quantum Quantum Quantum\"\nsummary: \"quantum\"\nstatus: active\ntype: concept\nconfidence: 0.1\n---\nquantum quantum quantum quantum quantum\n",
    );
    let filler = "unrelated ".repeat(200);
    for name in ["high-1", "high-2"] {
        write_page(
            &wiki_root,
            &format!("concepts/{name}.md"),
            &format!(
                "---\ntitle: \"Notes\"\nsummary: \"s\"\nstatus: archived\ntype: concept\nconfidence: 0.9\n---\n{filler} quantum\n"
            ),
        );
    }

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let searcher = mgr.searcher().unwrap();

    // Confirm top-low is #1 without min_confidence (would consume a top_k slot under post-filtering).
    let unfiltered = search(
        "quantum",
        &SearchOptions {
            top_k: 2,
            ..Default::default()
        },
        &searcher,
        "test",
        &is,
    )
    .unwrap();
    assert_eq!(unfiltered.results[0].slug.as_ref(), "concepts/top-low");

    let filtered = search(
        "quantum",
        &SearchOptions {
            top_k: 2,
            min_confidence: Some(0.5),
            ..Default::default()
        },
        &searcher,
        "test",
        &is,
    )
    .unwrap();
    assert_eq!(filtered.results.len(), 2);
    let slugs: Vec<&str> = filtered.results.iter().map(|r| r.slug.as_ref()).collect();
    assert!(slugs.contains(&"concepts/high-1"));
    assert!(slugs.contains(&"concepts/high-2"));
    assert!(!slugs.contains(&"concepts/top-low"));
}

#[test]
fn list_and_search_min_confidence_facets_exclude_filtered() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/active-high.md",
        "---\ntitle: \"Active High\"\nstatus: active\ntype: concept\nconfidence: 0.9\ntags:\n  - rust\n  - shared\n---\nfacetneedle\n",
    );
    write_page(
        &wiki_root,
        "concepts/draft-low.md",
        "---\ntitle: \"Draft Low\"\nstatus: draft\ntype: concept\nconfidence: 0.2\ntags:\n  - python\n  - shared\n---\nfacetneedle\n",
    );
    write_page(
        &wiki_root,
        "concepts/active-absent.md",
        "---\ntitle: \"Active Absent\"\nstatus: active\ntype: concept\ntags:\n  - go\n---\nfacetneedle\n",
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let searcher = mgr.searcher().unwrap();

    let listed = list(
        &ListOptions {
            min_confidence: Some(0.5),
            facets_top_tags: 10,
            ..Default::default()
        },
        &searcher,
        "test",
        &is,
    )
    .unwrap();
    assert_eq!(listed.total, 2);
    assert_eq!(listed.facets.status.get("active").copied(), Some(2));
    assert_eq!(listed.facets.status.get("draft").copied(), None);
    assert_eq!(listed.facets.tags.get("rust").copied(), Some(1));
    assert_eq!(listed.facets.tags.get("shared").copied(), Some(1));
    assert_eq!(listed.facets.tags.get("go").copied(), Some(1));
    assert_eq!(listed.facets.tags.get("python").copied(), None);

    let searched = search(
        "facetneedle",
        &SearchOptions {
            min_confidence: Some(0.5),
            facets_top_tags: 10,
            ..Default::default()
        },
        &searcher,
        "test",
        &is,
    )
    .unwrap();
    assert_eq!(searched.results.len(), 2);
    assert_eq!(searched.facets.status.get("active").copied(), Some(2));
    assert_eq!(searched.facets.status.get("draft").copied(), None);
    assert_eq!(searched.facets.tags.get("rust").copied(), Some(1));
    assert_eq!(searched.facets.tags.get("shared").copied(), Some(1));
    assert_eq!(searched.facets.tags.get("go").copied(), Some(1));
    assert_eq!(searched.facets.tags.get("python").copied(), None);
}

#[test]
fn min_confidence_one_still_passes_absent_confidence() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/absent.md",
        "---\ntitle: \"Absent\"\nstatus: active\ntype: concept\n---\nexactone\n",
    );
    write_page(
        &wiki_root,
        "concepts/full.md",
        "---\ntitle: \"Full\"\nstatus: active\ntype: concept\nconfidence: 1.0\n---\nexactone\n",
    );
    write_page(
        &wiki_root,
        "concepts/below.md",
        "---\ntitle: \"Below\"\nstatus: active\ntype: concept\nconfidence: 0.9\n---\nexactone\n",
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let searcher = mgr.searcher().unwrap();

    let listed = list(
        &ListOptions {
            min_confidence: Some(1.0),
            ..Default::default()
        },
        &searcher,
        "test",
        &is,
    )
    .unwrap();
    assert_eq!(listed.total, 2);
    let list_slugs: Vec<&str> = listed.pages.iter().map(|p| p.slug.as_ref()).collect();
    assert_eq!(list_slugs, vec!["concepts/absent", "concepts/full"]);

    let searched = search(
        "exactone",
        &SearchOptions {
            min_confidence: Some(1.0),
            ..Default::default()
        },
        &searcher,
        "test",
        &is,
    )
    .unwrap();
    let search_slugs: Vec<&str> = searched.results.iter().map(|r| r.slug.as_ref()).collect();
    assert_eq!(search_slugs.len(), 2);
    assert!(search_slugs.contains(&"concepts/absent"));
    assert!(search_slugs.contains(&"concepts/full"));
}

#[test]
fn min_confidence_f32_f64_boundary_precision() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/p3.md",
        "---\ntitle: \"P3\"\nstatus: active\ntype: concept\nconfidence: 0.3\n---\nprecisiontest\n",
    );
    write_page(
        &wiki_root,
        "concepts/p4.md",
        "---\ntitle: \"P4\"\nstatus: active\ntype: concept\nconfidence: 0.4\n---\nprecisiontest\n",
    );
    write_page(
        &wiki_root,
        "concepts/p7.md",
        "---\ntitle: \"P7\"\nstatus: active\ntype: concept\nconfidence: 0.7\n---\nprecisiontest\n",
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let searcher = mgr.searcher().unwrap();

    let at_04 = list(
        &ListOptions {
            min_confidence: Some(0.4),
            ..Default::default()
        },
        &searcher,
        "test",
        &is,
    )
    .unwrap();
    assert_eq!(at_04.total, 2);
    let slugs_04: Vec<&str> = at_04.pages.iter().map(|p| p.slug.as_ref()).collect();
    assert_eq!(slugs_04, vec!["concepts/p4", "concepts/p7"]);

    // 0.7_f32 as f64 < 0.7_f64; exact threshold must still include confidence: 0.7.
    let at_07_list = list(
        &ListOptions {
            min_confidence: Some(0.7),
            ..Default::default()
        },
        &searcher,
        "test",
        &is,
    )
    .unwrap();
    assert_eq!(at_07_list.total, 1);
    assert_eq!(at_07_list.pages[0].slug.as_ref(), "concepts/p7");

    let at_07_search = search(
        "precisiontest",
        &SearchOptions {
            min_confidence: Some(0.7),
            ..Default::default()
        },
        &searcher,
        "test",
        &is,
    )
    .unwrap();
    assert_eq!(at_07_search.results.len(), 1);
    assert_eq!(at_07_search.results[0].slug.as_ref(), "concepts/p7");

    let above_07 = list(
        &ListOptions {
            min_confidence: Some(0.71),
            ..Default::default()
        },
        &searcher,
        "test",
        &is,
    )
    .unwrap();
    assert_eq!(above_07.total, 0);
}

#[test]
fn list_page_zero_returns_error() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(&wiki_root, "concepts/a.md", &concept_page("A", "a"));

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let err = list(
        &ListOptions {
            page: 0,
            ..Default::default()
        },
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap_err();
    assert!(err.to_string().contains("page must be at least 1"));
}

#[test]
fn list_sort_confidence_asc_with_absent() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/low.md",
        "---\ntitle: \"Low\"\nsummary: \"s\"\nstatus: active\ntype: concept\nconfidence: 0.2\n---\nbody\n",
    );
    write_page(
        &wiki_root,
        "concepts/high.md",
        "---\ntitle: \"High\"\nsummary: \"s\"\nstatus: active\ntype: concept\nconfidence: 0.9\n---\nbody\n",
    );
    write_page(
        &wiki_root,
        "concepts/absent.md",
        "---\ntitle: \"Absent\"\nsummary: \"s\"\nstatus: active\ntype: concept\n---\nbody\n",
    );

    let mgr = build_index(dir.path(), &wiki_root);
    let is = schema();
    let result = list(
        &ListOptions {
            sort: SortField::Confidence,
            order: SortOrder::Asc,
            ..Default::default()
        },
        &mgr.searcher().unwrap(),
        "test",
        &is,
    )
    .unwrap();
    let slugs: Vec<&str> = result.pages.iter().map(|p| p.slug.as_ref()).collect();
    assert_eq!(
        slugs,
        vec!["concepts/low", "concepts/high", "concepts/absent"]
    );
}
