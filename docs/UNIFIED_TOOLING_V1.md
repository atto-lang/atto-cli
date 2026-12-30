# Unified CLI, IDE and MCP tooling (draft proposal)

Status: **design note.** The tooling surfaces exist but are documented
independently: `docs/IDE_PROTOCOL.md` is the Oreslang-era protocol v1, open PR
#61 defines Zed-first build/cache/deployment command contracts, and MCP servers
live in atto-index.rs and atto-coverage.rs. No document describes how
`atto`, `attoc`, Zed, language servers and AI agents relate. This note draws
the map; it changes no command.

## Surfaces today

| Surface | State | Evidence |
| --- | --- | --- |
| `attoc` (compiler) | primary | compiler flags including `--index` |
| `atto` (driver) | partial | open PR #186 moves AttoIndex CLI into `cli/src`; PR #61 Zed command contracts |
| MCP servers | per-tool | atto-index.rs MCP (open PRs #122, #129), atto-coverage.rs |
| LSP / Zed | early | `IDE_PROTOCOL.md` (Oreslang era), PR #61 draft |
| AI agents | early | Atto Agent Profile v1 via CLI/MCP (#122) |

## Proposed layering

1. **One fact layer.** `attoc --index` facts and the SQLite store are the
   shared substrate; every surface above reads them. The release contract
   (atto-spec `architecture/atto-index-release-v1.md`) already mandates
   backend-neutral versioned facts and an offline read-only MCP service — this
   doc only points surfaces at that contract.
2. **One protocol document per transport, versioned.** The Oreslang
   IDE_PROTOCOL is a historical v1; a new protocol doc should state its
   version boundary explicitly (as the org does elsewhere with
   historical-named docs) instead of editing it in place.
3. **MCP admission rules shared, not duplicated.**atto-index.rs #129
   hardens stdio admission; the coverage server and any future server adopt
   the same admission and read-only rules rather than inventing per-server
   variants.
4. **Agent surface is a consumer.** The Atto Agent Profile (#122) composes
   CLI + MCP answers; it introduces no new fact access path.

## Gaps this names

- No document enumerates which commands each surface (Zed, LSP, agent) is
  allowed to invoke; PR #61 starts this for Zed only.
- Protocol versions are not cross-referenced: nothing tells a Zed client which
  `attoc` version's fact contract to expect.
- Error/diagnostic rendering is per surface; a shared diagnostic vocabulary
  (the compiler's, not each surface's) is unclaimed.

## Evidence and next steps

No implementation. First step: after PR #61 and #186 land or are superseded,
write the surface-capability matrix for real (which surface, which command,
which fact contract version) and check it against actual `atto --help` output.
No unified-tooling claim until that matrix matches executed behavior.