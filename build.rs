use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-env-changed=SKYREADER_LIB_DIR");
    println!("cargo:rerun-if-env-changed=MINGW_PREFIX");
    if let Some(paths) = env::var_os("SKYREADER_LIB_DIR") {
        for path in env::split_paths(&paths) {
            println!("cargo:rustc-link-search=native={}", path.display());
        }
        return;
    }
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => {
            println!("cargo:rustc-link-arg=-Wl,-headerpad_max_install_names");
            // Homebrew OpenSSL is keg-only. Prefer its libcrypto over the SDK.
            for args in [vec!["--prefix", "openssl@3"], vec!["--prefix"]] {
                if let Ok(output) = Command::new("brew").args(args).output() {
                    if output.status.success() {
                        let prefix = String::from_utf8_lossy(&output.stdout);
                        println!("cargo:rustc-link-search=native={}/lib", prefix.trim());
                    }
                }
            }
        }
        Ok("windows") => {
            if let Ok(output) = Command::new("cygpath")
                .args([
                    "-am",
                    &env::var("MINGW_PREFIX").unwrap_or_else(|_| "/ucrt64".into()),
                ])
                .output()
            {
                if output.status.success() {
                    let prefix = String::from_utf8_lossy(&output.stdout);
                    let dir = PathBuf::from(prefix.trim()).join("lib");
                    println!("cargo:rustc-link-search=native={}", dir.display());
                }
            }
        }
        _ => {}
    }
}
