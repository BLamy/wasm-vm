# E4-T40c4 verifier predictions (written before inspecting the corresponding state)

P1 digest differential, HEAD web/dist/pkg, 1.5 B, thresholds 2,256,131072: interpreter rerun REPRODUCIBLE;
   all three thresholds MATCH digest 168c4697...c0c3f4 with retired == 1500000000; units' stats.retired
   ~97/97/85% of N. Exit 0.
P1b novel variation, 700000000 instructions, thresholds 1,131072: EQUIVALENT; threshold 1 compiles more pages
   than 2 and still matches; 131072 at 700 M retires a lower share than at 1.5 B (fewer pages hot yet) but > 0.
P1c sabotage (one emitter line in crates/jit-translate/src/page_unit.rs perturbed, bundle rebuilt to a scratch
   copy): differential exits 1 with NOT EQUIVALENT (some threshold DIFFERENT), interpreter still REPRODUCIBLE.
P2 default: `?pages=0` -> main.js Number("0")||0 = 0 -> loader skips enablePageUnits (Number(0)>0 false);
   pageUnits stats null in the interp runs. 131072 appears only in replayDesktopBootOptions; other guests pass
   opts.pageUnits undefined -> loader default 0.
P3 browser re-measure, one interleaved pair, click+node, n=15: units click present median lower than interp by
   ~5-10 ms (direction: units faster), node -e ~0.85 s vs ~1.2 s (units faster by >20%).
   Key echo: claim itself says parity; acceptance says "faster by a stated margin" -> predict criterion NOT met
   for key echo as written.
P4 coverage: main.js default line executed by default runs (pageUnits stats non-null); ?pages=0 branch by interp
   runs; roadmap row declarative (waived).
