# Drop ACP support

**Status**: Accepted  
**Date**: 2026-12-01  
**Issue**: #203

## Context

llm-wiki supported two protocols:
- **MCP** (Model Context Protocol) — 24 tools via rmcp
- **ACP** (Agent Client Protocol) — 6 workflow wrappers via hand-rolled server

The ACP implementation (`src/acp/`, ~1300 lines) was stuck on `agent-client-protocol`
2.2.0. Upgrading to 5.x required significant migration effort. Dependabot PR #199
was blocked.

Issue #203 researched whether `agent-client-protocol-rmcp` could bridge our existing
rmcp `McpServer` to ACP, eliminating the hand-rolled code.

## Decision

Drop ACP support entirely.

## Rationale

`agent-client-protocol-rmcp`'s MCP-over-ACP feature (`unstable_mcp_over_acp`) is
designed for **clients/proxies** to inject MCP servers into sessions — not for
agents to expose tools.

llm-wiki is a tool server. It provides tools to clients. The MCP-over-ACP bridge
solves the opposite problem: clients that want to add tools to an agent.

Given:
- No known production ACP users
- MCP provides the same 24 tools
- The protocol mismatch is fundamental, not a missing feature

Dropping ACP is the right choice.

## Consequences

- ACP clients (e.g. Zed) must migrate to MCP
- ~1300 lines of code removed
- `agent-client-protocol` dependency removed
- Dependabot PR #199 closed (no longer applicable)
- Future ACP support would require the protocol to add agent-side tool exposure

## Alternatives considered

1. **Keep hand-rolled ACP on 2.x** — rejected; maintenance burden, blocked upgrades
2. **Run as Proxy** — rejected; we have no upstream agent to proxy to
3. **Wait for protocol changes** — rejected; no indication this is planned
