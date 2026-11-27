// Temporary T0 entry point; replaced by the egui app in T9.
const STUB: &[u8] = include_bytes!(env!("DGF_STUB_PATH"));

fn main() {
    println!(
        "{} v{} (stub {} bytes)",
        forger_core::config::PRODUCT_NAME,
        forger_core::config::VERSION,
        STUB.len()
    );
}
