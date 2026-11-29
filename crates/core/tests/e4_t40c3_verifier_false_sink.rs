//! E4-T40c3 verifier (promoted): with NO page-unit host installed, a public traced run whose sink
//! answers `wants_records() == false` must still receive one callback per retired instruction
//! when the turbo loop engages (block cache + interrupt batching on), exactly as it does on the
//! ordinary and cached paths (`retirement_capture.rs`, E5-T26p) and as `Hart::step_traced`
//! documents ("even a sink whose `wants_records()` is false remains an observing public traced
//! path"). Page units are off by default; turning on nothing must change no observable result.

use wasm_vm_core::bus::Bus;
use wasm_vm_core::bus::mmap::DRAM_BASE;
use wasm_vm_core::trace::{TraceRecord, TraceSink};
use wasm_vm_core::{Machine, RunOutcome};

const RAM_BYTES: usize = 64 * 1024;
const BUDGET: u64 = 3_000;

#[derive(Default)]
struct Records {
    records: Vec<TraceRecord>,
}

impl TraceSink for Records {
    fn retire(&mut self, record: &TraceRecord) {
        self.records.push(*record);
    }
}

#[derive(Default)]
struct FalseRecordingSink {
    records: Vec<TraceRecord>,
}

impl TraceSink for FalseRecordingSink {
    fn retire(&mut self, record: &TraceRecord) {
        self.records.push(*record);
    }

    fn wants_records(&self) -> bool {
        false
    }
}

fn addi(rd: u32, rs1: u32, imm: i32) -> u32 {
    (((imm as u32) & 0xfff) << 20) | (rs1 << 15) | (rd << 7) | 0x13
}

fn bne(rs1: u32, rs2: u32, off: i32) -> u32 {
    let o = off as u32;
    (((o >> 12) & 1) << 31)
        | (((o >> 5) & 0x3F) << 25)
        | (rs2 << 20)
        | (rs1 << 15)
        | (1 << 12)
        | (((o >> 1) & 0xF) << 8)
        | (((o >> 11) & 1) << 7)
        | 0x63
}

/// `loop: addi x1,x1,1; addi x2,x2,3; bne x1,x3,loop; j .` with x3 = 10,000 (never reached).
fn turbo_machine(turbo: bool) -> Machine {
    let mut m = Machine::new(RAM_BYTES);
    m.set_block_cache(true);
    m.set_interrupt_batching(true);
    m.set_turbo(turbo);
    m.hart_mut().regs.pc = DRAM_BASE;
    m.hart_mut().regs.write(3, 10_000);
    let bus = m.bus_mut();
    bus.store32(DRAM_BASE, addi(1, 1, 1)).unwrap();
    bus.store32(DRAM_BASE + 4, addi(2, 2, 3)).unwrap();
    bus.store32(DRAM_BASE + 8, bne(1, 3, -8)).unwrap();
    bus.store32(DRAM_BASE + 12, 0x0000_006F).unwrap();
    m
}

#[test]
fn false_sink_keeps_its_callbacks_in_the_turbo_loop_without_page_units() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop
    }
    // Positive control: a recording sink through the turbo loop.
    let mut control = turbo_machine(true);
    let mut expected = Records::default();
    assert_eq!(
        control.run_traced(BUDGET, &mut expected),
        RunOutcome::MaxInstrs
    );
    assert_eq!(expected.records.len() as u64, BUDGET);
    assert!(
        control.turbo_stats().entries > 0,
        "the turbo loop never engaged: the test would be vacuous"
    );

    // Subject: the same run with a zero-record (but observing) sink and no page-unit host.
    let mut subject = turbo_machine(true);
    assert_eq!(subject.page_unit_stats(), None, "no page-unit host");
    let mut sink = FalseRecordingSink::default();
    assert_eq!(subject.run_traced(BUDGET, &mut sink), RunOutcome::MaxInstrs);
    assert!(subject.turbo_stats().entries > 0, "turbo engaged");
    assert_eq!(subject.hart(), control.hart());
    assert_eq!(
        sink.records.len(),
        expected.records.len(),
        "the false sink lost callbacks in the turbo loop (units are off)"
    );
    assert_eq!(sink.records, expected.records);

    // And the ordinary (non-turbo) cached path gives the same records.
    let mut ordinary = turbo_machine(false);
    let mut sink = FalseRecordingSink::default();
    assert_eq!(
        ordinary.run_traced(BUDGET, &mut sink),
        RunOutcome::MaxInstrs
    );
    assert_eq!(sink.records, expected.records);
}
