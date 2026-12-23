//! The C++ of `octachrome-plaits` needs the C++ runtime's second half, which the static `c++_static` leaves out.
//! `-z defs` makes a missing symbol an error here; without it the library builds and Android refuses to load it.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-link-arg=-lc++abi");
        println!("cargo:rustc-link-arg=-Wl,-z,defs");
    }
}
