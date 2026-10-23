# Faction Dynamics Engine

Rust implementation of the FDE v0.2 specification in `FDE_Documentacao_v0.2/`.
Implementation is in progress; the complete domain is not yet accepted.

## Development

Install stable Rust with Cargo, rustfmt and Clippy, plus Python 3 for the dependency-boundary check.

```sh
cargo test --workspace
bash scripts/verify.sh
```

The verification script checks formatting, warning-free Clippy, workspace tests, a core-only test build, and transitive dependency boundaries. It uses `/tmp/opencode` by default for temporary metadata; set `TMPDIR` to an existing directory on other machines.

## Architecture and progress

- `fde-types`: shared typed IDs, checked quantities and cross-layer value types.
- `fde-core`: synchronous deterministic domain, executable without environment or UI.
- `fde-environment-api`: validated partial observation snapshots and capability preflight.
- `fde-host`: external observation authority, protected-effect policies and integer configuration controls.
- Environment addons and host/game-specific authority policies remain outside core.
- `IMPLEMENTATION.md`: ordered implementation gates, ownership, verification evidence and workflow graph.
- `docs/domain-acceptance.md`: full-domain requirements; a checklist is not an implementation claim.
- `docs/decisions/`: architectural decisions, including user-specific suspension/restoration and host authority rules.
- `docs/world-execution-contract.md`: cross-store atomicity, execution phases and replay requirements for the upcoming composed World/runtime.

Original archives and specification files are preserved. Licensing in the dossier is a proposal, not an automatic license grant for this implementation.
