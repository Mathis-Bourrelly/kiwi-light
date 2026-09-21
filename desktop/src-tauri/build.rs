use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    // When this build ran, as seconds since the epoch. Emitted raw and turned
    // into a date at runtime, so the formatting lives somewhere it can be
    // tested rather than in a build script.
    let built_at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    println!("cargo:rustc-env=KIWI_BUILT_AT={built_at}");

    // Which commit this was built from. A copy built from a working tree with
    // uncommitted changes says so, because "which version is on that machine"
    // is exactly the question this answers.
    let commit = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".to_string());

    let dirty = Command::new("git")
        .args(["status", "--porcelain"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| !out.stdout.is_empty())
        .unwrap_or(false);

    println!("cargo:rustc-env=KIWI_COMMIT={commit}{}", if dirty { "+" } else { "" });

    // A new commit has to produce a new build stamp, so the script reruns when
    // the checked-out commit changes.
    println!("cargo:rerun-if-changed=../../.git/HEAD");

    tauri_build::build()
}
