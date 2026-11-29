//! E4-T40c3 verifier (promoted): invalidation paths of the compiled tier that the worker's
//! recorded runs never reached, each held against a control machine (turbo loop, no units)
//! after EVERY `run()` call — the same complete comparison as `page_units.rs` (run outcome,
//! `save_resume` state, retired count, TLB hits):
//!
//! * a snapshot restore (`load_resume`) mid-run: the block cache's generation moves under live
//!   units;
//! * a dirty epoch (`begin_dirty_epoch`) mid-run, with the fresh bitmap inside and outside the
//!   unit arena: the layout moves under live units, and the dirty set the units leave must be
//!   the one the interpreter leaves;
//! * the decoded cache replaced (`set_block_cache_capacity`) mid-run, with the units' store
//!   being replaced every 3 instances (stale-epoch handles at the time of the clear);
//! * stores into a page that held code in an earlier cache generation: the code-page filter
//!   still answers "maybe" but `flush_page` drops nothing, so a unit's code-write exit leaves the
//!   running block in place and the loop resumes it.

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
/// A page that holds code only in an earlier block-cache generation.
const OLD_CODE: u64 = CODE + 0x7000;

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
const MARK: u64 = 4;

#[test]
fn a_snapshot_restore_mid_run_drops_live_units() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return;
    }
    let setup = work_setup(4);
    let a = build(WORK, None, false, None, &setup);
    let b = build(WORK, None, false, Some(usize::MAX), &setup);
    let mut blobs: Option<(Vec<u8>, Vec<u8>)> = None;
    let mut hook = |call: u64, a: &mut Machine, b: &mut Machine| {
        if call == 2 {
            blobs = Some((a.save_resume().unwrap(), b.save_resume().unwrap()));
        }
        if call == MARK {
            let (sa, sb) = blobs.take().expect("saved");
            a.load_resume(&sa).unwrap();
            b.load_resume(&sb).unwrap();
        }
    };
    let (before, total, _, b) = race(a, b, BUDGETS, "restore", MARK, &mut hook);
    let stats = b.page_unit_stats().unwrap();
    eprintln!("restore: units retired {before} before the restore, {total} in all; {stats:?}");
    assert!(before > 0, "units ran before the restore");
    assert!(total > before, "units ran after the restore");
}

fn dirty_epoch(arena: bool) {
    let setup = work_setup(4);
    let a = build(WORK, None, false, None, &setup);
    let b = build(WORK, None, false, Some(usize::MAX), &setup);
    let mut hook = |call: u64, a: &mut Machine, b: &mut Machine| {
        if call == MARK {
            for m in [a, b] {
                let begin = |m: &mut Machine| m.bus_mut().ram_mut().begin_dirty_epoch().unwrap();
                if arena {
                    in_arena(|| begin(m));
                } else {
                    begin(m);
                }
                m.bus_mut().ram_mut().finish_dirty_epoch(true).unwrap();
            }
        }
    };
    let label = format!("dirty epoch (arena={arena})");
    let (before, total, mut a, mut b) = race(a, b, BUDGETS, &label, MARK, &mut hook);
    eprintln!("{label}: units retired {before} before the epoch, {total} in all");
    assert!(before > 0, "{label}: units ran before the epoch");
    if arena {
        assert!(total > before, "{label}: units ran after the epoch");
    }
    // The dirty set since the epoch must be the interpreter's.
    a.bus_mut().ram_mut().begin_dirty_epoch().unwrap();
    b.bus_mut().ram_mut().begin_dirty_epoch().unwrap();
    let (ra, rb) = (a.bus_mut().ram_mut(), b.bus_mut().ram_mut());
    assert_eq!(
        ra.pending_dirty_pages(),
        rb.pending_dirty_pages(),
        "{label}: dirty page count"
    );
    assert!(
        ra.pending_dirty_pages().unwrap() > 0,
        "{label}: nothing dirty"
    );
    for page in 0..RAM_BYTES / 4096 {
        assert_eq!(
            ra.pending_page(page).is_some(),
            rb.pending_page(page).is_some(),
            "{label}: page {page} dirty"
        );
    }
}

#[test]
fn a_dirty_epoch_mid_run_moves_the_layout_under_live_units() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return;
    }
    dirty_epoch(true);
    dirty_epoch(false);
}

#[test]
fn replacing_the_decoded_cache_mid_run_drops_units_of_every_epoch() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return;
    }
    let setup = work_setup(4);
    let a = build(WORK, None, false, None, &setup);
    let b = build(WORK, None, false, Some(3), &setup);
    let mut hook = |call: u64, a: &mut Machine, b: &mut Machine| {
        if call == MARK || call == MARK + 3 {
            for m in [a, b] {
                in_arena(|| m.set_block_cache_capacity(1 << 10));
            }
        }
    };
    let (before, total, _, b) = race(a, b, BUDGETS, "cache replaced", MARK, &mut hook);
    let stats = b.page_unit_stats().unwrap();
    eprintln!("cache replaced: units retired {before} before, {total} in all; {stats:?}");
    assert!(before > 0 && total > before, "units ran before and after");
}

#[test]
fn a_code_write_to_an_old_generation_code_page_resumes_the_running_block() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return;
    }
    // OLD_CODE: `j CODE`, run once on the way in; the cache is then flushed, so the page keeps
    // its code-filter bit but no current-generation block.
    let hop = j_type((CODE as i64 - OLD_CODE as i64) as i32, 0).to_le_bytes();
    // loop: addi x10,x10,1; sd x10,0(x21); ld x11,0(x21); add x12,x12,x11; addi x31,x31,-1;
    //       bne x31,x0,loop; j EXIT
    let mut w = vec![
        i_type(1, 10, 0, 10, 0x13),
        s_type(0, 10, 21, 3),
        i_type(0, 21, 3, 11, 0x03),
        (11 << 20) | (12 << 15) | (12 << 7) | 0x33,
        i_type(-1, 31, 0, 31, 0x13),
    ];
    w.push(b_type(-(w.len() as i32) * 4, 0, 31, 1));
    w.push(j_type((EXIT - CODE) as i32 - (w.len() * 4) as i32, 0));
    let code = words(&w);
    let setup = |m: &mut Machine| {
        let r = &mut m.hart_mut().regs;
        r.write(31, 3000);
        r.write(21, OLD_CODE + 0x800);
    };
    for budgets in [&[1u64, 2, 3, 5][..], &[40, 7, 1000], &[100_000]] {
        let a = build(&code, Some((OLD_CODE, &hop)), true, None, &setup);
        let b = build(
            &code,
            Some((OLD_CODE, &hop)),
            true,
            Some(usize::MAX),
            &setup,
        );
        let label = format!("old-generation code page, budgets {budgets:?}");
        let (_, total, _, b) = race(a, b, budgets, &label, 0, &mut |_, _, _| {});
        let stats = b.page_unit_stats().unwrap();
        eprintln!("{label}: {stats:?}");
        // The loop block (6 ops) fits no budget of the first sequence: there the units are
        // only asked, never run.
        if budgets[0] >= 40 {
            assert!(total > 0, "{label}: no unit ran");
            assert!(stats.exit_code_write > 0, "{label}: no code-write exit");
        }
    }
}
