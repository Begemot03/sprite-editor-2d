use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/sprite-studio.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let (mut compiler, resource) = if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let resource = out.join("app.res");
        let mut rc = Command::new("rc.exe");
        rc.args(["/nologo", "/fo"])
            .arg(&resource)
            .arg("assets/app.rc");
        (rc, resource)
    } else {
        println!("cargo:rerun-if-env-changed=WINDRES");
        let target = env::var("TARGET").unwrap();
        let arch = target.split('-').next().unwrap();
        let tool = env::var("WINDRES").unwrap_or_else(|_| format!("{arch}-w64-mingw32-windres"));
        let resource = out.join("app.o");
        let mut windres = Command::new(tool);
        windres
            .args(["-i", "assets/app.rc", "-O", "coff", "-o"])
            .arg(&resource);
        (windres, resource)
    };

    let status = compiler
        .status()
        .unwrap_or_else(|e| panic!("Cannot run {compiler:?}: {e}"));
    assert!(
        status.success(),
        "Icon resource compilation failed: {status}"
    );
    println!(
        "cargo:rustc-link-arg-bin=sprite-studio={}",
        resource.display()
    );
}
