// The UI is embedded from ui/dist in release builds; rebuild when it changes.
fn main() {
    println!("cargo:rerun-if-changed=../../ui/dist");
}
