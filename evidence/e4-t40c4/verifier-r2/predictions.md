# E4-T40c4 round-2 verifier predictions (written before each check)

R1 diff 28eff2c04..HEAD touches only the task file and tasks/QUEUE.md; crates/ and web/dist/pkg unchanged.
R2 desktop-latency presentEchoMs = keydown -> host present call that drew row0's first change. Presents are
   scheduled by requestAnimationFrame (latest-wins), so the value is quantized to vsync: floor ~ one frame
   when guest echo work < one frame. Expect per-trial values in ~10-30 ms with medians near 16.7 in all runs.
R3 8 existing runs: per-run present-echo medians units {18.4,17.1,16.9,16.4}, interp {17.3,18.0,16.7,16.6};
   pooled units median not worse than pooled interp by more than 1 ms (i.e. within one-frame noise).
R4 one fresh interleaved pair (type, n=20, 8125): units present-echo median within +1 ms of interp
   (not worse); both near one 60 Hz frame; units echoMs (hash-probe) not worse by > 1 frame.
