use anyhow::{Result, bail};

const STRING_BRANCH: &str = "if (typeof module_or_path === 'string' || (typeof Request === 'function' && module_or_path instanceof Request) || (typeof URL === 'function' && module_or_path instanceof URL)) {";
const PATCHED_STRING_BRANCH: &str = "if (!WebAssembly.__wxminigamePathOnly && (typeof module_or_path === 'string' || (typeof Request === 'function' && module_or_path instanceof Request) || (typeof URL === 'function' && module_or_path instanceof URL))) {";
const CURRENT_SCRIPT: &str = "document.currentScript !== null";
const PATCHED_CURRENT_SCRIPT: &str = "document.currentScript != null";

/// Patch wasm-bindgen's no-modules glue for WXWebAssembly:
///
/// - a string `module_or_path` is treated as a package path, not a URL;
/// - `document.currentScript` is probed with a loose null check;
/// - the factory function is exported through CommonJS when one exists.
pub fn patch_glue(glue: &str) -> Result<String> {
    if !glue.contains(STRING_BRANCH) {
        bail!("glue patch mismatch: wasm-bindgen no-modules string branch changed");
    }
    let mut patched = glue.replace(STRING_BRANCH, PATCHED_STRING_BRANCH);

    if !patched.contains(CURRENT_SCRIPT) {
        bail!("glue patch mismatch: document.currentScript probe changed");
    }
    patched = patched.replace(CURRENT_SCRIPT, PATCHED_CURRENT_SCRIPT);

    if !patched.contains("module.exports = wasm_bindgen") {
        patched.push_str("\nif (typeof module !== \"undefined\") module.exports = wasm_bindgen;\n");
    }
    Ok(patched)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_the_known_markers() {
        let glue = format!("function init() {{ {STRING_BRANCH} }} if ({CURRENT_SCRIPT}) {{}}");
        let patched = patch_glue(&glue).unwrap();
        assert!(patched.contains(PATCHED_STRING_BRANCH));
        assert!(patched.contains(PATCHED_CURRENT_SCRIPT));
        assert!(patched.contains("module.exports = wasm_bindgen"));
    }

    #[test]
    fn rejects_changed_glue() {
        let error = patch_glue("unrelated glue").unwrap_err();
        assert!(error.to_string().contains("string branch"));
    }
}
