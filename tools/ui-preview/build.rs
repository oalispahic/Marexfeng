fn main() {
    println!("cargo:rustc-env=MAREX_GIT_REV=preview");
    println!("cargo:rustc-env=CARGO_PKG_VERSION=0.3.0");
}
