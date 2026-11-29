//! E4-T40c12 verifier — the unit-lookup skip countdown must neither change guest state nor starve
//! units. With thresholds of 128 and above, a block of a still-counting page skips the next
//! `min(threshold / 64, 63)` lookups; the page's compiled unit must still take over (most of the
//! work retired through units) and the machine state must match a turbo loop without units after
//! every call. Sabotage check: a gate that never decrements (or an absurd skip) leaves the state
//! equal but collapses the unit share, which the share assertion below catches.

use jit_runtime::page_units::{Arena, WasmtimePageUnits, in_arena};
use wasm_vm_core::Machine;

#[global_allocator]
static GLOBAL: Arena = Arena;

const RAM_BYTES: usize = 1 << 20;
const DRAM: u64 = 0x8000_0000;
const STUB: u64 = DRAM;
const TRAP: u64 = DRAM + 0x800;
const CODE: u64 = DRAM + 0x1_0000;
const DATA: u64 = DRAM + 0x2_0000;
const EXIT: u64 = CODE + 0x5000;

/// E4-T40c2's gcc -O2 rv64gc program over four pages: `_start` calls `work(s1)` `s2` times.
const WORK: &[u8] = include_bytes!("../../jit-translate/tests/fixtures/page_unit_c/work.bin");

fn csrw(csr: u32, rs1: u32) -> u32 {
    (csr << 20) | (rs1 << 15) | (1 << 12) | 0x73
}

fn words(ws: &[u32]) -> Vec<u8> {
    ws.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// M-mode machine at `CODE` running `work` `calls` times; units compiled after `threshold`
/// entries if `threshold` is `Some`.
fn build(calls: u64, threshold: Option<u32>) -> Box<Machine> {
    let mut m = in_arena(|| Box::new(Machine::new(RAM_BYTES)));
    m.set_block_cache(true);
    m.set_interrupt_batching(true);
    let mut x = 0x2545_F491_4F6C_DD1Du64;
    let data: Vec<u8> = (0..0x4000)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect();
    m.load_blob(DATA, &data).unwrap();
    let jself = 0x0000_006Fu32; // j .
    m.load_blob(TRAP, &jself.to_le_bytes()).unwrap();
    m.load_blob(EXIT, &jself.to_le_bytes()).unwrap();
    m.load_blob(CODE, WORK).unwrap();
    // mtvec, PMP over everything, then `jalr x0, 0(x7)` into the program.
    let stub = [
        csrw(0x305, 8),
        csrw(0x3B0, 10),
        csrw(0x3A0, 11),
        (7 << 15) | 0x67,
    ];
    m.load_blob(STUB, &words(&stub)).unwrap();
    {
        let r = &mut m.hart_mut().regs;
        r.write(7, CODE);
        r.write(8, TRAP);
        r.write(10, u64::MAX >> 10);
        r.write(11, 0x1F);
        r.pc = STUB;
    }
    while m.hart().regs.pc != CODE {
        m.run(1);
    }
    {
        let r = &mut m.hart_mut().regs;
        r.write(2, DATA + 0x4000);
        r.write(9, DATA);
        r.write(18, calls);
        r.write(19, EXIT);
        r.write(20, DATA + 0x3000);
    }
    if let Some(threshold) = threshold {
        let host = WasmtimePageUnits::new().expect("wasmtime");
        let base = host.base();
        in_arena(|| m.set_page_unit_host(Some(Box::new(host)), threshold, base));
    }
    m
}

#[test]
fn units_take_over_through_the_skip_countdown() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop
    }
    // Skips 2, 4, 16 and 63 (capped).
    for threshold in [128u32, 256, 1024, 8192] {
        let calls = 400;
        let mut a = build(calls, None);
        let mut b = build(calls, Some(threshold));
        let mut n = 0u64;
        while a.hart().regs.pc != EXIT && a.hart().regs.pc != TRAP {
            let (ra, rb) = (a.run(100_000), b.run(100_000));
            n += 1;
            assert_eq!(ra, rb, "threshold {threshold} call {n}: outcome");
            assert_eq!(
                a.hart().regs.pc,
                b.hart().regs.pc,
                "threshold {threshold}: PC"
            );
            assert_eq!(
                a.save_resume().unwrap(),
                b.save_resume().unwrap(),
                "threshold {threshold} call {n}: machine state"
            );
            assert!(n < 1_000_000, "threshold {threshold}: no end");
        }
        assert_eq!(a.hart().regs.pc, EXIT, "threshold {threshold}: trapped");
        let stats = b.page_unit_stats().expect("units on");
        let total = b.irq_stats().retired;
        eprintln!("threshold {threshold}: {stats:?}, {total} retired in all");
        assert!(
            stats.compiled >= 1,
            "threshold {threshold}: nothing compiled"
        );
        assert!(
            stats.retired * 2 > total,
            "threshold {threshold}: units retired {} of {total}",
            stats.retired
        );
    }
}
