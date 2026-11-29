//! E4-T40c6 verifier (promoted): invalidation and exits *inside a chain of units*. The E4-T40c3 and
//! E4-T40c5 promoted verifier tests install the host outside the unit arena, so their machines never
//! get a frame -> unit table and never chain (their stats show `chains: 0`). Here the host is
//! installed in the arena (as the CLI does) and every scenario asserts that units really continued
//! in each other, held against a control machine (turbo loop, no units) after EVERY `run()` call
//! (outcome, `save_resume` state, retired count, TLB hits):
//!
//! * a two-page program: page A calls into page B (`jal`, A's unit continues in B's), B reads
//!   `time` (a bail in the chained-into unit, resolved through exit cell 1), every 16 iterations
//!   rewrites an instruction of page A (a code write in the chained-into unit, against page A's
//!   frame in exit cell 0), and returns to A (`jalr`: B's unit continues in A's — which must be
//!   the recompiled one, never the released unit the table named before the write);
//! * the same with the units' store replaced every 3 instances (a host epoch change during a
//!   compile, with table entries of the old store live);
//! * a snapshot restore and a decoded-cache replacement mid-run with chaining units.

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
/// Page B of the two-page program (A is `CODE`).
const FUNC: u64 = CODE + 0x1000;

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
fn csrr(rd: u32, csr: u32) -> u32 {
    (csr << 20) | (2 << 12) | (rd << 7) | 0x73
}
const FENCE_I: u32 = 0x0000_100F;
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
        // In the arena, as the CLI installs it: the frame -> unit table is reachable, units chain.
        in_arena(|| m.set_page_unit_host(Some(Box::new(host)), 2, base));
    }
    m
}

type Hook<'a> = &'a mut dyn FnMut(u64, &mut Machine, &mut Machine);

/// Run control `a` and subject `b` to `EXIT` with the budget sequence, comparing after every call
/// and calling `hook(call, a, b)` before each call. Returns the units' retirements before call
/// `mark` and in total.
fn race(
    mut a: Box<Machine>,
    mut b: Box<Machine>,
    budgets: &[u64],
    label: &str,
    mark: u64,
    hook: Hook<'_>,
) -> (u64, u64, Box<Machine>, Box<Machine>) {
    compare(&mut a, &mut b, label);
    let mut calls = 0u64;
    let mut before_mark = 0;
    while a.hart().regs.pc != EXIT && a.hart().regs.pc != TRAP {
        if calls == mark {
            before_mark = b.page_unit_stats().expect("units on").retired;
        }
        hook(calls, &mut a, &mut b);
        let budget = budgets[calls as usize % budgets.len()];
        let (ra, rb) = (a.run(budget), b.run(budget));
        calls += 1;
        let at = format!(
            "{label} call {calls} (budget {budget}) at {:#x}",
            a.hart().regs.pc
        );
        assert_eq!(ra, rb, "{at}: outcome");
        compare(&mut a, &mut b, &at);
        assert!(calls < 5_000_000, "{label}: no end");
    }
    assert_ne!(a.hart().regs.pc, TRAP, "{label}: the program trapped");
    assert!(
        calls > mark,
        "{label}: the run ended before the hook's call"
    );
    let total = b.page_unit_stats().expect("units on").retired;
    (before_mark, total, a, b)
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

const BUDGETS: &[u64] = &[50_000, 3, 999, 20_000];

/// The two-page program: A (at `CODE`) loops calling B (at `FUNC`), whose every 16th call patches
/// A's `patched` instruction (`addi x12, x12, x31 & 0x7ff`) and runs `fence.i`.
fn two_pages() -> (Vec<u8>, Vec<u8>) {
    // Page A.
    let mut a: Vec<u32> = Vec::new();
    let head = a.len();
    a.push(i_type(1, 10, 0, 10, 0x13)); // addi x10, x10, 1
    a.push(i_type(5, 12, 0, 12, 0x13)); // patched: addi x12, x12, 5 (rewritten by B)
    let call = a.len();
    a.push(j_type((FUNC - CODE) as i32 - (call * 4) as i32, 1)); // jal x1, FUNC
    a.push(i_type(-1, 31, 0, 31, 0x13)); // addi x31, x31, -1
    a.push(b_type((head as i32 - a.len() as i32) * 4, 0, 31, 1)); // bne x31, x0, head
    a.push(j_type((EXIT - CODE) as i32 - (a.len() * 4) as i32, 0)); // j EXIT
    // Page B.
    let mut b: Vec<u32> = vec![
        i_type(1, 13, 0, 13, 0x13),                // addi x13, x13, 1
        csrr(9, 0xC01),                            // rdtime x9 (a bail)
        (9 << 20) | (12 << 15) | (12 << 7) | 0x33, // add x12, x12, x9
        i_type(15, 31, 7, 14, 0x13),               // andi x14, x31, 15
    ];
    let skip = b.len();
    b.push(0); // bne x14, x0, over the patch
    b.push(i_type(0x7FF, 31, 7, 15, 0x13)); // andi x15, x31, 0x7ff
    b.push(i_type(20, 15, 1, 15, 0x13)); // slli x15, x15, 20
    b.push((16 << 20) | (15 << 15) | (6 << 12) | (15 << 7) | 0x33); // or x15, x15, x16
    b.push(s_type(4 - 2048, 15, 24, 2)); // sw x15, patched(page A)
    b.push(FENCE_I);
    b[skip] = b_type(((b.len() - skip) * 4) as i32, 0, 14, 1);
    b.push(i_type(2, 13, 0, 13, 0x13)); // addi x13, x13, 2
    b.push(i_type(0, 1, 0, 0, 0x67)); // jalr x0, 0(x1)
    (words(&a), words(&b))
}

fn two_page_setup(m: &mut Machine) {
    let r = &mut m.hart_mut().regs;
    r.write(31, 400);
    r.write(24, CODE + 2048);
    r.write(12, 0);
    r.write(13, 0);
    // The `addi x12, x12, 0` template.
    r.write(16, u64::from(i_type(0, 12, 0, 12, 0x13)));
}

fn two_page_machine(units: Option<usize>) -> Box<Machine> {
    let (a, b) = two_pages();
    let mut m = build(&a, None, false, units, &two_page_setup);
    // Page B, loaded after `build` reached CODE (nothing of it is cached yet).
    m.load_blob(FUNC, &b).unwrap();
    m
}

#[test]
fn exits_and_code_writes_inside_a_chain_run_the_same() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return;
    }
    for limit in [usize::MAX, 3] {
        for budgets in [
            &[1u64, 2, 3, 5][..],
            &[40, 7, 1000, 13],
            &[50_000, 3, 999],
            &[1_000_000],
        ] {
            let a = two_page_machine(None);
            let b = two_page_machine(Some(limit));
            let label = format!("two pages, store limit {limit}, budgets {budgets:?}");
            let (_, total, a, b) = race(a, b, budgets, &label, 0, &mut |_, _, _| {});
            let stats = b.page_unit_stats().unwrap();
            eprintln!("{label}: {stats:?}");
            // The loop's own result: the patched immediates were executed (not the stale 5s).
            assert_eq!(
                a.hart().regs.read(12),
                b.hart().regs.read(12),
                "{label}: x12"
            );
            if budgets[0] >= 40 {
                assert!(total > 0, "{label}: no unit ran");
                assert!(stats.chains > 100, "{label}: only {} chains", stats.chains);
                assert!(stats.exit_bail > 0, "{label}: no bail");
                assert!(stats.exit_code_write > 0, "{label}: no code write");
                assert!(stats.invalidated > 0, "{label}: page A never dropped");
            }
            if limit == 3 && budgets[0] >= 40 {
                assert!(stats.resets > 0, "{label}: the store was never replaced");
            }
        }
    }
}

#[test]
fn restore_and_cache_replacement_mid_run_with_chaining_units() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return;
    }
    // A snapshot restore at call 20 (blobs from call 10), then the decoded cache replaced at call
    // 30, on the gcc program over four pages, whose units chain.
    const SAVE: u64 = 10;
    const RESTORE: u64 = 20;
    const REPLACE: u64 = 30;
    let setup = work_setup(12);
    let a = build(WORK, None, false, None, &setup);
    let b = build(WORK, None, false, Some(usize::MAX), &setup);
    let mut blobs: Option<(Vec<u8>, Vec<u8>)> = None;
    let mut chains_before = 0;
    let mut hook = |call: u64, a: &mut Machine, b: &mut Machine| {
        if call == SAVE {
            blobs = Some((a.save_resume().unwrap(), b.save_resume().unwrap()));
        }
        if call == RESTORE {
            chains_before = b.page_unit_stats().unwrap().chains;
            let (sa, sb) = blobs.take().expect("saved");
            a.load_resume(&sa).unwrap();
            b.load_resume(&sb).unwrap();
        }
        if call == REPLACE {
            for m in [a, b] {
                in_arena(|| m.set_block_cache_capacity(1 << 10));
            }
        }
    };
    let (before, total, _, b) = race(a, b, BUDGETS, "restore + cache", RESTORE, &mut hook);
    let stats = b.page_unit_stats().unwrap();
    eprintln!("restore + cache: units retired {before} before, {total} in all; {stats:?}");
    assert!(before > 0 && total > before, "units ran before and after");
    assert!(chains_before > 0, "units chained before the restore");
    assert!(
        stats.chains > chains_before,
        "units chained after the restore"
    );
    assert!(
        stats.resets >= 2,
        "the restore and the cache replacement reset the tier"
    );
}

/// Novel attack: page B reached through two virtual mappings (its own and an alias gigapage at
/// `0x4000_0000`), alternately, so a unit continues into the same callee unit from different
/// virtual pages; B's `auipc` exposes the virtual base the callee derived from the PC its caller
/// wrote back.
#[test]
fn a_callee_reached_through_two_virtual_mappings_runs_the_same() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return;
    }
    const ALIAS: u64 = 0x4000_0000;
    let mut a: Vec<u32> = Vec::new();
    let head = a.len();
    a.push(i_type(1, 10, 0, 10, 0x13)); // addi x10, x10, 1
    a.push(i_type(1, 31, 7, 14, 0x13)); // andi x14, x31, 1
    let branch = a.len();
    a.push(0); // beq x14, x0, real
    a.push(i_type(0, 22, 0, 1, 0x67)); // jalr x1, 0(x22): B through the alias
    let skip = a.len();
    a.push(0); // j after
    let real = a.len();
    a.push(j_type((FUNC - CODE) as i32 - (real * 4) as i32, 1)); // jal x1, FUNC
    let after = a.len();
    a[branch] = b_type(((real - branch) * 4) as i32, 0, 14, 0);
    a[skip] = j_type(((after - skip) * 4) as i32, 0);
    a.push(i_type(-1, 31, 0, 31, 0x13)); // addi x31, x31, -1
    a.push(b_type((head as i32 - a.len() as i32) * 4, 0, 31, 1)); // bne x31, x0, head
    a.push(j_type((EXIT - CODE) as i32 - (a.len() * 4) as i32, 0)); // j EXIT
    let b = words(&[
        i_type(1, 13, 0, 13, 0x13),                 // addi x13, x13, 1
        (17 << 7) | 0x17,                           // auipc x17, 0
        (17 << 20) | (12 << 15) | (12 << 7) | 0x33, // add x12, x12, x17
        i_type(0, 1, 0, 0, 0x67),                   // jalr x0, 0(x1)
    ]);
    let code = words(&a);
    let setup = |m: &mut Machine| {
        let r = &mut m.hart_mut().regs;
        r.write(31, 600);
        r.write(12, 0);
        r.write(22, ALIAS + (FUNC - DRAM));
    };
    let machine = |units: Option<usize>| {
        let mut m = build(&code, None, false, units, &setup);
        m.load_blob(FUNC, &b).unwrap();
        // The alias gigapage: VA 0x4000_0000.. -> DRAM (not yet walked, so no fence is needed).
        let pte = ((DRAM >> 12) << 10) | 0xCF;
        m.load_blob(ROOT + 8 * (ALIAS >> 30), &pte.to_le_bytes())
            .unwrap();
        m
    };
    for budgets in [&[1u64, 2, 3, 5][..], &[40, 7, 1000, 13], &[1_000_000]] {
        let label = format!("alias, budgets {budgets:?}");
        let (_, total, a, b) = race(
            machine(None),
            machine(Some(usize::MAX)),
            budgets,
            &label,
            0,
            &mut |_, _, _| {},
        );
        let stats = b.page_unit_stats().unwrap();
        eprintln!("{label}: x12 {:#x}; {stats:?}", a.hart().regs.read(12));
        // Both mappings were used: 300 calls through each.
        assert_eq!(a.hart().regs.read(13), 600, "{label}: calls into B");
        if budgets[0] >= 40 {
            assert!(total > 0, "{label}: no unit ran");
            assert!(stats.chains > 200, "{label}: only {} chains", stats.chains);
        }
    }
}
