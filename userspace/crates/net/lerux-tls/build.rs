use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

fn main() {
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR");
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("unix time")
        .as_secs();
    let path = Path::new(&out_dir).join("build_unix.rs");
    let text = format!("const BUILD_UNIX: u64 = {};\n", grouped(secs));
    fs::write(path, text).expect("write stamp");
    // Cargo treats a missing path as changed, so every rebuild records a new
    // stamp. `rerun-if-changed=build.rs` would keep the first one.
    println!("cargo:rerun-if-changed=build-stamp-always");
}

fn grouped(value: u64) -> String {
    let digits: Vec<char> = value.to_string().chars().rev().collect();
    let mut out = String::new();
    for (index, digit) in digits.into_iter().enumerate() {
        if index > 0 && index % 3 == 0 {
            out.push('_');
        }
        out.push(digit);
    }
    out.chars().rev().collect()
}
