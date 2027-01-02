use std::{env, path::PathBuf, process::Command};

fn main() {
    if !matches!(
        env::var("CARGO_CFG_TARGET_OS").as_deref(),
        Ok("linux" | "windows")
    ) {
        return;
    }
    println!("cargo:rerun-if-changed=packaging/resources.xml");
    println!("cargo:rerun-if-changed=packaging/tinyasr.svg");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icons.gresource");
    let status = Command::new("glib-compile-resources")
        .args([
            "packaging/resources.xml",
            "--sourcedir=packaging",
            "--target",
        ])
        .arg(output)
        .status()
        .expect("Install GLib development tools (glib-compile-resources)");
    assert!(
        status.success(),
        "Could not build application icon resources"
    );
}
