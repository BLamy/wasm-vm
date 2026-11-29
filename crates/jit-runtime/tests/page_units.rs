//! E4-T40c3 — the turbo loop with compiled page units against the turbo loop without them.
//!
//! Two machines run the same guest program, one run() call at a time with the same budgets: a
//! control (turbo loop, no units) and a subject (turbo loop with `WasmtimePageUnits`, pages
//! compiled after two entries). After EVERY call the run outcome, the complete serialized machine
//! state (`save_resume`: registers, CSRs and counters, the `time` shadow, devices, RAM), the
//! retire counter and the TLB hit count must be identical. Budgets of 1, 2, 3, 7, ... make the
//! budget expire on every op of every block, a CLINT deadline makes the timer horizon cut runs
//! short, and the subject must actually have run its instructions through units.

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

/// gcc -O2 rv64gc code over four pages (E4-T40c2's recorded block set): `_start` calls
/// `work(s1)` `s2` times, storing each result at `s4`, then jumps to `s3`.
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
const MRET: u32 = 0x3020_0073;
const SFENCE_VMA: u32 = 0x1200_0073;
const FENCE_I: u32 = 0x0000_100F;

fn words(ws: &[u32]) -> Vec<u8> {
    ws.iter().flat_map(|w| w.to_le_bytes()).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Machine,
    Supervisor,
    /// M-mode with the machine timer interrupt enabled and taken: the handler at `INT` counts
    /// interrupts at `IRQ_COUNT` and re-arms the deadline `REARM` ticks later.
    MachineTimer,
}

const INT: u64 = DRAM + 0x900;
const IRQ_COUNT: u64 = DRAM + 0xF00;
const REARM: i32 = 137;

/// The timer handler: t0/t1 saved in mscratch/sscratch, `mtimecmp = mtime + REARM`, the count
/// incremented, registers restored, `mret`.
fn timer_handler() -> Vec<u8> {
    let count_off = (IRQ_COUNT - (INT + 7 * 4)) as i32;
    words(&[
        csrw(0x340, 5),                   // csrw mscratch, t0
        csrw(0x140, 6),                   // csrw sscratch, t1
        (0x200C << 12) | (5 << 7) | 0x37, // lui t0, 0x200C   (CLINT + 0xC000)
        i_type(-8, 5, 3, 6, 0x03),        // ld t1, -8(t0)    (mtime at +0xBFF8)
        i_type(REARM, 6, 0, 6, 0x13),     // addi t1, t1, REARM
        (0x2004 << 12) | (5 << 7) | 0x37, // lui t0, 0x2004   (mtimecmp at +0x4000)
        s_type(0, 6, 5, 3),               // sd t1, 0(t0)
        0x0000_0297,                      // auipc t0, 0
        i_type(count_off, 5, 3, 6, 0x03), // ld t1, count(t0)
        i_type(1, 6, 0, 6, 0x13),         // addi t1, t1, 1
        s_type(count_off, 6, 5, 3),       // sd t1, count(t0)
        csrr(6, 0x140),                   // csrr t1, sscratch
        csrr(5, 0x340),                   // csrr t0, mscratch
        MRET,
    ])
}

/// A machine at `entry` (in `mode`) with `code` at `CODE`, random data, and `setup` applied to
/// its registers; with a CLINT whose deadline is `deadline` (retirements / 4 ticks), if any.
fn build(
    code: &[u8],
    mode: Mode,
    deadline: Option<u64>,
    units: bool,
    setup: &dyn Fn(&mut Machine),
) -> Box<Machine> {
    build_with(code, mode, deadline, units.then_some(usize::MAX), setup)
}

/// [`build`], with the units' store replaced every `store_limit` instances (`None`: no units).
fn build_with(
    code: &[u8],
    mode: Mode,
    deadline: Option<u64>,
    store_limit: Option<usize>,
    setup: &dyn Fn(&mut Machine),
) -> Box<Machine> {
    let mut m = in_arena(|| Box::new(Machine::new(RAM_BYTES)));
    m.set_block_cache(true);
    m.set_interrupt_batching(true);
    let clint = m.enable_clint(4);
    clint.borrow_mut().mtimecmp = deadline.unwrap_or(u64::MAX);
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
    let pte = ((DRAM >> 12) << 10) | 0xCF;
    m.load_blob(ROOT + 8 * (DRAM >> 30), &pte.to_le_bytes())
        .unwrap();
    // mtvec, stvec, PMP over everything, and mcounteren so S-mode may read cycle/time/instret.
    let mut stub = vec![
        csrw(0x305, 8),
        csrw(0x105, 8),
        csrw(0x3B0, 10),
        csrw(0x3A0, 11),
        csrw(0x306, 11),
    ];
    if mode == Mode::MachineTimer {
        m.load_blob(INT, &timer_handler()).unwrap();
        // mtvec = the handler, mie.MTIE, mstatus.MIE, then into the program.
        stub.extend([
            csrw(0x305, 9),
            csrw(0x304, 13),
            csrw(0x300, 14),
            i_type(0, 7, 0, 0, 0x67),
        ]);
    } else if mode == Mode::Machine {
        stub.push(i_type(0, 7, 0, 0, 0x67));
    } else {
        stub.extend([
            csrw(0x180, 5),
            csrw(0x300, 6),
            csrw(0x341, 7),
            SFENCE_VMA,
            MRET,
        ]);
    }
    m.load_blob(STUB, &words(&stub)).unwrap();
    {
        let r = &mut m.hart_mut().regs;
        r.write(5, (8 << 60) | (ROOT >> 12));
        r.write(6, 1 << 11);
        r.write(7, CODE);
        r.write(8, TRAP);
        r.write(9, INT);
        r.write(13, 1 << 7);
        r.write(14, 1 << 3);
        r.write(10, u64::MAX >> 10);
        r.write(11, 0x1F);
        r.pc = STUB;
    }
    while m.hart().regs.pc != CODE {
        m.run(1);
    }
    setup(&mut m);
    if let Some(limit) = store_limit {
        let host = WasmtimePageUnits::new()
            .expect("wasmtime")
            .with_store_limit(limit);
        let base = host.base();
        // In the arena: the machine's frame → unit table is read by units (E4-T40c6).
        in_arena(|| m.set_page_unit_host(Some(Box::new(host)), 2, base));
    }
    m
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

struct Run {
    invalidated: u64,
    chains: u64,
    calls: u64,
    unit_retired: u64,
    total_retired: u64,
}

/// Run control and subject to `exit` with the budget sequence, comparing after every call.
fn race(mut a: Box<Machine>, mut b: Box<Machine>, exit: u64, budgets: &[u64], label: &str) -> Run {
    race_ref(&mut a, &mut b, exit, budgets, label)
}

/// [`race`] on borrowed machines (to inspect them afterwards).
fn race_ref(a: &mut Machine, b: &mut Machine, exit: u64, budgets: &[u64], label: &str) -> Run {
    compare(a, b, label);
    let mut k = 0usize;
    let mut calls = 0u64;
    while a.hart().regs.pc != exit && a.hart().regs.pc != TRAP {
        let budget = budgets[k % budgets.len()];
        k += 1;
        let (ra, rb) = (a.run(budget), b.run(budget));
        calls += 1;
        let at = format!(
            "{label} call {calls} (budget {budget}) at {:#x}",
            a.hart().regs.pc
        );
        assert_eq!(ra, rb, "{at}: outcome");
        compare(a, b, &at);
        assert!(calls < 20_000_000, "{label}: no end");
    }
    assert_ne!(a.hart().regs.pc, TRAP, "{label}: the program trapped");
    let stats = b.page_unit_stats().expect("units on");
    Run {
        invalidated: stats.invalidated,
        chains: stats.chains,
        calls,
        unit_retired: stats.retired,
        total_retired: b.irq_stats().retired,
    }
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
fn compiled_c_runs_the_same_with_units_at_every_budget() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop
    }
    for mode in [Mode::Machine, Mode::Supervisor] {
        for budgets in [&[1u64, 2, 3, 7][..], &[64, 1000, 5, 100_000], &[1_000_000]] {
            let setup = work_setup(3);
            let a = build(WORK, mode, None, false, &setup);
            let b = build(WORK, mode, None, true, &setup);
            let label = format!("work.bin {mode:?} budgets {budgets:?}");
            let r = race(a, b, EXIT, budgets, &label);
            eprintln!(
                "{label}: {} calls, {} of {} retired through units, {} chains",
                r.calls, r.unit_retired, r.total_retired, r.chains
            );
            // Whole blocks only fit large budgets; with budgets of a few instructions most of the
            // work is interpreted, but units still run.
            let majority =
                budgets.iter().all(|&b| b >= 1000) || budgets.len() > 3 && budgets[3] >= 1000;
            // E4-T40c6: the program's functions sit on four pages; with large budgets units continue in
            // each other instead of returning to the turbo loop at every page change.
            assert!(
                !majority || r.chains > 50,
                "{label}: only {} chains",
                r.chains
            );
            assert!(
                r.unit_retired > 0 && (!majority || r.unit_retired * 2 > r.total_retired),
                "{label}: units ran {} of {}",
                r.unit_retired,
                r.total_retired
            );
        }
    }
}

#[test]
fn the_timer_horizon_stops_units_where_it_stops_the_loop() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop
    }
    // Timer interrupts taken every REARM ticks (4 retirements a tick), from a first deadline
    // inside the run. The turbo loop must stop at the first block boundary at or past each
    // deadline — with units exactly as without — or the interrupt is taken at another
    // instruction (mepc, the interrupted registers, the handler's count) and the states differ.
    for deadline in [500u64, 20_011] {
        let setup = work_setup(2);
        let a = build(WORK, Mode::MachineTimer, Some(deadline), false, &setup);
        let b = build(WORK, Mode::MachineTimer, Some(deadline), true, &setup);
        let label = format!("work.bin timer every {REARM} ticks from {deadline}");
        let mut a2 = a;
        let mut b2 = b;
        let r = race_ref(&mut a2, &mut b2, EXIT, &[50_000, 3, 999], &label);
        let mut count = [0u8; 8];
        a2.bus_mut()
            .ram()
            .read_slice(IRQ_COUNT, &mut count)
            .unwrap();
        let taken = u64::from_le_bytes(count);
        eprintln!(
            "{label}: {taken} interrupts, {} of {} retired through units",
            r.unit_retired, r.total_retired
        );
        assert!(
            taken > 50,
            "{label}: only {taken} timer interrupts were taken"
        );
        assert!(
            r.unit_retired * 2 > r.total_retired,
            "{label}: units ran {} of {}",
            r.unit_retired,
            r.total_retired
        );
    }
}

/// A loop that reads `time` (the shadow the deferred accounting must keep exact), stores into
/// its own code page (data area and, every 16 iterations, a live instruction it then executes,
/// followed by `fence.i`), and does arithmetic and loads/stores.
fn smc_program() -> Vec<u8> {
    let mut w: Vec<u32> = Vec::new();
    // x31 counter, x24 = CODE + 2048, x20 = DATA + 2048, x13 = imm patch template
    let head = w.len();
    w.push(csrr(9, 0xC01)); // rdtime x9
    w.push(i_type(1, 9, 0, 10, 0x13)); // addi x10, x9, 1
    w.push(s_type(0x700 - 2048, 10, 24, 3)); // sd x10, 0x700(code page)
    w.push(i_type(8, 20, 3, 11, 0x03)); // ld x11, 8(x20)
    w.push((11 << 20) | (10 << 15) | (10 << 7) | 0x33); // add x10, x10, x11
    w.push(s_type(16, 10, 20, 3)); // sd x10, 16(x20)
    let patched = w.len();
    w.push(i_type(5, 12, 0, 12, 0x13)); // addi x12, x12, 5   (rewritten below)
    w.push(i_type(15, 31, 7, 14, 0x13)); // andi x14, x31, 15
    let skip = w.len();
    w.push(0); // bne x14, x0, over the patch
    // The patch: `patched` becomes `addi x12, x12, x31 & 0x7ff`, then fence.i.
    w.push(i_type(0x7FF, 31, 7, 15, 0x13)); // andi x15, x31, 0x7ff
    w.push(i_type(20, 15, 1, 15, 0x13)); // slli x15, x15, 20
    w.push((16 << 20) | (15 << 15) | (6 << 12) | (15 << 7) | 0x33); // or x15, x15, x16
    w.push(s_type((patched as i32) * 4 - 2048, 15, 24, 2)); // sw x15, patched(code page)
    w.push(FENCE_I);
    let after = w.len();
    w[skip] = b_type(((after - skip) * 4) as i32, 0, 14, 1);
    w.push(i_type(-1, 31, 0, 31, 0x13)); // addi x31, x31, -1
    let back = (head as i32 - w.len() as i32) * 4;
    w.push(b_type(back, 0, 31, 1)); // bne x31, x0, head
    let out = (EXIT - CODE) as i32 - (w.len() * 4) as i32;
    w.push(j_type(out, 0));
    words(&w)
}

#[test]
fn time_reads_and_self_modifying_code_run_the_same_with_units() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop
    }
    let code = smc_program();
    let setup = |m: &mut Machine| {
        let r = &mut m.hart_mut().regs;
        r.write(31, 200);
        r.write(24, CODE + 2048);
        r.write(20, DATA + 2048);
        r.write(12, 0);
        // The `addi x12, x12, 0` template: rd = rs1 = x12.
        r.write(16, u64::from(i_type(0, 12, 0, 12, 0x13)));
    };
    for budgets in [&[1u64, 2, 3, 5][..], &[40, 7, 1000], &[100_000]] {
        let a = build(&code, Mode::Supervisor, Some(3_000), false, &setup);
        let b = build(&code, Mode::Supervisor, Some(3_000), true, &setup);
        let label = format!("smc budgets {budgets:?}");
        let r = race(a, b, EXIT, budgets, &label);
        eprintln!(
            "{label}: {} calls, {} of {} retired through units",
            r.calls, r.unit_retired, r.total_retired
        );
        assert!(r.unit_retired > 0, "{label}: no unit ran");
    }
}

#[test]
fn units_survive_their_store_being_replaced() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop
    }
    // A store replaced every 3 instances: every unit is dropped again and again (a new host
    // epoch), and the machine must notice, never call a stale handle, and compile again.
    let setup = work_setup(3);
    let a = build(WORK, Mode::Supervisor, None, false, &setup);
    let b = build_with(WORK, Mode::Supervisor, None, Some(3), &setup);
    let r = race(a, b, EXIT, &[50_000, 777], "work.bin store limit 3");
    eprintln!(
        "store limit 3: {} of {} retired through units",
        r.unit_retired, r.total_retired
    );
    assert!(r.unit_retired * 2 > r.total_retired);
    assert!(
        r.invalidated > 2,
        "the store was replaced: {} units dropped",
        r.invalidated
    );
}
