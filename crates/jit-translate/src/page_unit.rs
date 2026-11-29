//! E4-T40c2: page units — one WebAssembly function for the decoded blocks of one physical code
//! page, run by the turbo loop's compiled tier (`wasm_vm_core::turbo_jit` holds the contract).
//!
//! [`compile_page`] turns the cached blocks of one 4 KiB physical page into a module exporting
//!
//! ```text
//! run(entry_offset: i32, budget: i64, horizon: i64,
//!     load_ctx: i64, store_ctx: i64, pmp_rev: i64, fetch_ctx: i64) -> i64
//! ```
//!
//! over an imported memory `env.mem`: the memory the machine itself lives in (in the browser, the
//! Rust module's own memory). It works on the machine in place through the addresses of a
//! [`TurboLayout`] and returns a packed [`wasm_vm_core::turbo_jit::UnitExit`].
//!
//! # Shape
//!
//! A dispatch loop: `br_table` on the page offset selects a block; a block's code ends by setting
//! the next page offset and branching back to the loop (a transfer to the same virtual page) or by
//! leaving at a block boundary (anything else). Every exit — a boundary, a bail, a code write —
//! branches to one shared tail that writes the machine state back and returns. The unit is
//! position-independent in the virtual address space: the page's virtual base is the PC at entry
//! with the low 12 bits cleared, so the one unit serves every virtual mapping of its page.
//!
//! # Semantics
//!
//! Every op is a transcription of what the turbo loop does inline for it: integer ops of
//! `Hart::integer_result`, and the loads, stores, branches and jumps of `Hart::turbo_step`, with the
//! same fast-TLB probe and hit accounting, the same dirty-bitmap mark and the same code-filter test
//! after a store. An op with no transcription ends the unit's run at that op ([`UNIT_BAIL`]); the
//! interpreter runs it.
//!
//! # What a call keeps in locals (E4-T40c4)
//!
//! Nothing a unit can do changes the fast TLB, the PMP revision, the code-page filter or which
//! dirty bits are set except by setting more (any op that could is not compiled), so within one
//! call a unit keeps, in locals:
//!
//! * the integer registers the unit uses, loaded at entry and the written ones stored at the exit;
//! * the TLB hit count, added to the counter at the exit;
//! * for loads and for stores, the last page translated (its RAM offset and whether its hit is
//!   architectural): an access to the same page skips the probe, and a probe is a call to one
//!   shared function per module;
//! * whether the page's fetch entry is live (checked once, at entry) and whether its hit counts;
//! * the last page marked dirty and the last frame the code filter cleared.
//!
//! The fast TLB entry a probe finds is required to map a page lying wholly in RAM (a fast entry
//! only ever does), so an aligned access in it needs no further range check.
//!
//! # Continuing in another page's unit (E4-T40c6)
//!
//! With a frame → unit table in the layout, a transfer to another virtual page probes that page's
//! fetch entry; if it is live and its RAM frame has a unit, the unit writes the machine state back
//! (registers, hits, PC), counts the continuation in exit cell 2, and tail-calls the other unit
//! through the imported `env.table` with its retired count and last completed block, flagged as a
//! continuation so the callee enters its first block like a later one (horizon, fetch entry, fetch
//! hit). Otherwise it leaves at the boundary as before. Every unit's exit tail records its own frame
//! in exit cell 1, so the turbo loop resolves a bail or code write against the unit that stopped.

use alloc::vec;
use alloc::vec::Vec;
use wasm_emit::{
    BlockType, ExportKind, FuncBuilder, FuncType, Limits, MemType, ModuleBuilder, RefType,
    TableType, ValType,
};
use wasm_vm_core::decode::{AmoOp, Instr};
use wasm_vm_core::dispatch::{DecodedBlock, MicroOp, is_terminator};
use wasm_vm_core::turbo_jit::{TurboLayout, UNIT_BAIL, UNIT_BOUNDARY, UNIT_CODE_WRITE};

/// Page size and the number of 2-byte entry slots in a page.
const PAGE: u64 = 4096;
const SLOTS: usize = (PAGE / 2) as usize;

/// Fast-TLB rows, in entry-array order.
const KIND_FETCH: u64 = 0;
const KIND_LOAD: u64 = 1;
const KIND_STORE: u64 = 2;

// `run`'s parameters.
const P_ENTRY: u32 = 0;
const P_BUDGET: u32 = 1;
const P_HORIZON: u32 = 2;
const P_LOAD_CTX: u32 = 3;
const P_STORE_CTX: u32 = 4;
const P_PMP_REV: u32 = 5;
const P_FETCH_CTX: u32 = 6;
/// E4-T40c6: what a chained call carries in: the retired count so far, the last completed block's
/// `ops << 40 | block << 48` (0: none yet), and 1 when the call is a continuation (its first block is
/// then entered like any later block: horizon, fetch entry and fetch hit).
const P_RET0: u32 = 7;
const P_LAST0: u32 = 8;
const P_CHAINED: u32 = 9;

/// Module type indices: the probe's, then `run`'s.
const T_RUN: u32 = 1;

/// `run`'s parameters (see the module docs and `P_*`).
const RUN_PARAMS: [ValType; 10] = [
    ValType::I32,
    ValType::I64,
    ValType::I64,
    ValType::I64,
    ValType::I64,
    ValType::I64,
    ValType::I64,
    ValType::I64,
    ValType::I64,
    ValType::I32,
];

/// Module function indices: the shared probe, then `run`.
const F_PROBE: u32 = 0;

/// A compiled page.
#[derive(Debug, Clone)]
pub struct PageUnit {
    /// The physical page frame (`phys >> 12`).
    pub frame: u64,
    /// The module bytes.
    pub wasm: Vec<u8>,
    /// Page offset of each unit block, in unit block order (the `block` of a
    /// [`wasm_vm_core::turbo_jit::UnitExit`] indexes this).
    pub offsets: Vec<u16>,
    /// For each unit block, its index in the slice given to [`compile_page`].
    pub sources: Vec<usize>,
    /// Ops compiled, over all blocks (each block up to its first op with no transcription).
    pub compiled_ops: usize,
}

/// Whether the unit compiles `instr`.
pub fn unit_compiles(instr: &Instr) -> bool {
    use Instr::*;
    matches!(
        instr,
        Lui { .. }
            | Auipc { .. }
            | Addi { .. }
            | Slti { .. }
            | Sltiu { .. }
            | Xori { .. }
            | Ori { .. }
            | Andi { .. }
            | Slli { .. }
            | Srli { .. }
            | Srai { .. }
            | Addiw { .. }
            | Slliw { .. }
            | Srliw { .. }
            | Sraiw { .. }
            | Add { .. }
            | Sub { .. }
            | Sll { .. }
            | Slt { .. }
            | Sltu { .. }
            | Xor { .. }
            | Srl { .. }
            | Sra { .. }
            | Or { .. }
            | And { .. }
            | Addw { .. }
            | Subw { .. }
            | Sllw { .. }
            | Srlw { .. }
            | Sraw { .. }
            | Mul { .. }
            | Mulh { .. }
            | Mulhsu { .. }
            | Mulhu { .. }
            | Div { .. }
            | Divu { .. }
            | Rem { .. }
            | Remu { .. }
            | Mulw { .. }
            | Divw { .. }
            | Divuw { .. }
            | Remw { .. }
            | Remuw { .. }
            | Ld { .. }
            | Lw { .. }
            | Lwu { .. }
            | Lh { .. }
            | Lhu { .. }
            | Lb { .. }
            | Lbu { .. }
            | Sd { .. }
            | Sw { .. }
            | Sh { .. }
            | Sb { .. }
            | Beq { .. }
            | Bne { .. }
            | Blt { .. }
            | Bge { .. }
            | Bltu { .. }
            | Bgeu { .. }
            | Jal { .. }
            | Jalr { .. }
            | Fence { .. }
            | AmoW { .. }
            | AmoD { .. }
    )
}

fn addr(a: u32) -> i32 {
    a as i32
}

#[derive(Clone, Copy)]
enum DivOp {
    Div,
    Divu,
    Rem,
    Remu,
}

#[derive(Clone, Copy)]
enum MulhOp {
    Ss,
    Su,
    Uu,
}

/// The per-kind translation cache of a call (loads: 0, stores: 1).
#[derive(Clone, Copy)]
struct Tc {
    /// i64: the virtual page number cached (`-1`: none).
    vpn: u32,
    /// i64: `addend - ram_base` (RAM offset = va + this).
    add: u32,
    /// i64: 1 if the entry's hit is architectural.
    arch: u32,
}

struct Emitter<'a> {
    f: FuncBuilder,
    l: &'a TurboLayout,
    /// Locals of x1..x31 (index 0 unused).
    xr: [u32; 32],
    /// Registers read / written by the code emitted so far.
    used: u32,
    written: u32,
    /// i64: the page's virtual base address.
    page_va: u32,
    /// i32: the page offset to dispatch on.
    off: u32,
    /// i64: the virtual address a boundary exit leaves at.
    next: u32,
    /// i64: instructions retired so far.
    ret: u32,
    /// i64: `ops << 40 | block << 48` of the last block completed (0 before any).
    last: u32,
    /// i32: 1 until the first block has been entered.
    first: u32,
    /// i32: the page's fetch entry is live and maps this page; i64: its hit (0 or 1).
    fetch_ok: u32,
    fetch_arch: u32,
    /// i64: TLB hits counted this call.
    hits: u32,
    /// The exit: the PC to leave at and the packed result.
    exit_pc: u32,
    exit_code: u32,
    tc: [Tc; 2],
    /// i64: the last RAM page marked dirty (`-1`: none) and the last frame the code filter
    /// cleared (`-1`: none).
    ldirty: u32,
    lclear: u32,
    // Scratch.
    a: u32,
    v: u32,
    s: u32,
    t: u32,
    e: u32,
    /// i64 scratch for the M extension.
    m: [u32; 6],
    /// i32 scratch for the 32-bit divides.
    w: [u32; 3],
    /// Offset -> unit block index.
    index_of: Vec<Option<u16>>,
    /// Number of unit blocks (for branch depths).
    nblocks: usize,
    /// The block being emitted.
    cur: usize,
    /// Control frames opened inside the current block's code (each `if` adds one).
    cur_depth_bias: u32,
    /// E4-T40c6: transfers to another virtual page continue in that page's unit when it has one.
    chains: bool,
}

impl Emitter<'_> {
    // ── registers ────────────────────────────────────────────────────────────────────────────

    fn reg(&mut self, r: u8) {
        if r == 0 {
            self.f.i64_const(0);
        } else {
            self.used |= 1 << r;
            self.f.local_get(self.xr[r as usize]);
        }
    }

    fn reg_i32(&mut self, r: u8) {
        self.reg(r);
        self.f.i32_wrap_i64();
    }

    /// `x[rd] = value`. Every value expression here is pure, so for x0 nothing is emitted.
    fn set(&mut self, rd: u8, value: impl FnOnce(&mut Self)) {
        if rd != 0 {
            value(self);
            self.used |= 1 << rd;
            self.written |= 1 << rd;
            self.f.local_set(self.xr[rd as usize]);
        }
    }

    /// Push the virtual address `page_va + off` (`off` may lie outside the page).
    fn va(&mut self, off: i64) {
        self.f.local_get(self.page_va);
        if off != 0 {
            self.f.i64_const(off);
            self.f.i64_add();
        }
    }

    // ── exits ────────────────────────────────────────────────────────────────────────────────

    /// Branch depth, from the current point of the current block's code, of the loop
    /// (`top == true`) or of the boundary-exit block.
    fn depth(&self, top: bool) -> u32 {
        let exit = (self.nblocks - 1 - self.cur) as u32 + self.cur_depth_bias;
        if top { exit + 1 } else { exit }
    }

    /// Leave with `ret + retired | status << 32 | op << 40 | block << 48` and the PC at `pc`.
    fn ret(&mut self, retired: u32, status: u8, op: u32, pc: impl FnOnce(&mut Self)) {
        pc(self);
        self.f.local_set(self.exit_pc);
        self.f.local_get(self.ret);
        let packed = u64::from(retired)
            | u64::from(status) << 32
            | u64::from(op) << 40
            | (self.cur as u64) << 48;
        self.f.i64_const(packed as i64);
        self.f.i64_add();
        self.f.local_set(self.exit_code);
        // The shared tail follows `$out`, outside the loop and the chain block.
        let d = self.depth(true) + 2;
        self.f.br(d);
    }

    /// `if <i32 on the stack> { bail before op `op` (at page offset `off`) }`.
    fn bail_if(&mut self, op: u32, off: i64) {
        self.f.if_(BlockType::Empty);
        self.cur_depth_bias += 1;
        self.ret(op, UNIT_BAIL, op, |e| e.va(off));
        self.cur_depth_bias -= 1;
        self.f.end();
    }

    /// The block is done (`ret` already advanced): continue at the virtual address
    /// `page_va + target_off`, known at compile time.
    fn goto_static(&mut self, target_off: i64) {
        self.va(target_off);
        self.f.local_set(self.next);
        let in_page = (0..PAGE as i64).contains(&target_off)
            && self.index_of[(target_off as usize) >> 1].is_some()
            && target_off & 1 == 0;
        if in_page {
            // E4-T40c7: a later block's code starts at the end of its label (`$b_m` encloses this
            // block's code), and every block's code is a loop, so a branch to this block or to a
            // later one is direct; only an earlier block needs the dispatch.
            let m = self.index_of[(target_off as usize) >> 1].unwrap() as usize;
            if m == self.cur {
                let d = self.cur_depth_bias - 1;
                self.f.br(d);
            } else if m > self.cur {
                let d = self.cur_depth_bias + (m - self.cur - 1) as u32;
                self.f.br(d);
            } else {
                self.f.i32_const(target_off as i32);
                self.f.local_set(self.off);
                let d = self.depth(true);
                self.f.br(d);
            }
        } else if self.chains && !(0..PAGE as i64).contains(&target_off) {
            // Another virtual page: continue in its unit if there is one (`$chain`).
            let d = self.depth(true) + 1;
            self.f.br(d);
        } else {
            let d = self.depth(false);
            self.f.br(d);
        }
    }

    /// The block is done: continue at the virtual address in local `t`.
    fn goto_dynamic(&mut self) {
        self.f.local_get(self.t);
        self.f.local_set(self.next);
        // Same virtual page: dispatch on the offset (an offset with no block exits there).
        self.f.local_get(self.t);
        self.f.local_get(self.page_va);
        self.f.i64_xor();
        self.f.i64_const(!(PAGE as i64 - 1));
        self.f.i64_and();
        self.f.i64_eqz();
        self.f.if_(BlockType::Empty);
        self.cur_depth_bias += 1;
        self.f.local_get(self.t);
        self.f.i32_wrap_i64();
        self.f.i32_const(PAGE as i32 - 1);
        self.f.i32_and();
        self.f.local_set(self.off);
        let d = self.depth(true);
        self.f.br(d);
        self.cur_depth_bias -= 1;
        self.f.end();
        // Another virtual page: continue in its unit if there is one (`$chain`).
        let d = if self.chains {
            self.depth(true) + 1
        } else {
            self.depth(false)
        };
        self.f.br(d);
    }

    /// The current block completed its `n` ops: add them to the retired count, and remember the
    /// block and its length for a boundary exit (`op << 40 | block << 48`).
    fn retire(&mut self, n: usize) {
        self.f.local_get(self.ret);
        self.f.i64_const(n as i64);
        self.f.i64_add();
        self.f.local_set(self.ret);
        self.f
            .i64_const(((n as u64) << 40 | (self.cur as u64) << 48) as i64);
        self.f.local_set(self.last);
    }

    // ── block entry ──────────────────────────────────────────────────────────────────────────

    /// The checks before a block is entered: the whole block within the budget; after the first
    /// block, below the horizon and the page's fetch entry live (its hit counted, as
    /// `enter_block`'s fetch translation counts it). A failure leaves at this block's boundary
    /// (`next` holds its address).
    fn prologue(&mut self, ops: usize) {
        let exit = self.depth(false);
        self.f.local_get(self.ret);
        self.f.i64_const(ops as i64);
        self.f.i64_add();
        self.f.local_get(P_BUDGET);
        self.f.i64_gt_u();
        self.f.br_if(exit);
        self.f.local_get(self.first);
        self.f.i32_eqz();
        self.f.if_(BlockType::Empty);
        {
            let exit = exit + 1;
            self.f.local_get(self.ret);
            self.f.local_get(P_HORIZON);
            self.f.i64_ge_u();
            self.f.br_if(exit);
            self.f.local_get(self.fetch_ok);
            self.f.i32_eqz();
            self.f.br_if(exit);
            self.f.local_get(self.hits);
            self.f.local_get(self.fetch_arch);
            self.f.i64_add();
            self.f.local_set(self.hits);
        }
        self.f.end();
        self.f.i32_const(0);
        self.f.local_set(self.first);
    }

    // ── memory ───────────────────────────────────────────────────────────────────────────────

    /// The interpreter's inline probe for an aligned `width`-byte access at `x[rs1] + imm`. On
    /// success local `a` holds the RAM offset and the hit is counted; otherwise the run bails
    /// before op `op` (at page offset `off`).
    fn probe(&mut self, kind: u64, rs1: u8, imm: i64, width: u64, op: u32, off: i64) {
        let tc = self.tc[(kind - 1) as usize];
        let ctx = if kind == KIND_LOAD {
            P_LOAD_CTX
        } else {
            P_STORE_CTX
        };
        self.reg(rs1);
        self.f.i64_const(imm);
        self.f.i64_add();
        self.f.local_set(self.a);
        if width > 1 {
            self.f.local_get(self.a);
            self.f.i64_const(width as i64 - 1);
            self.f.i64_and();
            self.f.i32_wrap_i64();
            self.bail_if(op, off);
        }
        // A page other than the cached one: the shared probe.
        self.f.local_get(self.a);
        self.f.i64_const(12);
        self.f.i64_shr_u();
        self.f.local_tee(self.v);
        self.f.local_get(tc.vpn);
        self.f.i64_ne();
        self.f.if_(BlockType::Empty);
        self.cur_depth_bias += 1;
        {
            self.f.local_get(self.v);
            self.f.local_get(ctx);
            self.f.local_get(P_PMP_REV);
            self.f.i64_const(kind as i64);
            self.f.call(F_PROBE);
            // (ok, add, arch)
            self.f.local_set(tc.arch);
            self.f.local_set(self.s);
            self.f.i32_eqz();
            self.bail_if(op, off);
            self.f.local_get(self.s);
            self.f.local_set(tc.add);
            self.f.local_get(self.v);
            self.f.local_set(tc.vpn);
        }
        self.cur_depth_bias -= 1;
        self.f.end();
        self.f.local_get(self.hits);
        self.f.local_get(tc.arch);
        self.f.i64_add();
        self.f.local_set(self.hits);
        self.f.local_get(self.a);
        self.f.local_get(tc.add);
        self.f.i64_add();
        self.f.local_set(self.a);
    }

    /// Host address (i32) of the RAM byte at offset `a`.
    fn ram_addr(&mut self) {
        self.f.local_get(self.a);
        self.f.i32_wrap_i64();
        self.f.i32_const(addr(self.l.ram));
        self.f.i32_add();
    }

    /// After a store at RAM offset `a`: mark the dirty bit, then test the code filter; on a
    /// possible code page, leave with [`UNIT_CODE_WRITE`] after op `op` (next op at `next_off`).
    fn after_store(&mut self, op: u32, next_off: i64) {
        let l = self.l;
        if let Some(dirty) = l.dirty {
            // page = RAM offset >> 12; if it is not the last page marked: dirty[page / 64] |= ...
            self.f.local_get(self.a);
            self.f.i64_const(12);
            self.f.i64_shr_u();
            self.f.local_tee(self.v);
            self.f.local_get(self.ldirty);
            self.f.i64_ne();
            self.f.if_(BlockType::Empty);
            self.f.local_get(self.v);
            self.f.local_set(self.ldirty);
            self.f.local_get(self.v);
            self.f.i64_const(6);
            self.f.i64_shr_u();
            self.f.i32_wrap_i64();
            self.f.i32_const(3);
            self.f.i32_shl();
            self.f.i32_const(addr(dirty));
            self.f.i32_add();
            self.f.local_tee(self.e);
            self.f.local_get(self.e);
            self.f.i64_load(3, 0);
            self.f.i64_const(1);
            self.f.local_get(self.v);
            self.f.i64_const(63);
            self.f.i64_and();
            self.f.i64_shl();
            self.f.i64_or();
            self.f.i64_store(3, 0);
            self.f.end();
        }
        if let Some((bits, mask)) = l.code_filter {
            // v = the stored frame; unless the filter already cleared it, its bit decides.
            self.f.local_get(self.a);
            self.f.i64_const(l.ram_base as i64);
            self.f.i64_add();
            self.f.i64_const(12);
            self.f.i64_shr_u();
            self.f.local_tee(self.v);
            self.f.local_get(self.lclear);
            self.f.i64_ne();
            self.f.if_(BlockType::Empty);
            self.cur_depth_bias += 1;
            {
                self.f.local_get(self.v);
                self.f.i64_const(mask as i64);
                self.f.i64_and();
                self.f.local_tee(self.s);
                self.f.i64_const(6);
                self.f.i64_shr_u();
                self.f.i32_wrap_i64();
                self.f.i32_const(3);
                self.f.i32_shl();
                self.f.i32_const(addr(bits));
                self.f.i32_add();
                self.f.i64_load(3, 0);
                self.f.local_get(self.s);
                self.f.i64_const(63);
                self.f.i64_and();
                self.f.i64_shr_u();
                self.f.i32_wrap_i64();
                self.f.i32_const(1);
                self.f.i32_and();
                self.f.if_(BlockType::Empty);
                self.cur_depth_bias += 1;
                self.f.i32_const(addr(l.exit_cell));
                self.f.local_get(self.v);
                self.f.i64_store(3, 0);
                self.ret(op + 1, UNIT_CODE_WRITE, op + 1, |e| e.va(next_off));
                self.cur_depth_bias -= 1;
                self.f.end();
                self.f.local_get(self.v);
                self.f.local_set(self.lclear);
            }
            self.cur_depth_bias -= 1;
            self.f.end();
        }
    }

    // ── A extension (E4-T40c9) ───────────────────────────────────────────────────────────────

    /// An AMO at `x[rs1]`, as `Hart::execute` performs it on a fast-TLB hit: the read half is
    /// translated as a store (`xlate_amo`: the store fast entry, one hit), then the write half
    /// (`cstore`: the same entry, a second hit); `rd` gets the old value (sign-extended for the
    /// word form); the store marks the dirty page and is tested against the code filter like any
    /// store. A misaligned address or a fast-TLB miss bails (the interpreter traps or walks). The
    /// LR/SC reservation needs no handling: a unit only runs while none is live.
    #[allow(clippy::too_many_arguments)]
    fn amo(
        &mut self,
        op: AmoOp,
        rd: u8,
        rs1: u8,
        rs2: u8,
        dword: bool,
        index: u32,
        off: i64,
        next: i64,
    ) {
        let width = if dword { 8 } else { 4 };
        self.probe(KIND_STORE, rs1, 0, width, index, off);
        let arch = self.tc[1].arch;
        self.f.local_get(self.hits);
        self.f.local_get(arch);
        self.f.i64_add();
        self.f.local_set(self.hits);
        let (old, rhs) = (self.m[0], self.m[1]);
        self.ram_addr();
        if dword {
            self.f.i64_load(3, 0);
        } else {
            self.f.i64_load32_u(2, 0);
        }
        self.f.local_set(old);
        self.reg(rs2);
        self.f.local_set(rhs);
        // mem = op(old, rhs)
        self.ram_addr();
        if dword {
            self.amo_value(op, old, rhs, false);
            self.f.i64_store(3, 0);
        } else {
            self.amo_value(op, old, rhs, true);
            self.f.i64_store32(2, 0);
        }
        self.set(rd, |e| {
            e.f.local_get(old);
            if !dword {
                e.f.i32_wrap_i64();
                e.f.i64_extend_i32_s();
            }
        });
        self.after_store(index, next);
    }

    /// Push `op(old, rhs)` (locals, i64) as an i64; `word`: on the low 32 bits, with 32-bit
    /// comparisons (the result's upper bits are not stored).
    fn amo_value(&mut self, op: AmoOp, old: u32, rhs: u32, word: bool) {
        use AmoOp::*;
        let get = |e: &mut Self, l: u32| {
            e.f.local_get(l);
            if word {
                e.f.i32_wrap_i64();
            }
        };
        match op {
            Swap => self.f.local_get(rhs),
            Add | Xor | And | Or => {
                self.f.local_get(old);
                self.f.local_get(rhs);
                match op {
                    Add => self.f.i64_add(),
                    Xor => self.f.i64_xor(),
                    And => self.f.i64_and(),
                    _ => self.f.i64_or(),
                }
            }
            Min | Max | Minu | Maxu => {
                // select(old, rhs, old <cmp> rhs)
                self.f.local_get(old);
                self.f.local_get(rhs);
                get(self, old);
                get(self, rhs);
                match (op, word) {
                    (Min, false) => self.f.i64_lt_s(),
                    (Max, false) => self.f.i64_gt_s(),
                    (Minu, false) => self.f.i64_lt_u(),
                    (Maxu, false) => self.f.i64_gt_u(),
                    (Min, true) => self.f.i32_lt_s(),
                    (Max, true) => self.f.i32_gt_s(),
                    (Minu, true) => self.f.i32_lt_u(),
                    _ => self.f.i32_gt_u(),
                }
                self.f.select();
            }
        }
    }

    // ── M extension helpers ──────────────────────────────────────────────────────────────────

    /// Push the high 64 bits of the unsigned 128-bit product of locals `a` and `b`.
    fn mul_high_unsigned(&mut self, a: u32, b: u32) {
        let [ll, lh, hl, ..] = self.m;
        // ll = lo(a) * lo(b); lh = lo(a) * hi(b); hl = hi(a) * lo(b)
        for (dst, x_hi, y_hi) in [(ll, false, false), (lh, false, true), (hl, true, false)] {
            self.f.local_get(a);
            if x_hi {
                self.f.i64_const(32);
                self.f.i64_shr_u();
            } else {
                self.f.i64_const(0xFFFF_FFFF);
                self.f.i64_and();
            }
            self.f.local_get(b);
            if y_hi {
                self.f.i64_const(32);
                self.f.i64_shr_u();
            } else {
                self.f.i64_const(0xFFFF_FFFF);
                self.f.i64_and();
            }
            self.f.i64_mul();
            self.f.local_set(dst);
        }
        // hi(a) * hi(b)
        self.f.local_get(a);
        self.f.i64_const(32);
        self.f.i64_shr_u();
        self.f.local_get(b);
        self.f.i64_const(32);
        self.f.i64_shr_u();
        self.f.i64_mul();
        // + (lh >> 32) + (hl >> 32)
        self.f.local_get(lh);
        self.f.i64_const(32);
        self.f.i64_shr_u();
        self.f.i64_add();
        self.f.local_get(hl);
        self.f.i64_const(32);
        self.f.i64_shr_u();
        self.f.i64_add();
        // + (((ll >> 32) + lo(lh) + lo(hl)) >> 32)
        self.f.local_get(ll);
        self.f.i64_const(32);
        self.f.i64_shr_u();
        self.f.local_get(lh);
        self.f.i64_const(0xFFFF_FFFF);
        self.f.i64_and();
        self.f.i64_add();
        self.f.local_get(hl);
        self.f.i64_const(0xFFFF_FFFF);
        self.f.i64_and();
        self.f.i64_add();
        self.f.i64_const(32);
        self.f.i64_shr_u();
        self.f.i64_add();
    }

    fn mulh(&mut self, rd: u8, rs1: u8, rs2: u8, kind: MulhOp) {
        if rd == 0 {
            return;
        }
        let (a, b) = (self.m[3], self.m[4]);
        self.reg(rs1);
        self.f.local_set(a);
        self.reg(rs2);
        self.f.local_set(b);
        self.set(rd, |e| {
            e.mul_high_unsigned(a, b);
            // Signed corrections: high_s(a, b) = high_u(a, b) - (a < 0 ? b : 0) - (b < 0 ? a : 0)
            // for signed × signed; only the first term for signed × unsigned.
            if matches!(kind, MulhOp::Ss | MulhOp::Su) {
                e.f.local_get(b);
                e.f.i64_const(0);
                e.f.local_get(a);
                e.f.i64_const(0);
                e.f.i64_lt_s();
                e.f.select();
                e.f.i64_sub();
            }
            if matches!(kind, MulhOp::Ss) {
                e.f.local_get(a);
                e.f.i64_const(0);
                e.f.local_get(b);
                e.f.i64_const(0);
                e.f.i64_lt_s();
                e.f.select();
                e.f.i64_sub();
            }
        });
    }

    /// RV64 divide/remainder with the architectural results for a zero divisor and for overflow
    /// (the wasm operators trap on both, so the divisor is replaced by 1 in those cases first).
    fn div64(&mut self, rd: u8, rs1: u8, rs2: u8, op: DivOp) {
        if rd == 0 {
            return;
        }
        let (a, b, d) = (self.m[3], self.m[4], self.m[5]);
        self.reg(rs1);
        self.f.local_set(a);
        self.reg(rs2);
        self.f.local_set(b);
        // d = guard ? 1 : b
        self.f.i64_const(1);
        self.f.local_get(b);
        self.f.local_get(b);
        self.f.i64_eqz();
        if matches!(op, DivOp::Div | DivOp::Rem) {
            self.f.local_get(a);
            self.f.i64_const(i64::MIN);
            self.f.i64_eq();
            self.f.local_get(b);
            self.f.i64_const(-1);
            self.f.i64_eq();
            self.f.i32_and();
            self.f.i32_or();
        }
        self.f.select();
        self.f.local_set(d);
        self.set(rd, |e| {
            // b == 0 ? (div: all ones, rem: the dividend) : a op d
            match op {
                DivOp::Div | DivOp::Divu => e.f.i64_const(-1),
                DivOp::Rem | DivOp::Remu => e.f.local_get(a),
            }
            e.f.local_get(a);
            e.f.local_get(d);
            match op {
                DivOp::Div => e.f.i64_div_s(),
                DivOp::Divu => e.f.i64_div_u(),
                DivOp::Rem => e.f.i64_rem_s(),
                DivOp::Remu => e.f.i64_rem_u(),
            }
            e.f.local_get(b);
            e.f.i64_eqz();
            e.f.select();
        });
    }

    /// The 32-bit forms: operands are the low words, the 32-bit result is sign-extended.
    fn div32(&mut self, rd: u8, rs1: u8, rs2: u8, op: DivOp) {
        if rd == 0 {
            return;
        }
        // i32 scratch lives in the i32 locals `c`/`e`-style slots: reuse three dedicated i32s.
        let (a, b, d) = (self.w[0], self.w[1], self.w[2]);
        self.reg_i32(rs1);
        self.f.local_set(a);
        self.reg_i32(rs2);
        self.f.local_set(b);
        self.f.i32_const(1);
        self.f.local_get(b);
        self.f.local_get(b);
        self.f.i32_eqz();
        if matches!(op, DivOp::Div | DivOp::Rem) {
            self.f.local_get(a);
            self.f.i32_const(i32::MIN);
            self.f.i32_eq();
            self.f.local_get(b);
            self.f.i32_const(-1);
            self.f.i32_eq();
            self.f.i32_and();
            self.f.i32_or();
        }
        self.f.select();
        self.f.local_set(d);
        self.set(rd, |e| {
            match op {
                DivOp::Div | DivOp::Divu => e.f.i32_const(-1),
                DivOp::Rem | DivOp::Remu => e.f.local_get(a),
            }
            e.f.local_get(a);
            e.f.local_get(d);
            match op {
                DivOp::Div => e.f.i32_div_s(),
                DivOp::Divu => e.f.i32_div_u(),
                DivOp::Rem => e.f.i32_rem_s(),
                DivOp::Remu => e.f.i32_rem_u(),
            }
            e.f.local_get(b);
            e.f.i32_eqz();
            e.f.select();
            e.f.i64_extend_i32_s();
        });
    }
}

impl Emitter<'_> {
    /// One op at page offset `off`, op index `index` of the current block. `true`: the op ended
    /// the block (it emitted the block's exit). `false`: fall through to the next op.
    fn op(&mut self, op: &MicroOp, index: u32, off: i64, nops: usize) -> bool {
        use Instr::*;
        let len = i64::from(op.len);
        let next = off + len;
        macro_rules! bin {
            ($rd:expr, $rs1:expr, $rs2:expr, $op:ident) => {{
                let (rs1, rs2) = ($rs1, $rs2);
                self.set($rd, |e| {
                    e.reg(rs1);
                    e.reg(rs2);
                    e.f.$op();
                });
            }};
        }
        macro_rules! bin_imm {
            ($rd:expr, $rs1:expr, $imm:expr, $op:ident) => {{
                let (rs1, imm) = ($rs1, $imm);
                self.set($rd, |e| {
                    e.reg(rs1);
                    e.f.i64_const(imm);
                    e.f.$op();
                });
            }};
        }
        macro_rules! bin_w {
            ($rd:expr, $rs1:expr, $rs2:expr, $op:ident) => {{
                let (rs1, rs2) = ($rs1, $rs2);
                self.set($rd, |e| {
                    e.reg_i32(rs1);
                    e.reg_i32(rs2);
                    e.f.$op();
                    e.f.i64_extend_i32_s();
                });
            }};
        }
        macro_rules! shift_w_imm {
            ($rd:expr, $rs1:expr, $shamt:expr, $op:ident) => {{
                let (rs1, shamt) = ($rs1, $shamt);
                self.set($rd, |e| {
                    e.reg_i32(rs1);
                    e.f.i32_const(i32::from(shamt));
                    e.f.$op();
                    e.f.i64_extend_i32_s();
                });
            }};
        }
        macro_rules! cmp {
            ($rd:expr, $rs1:expr, |$e:ident| $b:expr, $op:ident) => {{
                let rs1 = $rs1;
                self.set($rd, |$e| {
                    $e.reg(rs1);
                    $b;
                    $e.f.$op();
                    $e.f.i64_extend_i32_u();
                });
            }};
        }
        macro_rules! load {
            ($rd:expr, $rs1:expr, $imm:expr, $w:expr, $op:ident, $align:expr) => {{
                self.probe(KIND_LOAD, $rs1, $imm, $w, index, off);
                self.set($rd, |e| {
                    e.ram_addr();
                    e.f.$op($align, 0);
                });
            }};
        }
        macro_rules! store {
            ($rs1:expr, $rs2:expr, $imm:expr, $w:expr, $op:ident, $align:expr) => {{
                let rs2 = $rs2;
                self.probe(KIND_STORE, $rs1, $imm, $w, index, off);
                self.ram_addr();
                self.reg(rs2);
                self.f.$op($align, 0);
                self.after_store(index, next);
            }};
        }
        macro_rules! branch {
            ($rs1:expr, $rs2:expr, $imm:expr, $op:ident) => {{
                let (rs1, rs2, imm) = ($rs1, $rs2, $imm);
                self.reg(rs1);
                self.reg(rs2);
                self.f.$op();
                self.f.local_set(self.e);
                self.retire(nops);
                self.f.local_get(self.e);
                self.f.if_(BlockType::Empty);
                // Inside the `if`, every depth is one deeper.
                self.cur_depth_bias += 1;
                self.goto_static(off.wrapping_add(imm));
                self.f.else_();
                self.goto_static(next);
                self.cur_depth_bias -= 1;
                self.f.end();
                // Both arms branched away.
                self.f.unreachable();
                return true;
            }};
        }
        match op.instr {
            Lui { rd, imm } => self.set(rd, |e| e.f.i64_const(imm)),
            Auipc { rd, imm } => self.set(rd, |e| e.va(off.wrapping_add(imm))),
            Addi { rd, rs1, imm } => bin_imm!(rd, rs1, imm, i64_add),
            Xori { rd, rs1, imm } => bin_imm!(rd, rs1, imm, i64_xor),
            Ori { rd, rs1, imm } => bin_imm!(rd, rs1, imm, i64_or),
            Andi { rd, rs1, imm } => bin_imm!(rd, rs1, imm, i64_and),
            Slti { rd, rs1, imm } => cmp!(rd, rs1, |e| e.f.i64_const(imm), i64_lt_s),
            Sltiu { rd, rs1, imm } => cmp!(rd, rs1, |e| e.f.i64_const(imm), i64_lt_u),
            Slli { rd, rs1, shamt } => bin_imm!(rd, rs1, i64::from(shamt), i64_shl),
            Srli { rd, rs1, shamt } => bin_imm!(rd, rs1, i64::from(shamt), i64_shr_u),
            Srai { rd, rs1, shamt } => bin_imm!(rd, rs1, i64::from(shamt), i64_shr_s),
            Addiw { rd, rs1, imm } => self.set(rd, |e| {
                e.reg(rs1);
                e.f.i64_const(imm);
                e.f.i64_add();
                e.f.i32_wrap_i64();
                e.f.i64_extend_i32_s();
            }),
            Slliw { rd, rs1, shamt } => shift_w_imm!(rd, rs1, shamt, i32_shl),
            Srliw { rd, rs1, shamt } => shift_w_imm!(rd, rs1, shamt, i32_shr_u),
            Sraiw { rd, rs1, shamt } => shift_w_imm!(rd, rs1, shamt, i32_shr_s),
            Add { rd, rs1, rs2 } => bin!(rd, rs1, rs2, i64_add),
            Sub { rd, rs1, rs2 } => bin!(rd, rs1, rs2, i64_sub),
            Xor { rd, rs1, rs2 } => bin!(rd, rs1, rs2, i64_xor),
            Or { rd, rs1, rs2 } => bin!(rd, rs1, rs2, i64_or),
            And { rd, rs1, rs2 } => bin!(rd, rs1, rs2, i64_and),
            // wasm shifts take the count modulo the operand width, as RV64 does.
            Sll { rd, rs1, rs2 } => bin!(rd, rs1, rs2, i64_shl),
            Srl { rd, rs1, rs2 } => bin!(rd, rs1, rs2, i64_shr_u),
            Sra { rd, rs1, rs2 } => bin!(rd, rs1, rs2, i64_shr_s),
            Slt { rd, rs1, rs2 } => cmp!(rd, rs1, |e| e.reg(rs2), i64_lt_s),
            Sltu { rd, rs1, rs2 } => cmp!(rd, rs1, |e| e.reg(rs2), i64_lt_u),
            Addw { rd, rs1, rs2 } => bin_w!(rd, rs1, rs2, i32_add),
            Subw { rd, rs1, rs2 } => bin_w!(rd, rs1, rs2, i32_sub),
            Sllw { rd, rs1, rs2 } => bin_w!(rd, rs1, rs2, i32_shl),
            Srlw { rd, rs1, rs2 } => bin_w!(rd, rs1, rs2, i32_shr_u),
            Sraw { rd, rs1, rs2 } => bin_w!(rd, rs1, rs2, i32_shr_s),
            Mul { rd, rs1, rs2 } => bin!(rd, rs1, rs2, i64_mul),
            Mulw { rd, rs1, rs2 } => bin_w!(rd, rs1, rs2, i32_mul),
            Mulh { rd, rs1, rs2 } => self.mulh(rd, rs1, rs2, MulhOp::Ss),
            Mulhsu { rd, rs1, rs2 } => self.mulh(rd, rs1, rs2, MulhOp::Su),
            Mulhu { rd, rs1, rs2 } => self.mulh(rd, rs1, rs2, MulhOp::Uu),
            Div { rd, rs1, rs2 } => self.div64(rd, rs1, rs2, DivOp::Div),
            Divu { rd, rs1, rs2 } => self.div64(rd, rs1, rs2, DivOp::Divu),
            Rem { rd, rs1, rs2 } => self.div64(rd, rs1, rs2, DivOp::Rem),
            Remu { rd, rs1, rs2 } => self.div64(rd, rs1, rs2, DivOp::Remu),
            Divw { rd, rs1, rs2 } => self.div32(rd, rs1, rs2, DivOp::Div),
            Divuw { rd, rs1, rs2 } => self.div32(rd, rs1, rs2, DivOp::Divu),
            Remw { rd, rs1, rs2 } => self.div32(rd, rs1, rs2, DivOp::Rem),
            Remuw { rd, rs1, rs2 } => self.div32(rd, rs1, rs2, DivOp::Remu),

            Ld { rd, rs1, imm } => load!(rd, rs1, imm, 8, i64_load, 3),
            Lw { rd, rs1, imm } => load!(rd, rs1, imm, 4, i64_load32_s, 2),
            Lwu { rd, rs1, imm } => load!(rd, rs1, imm, 4, i64_load32_u, 2),
            Lh { rd, rs1, imm } => load!(rd, rs1, imm, 2, i64_load16_s, 1),
            Lhu { rd, rs1, imm } => load!(rd, rs1, imm, 2, i64_load16_u, 1),
            Lb { rd, rs1, imm } => load!(rd, rs1, imm, 1, i64_load8_s, 0),
            Lbu { rd, rs1, imm } => load!(rd, rs1, imm, 1, i64_load8_u, 0),

            Sd { rs1, rs2, imm } => store!(rs1, rs2, imm, 8, i64_store, 3),
            Sw { rs1, rs2, imm } => store!(rs1, rs2, imm, 4, i64_store32, 2),
            Sh { rs1, rs2, imm } => store!(rs1, rs2, imm, 2, i64_store16, 1),
            Sb { rs1, rs2, imm } => store!(rs1, rs2, imm, 1, i64_store8, 0),

            Beq { rs1, rs2, imm } => branch!(rs1, rs2, imm, i64_eq),
            Bne { rs1, rs2, imm } => branch!(rs1, rs2, imm, i64_ne),
            Blt { rs1, rs2, imm } => branch!(rs1, rs2, imm, i64_lt_s),
            Bge { rs1, rs2, imm } => branch!(rs1, rs2, imm, i64_ge_s),
            Bltu { rs1, rs2, imm } => branch!(rs1, rs2, imm, i64_lt_u),
            Bgeu { rs1, rs2, imm } => branch!(rs1, rs2, imm, i64_ge_u),

            // E4-T40c9: AMOs, as `Hart::execute` performs them on a fast-TLB hit.
            AmoW {
                op, rd, rs1, rs2, ..
            } => self.amo(op, rd, rs1, rs2, false, index, off, next),
            AmoD {
                op, rd, rs1, rs2, ..
            } => self.amo(op, rd, rs1, rs2, true, index, off, next),
            // E4-T40c8: FENCE is a no-op that ends the block (`Hart::turbo_step`).
            Fence { .. } => {
                self.retire(nops);
                self.goto_static(next);
                self.f.unreachable();
                return true;
            }
            Jal { rd, imm } => {
                self.set(rd, |e| e.va(next));
                self.retire(nops);
                self.goto_static(off.wrapping_add(imm));
                self.f.unreachable();
                return true;
            }
            Jalr { rd, rs1, imm } => {
                // Target first: `jalr rd, rd` jumps through the old value.
                self.reg(rs1);
                self.f.i64_const(imm);
                self.f.i64_add();
                self.f.i64_const(!1);
                self.f.i64_and();
                self.f.local_set(self.t);
                self.set(rd, |e| e.va(next));
                self.retire(nops);
                self.goto_dynamic();
                self.f.unreachable();
                return true;
            }
            _ => unreachable!("unit_compiles admitted {:?}", op.instr),
        }
        false
    }

    /// The code of unit block `k`: a loop (so the block can branch to its own start) around its
    /// checks and ops, which always leave by a branch.
    fn block(&mut self, k: usize, off: u16, ops: &[MicroOp]) {
        self.f.loop_(BlockType::Empty);
        self.cur_depth_bias += 1;
        self.block_body(k, off, ops);
        self.cur_depth_bias -= 1;
        self.f.end();
    }

    fn block_body(&mut self, k: usize, off: u16, ops: &[MicroOp]) {
        self.cur = k;
        // Ops compiled: up to the first one with no transcription.
        let n = ops.iter().take_while(|op| unit_compiles(&op.instr)).count();
        self.prologue(n);
        let mut o = i64::from(off);
        for (index, op) in ops.iter().enumerate().take(n) {
            if self.op(op, index as u32, o, ops.len()) {
                return;
            }
            o += i64::from(op.len);
        }
        if n < ops.len() {
            // The op at `o` has no transcription: the interpreter runs it.
            self.ret(n as u32, UNIT_BAIL, n as u32, |e| e.va(o));
            return;
        }
        // The block ended at the page edge or the op cap without a control transfer.
        debug_assert!(!ops.last().is_some_and(|op| is_terminator(&op.instr)));
        self.retire(ops.len());
        self.goto_static(o);
    }
}

/// The shared probe: `(vpn, ctx, pmp_rev, kind) -> (ok, ram_add, arch)`, the fast-TLB lookup of
/// `Tlb::fast_lookup` (the same index, tag, stamp and PMP-revision tests) for page `vpn` in
/// context `ctx`, and the requirement that the page lie wholly in RAM. `ram_add` is
/// `addend - ram_base` (a RAM offset is `va + ram_add`); `arch` is whether the hit counts.
fn probe_function(l: &TurboLayout) -> FuncBuilder {
    let g = &l.tlb;
    let (v, ctx, pmp, kind) = (0, 1, 2, 3);
    let mut f = FuncBuilder::new(&[ValType::I64, ValType::I64, ValType::I64, ValType::I64]);
    let e = f.local(ValType::I32);
    let s = f.local(ValType::I64);
    let add = f.local(ValType::I64);
    let fail = |f: &mut FuncBuilder| {
        f.if_(BlockType::Empty);
        f.i32_const(0);
        f.i64_const(0);
        f.i64_const(0);
        f.return_();
        f.end();
    };
    // e = entries + bytes * (kind * N + ((v ^ (ctx << (bits - 4))) & (N - 1)))
    f.local_get(v);
    f.local_get(ctx);
    f.i64_const(i64::from(g.index_bits) - 4);
    f.i64_shl();
    f.i64_xor();
    f.i64_const(i64::from(g.per_kind) - 1);
    f.i64_and();
    f.local_get(kind);
    f.i64_const(i64::from(g.per_kind));
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_const(g.entry_bytes as i32);
    f.i32_mul();
    f.i32_const(addr(g.entries as u32));
    f.i32_add();
    f.local_set(e);
    // tag == v | ctx << ctx_shift
    f.local_get(e);
    f.i64_load(3, 0);
    f.local_get(v);
    f.local_get(ctx);
    f.i64_const(i64::from(g.ctx_shift));
    f.i64_shl();
    f.i64_or();
    f.i64_ne();
    fail(&mut f);
    // slot_stamp[stamp & mask] == stamp
    f.local_get(e);
    f.i64_load(3, 16);
    f.local_tee(s);
    f.i64_const(g.stamp_slot_mask as i64);
    f.i64_and();
    f.i32_wrap_i64();
    f.i32_const(3);
    f.i32_shl();
    f.i32_const(addr(g.slot_stamp as u32));
    f.i32_add();
    f.i64_load(3, 0);
    f.local_get(s);
    f.i64_ne();
    fail(&mut f);
    // The PMP revision the entries were validated under is the current one.
    f.i32_const(addr(g.pmp_rev as u32));
    f.i64_load(3, 0);
    f.local_get(pmp);
    f.i64_ne();
    fail(&mut f);
    // add = addend - ram_base; the page's RAM offset (v << 12) + add must leave a whole page.
    f.local_get(e);
    f.i64_load(3, 8);
    f.i64_const(l.ram_base as i64);
    f.i64_sub();
    f.local_tee(add);
    f.local_get(v);
    f.i64_const(12);
    f.i64_shl();
    f.i64_add();
    f.i64_const(l.ram_len.wrapping_sub(PAGE) as i64);
    f.i64_gt_u();
    fail(&mut f);
    f.i32_const(1);
    f.local_get(add);
    f.local_get(s);
    f.i64_const(g.stamp_slot_mask as i64);
    f.i64_and();
    f.i64_const(g.arch_slots as i64);
    f.i64_lt_u();
    f.i64_extend_i32_u();
    f
}

/// `run` for the chosen blocks, with the registers in `preload` loaded at entry. Also returns
/// the registers the code uses and writes.
fn run_function(
    frame: u64,
    chosen: &[&DecodedBlock],
    index_of: Vec<Option<u16>>,
    layout: &TurboLayout,
    preload: u32,
    writeback: u32,
) -> (FuncBuilder, u32, u32) {
    let mut f = FuncBuilder::new(&RUN_PARAMS);
    let mut xr = [0u32; 32];
    for slot in xr.iter_mut().skip(1) {
        *slot = f.local(ValType::I64);
    }
    let i64l = |f: &mut FuncBuilder| f.local(ValType::I64);
    let page_va = i64l(&mut f);
    let off = f.local(ValType::I32);
    let next = i64l(&mut f);
    let ret = i64l(&mut f);
    let last = i64l(&mut f);
    let first = f.local(ValType::I32);
    let fetch_ok = f.local(ValType::I32);
    let fetch_arch = i64l(&mut f);
    let hits = i64l(&mut f);
    let exit_pc = i64l(&mut f);
    let exit_code = i64l(&mut f);
    let tc = core::array::from_fn(|_| Tc {
        vpn: f.local(ValType::I64),
        add: f.local(ValType::I64),
        arch: f.local(ValType::I64),
    });
    let ldirty = i64l(&mut f);
    let lclear = i64l(&mut f);
    let a = i64l(&mut f);
    let v = i64l(&mut f);
    let s = i64l(&mut f);
    let t = i64l(&mut f);
    let e = f.local(ValType::I32);
    let m = core::array::from_fn(|_| f.local(ValType::I64));
    let w = core::array::from_fn(|_| f.local(ValType::I32));
    let mut em = Emitter {
        f,
        l: layout,
        xr,
        used: 0,
        written: 0,
        page_va,
        off,
        next,
        ret,
        last,
        first,
        fetch_ok,
        fetch_arch,
        hits,
        exit_pc,
        exit_code,
        tc,
        ldirty,
        lclear,
        a,
        v,
        s,
        t,
        e,
        m,
        w,
        index_of,
        nblocks: chosen.len(),
        cur: 0,
        cur_depth_bias: 0,
        chains: layout.unit_table.is_some(),
    };

    // The registers the code uses.
    for r in 1..32u8 {
        if preload & (1 << r) != 0 {
            em.f.i32_const(addr(layout.xregs + 8 * u32::from(r)));
            em.f.i64_load(3, 0);
            em.f.local_set(em.xr[r as usize]);
        }
    }
    // page_va = pc & !0xfff
    em.f.i32_const(addr(layout.pc));
    em.f.i64_load(3, 0);
    em.f.i64_const(!(PAGE as i64 - 1));
    em.f.i64_and();
    em.f.local_set(page_va);
    // The page's fetch entry: live, mapping this physical page, and whether its hit counts.
    em.f.local_get(page_va);
    em.f.i64_const(12);
    em.f.i64_shr_u();
    em.f.local_get(P_FETCH_CTX);
    em.f.local_get(P_PMP_REV);
    em.f.i64_const(KIND_FETCH as i64);
    em.f.call(F_PROBE);
    em.f.local_set(fetch_arch);
    em.f.local_set(s);
    // ok && page_va + add + ram_base == frame << 12
    em.f.local_get(page_va);
    em.f.local_get(s);
    em.f.i64_add();
    em.f.i64_const(layout.ram_base as i64);
    em.f.i64_add();
    em.f.i64_const((frame << 12) as i64);
    em.f.i64_eq();
    em.f.i32_and();
    em.f.local_set(fetch_ok);
    for k in 0..2 {
        em.f.i64_const(-1);
        em.f.local_set(em.tc[k].vpn);
    }
    em.f.i64_const(-1);
    em.f.local_set(ldirty);
    em.f.i64_const(-1);
    em.f.local_set(lclear);
    em.f.local_get(P_ENTRY);
    em.f.i32_const(PAGE as i32 - 1);
    em.f.i32_and();
    em.f.local_set(off);
    em.f.local_get(page_va);
    em.f.local_get(off);
    em.f.i64_extend_i32_u();
    em.f.i64_add();
    em.f.local_set(next);
    // A continuation carries the retired count and the last completed block in, and enters its
    // first block like a later one.
    em.f.local_get(P_RET0);
    em.f.local_set(ret);
    em.f.local_get(P_LAST0);
    em.f.local_set(last);
    em.f.local_get(P_CHAINED);
    em.f.i32_eqz();
    em.f.local_set(first);

    let n = chosen.len();
    em.f.block(BlockType::Empty); // $out: the shared tail follows it
    em.f.block(BlockType::Empty); // $chain: continue in another page's unit (E4-T40c6)
    em.f.loop_(BlockType::Empty);
    em.f.block(BlockType::Empty); // the boundary exit
    for _ in 0..n {
        em.f.block(BlockType::Empty);
    }
    // Dispatch: slot s of the page -> unit block, or the boundary exit.
    let targets: Vec<u32> = em
        .index_of
        .iter()
        .map(|slot| slot.map_or(n as u32, u32::from))
        .collect();
    em.f.local_get(off);
    em.f.i32_const(1);
    em.f.i32_shr_u();
    em.f.br_table(&targets, n as u32);
    for (k, b) in chosen.iter().enumerate() {
        em.f.end(); // the end of block k's label: its code follows
        em.block(k, (b.phys_start & (PAGE - 1)) as u16, &b.ops);
    }
    em.f.end(); // the boundary exit: leave at `next`
    em.f.local_get(next);
    em.f.local_set(exit_pc);
    em.f.local_get(ret);
    em.f.i64_const(i64::from(UNIT_BOUNDARY) << 32);
    em.f.i64_or();
    em.f.local_get(last);
    em.f.i64_or();
    em.f.local_set(exit_code);
    em.f.br(2);
    em.f.end(); // loop
    em.f.end(); // $chain: `next` is in another virtual page
    if let Some(table) = layout.unit_table {
        em.f.block(BlockType::Empty); // $nochain
        // The target page's fetch entry: live (its hit is the callee's to count), and the RAM frame
        // it maps to has a unit.
        em.f.local_get(next);
        em.f.i64_const(12);
        em.f.i64_shr_u();
        em.f.local_tee(v);
        em.f.local_get(P_FETCH_CTX);
        em.f.local_get(P_PMP_REV);
        em.f.i64_const(KIND_FETCH as i64);
        em.f.call(F_PROBE);
        em.f.drop(); // arch
        em.f.local_set(s); // ram_add
        em.f.i32_eqz();
        em.f.br_if(0);
        // frame index = ((v << 12) + ram_add) >> 12, below the table's length
        em.f.local_get(v);
        em.f.i64_const(12);
        em.f.i64_shl();
        em.f.local_get(s);
        em.f.i64_add();
        em.f.i64_const(12);
        em.f.i64_shr_u();
        em.f.local_tee(a);
        em.f.i64_const(i64::from(table.frames));
        em.f.i64_ge_u();
        em.f.br_if(0);
        em.f.local_get(a);
        em.f.i32_wrap_i64();
        em.f.i32_const(2);
        em.f.i32_shl();
        em.f.i32_const(addr(table.addr));
        em.f.i32_add();
        em.f.i32_load(2, 0);
        em.f.local_tee(e);
        em.f.i32_eqz();
        em.f.br_if(0);
        // Leave the machine as the callee expects it: registers, the hit count, the PC.
        tail_state(&mut em, writeback, layout, next);
        // count the continuation (exit cell 2)
        em.f.i32_const(addr(layout.exit_cell + 16));
        em.f.i32_const(addr(layout.exit_cell + 16));
        em.f.i64_load(3, 0);
        em.f.i64_const(1);
        em.f.i64_add();
        em.f.i64_store(3, 0);
        em.f.local_get(next);
        em.f.i32_wrap_i64();
        em.f.i32_const(PAGE as i32 - 1);
        em.f.i32_and();
        for p in [
            P_BUDGET,
            P_HORIZON,
            P_LOAD_CTX,
            P_STORE_CTX,
            P_PMP_REV,
            P_FETCH_CTX,
        ] {
            em.f.local_get(p);
        }
        em.f.local_get(ret);
        em.f.local_get(last);
        em.f.i32_const(1);
        em.f.local_get(e);
        em.f.i32_const(1);
        em.f.i32_sub();
        em.f.return_call_indirect(T_RUN, 0);
        em.f.end(); // $nochain: leave at the boundary
    }
    em.f.local_get(next);
    em.f.local_set(exit_pc);
    em.f.local_get(ret);
    em.f.i64_const(i64::from(UNIT_BOUNDARY) << 32);
    em.f.i64_or();
    em.f.local_get(last);
    em.f.i64_or();
    em.f.local_set(exit_code);
    em.f.end(); // $out
    // The shared tail: registers, the hit count, the PC, which unit the call ended in, the result.
    tail_state(&mut em, writeback, layout, exit_pc);
    em.f.i32_const(addr(layout.exit_cell + 8));
    em.f.i64_const(frame as i64);
    em.f.i64_store(3, 0);
    em.f.local_get(exit_code);
    let (used, written) = (em.used, em.written);
    (em.f, used, written)
}

/// Store the registers in `writeback`, add the call's TLB hits to the counter, and store the PC
/// from local `pc`.
fn tail_state(em: &mut Emitter<'_>, writeback: u32, layout: &TurboLayout, pc: u32) {
    for r in 1..32u8 {
        if writeback & (1 << r) != 0 {
            em.f.i32_const(addr(layout.xregs + 8 * u32::from(r)));
            em.f.local_get(em.xr[r as usize]);
            em.f.i64_store(3, 0);
        }
    }
    em.f.i32_const(addr(layout.tlb.hits as u32));
    em.f.i32_const(addr(layout.tlb.hits as u32));
    em.f.i64_load(3, 0);
    em.f.local_get(em.hits);
    em.f.i64_add();
    em.f.i64_store(3, 0);
    em.f.i32_const(addr(layout.pc));
    em.f.local_get(pc);
    em.f.i64_store(3, 0);
}

/// Compile the blocks of physical page `frame` (each must lie in it) for `layout`. Blocks whose
/// first op has no transcription are left out (entering them would retire nothing), and of two
/// blocks with the same entry the first is kept. `None` when no block is left.
pub fn compile_page(
    frame: u64,
    blocks: &[&DecodedBlock],
    layout: &TurboLayout,
) -> Option<PageUnit> {
    let mut chosen: Vec<&DecodedBlock> = Vec::new();
    let mut sources: Vec<usize> = Vec::new();
    let mut index_of: Vec<Option<u16>> = vec![None; SLOTS];
    for (source, b) in blocks.iter().enumerate() {
        assert_eq!(b.page_frame, frame, "block outside the unit's page");
        let off = (b.phys_start & (PAGE - 1)) as usize;
        let slot = &mut index_of[off >> 1];
        if slot.is_some()
            || off & 1 != 0
            || !b.ops.first().is_some_and(|op| unit_compiles(&op.instr))
        {
            continue;
        }
        *slot = Some(chosen.len() as u16);
        chosen.push(b);
        sources.push(source);
    }
    if chosen.is_empty() || chosen.len() > usize::from(u16::MAX) {
        return None;
    }
    // E4-T40c7: unit blocks in page order, so a transfer to a later address is a direct branch.
    let mut order: Vec<usize> = (0..chosen.len()).collect();
    order.sort_by_key(|&k| chosen[k].phys_start);
    let chosen: Vec<&DecodedBlock> = order.iter().map(|&k| chosen[k]).collect();
    let sources: Vec<usize> = order.iter().map(|&k| sources[k]).collect();
    for (k, b) in chosen.iter().enumerate() {
        index_of[((b.phys_start & (PAGE - 1)) as usize) >> 1] = Some(k as u16);
    }
    // Once to learn the registers the code uses and writes, then with them loaded and stored.
    let (_, used, written) = run_function(frame, &chosen, index_of.clone(), layout, 0, 0);
    let (run, _, _) = run_function(frame, &chosen, index_of, layout, used, written);

    let compiled_ops = chosen
        .iter()
        .map(|b| {
            b.ops
                .iter()
                .take_while(|op| unit_compiles(&op.instr))
                .count()
        })
        .sum();
    let offsets = chosen
        .iter()
        .map(|b| (b.phys_start & (PAGE - 1)) as u16)
        .collect();

    let mut module = ModuleBuilder::new();
    let probe_ty = module.add_type(FuncType::new(
        &[ValType::I64, ValType::I64, ValType::I64, ValType::I64],
        &[ValType::I32, ValType::I64, ValType::I64],
    ));
    let run_ty = module.add_type(FuncType::new(&RUN_PARAMS, &[ValType::I64]));
    debug_assert_eq!(run_ty, T_RUN);
    module.import_memory(
        "env",
        "mem",
        MemType {
            limits: Limits::new(0),
        },
    );
    if layout.unit_table.is_some() {
        // E4-T40c6: the table the units' `run`s sit in, for continuing in another page's unit.
        module.import_table(
            "env",
            "table",
            TableType {
                elem: RefType::FuncRef,
                limits: Limits::new(0),
            },
        );
    }
    let probe = module.add_function(probe_ty);
    debug_assert_eq!(probe, F_PROBE);
    let func = module.add_function(run_ty);
    module.add_code(probe_function(layout).finish());
    module.add_code(run.finish());
    module.export("run", ExportKind::Func, func);
    Some(PageUnit {
        frame,
        wasm: module.finish(),
        offsets,
        sources,
        compiled_ops,
    })
}
