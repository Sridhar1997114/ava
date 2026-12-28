use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/ava.ico");
    println!("cargo:rerun-if-changed=assets/ava.rc");
    println!("cargo:rerun-if-changed=assets/ava.manifest");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if let Ok(out) = Command::new("x86_64-w64-mingw32-clang").arg("-print-file-name=libunwind.a").output() {
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let path = PathBuf::from(&p);
            if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                println!("cargo:rustc-link-search=native={}", dir.display());
            }
            println!("cargo:rustc-link-lib=static:+whole-archive=c++");
            println!("cargo:rustc-link-lib=static:+whole-archive=unwind");
        }

        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        let res_obj = out_dir.join("ava_res.o");
        let windres_status = Command::new("llvm-windres")
            .args([
                "assets/ava.rc",
                "-O",
                "coff",
                "--codepage=65001",
                "-o",
                res_obj.to_str().unwrap(),
            ])
            .status();

        if matches!(windres_status, Ok(ref status) if status.success()) {
            println!("cargo:rustc-link-arg={}", res_obj.display());
        } else {
            let res_file = out_dir.join("ava_res.res");
            let llvm_rc_status = Command::new("llvm-rc")
                .args(["/C", "65001", "/FO", res_file.to_str().unwrap(), "assets/ava.rc"])
                .status();
            if matches!(llvm_rc_status, Ok(ref status) if status.success()) {
                println!("cargo:rustc-link-arg={}", res_file.display());
            }
        }
    }
}
