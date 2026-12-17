// SPDX-License-Identifier: AGPL-3.0-or-later

fn main() {
    // Die UMDF-Header brauchen die statisch gelinkte C-Laufzeit.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo::rustc-link-lib=static=ucrt");
    }
    println!("cargo::rerun-if-changed=build.rs");
}
