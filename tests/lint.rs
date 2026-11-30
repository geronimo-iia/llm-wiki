use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use llm_wiki_engine::config::{GlobalConfig, IngestConfig, Tokenizer};
use llm_wiki_engine::engine::{EngineState, SpaceContext};
use llm_wiki_engine::git;
use llm_wiki_engine::index_manager::SpaceIndexManager;
use llm_wiki_engine::index_schema::IndexSchema;
use llm_wiki_engine::ops::{LintFinding, LintOptions, Severity, run_lint};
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

fn build_engine(dir: &Path, wiki_root: &Path) -> EngineState {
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

    let space = Arc::new(SpaceContext {
        name: "test".to_string(),
        wiki_root: wiki_root.to_path_buf(),
        repo_root: dir.to_path_buf(),
        type_registry: Arc::new(registry()),
        index_schema: schema(),
        index_manager: Arc::new(mgr),
        graph_cache: llm_wiki_engine::graph::WikiGraphCache::NoSnapshot(
            petgraph_live::cache::GenerationCache::new(),
        ),
        community_cache: petgraph_live::cache::GenerationCache::new(),
        rebuilding: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        ingest_config: llm_wiki_engine::config::IngestConfig::default(),
        resolved_cfg: llm_wiki_engine::config::resolve(
            &GlobalConfig::default(),
            &Default::default(),
        ),
    });

    let mut spaces = HashMap::new();
    spaces.insert("test".to_string(), space);

    EngineState {
        config: GlobalConfig::default(),
        config_path: dir.join("config.toml"),
        state_dir: dir.to_path_buf(),
        spaces,
    }
}

fn findings_for_rule<'a>(findings: &'a [LintFinding], rule: &str) -> Vec<&'a LintFinding> {
    findings.iter().filter(|f| f.rule == rule).collect()
}

fn slugs_for_rule(findings: &[LintFinding], rule: &str) -> Vec<String> {
    findings_for_rule(findings, rule)
        .into_iter()
        .map(|f| f.slug.clone())
        .collect()
}

// ── orphan ────────────────────────────────────────────────────────────────────

#[test]
fn orphan_detects_unlinked_page() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    // linked.md links to orphan.md, so orphan.md has an incoming link
    // linked.md itself has no incoming link → it is the orphan
    write_page(
        &wiki_root,
        "concepts/linked.md",
        "---\ntitle: \"Linked\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [[concepts/orphan]].\n",
    );
    write_page(
        &wiki_root,
        "concepts/orphan.md",
        "---\ntitle: \"Orphan\"\ntype: concept\nread_when: [\"x\"]\n---\n\nNo one links here.\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("orphan"),
            ..Default::default()
        },
    )
    .unwrap();
    let slugs = slugs_for_rule(&report.findings, "orphan");

    assert!(
        slugs.contains(&"concepts/linked".to_string()),
        "linked.md has no incoming links so it is the orphan: {slugs:?}"
    );
    assert!(
        !slugs.contains(&"concepts/orphan".to_string()),
        "orphan.md is linked to by linked.md, so it is not an orphan: {slugs:?}"
    );
}

#[test]
fn orphan_ignores_section_pages() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    write_page(
        &wiki_root,
        "concepts/index.md",
        "---\ntitle: \"Concepts\"\ntype: section\n---\n\nSection root.\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("orphan"),
            ..Default::default()
        },
    )
    .unwrap();
    let slugs = slugs_for_rule(&report.findings, "orphan");

    assert!(
        !slugs.contains(&"concepts/index".to_string()),
        "section pages should not be flagged as orphans"
    );
    assert!(
        !slugs.contains(&"concepts".to_string()),
        "section index pages should not be flagged as orphans"
    );
}

// ── broken-link ───────────────────────────────────────────────────────────────

#[test]
fn broken_link_detects_missing_slug_in_body_links() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    write_page(
        &wiki_root,
        "concepts/alpha.md",
        "---\ntitle: \"Alpha\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [[concepts/does-not-exist]] for details.\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("broken-link"),
            ..Default::default()
        },
    )
    .unwrap();
    let findings = findings_for_rule(&report.findings, "broken-link");

    assert!(!findings.is_empty(), "should detect broken link");
    assert_eq!(findings[0].slug, "concepts/alpha");
    assert!(
        findings[0].message.contains("concepts/does-not-exist"),
        "message should name the missing slug: {}",
        findings[0].message
    );
    assert_eq!(findings[0].severity, Severity::Error);
}

#[test]
fn broken_link_clean_when_all_slugs_exist() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    write_page(
        &wiki_root,
        "concepts/alpha.md",
        "---\ntitle: \"Alpha\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [[concepts/beta]].\n",
    );
    write_page(
        &wiki_root,
        "concepts/beta.md",
        "---\ntitle: \"Beta\"\ntype: concept\nread_when: [\"x\"]\n---\n\nExists.\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("broken-link"),
            ..Default::default()
        },
    )
    .unwrap();
    let findings = findings_for_rule(&report.findings, "broken-link");

    assert!(
        findings.is_empty(),
        "no broken links expected: {findings:?}"
    );
}

// ── unknown-type ──────────────────────────────────────────────────────────────

#[test]
fn unknown_type_flags_unregistered_type() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    write_page(
        &wiki_root,
        "things/widget.md",
        "---\ntitle: \"Widget\"\ntype: widget\n---\n\nA widget.\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("unknown-type"),
            ..Default::default()
        },
    )
    .unwrap();
    let findings = findings_for_rule(&report.findings, "unknown-type");

    assert!(!findings.is_empty(), "unknown type should be flagged");
    assert_eq!(findings[0].slug, "things/widget");
    assert_eq!(findings[0].severity, Severity::Error);
}

#[test]
fn unknown_type_clean_for_known_types() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    write_page(
        &wiki_root,
        "concepts/moe.md",
        "---\ntitle: \"MoE\"\ntype: concept\nread_when: [\"x\"]\n---\n\nContent.\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("unknown-type"),
            ..Default::default()
        },
    )
    .unwrap();
    let findings = findings_for_rule(&report.findings, "unknown-type");

    assert!(
        findings.is_empty(),
        "known type should not be flagged: {findings:?}"
    );
}

// ── stale ─────────────────────────────────────────────────────────────────────

#[test]
fn stale_old_page_low_confidence_is_flagged() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    write_page(
        &wiki_root,
        "concepts/old.md",
        "---\ntitle: \"Old\"\ntype: concept\nread_when: [\"x\"]\nlast_updated: \"2020-01-01\"\nconfidence: 0.2\n---\n\nOld content.\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("stale"),
            ..Default::default()
        },
    )
    .unwrap();
    let findings = findings_for_rule(&report.findings, "stale");

    assert!(!findings.is_empty(), "old + low confidence should be stale");
    assert_eq!(findings[0].slug, "concepts/old");
    assert_eq!(findings[0].severity, Severity::Warning);
}

#[test]
fn stale_old_page_without_confidence_not_flagged() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    // No confidence field at all: absence is neutral, not low.
    write_page(
        &wiki_root,
        "concepts/no-confidence.md",
        "---\ntitle: \"No Confidence\"\ntype: concept\nread_when: [\"x\"]\nlast_updated: \"2020-01-01\"\n---\n\nOld but confidence-less content.\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("stale"),
            ..Default::default()
        },
    )
    .unwrap();
    let findings = findings_for_rule(&report.findings, "stale");

    assert!(
        findings.is_empty(),
        "old page without declared confidence must NOT be stale: {findings:?}"
    );
}

#[test]
fn stale_old_page_explicit_low_confidence_is_flagged() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    write_page(
        &wiki_root,
        "concepts/shaky-old.md",
        "---\ntitle: \"Shaky Old\"\ntype: concept\nread_when: [\"x\"]\nlast_updated: \"2020-01-01\"\nconfidence: 0.1\n---\n\nSpeculative and old.\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("stale"),
            ..Default::default()
        },
    )
    .unwrap();
    let findings = findings_for_rule(&report.findings, "stale");

    assert!(
        !findings.is_empty(),
        "old + explicit low confidence must be stale"
    );
    assert_eq!(findings[0].slug, "concepts/shaky-old");
}

#[test]
fn stale_old_page_high_confidence_not_flagged() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    write_page(
        &wiki_root,
        "concepts/trusted.md",
        "---\ntitle: \"Trusted\"\ntype: concept\nread_when: [\"x\"]\nlast_updated: \"2020-01-01\"\nconfidence: 0.9\n---\n\nWell-verified content.\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("stale"),
            ..Default::default()
        },
    )
    .unwrap();
    let findings = findings_for_rule(&report.findings, "stale");

    assert!(
        findings.is_empty(),
        "old but high-confidence should NOT be stale: {findings:?}"
    );
}

#[test]
fn stale_recent_page_not_flagged_regardless_of_confidence() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    let recent = jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .date()
        .strftime("%Y-%m-%d")
        .to_string();
    write_page(
        &wiki_root,
        "concepts/shaky.md",
        &format!(
            "---\ntitle: \"Shaky\"\ntype: concept\nread_when: [\"x\"]\nlast_updated: \"{recent}\"\nconfidence: 0.1\n---\n\nSpeculative.\n"
        ),
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("stale"),
            ..Default::default()
        },
    )
    .unwrap();
    let findings = findings_for_rule(&report.findings, "stale");

    // Both conditions (old AND low confidence) must hold — recent date means not stale
    assert!(
        findings.is_empty(),
        "recent date means stale condition not met: {findings:?}"
    );
}

// ── severity filter ───────────────────────────────────────────────────────────

#[test]
fn severity_filter_returns_only_errors() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    write_page(
        &wiki_root,
        "concepts/alpha.md",
        "---\ntitle: \"Alpha\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [[concepts/missing]].\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            severity: Some("error"),
            ..Default::default()
        },
    )
    .unwrap();

    for f in &report.findings {
        assert_eq!(
            f.severity,
            Severity::Error,
            "only errors expected, got: {f:?}"
        );
    }
}

// ── integration: known-bad wiki ───────────────────────────────────────────────

#[test]
fn integration_known_bad_wiki() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    // broken link
    write_page(
        &wiki_root,
        "concepts/broken.md",
        "---\ntitle: \"Broken\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [[concepts/ghost]].\n",
    );
    // unknown type
    write_page(
        &wiki_root,
        "things/widget.md",
        "---\ntitle: \"Widget\"\ntype: widget\n---\n\nA widget.\n",
    );
    // clean page that links to broken.md (gives it an incoming link)
    write_page(
        &wiki_root,
        "concepts/clean.md",
        "---\ntitle: \"Clean\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [[concepts/broken]].\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            ..Default::default()
        },
    )
    .unwrap();

    let broken_link_slugs = slugs_for_rule(&report.findings, "broken-link");
    let unknown_type_slugs = slugs_for_rule(&report.findings, "unknown-type");

    assert!(
        broken_link_slugs.contains(&"concepts/broken".to_string()),
        "broken link should be flagged: {broken_link_slugs:?}"
    );
    assert!(
        unknown_type_slugs.contains(&"things/widget".to_string()),
        "unknown type should be flagged: {unknown_type_slugs:?}"
    );
    assert!(report.errors > 0, "should have errors");
}

// ── broken-cross-wiki-link ────────────────────────────────────────────────────

fn build_engine_with_name(dir: &Path, wiki_root: &Path, name: &str) -> EngineState {
    let index_path = dir.join("index-store");
    git::commit(dir, "index pages").unwrap();
    let mgr = SpaceIndexManager::new(name, &index_path, 50_000_000);
    mgr.rebuild(
        wiki_root,
        dir,
        &schema(),
        &registry(),
        &IngestConfig::default(),
    )
    .unwrap();
    mgr.open(&schema(), None).unwrap();

    let space = Arc::new(SpaceContext {
        name: name.to_string(),
        wiki_root: wiki_root.to_path_buf(),
        repo_root: dir.to_path_buf(),
        type_registry: Arc::new(registry()),
        index_schema: schema(),
        index_manager: Arc::new(mgr),
        graph_cache: llm_wiki_engine::graph::WikiGraphCache::NoSnapshot(
            petgraph_live::cache::GenerationCache::new(),
        ),
        community_cache: petgraph_live::cache::GenerationCache::new(),
        rebuilding: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        ingest_config: llm_wiki_engine::config::IngestConfig::default(),
        resolved_cfg: llm_wiki_engine::config::resolve(
            &GlobalConfig::default(),
            &Default::default(),
        ),
    });

    let mut spaces = HashMap::new();
    spaces.insert(name.to_string(), space);

    EngineState {
        config: GlobalConfig::default(),
        config_path: dir.join("config.toml"),
        state_dir: dir.to_path_buf(),
        spaces,
    }
}

#[test]
fn broken_cross_wiki_link_to_unmounted_wiki_is_warning() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/a.md",
        "---\ntitle: \"A\"\ntype: concept\nread_when: [\"x\"]\nsources:\n  - wiki://unmounted/concepts/b\n---\n\nBody.\n",
    );

    let engine = build_engine_with_name(dir.path(), &wiki_root, "mywiki");
    let report = run_lint(
        &engine,
        "mywiki",
        &LintOptions {
            rules: Some("broken-cross-wiki-link"),
            ..Default::default()
        },
    )
    .unwrap();

    let cross_wiki_findings = slugs_for_rule(&report.findings, "broken-cross-wiki-link");
    assert!(
        cross_wiki_findings.contains(&"concepts/a".to_string()),
        "should flag cross-wiki link to unmounted wiki: {cross_wiki_findings:?}"
    );
    // Should be Warning severity, not Error
    let finding = report
        .findings
        .iter()
        .find(|f| f.rule == "broken-cross-wiki-link")
        .unwrap();
    assert_eq!(finding.severity, Severity::Warning);
}

#[test]
fn broken_cross_wiki_link_to_mounted_wiki_no_finding() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "concepts/a.md",
        "---\ntitle: \"A\"\ntype: concept\nread_when: [\"x\"]\nsources:\n  - wiki://mywiki/concepts/local\n---\n\nBody.\n",
    );
    // Provide a second page so there's an incoming link to concepts/a
    write_page(
        &wiki_root,
        "concepts/b.md",
        "---\ntitle: \"B\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [[concepts/a]].\n",
    );

    // Engine named "mywiki" — the wiki:// link targets "mywiki" which IS mounted
    let engine = build_engine_with_name(dir.path(), &wiki_root, "mywiki");
    let report = run_lint(
        &engine,
        "mywiki",
        &LintOptions {
            rules: Some("broken-cross-wiki-link"),
            ..Default::default()
        },
    )
    .unwrap();

    let cross_wiki_findings = slugs_for_rule(&report.findings, "broken-cross-wiki-link");
    assert!(
        cross_wiki_findings.is_empty(),
        "mounted wiki should not produce findings: {cross_wiki_findings:?}"
    );
}

#[test]
fn broken_link_body_cross_wiki_to_mounted_wiki_no_finding() {
    // Regression for issue #132: [text](wiki://name/slug) in the body was
    // stripped to "slug" before indexing. Lint then checked the bare slug
    // against the current wiki and reported a false "broken-link" error.
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "design/overview.md",
        "---\ntitle: \"Overview\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [SAA Design](wiki://mywiki/cognition/design/target).\n",
    );

    // Engine named "mywiki" — the wiki:// body link targets "mywiki" which IS mounted.
    // After the fix, "wiki://mywiki/cognition/design/target" is stored in body_links
    // and the lint rule routes it to the mounted-wiki check, not the local slug check.
    let engine = build_engine_with_name(dir.path(), &wiki_root, "mywiki");
    let report = run_lint(
        &engine,
        "mywiki",
        &LintOptions {
            rules: Some("broken-link"),
            ..Default::default()
        },
    )
    .unwrap();

    let broken_findings: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule == "broken-link")
        .collect();
    assert!(
        broken_findings.is_empty(),
        "wiki:// body link to mounted wiki must not produce broken-link finding, got: {:?}",
        broken_findings
    );
}

#[test]
fn broken_link_body_cross_wiki_to_unmounted_wiki_is_warning() {
    // [text](wiki://unmounted/slug) in body must produce a broken-cross-wiki-link
    // warning, not a broken-link error.
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "design/overview.md",
        "---\ntitle: \"Overview\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [ext](wiki://other-unmounted/some/slug).\n",
    );

    let engine = build_engine_with_name(dir.path(), &wiki_root, "mywiki");
    // Run both rules so we can assert the right one fires
    let report = run_lint(
        &engine,
        "mywiki",
        &LintOptions {
            rules: Some("broken-link,broken-cross-wiki-link"),
            ..Default::default()
        },
    )
    .unwrap();

    let broken: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule == "broken-link")
        .collect();
    assert!(
        broken.is_empty(),
        "wiki:// body link must not produce broken-link error, got: {:?}",
        broken
    );

    let cross: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule == "broken-cross-wiki-link")
        .collect();
    assert!(
        !cross.is_empty(),
        "unmounted wiki:// body link must produce broken-cross-wiki-link warning"
    );
    assert_eq!(cross[0].severity, Severity::Warning);
}

// ── structural rules ─────────────────────────────────────────────────────────

#[test]
fn articulation_point_rule_finds_connector_page() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    // a → b → c: b is the only articulation point (removing it disconnects a from c)
    write_page(
        &wiki_root,
        "concepts/a.md",
        "---\ntitle: \"A\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [[concepts/b]].\n",
    );
    write_page(
        &wiki_root,
        "concepts/b.md",
        "---\ntitle: \"B\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [[concepts/c]].\n",
    );
    write_page(
        &wiki_root,
        "concepts/c.md",
        "---\ntitle: \"C\"\ntype: concept\nread_when: [\"x\"]\n---\n\nLeaf.\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("articulation-point"),
            ..Default::default()
        },
    )
    .unwrap();
    let findings = findings_for_rule(&report.findings, "articulation-point");

    assert!(
        !findings.is_empty(),
        "articulation-point rule should fire on a–b–c chain"
    );
    let slugs: Vec<&str> = findings.iter().map(|f| f.slug.as_str()).collect();
    assert!(
        slugs.contains(&"concepts/b"),
        "concepts/b must be flagged as articulation point, got: {slugs:?}"
    );
    for f in &findings {
        assert_eq!(f.rule, "articulation-point");
        assert_eq!(f.severity, Severity::Warning);
        assert!(
            f.message.contains("disconnect"),
            "message should mention disconnect: {}",
            f.message
        );
        assert!(!f.path.is_empty(), "path must be populated");
        assert!(
            f.path.ends_with(".md"),
            "path must end with .md: {}",
            f.path
        );
    }
}

#[test]
fn bridge_rule_finds_load_bearing_link() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    // a → b → c: both directed edges are bridges in the undirected view
    write_page(
        &wiki_root,
        "concepts/a.md",
        "---\ntitle: \"A\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [[concepts/b]].\n",
    );
    write_page(
        &wiki_root,
        "concepts/b.md",
        "---\ntitle: \"B\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [[concepts/c]].\n",
    );
    write_page(
        &wiki_root,
        "concepts/c.md",
        "---\ntitle: \"C\"\ntype: concept\nread_when: [\"x\"]\n---\n\nLeaf.\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("bridge"),
            ..Default::default()
        },
    )
    .unwrap();
    let findings = findings_for_rule(&report.findings, "bridge");

    assert!(
        !findings.is_empty(),
        "bridge rule should fire on a–b–c chain"
    );
    for f in &findings {
        assert_eq!(f.rule, "bridge");
        assert_eq!(f.severity, Severity::Warning);
        assert!(
            f.message.contains("→"),
            "message must show the bridged link: {}",
            f.message
        );
        assert!(
            f.message.contains("bridge"),
            "message must contain 'bridge': {}",
            f.message
        );
        assert!(!f.path.is_empty(), "path must be populated");
        assert!(
            f.path.ends_with(".md"),
            "path must end with .md: {}",
            f.path
        );
    }
}

#[test]
fn periphery_rule_finds_isolated_pages() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    // a → b → c → a: strongly connected cycle, all nodes have equal eccentricity
    // so all are in the periphery (eccentricity = diameter)
    write_page(
        &wiki_root,
        "concepts/a.md",
        "---\ntitle: \"A\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [[concepts/b]].\n",
    );
    write_page(
        &wiki_root,
        "concepts/b.md",
        "---\ntitle: \"B\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [[concepts/c]].\n",
    );
    write_page(
        &wiki_root,
        "concepts/c.md",
        "---\ntitle: \"C\"\ntype: concept\nread_when: [\"x\"]\n---\n\nSee [[concepts/a]].\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("periphery"),
            ..Default::default()
        },
    )
    .unwrap();
    let findings = findings_for_rule(&report.findings, "periphery");

    assert!(
        !findings.is_empty(),
        "periphery rule should fire on a symmetric directed cycle"
    );
    for f in &findings {
        assert_eq!(f.rule, "periphery");
        assert_eq!(f.severity, Severity::Warning);
        assert!(
            f.message.contains("isolated"),
            "message should mention isolated: {}",
            f.message
        );
        assert!(!f.path.is_empty(), "path must be populated");
        assert!(
            f.path.ends_with(".md"),
            "path must end with .md: {}",
            f.path
        );
    }
}

// ── LintFinding.path ──────────────────────────────────────────────────────────

#[test]
fn lint_finding_path_is_populated() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    write_page(
        &wiki_root,
        "concepts/orphan.md",
        "---\ntitle: \"Orphan\"\ntype: concept\nread_when: [\"x\"]\n---\n\nNo one links here.\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("orphan"),
            ..Default::default()
        },
    )
    .unwrap();

    let findings = findings_for_rule(&report.findings, "orphan");
    assert!(!findings.is_empty(), "expected at least one orphan finding");

    for f in &findings {
        assert!(
            !f.path.is_empty(),
            "path should be non-empty for finding: {:?}",
            f.slug
        );
        assert!(
            f.path.ends_with(".md"),
            "path should end with .md: {}",
            f.path
        );
        assert!(
            f.path.contains(f.slug.as_str()),
            "path should contain slug: path={} slug={}",
            f.path,
            f.slug
        );
    }
}

// ── stale rule edge cases ─────────────────────────────────────────────────────

#[test]
fn lint_stale_rule_no_false_positive_on_draft() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    // Draft page with old date and low confidence — stale must NOT fire
    write_page(
        &wiki_root,
        "concepts/wip.md",
        "---\ntitle: \"WIP\"\ntype: concept\nstatus: draft\nconfidence: 0.1\nlast_updated: \"2019-01-01\"\n---\n\nDraft content.\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("stale"),
            ..Default::default()
        },
    )
    .unwrap();
    let findings = findings_for_rule(&report.findings, "stale");

    assert!(
        findings.iter().all(|f| f.slug != "concepts/wip"),
        "draft page must not be flagged as stale: {findings:?}"
    );
}

// ── broken-link cross-section contract ───────────────────────────────────────

#[test]
fn lint_broken_link_cross_section_page_not_flagged() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());

    // Section page exists in the index
    write_page(
        &wiki_root,
        "concepts/index.md",
        "---\ntitle: \"Concepts\"\ntype: section\nstatus: active\n---\n\nSection root.\n",
    );
    // Regular page links to the section slug
    write_page(
        &wiki_root,
        "concepts/alpha.md",
        "---\ntitle: \"Alpha\"\ntype: concept\nread_when: [\"x\"]\nstatus: active\n---\n\nSee [[concepts]] for overview.\n",
    );

    let engine = build_engine(dir.path(), &wiki_root);
    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("broken-link"),
            ..Default::default()
        },
    )
    .unwrap();
    let findings = findings_for_rule(&report.findings, "broken-link");

    assert!(
        findings.is_empty(),
        "link to existing section slug must not be flagged: {findings:?}"
    );
}

#[test]
fn lint_summary_mode_returns_counts_no_findings() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    // orphan: page with no incoming links
    write_page(
        &wiki_root,
        "isolated.md",
        "---\ntitle: Isolated\ntype: concept\nstatus: active\n---\n\nBody.\n",
    );
    let engine = build_engine(dir.path(), &wiki_root);

    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("orphan"),
            summary: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        report.findings.is_empty(),
        "summary mode must have empty findings"
    );
    let by_rule = report.by_rule.expect("by_rule present in summary mode");
    assert!(
        by_rule.get("orphan").copied().unwrap_or(0) >= 1,
        "orphan count >= 1"
    );
}

#[test]
fn lint_path_prefix_filters_to_subtree() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    // Two orphan pages under different prefixes
    write_page(
        &wiki_root,
        "alpha/page-a.md",
        "---\ntitle: A\ntype: concept\nstatus: active\n---\n\nBody.\n",
    );
    write_page(
        &wiki_root,
        "beta/page-b.md",
        "---\ntitle: B\ntype: concept\nstatus: active\n---\n\nBody.\n",
    );
    let engine = build_engine(dir.path(), &wiki_root);

    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("orphan"),
            path_prefix: Some("alpha"),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        report.findings.iter().all(|f| f.slug.starts_with("alpha")),
        "all findings must be under alpha/",
    );
    assert!(
        report.findings.iter().all(|f| !f.slug.starts_with("beta")),
        "beta findings must be excluded",
    );
}

#[test]
fn lint_pagination_has_more_and_next_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    // Create 5 orphan pages
    for i in 0..5u8 {
        write_page(
            &wiki_root,
            &format!("page-{i}.md"),
            &format!("---\ntitle: Page {i}\ntype: concept\nstatus: active\n---\n\nBody.\n"),
        );
    }
    let engine = build_engine(dir.path(), &wiki_root);

    let page1 = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("orphan"),
            page_size: Some(3),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(page1.findings.len(), 3);
    assert!(page1.has_more, "has_more must be true");
    let cursor = page1
        .next_cursor
        .expect("next_cursor present when has_more");
    assert_eq!(cursor, 3);

    let page2 = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("orphan"),
            page_size: Some(3),
            cursor: Some(cursor),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(page2.findings.len() <= 2);
    assert!(!page2.has_more, "last page has_more must be false");
    assert_eq!(page2.next_cursor, None);
}

#[test]
fn lint_pagination_last_page_no_next_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let wiki_root = setup_repo(dir.path());
    write_page(
        &wiki_root,
        "solo.md",
        "---\ntitle: Solo\ntype: concept\nstatus: active\n---\n\nBody.\n",
    );
    let engine = build_engine(dir.path(), &wiki_root);

    let report = run_lint(
        &engine,
        "test",
        &LintOptions {
            rules: Some("orphan"),
            page_size: Some(100),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(!report.has_more);
    assert_eq!(report.next_cursor, None);
}
