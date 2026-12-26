use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

/// What a release binary carries inside itself and unpacks where it runs (see `src/standalone.rs`).
const BUNDLED: [&str; 4] = [
    "public/build",
    "public/favicon.ico",
    "public/favicon.svg",
    "resources/views",
];

fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
    println!("cargo::rerun-if-changed=database/schema");

    let is_release = env::var("PROFILE").is_ok_and(|profile| profile == "release");
    let mut files = Vec::new();

    // Debug builds read the project folder, and tracking the assets would rebuild on every frontend change
    if is_release {
        assert!(
            Path::new("public/build/manifest.json").exists(),
            "run `npm run build` before a release build: the binary carries the built pages"
        );

        for bundled in BUNDLED {
            println!("cargo::rerun-if-changed={bundled}");
            collect(Path::new(bundled), &mut files);
        }
        files.sort();
    }

    let root = env::var("CARGO_MANIFEST_DIR").expect("cargo sets the manifest directory");
    let mut source = String::from("pub static BUNDLED_FILES: &[(&str, &[u8])] = &[\n");
    for file in files {
        let relative = file.to_string_lossy().replace('\\', "/");
        writeln!(
            source,
            "    ({relative:?}, include_bytes!({:?})),",
            format!("{root}/{relative}")
        )
        .expect("writing to a string cannot fail");
    }
    source.push_str("];\n");

    let out_dir = env::var("OUT_DIR").expect("cargo sets the output directory");
    fs::write(Path::new(&out_dir).join("bundled_files.rs"), source).expect("the bundled file list is written");
}

fn collect(path: &Path, files: &mut Vec<PathBuf>) {
    if path.is_file() {
        files.push(path.to_owned());
    } else if let Ok(children) = fs::read_dir(path) {
        for child in children.flatten() {
            collect(&child.path(), files);
        }
    }
}
