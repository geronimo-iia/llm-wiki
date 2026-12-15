---
title: "Agent Context"
summary: "Orientation, invariants, and verification rules for AI agents and contributors working on llm-wiki."
last_updated: "2026-12-15"
---

# Agent Context

Git-backed wiki engine (`llm_wiki_engine` library + `llm-wiki` CLI/MCP binary; Rust `1.95`, Edition `2024`).
Not a spec — read `docs/specifications/` for contracts, `docs/implementation/` for deep dives, `docs/invariants.md` for invariants, and `docs/guides/release.md` for releases.

## Verify before finishing

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo nextest run --locked          # or: cargo test --locked
cargo test --doc --locked
cargo build --examples --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
```

When touching `src/cli.rs`, `src/main.rs`, `src/mcp/`, `src/server.rs`, `src/ops/`, or `tests-integration/`:

```bash
make validate-py                    # full Python CLI + MCP suites (or validate-py-engine / validate-py-mcp)
```

## Hard boundaries

- **Zero LLM calls or dependencies:** Never add an LLM client crate or make LLM API calls. External LLMs drive `llm-wiki` via CLI or MCP.
- **`ops::*` is the single source of truth:** Both CLI (`src/main.rs`) and MCP (`src/mcp/handlers.rs`) are thin wrappers over `src/ops/`. Side effects (graph cache refresh, logging, commits) belong in `ops::*` — never call `graph_cache.rebuild()` or duplicate side effects in callers.
- **Dual publication path (`lib` + `bin`):** `src/lib.rs` enforces `#![warn(unreachable_pub)]` and docs.rs requires zero `cargo doc` warnings. Keep `Cargo.lock` committed and use `--locked`; preserve the `rmcp >= 3.5.1` floor in `Cargo.toml`.
- **Cross-platform (Windows CI):** Gate Unix APIs with `#[cfg(unix)]`, fall back `HOME` → `USERPROFILE`, use `Path::ends_with` instead of string suffix checks, `canonicalize()` both sides in path assertions, and pass `encoding="utf-8"` in Python test file/subprocess I/O (see `docs/guides/ci-cd.md#cross-platform-test-hygiene`).

## Codebase map

| Path | Purpose |
|---|---|
| `src/lib.rs` | Public library surface (`llm_wiki_engine`); see `examples/embed.rs` |
| `src/engine.rs` | `WikiEngine`, `EngineState`, `SpaceContext`; space mounting at startup |
| `src/ops/` | One module per user-facing operation; shared by CLI and MCP |
| `src/cli.rs`, `src/main.rs` | Clap CLI definitions and thin dispatch to `ops::*` |
| `src/mcp/{tools,handlers}.rs`, `src/server.rs` | `rmcp` tool schemas, dispatch to `ops::*`, stdio/HTTP (`axum`) servers |
| `src/index_manager.rs`, `src/search.rs` | Tantivy index lifecycle (`last_commit()`, `generation()`, `reload_reader()`) and BM25 search |
| `src/graph.rs` | `WikiGraphCache`, `get_or_build_graph`, community helpers |
| `src/config.rs`, `src/spaces.rs`, `src/type_registry.rs`, `src/watch.rs` | Config, space registry, schema compilation, filesystem auto-ingest watcher |
| `tests/` | Rust integration tests (`cargo test` / `cargo nextest run`) |
| `tests-integration/` | Python end-to-end suites (`engine/` CLI, `mcp/` stdio via `uv` + `pytest`) |

## Key runtime invariants

- **`WikiEngine` state access:** Holds `pub(crate) state: Arc<RwLock<EngineState>>` (cheap to clone). External callers use `with_state(|s| ...)`; integration tests use `#[doc(hidden)] pub fn state_for_test()`.
- **CLI vs. MCP process lifetime:** CLI is **short-lived** (fresh process per command); MCP server is **long-lived** (`generation()` accumulates). Design state/cache logic for both (see `docs/invariants.md`).
- **Graph snapshot key stability:** `WikiGraphCache::WithSnapshot` keys snapshots by `index_manager.last_commit()` (HEAD SHA in `state.toml`), never by `generation()` (which resets to `0` on restart; see `docs/invariants.md#snapshot-key-stability`).

## Test patterns

- **Three-engine pattern:** Drop and recreate `WikiEngine::build` against the same tmpdir to test cross-process snapshot behavior.
- **CLI binary tests:** `Command::new(env!("CARGO_BIN_EXE_llm-wiki"))` (see `tests/cli.rs`).
- **ops test fixture:** `tests/ops/helpers.rs::setup_wiki` (2 committed pages + config).
- **Snapshot isolation:** Set `graph.snapshot = false` in test config to avoid `.snap.lz4` files unless testing snapshots directly.

## Further references

- Conventions & patterns: `docs/implementation/rust.md`, `docs/implementation/lock-patterns.md`, `docs/implementation/mcp-tool-pattern.md`
- CI & release workflows: `.github/workflows/` and `docs/guides/release.md` (`make pre-release` locally)
