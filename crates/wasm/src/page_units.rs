//! E4-T40c4: compiled page units in the browser.
//!
//! The machine lives in this module's own linear memory, which is exactly the memory a page unit
//! (`jit_translate::page_unit`) addresses (the layout's base is 0). A unit is compiled with
//! `WebAssembly.Module`, instantiated against this module's memory, and its `run` export is
//! installed in this module's own indirect function table (linked `--growable-table`, see
//! `crates/wasm-web/build.rs`). On wasm32 a table index is a function pointer, so the turbo loop
//! calls a unit with one `call_indirect` and no JavaScript in between.

use js_sys::{Function, Object, Reflect, Uint8Array, WebAssembly};
use wasm_bindgen::{JsCast, JsValue};
use wasm_vm_core::dispatch::DecodedBlock;
use wasm_vm_core::turbo_jit::TurboLayout;
use wasm_vm_core::turbo_units::{CompiledPage, PageUnitHost, UnitArgs};

/// Units installed at once; past it, compile requests are declined until a unit is released
/// (bounds the table and the engine's compiled code).
pub const MAX_UNITS: usize = 4096;

thread_local! {
    /// Wall-clock milliseconds spent compiling and installing units (diagnostics).
    pub static COMPILE_MS: core::cell::Cell<f64> = const { core::cell::Cell::new(0.0) };
}

fn now_ms() -> f64 {
    Reflect::get(&js_sys::global(), &JsValue::from_str("performance"))
        .ok()
        .and_then(|p| {
            let now: Function = Reflect::get(&p, &JsValue::from_str("now"))
                .ok()?
                .dyn_into()
                .ok()?;
            now.call0(&p).ok()?.as_f64()
        })
        .unwrap_or(0.0)
}

type RunFn = unsafe extern "C" fn(i32, i64, i64, i64, i64, i64, i64, i64, i64, i32) -> i64;

pub struct BrowserPageUnits {
    table: WebAssembly::Table,
    imports: Object,
    /// Table slots that hold a live unit, and slots free for reuse.
    live: usize,
    free: Vec<u32>,
    /// Bytes of unit code compiled so far (diagnostics).
    pub code_bytes: u64,
}

impl BrowserPageUnits {
    pub fn new() -> Result<Self, JsValue> {
        let table: WebAssembly::Table = wasm_bindgen::function_table().unchecked_into();
        let env = Object::new();
        Reflect::set(&env, &JsValue::from_str("mem"), &wasm_bindgen::memory())?;
        // E4-T40c6: units continue in each other through this module's own table.
        Reflect::set(&env, &JsValue::from_str("table"), &table)?;
        let imports = Object::new();
        Reflect::set(&imports, &JsValue::from_str("env"), &env)?;
        Ok(Self {
            table,
            imports,
            live: 0,
            free: Vec::new(),
            code_bytes: 0,
        })
    }

    fn install(&mut self, bytes: &[u8]) -> Result<u32, JsValue> {
        let array = Uint8Array::new_with_length(bytes.len() as u32);
        array.copy_from(bytes);
        let module = WebAssembly::Module::new(array.as_ref())?;
        let instance = WebAssembly::Instance::new(&module, &self.imports)?;
        let run: Function =
            Reflect::get(&instance.exports(), &JsValue::from_str("run"))?.dyn_into()?;
        let slot = match self.free.pop() {
            Some(slot) => slot,
            None => self.table.grow(1)?,
        };
        self.table.set(slot, &run)?;
        self.live += 1;
        self.code_bytes += bytes.len() as u64;
        Ok(slot)
    }
}

impl PageUnitHost for BrowserPageUnits {
    fn compile(
        &mut self,
        frame: u64,
        blocks: &[&DecodedBlock],
        layout: &TurboLayout,
    ) -> Option<CompiledPage> {
        if self.live >= MAX_UNITS {
            return None;
        }
        let t0 = now_ms();
        let unit = jit_translate::page_unit::compile_page(frame, blocks, layout);
        let handle = unit.as_ref().and_then(|u| self.install(&u.wasm).ok());
        COMPILE_MS.with(|c| c.set(c.get() + (now_ms() - t0)));
        let (unit, handle) = (unit?, handle?);
        Some(CompiledPage {
            handle,
            offsets: unit.offsets,
            sources: unit.sources,
        })
    }

    #[inline(always)]
    fn call(&mut self, handle: u32, args: &UnitArgs) -> u64 {
        // SAFETY: `handle` is a slot of this module's indirect function table that `install`
        // filled with a unit's `run` export, whose signature is `RunFn`; on wasm32 a function
        // pointer is a table index. The unit upholds the contract of `wasm_vm_core::turbo_jit`.
        let run: RunFn = unsafe { core::mem::transmute::<usize, RunFn>(handle as usize) };
        unsafe {
            run(
                args.entry_offset as i32,
                args.budget as i64,
                args.horizon as i64,
                args.inputs.load_ctx as i64,
                args.inputs.store_ctx as i64,
                args.inputs.pmp_rev as i64,
                args.inputs.fetch_ctx as i64,
                0,
                0,
                0,
            ) as u64
        }
    }

    fn chains(&self) -> bool {
        true
    }

    fn release(&mut self, handle: u32) {
        // The slot keeps its function until reused; nothing calls a released handle.
        self.live -= 1;
        self.free.push(handle);
    }
}
