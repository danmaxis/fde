# Worker report: R0, the indexed draw

Branch: `Danilo/simul-r0-indexed-draw`
Commit: `feat(fde-core): add pure indexed draw for simul-tick` (not pushed).

## Files changed

- `crates/fde-core/src/draw.rs` (new): `DRAW_VERSION`, `domain`, `DrawKey`,
  `DrawError`, `mix64`, `draw`, `draw_below`, `drawn_order`.
- `crates/fde-core/tests/draw.rs` (new): 12 tests covering golden vectors,
  field separation, `draw_below`, `drawn_order` and purity.
- `crates/fde-core/src/lib.rs`: added `pub mod draw;` only.
- `WORKER_REPORT.md` (this file, uncommitted).

No dependency, manifest, lockfile or other file was touched. No floats, no
`unsafe`, no `HashMap`/`HashSet`.

## Test-first evidence

### 1. Before the module existed (test file written first)

`export CARGO_TARGET_DIR="$PWD/target"; cargo test -p fde-core --test draw`

```text
   Compiling fde-core v0.1.0 (/home/ai-debian/orca/workspaces/fde/simul-r0-indexed-draw/crates/fde-core)
error[E0432]: unresolved import `fde_core::draw`
 --> crates/fde-core/tests/draw.rs:1:15
  |
1 | use fde_core::draw::{
  |               ^^^^ could not find `draw` in `fde_core`

For more information about this error, try `rustc --explain E0432`.
error: could not compile `fde-core` (test "draw") due to 1 previous error
```

### 2. With the API present and `draw` temporarily returning `0`

`cargo test -p fde-core --test draw`

```text
warning: constant `GAMMA` is never used
  --> crates/fde-core/src/draw.rs:53:7
   |
53 | const GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
   |       ^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: function `mix64` is never used
  --> crates/fde-core/src/draw.rs:55:4
   |
55 | fn mix64(mut z: u64) -> u64 {
   |       ^^^^^

warning: `fde-core` (lib) generated 2 warnings
    Finished `test` profile [unoptimized + debuginfo] target(s) in 16.98s
     Running tests/draw.rs (target/debug/deps/draw-a1fd5df7db06f700)

running 12 tests
test draw_below_rejects_zero_bound ... ok
test draw_below_one_is_always_zero ... ok
test draw_is_pure ... ok
test draw_version_is_one ... ok
test drawn_order_of_nothing_is_empty ... ok
test drawn_order_refuses_duplicates ... ok
test drawn_order_ignores_input_order ... ok
test draw_below_stays_in_range ... ok
test swapping_any_two_fields_changes_the_result ... FAILED
test golden_vectors ... FAILED
test draw_below_is_approximately_uniform ... FAILED
test drawn_order_first_place_is_spread_fairly_among_thirty ... FAILED

failures:

---- swapping_any_two_fields_changes_the_result stdout ----

thread 'swapping_any_two_fields_changes_the_result' (1505930) panicked at crates/fde-core/tests/draw.rs:89:13:
assertion `left != right` failed: swapping fields 0 and 1 did not change the draw
  left: 0
 right: 0

---- golden_vectors stdout ----

thread 'golden_vectors' (1505929) panicked at crates/fde-core/tests/draw.rs:64:9:
assertion `left == right` failed: key DrawKey { seed: 0, tick: 0, domain: 0, entity: 0, alternative: 0, round: 0, draw: 0, attempt: 0 }
  left: 0
 right: 9506511659278244317
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- draw_below_is_approximately_uniform stdout ----

thread 'draw_below_is_approximately_uniform' (1505919) panicked at crates/fde-core/tests/draw.rs:152:9:
bucket 0 has 60000 draws

---- drawn_order_first_place_is_spread_fairly_among_thirty stdout ----

thread 'drawn_order_first_place_is_spread_fairly_among_thirty' (1505925) panicked at crates/fde-core/tests/draw.rs:204:5:
entity 1 came first 4096 times


failures:
    draw_below_is_approximately_uniform
    drawn_order_first_place_is_spread_fairly_among_thirty
    golden_vectors
    swapping_any_two_fields_changes_the_result

test result: FAILED. 8 passed; 4 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p fde-core --test draw`
```

### 3. After implementing the construction (passing output)

`cargo test -p fde-core --test draw`

```text
   Compiling fde-core v0.1.0 (/home/ai-debian/orca/workspaces/fde/simul-r0-indexed-draw/crates/fde-core)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 5.92s
     Running tests/draw.rs (target/debug/deps/draw-a1fd5df7db06f700)

running 12 tests
test draw_below_one_is_always_zero ... ok
test draw_below_rejects_zero_bound ... ok
test draw_version_is_one ... ok
test draw_is_pure ... ok
test drawn_order_of_nothing_is_empty ... ok
test drawn_order_refuses_duplicates ... ok
test golden_vectors ... ok
test swapping_any_two_fields_changes_the_result ... ok
test drawn_order_ignores_input_order ... ok
test draw_below_stays_in_range ... ok
test draw_below_is_approximately_uniform ... ok
test drawn_order_first_place_is_spread_fairly_among_thirty ... ok

test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.21s
```

After a test-only formatting/Clippy adjustment (`#[allow(clippy::too_many_arguments)]`
on the 8-argument test key helper, and rustfmt layout), the final verification
was:

- `cargo test -p fde-core --test draw`: 12 passed, 0 failed.
- `cargo fmt --check`: exit 0.
- `cargo clippy -p fde-core --all-targets -- -D warnings`: exit 0.

(`cargo fmt --check` initially exited 1 and Clippy initially failed on
`clippy::too_many_arguments` in the test helper; both were corrected without
changing any assertion or the construction.)

## Golden vectors

The expected values were computed independently in Python with explicit 64-bit
masking, not by the Rust code. Script run:

```python
MASK = (1 << 64) - 1
GAMMA = 0x9E37_79B9_7F4A_7C15
DRAW_VERSION = 1

def mix64(z):
    z &= MASK
    z = ((z ^ (z >> 30)) * 0xBF58_476D_1CE4_E5B9) & MASK
    z = ((z ^ (z >> 27)) * 0x94D0_49BB_1331_11EB) & MASK
    return (z ^ (z >> 31)) & MASK

def draw(seed, tick, domain, entity, alternative, round, draw, attempt):
    state = mix64(GAMMA ^ DRAW_VERSION)
    for f in (seed, tick, domain, entity, alternative, round, draw, attempt):
        state = mix64((state + GAMMA) & MASK ^ (f & MASK))
    return state

base = (1, 2, 1, 3, 4, 5, 6, 7)
keys = [
    ("all_zero", (0, 0, 0, 0, 0, 0, 0, 0)),
    ("all_max", (MASK, MASK, 0xFFFF_FFFF, MASK, MASK, 0xFFFF_FFFF, 0xFFFF_FFFF, 0xFFFF_FFFF)),
    ("base", base),
    ("base_seed", (2, 2, 1, 3, 4, 5, 6, 7)),
    ("base_tick", (1, 3, 1, 3, 4, 5, 6, 7)),
    ("base_domain", (1, 2, 2, 3, 4, 5, 6, 7)),
    ("base_entity", (1, 2, 1, 4, 4, 5, 6, 7)),
    ("base_alternative", (1, 2, 1, 3, 5, 5, 6, 7)),
    ("base_round", (1, 2, 1, 3, 4, 6, 6, 7)),
    ("base_draw", (1, 2, 1, 3, 4, 5, 7, 7)),
    ("base_attempt", (1, 2, 1, 3, 4, 5, 6, 8)),
]
for name, vals in keys:
    print(f"{name:18} {draw(*vals):#018x}")
```

Output:

```text
all_zero           0x83ede9fc886399dd
all_max            0x8c1a2566069c3501
base               0x14365ddf8557e87a
base_seed          0xda11383989a12fa5
base_tick          0x7062a36e4bd41444
base_domain        0x6dd506b5425af136
base_entity        0x64b5697918cc66ee
base_alternative   0x8f57831fe258127b
base_round         0x6d6a497c75b8749c
base_draw          0x19ba5dcc3a899d1c
base_attempt       0x153e0fe13096d215
```

## Decisions

- `draw` absorbs the eight fields in the exact fixed order from the brief via
  a `[u64; 8]` array, mixing after each field. `DRAW_VERSION` is converted with
  `u64::from`.
- `draw_below` uses `threshold = u64::MAX - (u64::MAX % bound)`, the largest
  multiple of `bound` that fits in `u64`; values `< threshold` are accepted and
  reduced with `% bound`. A zero bound returns `ZeroBound` first. Rejections
  advance `attempt` with `checked_add`; the 64-rejection limit and attempt
  overflow both return `Exhausted`.
- `drawn_order` checks duplicates by sorting a copy and comparing adjacent
  values, then sorts the entities by `(draw, entity)`. It allocates plain `Vec`s
  because no `try_reserve` convention exists in the crate (the only reservation
  found is a bounded `Vec::with_capacity` in `foundation.rs`, and the input here
  is already a slice of bounded length). No forbidden collections are used.
- `DrawError` has the three variants `ZeroBound`, `Exhausted`, `Duplicate`, with
  plain-language documentation on each public item.

## Known gaps

- None in the assigned scope. `scripts/verify.sh` was not run, as instructed;
  the coordinator runs it. No push was made.
