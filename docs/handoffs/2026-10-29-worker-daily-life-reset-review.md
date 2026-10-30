# Focused acceptance follow-up: spatial resize mappings

## Revision and scope

- Reviewed exact revision `d74f07290fb737a225011cddf65cd8cb03804978` (`d74f072`).
- Reviewed only `crates/fde-runtime/src/scenario.rs::resize_with_space` and `crates/fde-runtime/tests/laboratory_kind.rs::an_integrated_spatial_resize_keeps_its_places_or_refuses_a_foreign_space`, plus the relevant configuration validation and approved plan context.
- Read-only review. No source, test, manifest, or lockfile edits; no commit or push.

## Finding and reasoning

No concrete defect found in the focused change. `resize_with_space` captures the rebuilt fixture's generated activity mapping before restoring the prior configuration, then inserts each generated mapping with `entry(kind).or_insert(activity)`. This satisfies the missing-template invariant enforced by `RuntimeConfig::validate` while preserving any pre-existing user mapping for the same action kind. Since it only adds missing mapping entries, the change leaves declared needs, actor selection, explicit mapping overrides, and the existing default-versus-custom event-budget logic intact.

This handles a nonspatial FDE-15 fixture resized into the connected FDE-15 form: the newly generated `SeekSafety`, `Comfort`, and `Wellbeing` action kinds receive mappings; a caller's customized `Work -> Sheltered` mapping remains in force. Standard and other nonspatial rebuilds receive the same generated mappings they previously had, and `or_insert` does not rewrite mappings already present. The test also checks that rejecting a foreign space leaves the saved runtime byte-identical. The generated fixture and ordered map make the merge deterministic; a reset/replay that repeats the same resize inputs therefore reproduces the same effective config. The shown test does not itself exercise save/replay after a successful resize, but the reviewed code path introduces no nondeterministic input or audit-state mutation.

## Evidence and recommendation

- **Tests not run by this reviewer**, per assignment. Coordinator-supplied evidence: the pre-fix focused test failed with `InvalidConfig` in `/tmp/fde-daily-spatial-reset-red.log`; post-fix `laboratory_kind` passed 14/14 and `kind_reset` passed 8/8 in `/tmp/fde-daily-spatial-reset-green.log`. Coordinator owns the integrated verification rerun `/tmp/fde-daily-final-verify-reset.log`.
- **Recommendation:** accept this focused resize fix, subject to the coordinator's integrated verification gate. No focused acceptance blocker identified.
- Remaining gate: coordinator completion/review of the integrated `scripts/verify.sh` run. No unrelated Stage 1 or Stage 2 scope was reviewed here.
