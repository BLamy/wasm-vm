//! E4-T40c5 verifier (promoted): the per-call layout key (`LayoutKey`: RAM's buffer, the dirty
//! bitmap, code-write tracking) against a Machine that moves. Every other address a unit bakes
//! in — the registers, the PC, the fast TLB's slot stamps, PMP revision and hit counter — lies
//! inside the `Machine` value itself, so moving the machine (here: into a new arena `Box`) moves
//! them while the key stays equal. The subject must still match the control after EVERY call.
//! (Passes at 3047e3749^, whose full-layout compare drops the units; fails at 3047e3749.)
//!
//! Also: loads and stores alternating between virtual pages with different translations inside
//! one unit call, which no acceptance suite did (a mutant that never re-probes after the first
//! translation passed all of them).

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
const ROOT: u64 = DRAM + 0x3_0000;
const EXIT: u64 = CODE + 0x5000;

const WORK: &[u8] = include_bytes!("../../jit-translate/tests/fixtures/page_unit_c/work.bin");

fn i_type(imm: i32, rs1: u32, f3: u32, rd: u32, op: u32) -> u32 {
    (((imm as u32) & 0xFFF) << 20) | (rs1 << 15) | (f3 << 12) | (rd << 7) | op
}
fn s_type(imm: i32, rs2: u32, rs1: u32, f3: u32) -> u32 {
    let iu = (imm as u32) & 0xFFF;
    ((iu >> 5) << 25) | (rs2 << 20) | (rs1 << 15) | (f3 << 12) | ((iu & 0x1F) << 7) | 0x23
}
fn b_type(off: i32, rs2: u32, rs1: u32, f3: u32) -> u32 {
    let o = off as u32;
    (((o >> 12) & 1) << 31)
        | (((o >> 5) & 0x3F) << 25)
        | (rs2 << 20)
        | (rs1 << 15)
        | (f3 << 12)
        | (((o >> 1) & 0xF) << 8)
        | (((o >> 11) & 1) << 7)
        | 0x63
}
fn j_type(off: i32, rd: u32) -> u32 {
    let o = off as u32;
    (((o >> 20) & 1) << 31)
        | (((o >> 1) & 0x3FF) << 21)
        | (((o >> 11) & 1) << 20)
        | (((o >> 12) & 0xFF) << 12)
        | (rd << 7)
        | 0x6F
}
fn csrw(csr: u32, rs1: u32) -> u32 {
    (csr << 20) | (rs1 << 15) | (1 << 12) | 0x73
}
const MRET: u32 = 0x3020_0073;
const SFENCE_VMA: u32 = 0x1200_0073;

fn words(ws: &[u32]) -> Vec<u8> {
    ws.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn compare(a: &mut Machine, b: &mut Machine, at: &str) {
    assert_eq!(a.hart().regs.pc, b.hart().regs.pc, "{at}: PC");
    assert_eq!(
        a.irq_stats().retired,
        b.irq_stats().retired,
        "{at}: retired"
    );
    assert_eq!(a.hart().tlb.hits(), b.hart().tlb.hits(), "{at}: TLB hits");
    let (sa, sb) = (a.save_resume().unwrap(), b.save_resume().unwrap());
    if sa != sb {
        let regs = |m: &Machine| (0..32u8).map(|r| m.hart().regs.read(r)).collect::<Vec<_>>();
        assert_eq!(regs(a), regs(b), "{at}: registers");
        for (name, csr) in [
            ("mcycle", 0xB00u16),
            ("minstret", 0xB02),
            ("time", 0xC01),
            ("mip", 0x344),
            ("mstatus", 0x300),
        ] {
            eprintln!(
                "{at}: {name} {:#x} / {:#x}",
                a.hart_mut().csr.read(csr),
                b.hart_mut().csr.read(csr)
            );
        }
        eprintln!("{at}: mtime {} / {}", a.clint_mtime(), b.clint_mtime());
        let first = sa.iter().zip(&sb).position(|(x, y)| x != y);
        panic!(
            "{at}: machine state differs (lengths {} / {}, first byte {first:?})",
            sa.len(),
            sb.len()
        );
    }
}

/// A Supervisor-mode machine at `CODE` (through `via` first, if given) with `code` loaded, data
/// at `DATA` and `setup` applied; with units (store replaced every `store_limit` instances) if
/// `store_limit` is `Some`. `flush` flushes the decoded cache after reaching `CODE`.
fn build(
    code: &[u8],
    via: Option<(u64, &[u8])>,
    flush: bool,
    store_limit: Option<usize>,
    setup: &dyn Fn(&mut Machine),
) -> Box<Machine> {
    let mut m = in_arena(|| Box::new(Machine::new(RAM_BYTES)));
    m.set_block_cache(true);
    m.set_interrupt_batching(true);
    let clint = m.enable_clint(4);
    clint.borrow_mut().mtimecmp = u64::MAX;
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
    m.load_blob(TRAP, &j_type(0, 0).to_le_bytes()).unwrap();
    m.load_blob(EXIT, &j_type(0, 0).to_le_bytes()).unwrap();
    m.load_blob(CODE, code).unwrap();
    if let Some((at, bytes)) = via {
        m.load_blob(at, bytes).unwrap();
    }
    let pte = ((DRAM >> 12) << 10) | 0xCF;
    m.load_blob(ROOT + 8 * (DRAM >> 30), &pte.to_le_bytes())
        .unwrap();
    let stub = vec![
        csrw(0x305, 8),
        csrw(0x105, 8),
        csrw(0x3B0, 10),
        csrw(0x3A0, 11),
        csrw(0x306, 11),
        csrw(0x180, 5),
        csrw(0x300, 6),
        csrw(0x341, 7),
        SFENCE_VMA,
        MRET,
    ];
    m.load_blob(STUB, &words(&stub)).unwrap();
    {
        let r = &mut m.hart_mut().regs;
        r.write(5, (8 << 60) | (ROOT >> 12));
        r.write(6, 1 << 11);
        r.write(7, via.map_or(CODE, |(at, _)| at));
        r.write(8, TRAP);
        r.write(10, u64::MAX >> 10);
        r.write(11, 0x1F);
        r.pc = STUB;
    }
    while m.hart().regs.pc != CODE {
        m.run(1);
        assert_ne!(m.hart().regs.pc, TRAP, "setup trapped");
    }
    if flush {
        m.set_block_cache(true);
    }
    setup(&mut m);
    if let Some(limit) = store_limit {
        let host = WasmtimePageUnits::new()
            .expect("wasmtime")
            .with_store_limit(limit);
        let base = host.base();
        m.set_page_unit_host(Some(Box::new(host)), 2, base);
    }
    m
}

fn work_setup(calls: u64) -> impl Fn(&mut Machine) {
    move |m: &mut Machine| {
        let r = &mut m.hart_mut().regs;
        r.write(2, DATA + 0x4000);
        r.write(9, DATA);
        r.write(18, calls);
        r.write(19, EXIT);
        r.write(20, DATA + 0x3000);
    }
}

#[test]
fn a_machine_moved_mid_run_runs_the_same_with_units() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return;
    }
    let setup = work_setup(4);
    let mut a = build(WORK, None, false, None, &setup);
    let mut b = build(WORK, None, false, Some(usize::MAX), &setup);
    let budgets: &[u64] = &[50_000, 3, 999, 20_000];
    let mut calls = 0u64;
    let mut before_move = 0;
    while a.hart().regs.pc != EXIT && a.hart().regs.pc != TRAP {
        if calls == 4 {
            before_move = b.page_unit_stats().unwrap().retired;
            let old = core::ptr::addr_of!(*b) as usize;
            b = in_arena(move || Box::new(*b));
            assert_ne!(old, core::ptr::addr_of!(*b) as usize, "the machine moved");
        }
        let budget = budgets[calls as usize % budgets.len()];
        let (ra, rb) = (a.run(budget), b.run(budget));
        calls += 1;
        let at = format!(
            "moved call {calls} (budget {budget}) at {:#x}",
            a.hart().regs.pc
        );
        assert_eq!(ra, rb, "{at}: outcome");
        compare(&mut a, &mut b, &at);
        assert!(calls < 5_000_000, "no end");
    }
    assert_ne!(a.hart().regs.pc, TRAP, "the program trapped");
    let stats = b.page_unit_stats().unwrap();
    eprintln!(
        "moved: units retired {before_move} before the move, {} in all; {stats:?}",
        stats.retired
    );
    assert!(before_move > 0, "units ran before the move");
    assert!(calls > 4, "the run outlived the move");
}

/// Loads and stores alternating, within one block, between two virtual pages with DIFFERENT
/// translations (an identity gigapage and an alias gigapage at 0xC000_0000 onto DRAM), and a
/// third page (VPNs chosen not to share a fast-TLB index, so every access hits). The per-kind one-entry translation cache must
/// re-probe on every page change: reusing the cached page's addend reads and writes the wrong RAM.
#[test]
fn alternating_pages_with_different_translations_run_the_same_with_units() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return;
    }
    const ALIAS: u64 = 0xC000_0000 - DRAM;
    let add = |rd: u32, rs1: u32, rs2: u32| (rs2 << 20) | (rs1 << 15) | (rd << 7) | 0x33;
    let mut w = vec![
        i_type(0, 20, 3, 10, 0x03),  // ld x10, 0(x20)       identity page
        i_type(0, 21, 3, 11, 0x03),  // ld x11, 0(x21)       alias page (other frame)
        add(12, 10, 11),             // add x12, x10, x11
        s_type(8, 12, 21, 3),        // sd x12, 8(x21)       alias page
        i_type(24, 22, 3, 13, 0x03), // ld x13, 24(x22)     alias page (a third frame)
        add(12, 12, 13),             // add x12, x12, x13
        s_type(16, 12, 20, 3),       // sd x12, 16(x20)      identity page
        s_type(32, 12, 22, 3),       // sd x12, 32(x22)      alias page (a third frame)
        i_type(-1, 31, 0, 31, 0x13), // addi x31, x31, -1
    ];
    let back = -(w.len() as i32) * 4;
    w.push(b_type(back, 0, 31, 1)); // bne x31, x0, top
    let out = (EXIT - CODE) as i32 - (w.len() * 4) as i32;
    w.push(j_type(out, 0));
    let code = words(&w);
    let setup = |m: &mut Machine| {
        let pte = ((DRAM >> 12) << 10) | 0xCF;
        m.load_blob(ROOT + 8 * 3, &pte.to_le_bytes()).unwrap();
        let r = &mut m.hart_mut().regs;
        r.write(31, 3000);
        r.write(20, DATA);
        r.write(21, DATA + 0x1000 + ALIAS);
        r.write(22, DATA + 0x2000 + ALIAS);
    };
    for budgets in [&[1_000_000u64][..], &[64, 1000, 5, 100_000]] {
        let mut a = build(&code, None, false, None, &setup);
        let mut b = build(&code, None, false, Some(usize::MAX), &setup);
        let mut calls = 0u64;
        while a.hart().regs.pc != EXIT && a.hart().regs.pc != TRAP {
            let budget = budgets[calls as usize % budgets.len()];
            let (ra, rb) = (a.run(budget), b.run(budget));
            calls += 1;
            let at = format!("alias {budgets:?} call {calls} at {:#x}", a.hart().regs.pc);
            assert_eq!(ra, rb, "{at}: outcome");
            compare(&mut a, &mut b, &at);
            assert!(calls < 5_000_000, "no end");
        }
        assert_ne!(a.hart().regs.pc, TRAP, "the program trapped");
        let stats = b.page_unit_stats().unwrap();
        eprintln!("alias {budgets:?}: {stats:?} of {}", b.irq_stats().retired);
        assert!(
            stats.exit_bail < 10 && stats.retired * 2 > b.irq_stats().retired,
            "units ran {} of {}",
            stats.retired,
            b.irq_stats().retired
        );
    }
}

/// E4-T40c5 round-2 verifier attack: two live machines with units, each at the other's address.
/// `mem::swap` of two boxed machines moves each (with its units) onto an address where a live,
/// DIFFERENT machine sat — the register-array address in the key must tell them apart — and a
/// second swap brings both home again, where units compiled before the first swap were already
/// released. Both subjects must match their controls (swapped identically) after every call.
#[test]
fn two_machines_swapped_mid_run_run_the_same_with_units() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return;
    }
    let (s1, s2) = (work_setup(4), work_setup(7));
    let mut a1 = build(WORK, None, false, None, &s1);
    let mut a2 = build(WORK, None, false, None, &s2);
    let mut b1 = build(WORK, None, false, Some(usize::MAX), &s1);
    let mut b2 = build(WORK, None, false, Some(usize::MAX), &s2);
    // Give the two machines different histories before the first swap.
    a2.run(777);
    b2.run(777);
    compare(&mut a2, &mut b2, "skew");
    let budgets: &[u64] = &[50_000, 3, 999, 20_000];
    let mut calls = 0u64;
    let mut swaps = 0;
    let done = |m: &Machine| m.hart().regs.pc == EXIT || m.hart().regs.pc == TRAP;
    while !(done(&a1) && done(&a2)) {
        if calls == 3 || calls == 9 {
            let before = (
                b1.page_unit_stats().unwrap().retired,
                b2.page_unit_stats().unwrap().retired,
            );
            assert!(
                before.0 > 0 && before.1 > 0,
                "units ran before swap {swaps}"
            );
            core::mem::swap(&mut *a1, &mut *a2);
            core::mem::swap(&mut *b1, &mut *b2);
            swaps += 1;
        }
        let budget = budgets[calls as usize % budgets.len()];
        for (a, b, name) in [(&mut a1, &mut b1, "first"), (&mut a2, &mut b2, "second")] {
            if done(a) {
                continue;
            }
            let (ra, rb) = (a.run(budget), b.run(budget));
            let at = format!(
                "swap {swaps} {name} call {calls} (budget {budget}) at {:#x}",
                a.hart().regs.pc
            );
            assert_eq!(ra, rb, "{at}: outcome");
            compare(a, b, &at);
        }
        calls += 1;
        assert!(calls < 5_000_000, "no end");
    }
    assert_ne!(a1.hart().regs.pc, TRAP, "the program trapped");
    assert_ne!(a2.hart().regs.pc, TRAP, "the program trapped");
    assert_eq!(swaps, 2, "both swaps happened mid-run");
    eprintln!(
        "swapped: {:?} / {:?}",
        b1.page_unit_stats().unwrap(),
        b2.page_unit_stats().unwrap()
    );
}
