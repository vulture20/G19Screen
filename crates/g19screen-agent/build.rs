// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Bettet unter Windows das G19Screen-Symbol und die Versionsangaben in die
//! EXE ein. Explorer, Startmenü und Taskleiste zeigen so das richtige Symbol.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/g19screen.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/g19screen.ico");
        res.set("ProductName", "G19Screen");
        res.set(
            "LegalCopyright",
            "© 2026 G19Screen-Mitwirkende, AGPL-3.0-or-later",
        );
        if let Err(e) = res.compile() {
            panic!("Windows-Ressourcen konnten nicht erzeugt werden: {e}");
        }
    }
}
