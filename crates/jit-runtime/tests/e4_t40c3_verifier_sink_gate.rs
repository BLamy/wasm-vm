//! E4-T40c3 verifier (promoted, round 2): the zero-record-sink gate in `run_turbo`.
//! A: host installed + observing sink (`wants_records() == true`): every callback, units never run.
//! B: host installed + zero-record sink: units run, same final hart state as the control.
//! C: host removed after units ran: a zero-record sink gets its callbacks back, records equal
//!    to the control's.

use jit_runtime::page_units::{Arena, WasmtimePageUnits, in_arena};
use wasm_vm_core::Machine;
use wasm_vm_core::bus::Bus;
use wasm_vm_core::bus::mmap::DRAM_BASE;
use wasm_vm_core::trace::{TraceRecord, TraceSink};

#[global_allocator]
static GLOBAL: Arena = Arena;

struct S {
    n: u64,
    recs: Vec<TraceRecord>,
    want: bool,
}
impl TraceSink for S {
    fn retire(&mut self, r: &TraceRecord) {
        self.n += 1;
        self.recs.push(*r);
    }
    fn wants_records(&self) -> bool {
        self.want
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
fn mk(host: bool) -> Box<Machine> {
    in_arena(|| {
        let mut m = Box::new(Machine::new(1 << 20));
        m.set_block_cache(true);
        m.set_interrupt_batching(true);
        m.set_turbo(true);
        m.hart_mut().regs.pc = DRAM_BASE;
        m.hart_mut().regs.write(3, 1_000_000);
        let b = m.bus_mut();
        b.store32(DRAM_BASE, addi(1, 1, 1)).unwrap();
        b.store32(DRAM_BASE + 4, addi(2, 2, 3)).unwrap();
        b.store32(DRAM_BASE + 8, bne(1, 3, -8)).unwrap();
        b.store32(DRAM_BASE + 12, 0x6F).unwrap();
        if host {
            let h = WasmtimePageUnits::new().unwrap();
            let base = h.base();
            m.set_page_unit_host(Some(Box::new(h)), 2, base);
        }
        m
    })
}
const N: u64 = 30_000;
#[test]
fn the_zero_record_sink_gate_follows_the_page_unit_host() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return;
    }
    let mut ctl = mk(false);
    let mut cs = S {
        n: 0,
        recs: vec![],
        want: true,
    };
    let ro = ctl.run_traced(N, &mut cs);
    assert_eq!(cs.n, N);
    // A: host + observing sink: every callback, units never run
    let mut a = mk(true);
    let mut s = S {
        n: 0,
        recs: vec![],
        want: true,
    };
    assert_eq!(a.run_traced(N, &mut s), ro);
    assert_eq!(s.recs, cs.recs, "A records");
    assert_eq!(a.hart(), ctl.hart());
    eprintln!("A stats {:?}", a.page_unit_stats());
    assert_eq!(
        a.page_unit_stats().unwrap().retired,
        0,
        "units ran under an observing sink"
    );
    // B: host + false sink: units run, same final state
    let mut b = mk(true);
    let mut s = S {
        n: 0,
        recs: vec![],
        want: false,
    };
    assert_eq!(b.run_traced(N, &mut s), ro);
    assert_eq!(b.hart(), ctl.hart(), "B state");
    let st = b.page_unit_stats().unwrap();
    eprintln!("B stats {st:?} callbacks {}", s.n);
    assert!(
        st.retired > 0,
        "units did not engage with host + false sink"
    );
    // C: host removed mid-life: false sink regains callbacks
    let mut c = mk(true);
    let mut s = S {
        n: 0,
        recs: vec![],
        want: false,
    };
    c.run_traced(N / 2, &mut s);
    assert!(c.page_unit_stats().unwrap().retired > 0);
    in_arena(|| c.set_page_unit_host(None, 2, 0));
    let mut s2 = S {
        n: 0,
        recs: vec![],
        want: false,
    };
    c.run_traced(N / 2, &mut s2);
    assert_eq!(s2.n, N / 2, "C callbacks after host removal");
    assert_eq!(s2.recs[..], cs.recs[(N / 2) as usize..], "C records");
    assert_eq!(c.hart(), ctl.hart(), "C state");
}
