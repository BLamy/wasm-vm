//! Link settings for the shipped browser module.
//!
//! E4-T40c4: the turbo loop's compiled tier (`wasm_vm_wasm::page_units`) installs generated
//! functions in this module's own indirect function table so Rust can call them with a plain
//! `call_indirect`. The linker sizes that table exactly by default; ask for a growable one.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        println!("cargo:rustc-link-arg=--growable-table");
    }
}
