# E4-T40c12 verifier predictions (written before running anything)

Diff under test: `git show 352d9f52a -- crates` (dispatch.rs `unit_skip`, turbo_units.rs `skip`/weight/`unit_skip()`, turbo.rs gate).

- P1 (guest invisibility, static): the gate in `turbo_unit` returns `UnitRun::NotRun` before touching
  `remaining_work`, `tally`, `deferred`, `page_units` or hart state; `unit_skip` is referenced only in
  dispatch.rs (field + ctor), turbo.rs (gate) and turbo_units.rs (set on `Found::Cold`) — no snapshot,
  restore, digest or trace code reads it.
- P2 (skip only on Cold): `unit_skip` is set only on the `Found::Cold` arm of `page_unit_for`; `Found::Unit`,
  `Found::Compile` (incl. declined) and layout-key mismatch never set it. Cold arises from (a) Counting below
  threshold, (b) compiled page generation mismatch (slot released), (c) compiled page entry offset not in unit
  with misses below the rebuild bound.
- P3 (skip values): unit_skip(2)=0, (127)=1 (!), (128)=2, (256)=4, (8192)=63 (cap), (131072)=63. Prediction:
  the claim "0 below a threshold of 128" is false for 64..127 (skip 1). Guest-invisible either way.
- P4 (deterministic tests): `cargo test -p wasm-vm-core --lib --release turbo` passes (100 tests) and
  `cargo test -p wasm-vm-jit-runtime --release` passes.
- P5 (browser digest): HEAD's web/dist/pkg wasm changed in 352d9f52a; `browser-units-digest.mjs web/dist/pkg
  1500000000 2,256,131072` prints MATCH for all three with digest 168c4697…c0c3f4 and units retire ≥1.2 B at
  131072 (worker: 1,281 M).
- P6 (novel attack): digest at 700000000 with thresholds 128 (skip 2) and 8192 (skip 63, capped) — both MATCH
  the interpreter, units retire a substantial share (> 50%) at each.
- P7 (sabotage): making the gate return NotRun without decrementing (skip never reaches 0) leaves the
  digests EQUIVALENT (units are guest-invisible) but collapses units retired to ~0 at threshold ≥128; the
  existing test suites (which use small thresholds, skip 0) will NOT catch it -> sufficiency gap unless a
  promoted test asserts units engage with a threshold ≥128.
- P8 (browser perf, optional): click present median for :8163 below :8160 by a few percent; node -e not worse.
