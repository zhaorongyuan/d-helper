use std::env;
use std::fs;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=models");
    let models_dir = Path::new("models");
    let mut entries: Vec<(String, String)> = Vec::new();

    if let Ok(read_dir) = fs::read_dir(models_dir) {
        for entry in read_dir.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("json") {
                if let Some(fname) = path.file_name().and_then(|s| s.to_str()) {
                    if fname.starts_with('_') {
                        continue;
                    }
                    println!("cargo:rerun-if-changed={}", path.display());
                    let fname_owned = fname.to_string();
                    let abs = fs::canonicalize(&path).unwrap_or(path);
                    entries.push((fname_owned, abs.to_string_lossy().to_string()));
                }
            }
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR not set");
    let dest = Path::new(&out_dir).join("embedded_models.rs");
    let mut code = String::from("pub const EMBEDDED_MODEL_JSONS: &[(&str, &str)] = &[\n");
    for (fname, abs_path) in entries {
        code.push_str(&format!(
            "    ({:?}, include_str!({:?})),\n",
            fname, abs_path
        ));
    }
    code.push_str("];\n");
    fs::write(dest, code).expect("failed to write embedded_models.rs");
}
