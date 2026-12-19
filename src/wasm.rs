use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};

/// Marker embedded in the wasm only when the game links
/// `WechatMinigamePlugin`: `Plugin::build` references it, so `wasm-ld`'s
/// section GC keeps it when the plugin is added and drops it otherwise.
///
/// The wasm preparation pipeline verifies the built artifact contains these
/// bytes so a game that forgot `add_plugins(WechatMinigamePlugin)` fails the
/// build instead of shipping a broken mini game.
pub const PLUGIN_LINK_MARKER: &str = "bevy-wxminigame:WechatMinigamePlugin:linked:v1";

/// Whether `bytes` contains [`PLUGIN_LINK_MARKER`].
pub fn contains_plugin_link_marker(bytes: &[u8]) -> bool {
    let marker = PLUGIN_LINK_MARKER.as_bytes();
    bytes.windows(marker.len()).any(|window| window == marker)
}

/// Whether the wasm file at `path` links `WechatMinigamePlugin`.
pub fn wasm_links_plugin(path: &Path) -> Result<bool> {
    let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    Ok(contains_plugin_link_marker(&bytes))
}

/// WXWebAssembly on iOS rejects exported Globals. Rust's wasm target exports
/// `__abort_handler` / `__instance_terminated`; wasm-bindgen never reads them,
/// so remove those export entries while leaving the globals internal.
pub fn strip_global_exports(path: &Path) -> Result<Vec<String>> {
    let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let (patched, removed) = strip_global_export_bytes(&bytes)?;
    if !removed.is_empty() {
        fs::write(path, patched).with_context(|| format!("write {}", path.display()))?;
    }
    Ok(removed)
}

pub fn strip_global_export_bytes(bytes: &[u8]) -> Result<(Vec<u8>, Vec<String>)> {
    if bytes.len() < 8 || &bytes[..4] != b"\0asm" {
        bail!("not a wasm module");
    }

    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&bytes[..8]);

    let mut removed = Vec::new();
    let mut offset = 8;
    while offset < bytes.len() {
        let section_id = bytes[offset];
        let (size, size_end) = read_u32(bytes, offset + 1)?;
        let body_start = size_end;
        let body_end = body_start
            .checked_add(size as usize)
            .with_context(|| "wasm section size overflow")?;
        if body_end > bytes.len() {
            bail!("truncated wasm section {section_id}");
        }

        if section_id != 7 {
            out.extend_from_slice(&bytes[offset..body_end]);
            offset = body_end;
            continue;
        }

        let (count, mut cursor) = read_u32(bytes, body_start)?;
        let mut kept: Vec<(String, u8, u32)> = Vec::new();
        for _ in 0..count {
            let (name_len, next) = read_u32(bytes, cursor)?;
            cursor = next;
            let name_end = cursor
                .checked_add(name_len as usize)
                .with_context(|| "wasm export name overflow")?;
            if name_end > body_end {
                bail!("truncated wasm export name");
            }
            let name = std::str::from_utf8(&bytes[cursor..name_end])
                .context("wasm export name is not UTF-8")?
                .to_string();
            cursor = name_end;
            let kind = *bytes.get(cursor).context("truncated wasm export kind")?;
            cursor += 1;
            let (index, next) = read_u32(bytes, cursor)?;
            cursor = next;

            if kind == 3 {
                removed.push(name);
            } else {
                kept.push((name, kind, index));
            }
        }

        let mut body = Vec::new();
        write_u32(&mut body, kept.len() as u32);
        for (name, kind, index) in kept {
            write_u32(&mut body, name.len() as u32);
            body.extend_from_slice(name.as_bytes());
            body.push(kind);
            write_u32(&mut body, index);
        }
        out.push(7);
        write_u32(&mut out, body.len() as u32);
        out.extend_from_slice(&body);
        offset = body_end;
    }

    if removed.is_empty() {
        Ok((bytes.to_vec(), removed))
    } else {
        Ok((out, removed))
    }
}

/// wasm-bindgen's CLI enables its `externref` transform when the wasm's
/// `target_features` section advertises `reference-types`. The build disables
/// that feature with `-C target-feature=-reference-types` (WXWebAssembly
/// support is inconsistent), which cfg's the `wasm-bindgen` runtime's
/// externref support out, but wasm-ld still unions `+reference-types` in from
/// precompiled std objects. wasm-bindgen then fails with "failed to find the
/// `__wbindgen_externref_table_alloc` function", so drop the advertisement
/// when the runtime support it refers to is absent.
///
/// Writes the repaired module to `patched` (leaving the cargo artifact
/// untouched) and returns whether a repair was needed.
pub fn repair_reference_types_for_bindgen(source: &Path, patched: &Path) -> Result<bool> {
    let bytes = fs::read(source).with_context(|| format!("read {}", source.display()))?;
    match strip_reference_types_feature_bytes(&bytes)? {
        Some(repaired) => {
            fs::write(patched, repaired).with_context(|| format!("write {}", patched.display()))?;
            Ok(true)
        }
        None => Ok(false),
    }
}

pub fn strip_reference_types_feature_bytes(bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    if bytes.len() < 8 || &bytes[..4] != b"\0asm" {
        bail!("not a wasm module");
    }

    let mut has_alloc_export = false;
    // (section start, section body end, custom-section name start, name length)
    let mut target_features: Option<(usize, usize, usize, usize)> = None;
    let mut features: Vec<(u8, Vec<u8>)> = Vec::new();

    let mut offset = 8;
    while offset < bytes.len() {
        let section_start = offset;
        let section_id = bytes[offset];
        let (size, body_start) = read_u32(bytes, offset + 1)?;
        let body_end = body_start
            .checked_add(size as usize)
            .with_context(|| "wasm section size overflow")?;
        if body_end > bytes.len() {
            bail!("truncated wasm section {section_id}");
        }

        match section_id {
            7 => {
                let (count, mut cursor) = read_u32(bytes, body_start)?;
                for _ in 0..count {
                    let (name_len, next) = read_u32(bytes, cursor)?;
                    cursor = next;
                    let name_end = cursor
                        .checked_add(name_len as usize)
                        .with_context(|| "wasm export name overflow")?;
                    if name_end > body_end {
                        bail!("truncated wasm export name");
                    }
                    if &bytes[cursor..name_end] == b"__externref_table_alloc" {
                        has_alloc_export = true;
                    }
                    cursor = name_end;
                    let _kind = *bytes.get(cursor).context("truncated wasm export kind")?;
                    cursor += 1;
                    let (_index, next) = read_u32(bytes, cursor)?;
                    cursor = next;
                }
            }
            0 => {
                let (name_len, name_start) = read_u32(bytes, body_start)?;
                let name_end = name_start
                    .checked_add(name_len as usize)
                    .with_context(|| "wasm custom section name overflow")?;
                if name_end > body_end {
                    bail!("truncated wasm custom section name");
                }
                if &bytes[name_start..name_end] == b"target_features" {
                    let (count, mut cursor) = read_u32(bytes, name_end)?;
                    let mut parsed = Vec::new();
                    for _ in 0..count {
                        let prefix = *bytes.get(cursor).context("truncated target feature")?;
                        cursor += 1;
                        let (len, next) = read_u32(bytes, cursor)?;
                        cursor = next;
                        let end = cursor
                            .checked_add(len as usize)
                            .with_context(|| "target feature name overflow")?;
                        if end > body_end {
                            bail!("truncated target feature name");
                        }
                        parsed.push((prefix, bytes[cursor..end].to_vec()));
                        cursor = end;
                    }
                    target_features =
                        Some((section_start, body_end, name_start, name_len as usize));
                    features = parsed;
                }
            }
            _ => {}
        }
        offset = body_end;
    }

    // With the symbol exported the runtime was built with reference types and
    // wasm-bindgen's transform is the intended path; leave the module alone.
    if has_alloc_export {
        return Ok(None);
    }
    let Some((section_start, body_end, name_start, name_len)) = target_features else {
        return Ok(None);
    };
    let advertised = features
        .iter()
        .any(|(prefix, name)| *prefix == b'+' && name == b"reference-types");
    if !advertised {
        return Ok(None);
    }

    let mut content = Vec::new();
    let kept: Vec<_> = features
        .iter()
        .filter(|(prefix, name)| !(*prefix == b'+' && name == b"reference-types"))
        .collect();
    write_u32(&mut content, kept.len() as u32);
    for (prefix, name) in kept {
        content.push(*prefix);
        write_u32(&mut content, name.len() as u32);
        content.extend_from_slice(name);
    }

    let mut section_body = Vec::new();
    write_u32(&mut section_body, name_len as u32);
    section_body.extend_from_slice(&bytes[name_start..name_start + name_len]);
    section_body.extend_from_slice(&content);

    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&bytes[..section_start]);
    out.push(0);
    write_u32(&mut out, section_body.len() as u32);
    out.extend_from_slice(&section_body);
    out.extend_from_slice(&bytes[body_end..]);
    Ok(Some(out))
}

fn read_u32(bytes: &[u8], mut offset: usize) -> Result<(u32, usize)> {
    let mut value = 0u32;
    let mut shift = 0u32;
    loop {
        let byte = *bytes.get(offset).context("truncated LEB128")?;
        offset += 1;
        value |= ((byte & 0x7f) as u32) << shift;
        if byte & 0x80 == 0 {
            return Ok((value, offset));
        }
        shift += 7;
        if shift >= 35 {
            bail!("invalid LEB128");
        }
    }
}

fn write_u32(out: &mut Vec<u8>, mut value: u32) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn export_names(bytes: &[u8]) -> Vec<(String, u8)> {
        let mut offset = 8;
        while offset < bytes.len() {
            let id = bytes[offset];
            let (size, size_end) = read_u32(bytes, offset + 1).unwrap();
            let body_end = size_end + size as usize;
            if id == 7 {
                let (count, mut cursor) = read_u32(bytes, size_end).unwrap();
                let mut names = Vec::new();
                for _ in 0..count {
                    let (len, next) = read_u32(bytes, cursor).unwrap();
                    cursor = next;
                    let name =
                        String::from_utf8(bytes[cursor..cursor + len as usize].to_vec()).unwrap();
                    cursor += len as usize;
                    let kind = bytes[cursor];
                    cursor += 1;
                    let (_index, next) = read_u32(bytes, cursor).unwrap();
                    cursor = next;
                    names.push((name, kind));
                }
                return names;
            }
            offset = body_end;
        }
        Vec::new()
    }

    fn module_with_sections(sections: &[(u8, Vec<u8>)]) -> Vec<u8> {
        let mut wasm = Vec::new();
        wasm.extend_from_slice(b"\0asm\x01\0\0\0");
        for (id, body) in sections {
            wasm.push(*id);
            write_u32(&mut wasm, body.len() as u32);
            wasm.extend_from_slice(body);
        }
        wasm
    }

    fn custom_section(name: &str, content: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        write_u32(&mut body, name.len() as u32);
        body.extend_from_slice(name.as_bytes());
        body.extend_from_slice(content);
        body
    }

    fn export_section(names: &[&str]) -> Vec<u8> {
        let mut body = Vec::new();
        write_u32(&mut body, names.len() as u32);
        for name in names {
            write_u32(&mut body, name.len() as u32);
            body.extend_from_slice(name.as_bytes());
            body.push(0); // function
            write_u32(&mut body, 0); // index
        }
        body
    }

    fn target_features_section(features: &[(u8, &str)]) -> Vec<u8> {
        let mut content = Vec::new();
        write_u32(&mut content, features.len() as u32);
        for (prefix, name) in features {
            content.push(*prefix);
            write_u32(&mut content, name.len() as u32);
            content.extend_from_slice(name.as_bytes());
        }
        custom_section("target_features", &content)
    }

    fn read_target_features(bytes: &[u8]) -> Vec<(u8, String)> {
        let mut offset = 8;
        while offset < bytes.len() {
            let id = bytes[offset];
            let (size, body_start) = read_u32(bytes, offset + 1).unwrap();
            let body_end = body_start + size as usize;
            if id == 0 {
                let (name_len, name_start) = read_u32(bytes, body_start).unwrap();
                if &bytes[name_start..name_start + name_len as usize] == b"target_features" {
                    let mut cursor = name_start + name_len as usize;
                    let (count, next) = read_u32(bytes, cursor).unwrap();
                    cursor = next;
                    let mut features = Vec::new();
                    for _ in 0..count {
                        let prefix = bytes[cursor];
                        cursor += 1;
                        let (len, next) = read_u32(bytes, cursor).unwrap();
                        cursor = next;
                        features.push((
                            prefix,
                            String::from_utf8(bytes[cursor..cursor + len as usize].to_vec())
                                .unwrap(),
                        ));
                        cursor += len as usize;
                    }
                    return features;
                }
            }
            offset = body_end;
        }
        Vec::new()
    }

    #[test]
    fn detects_the_plugin_link_marker() {
        let mut bytes = b"some wasm bytes".to_vec();
        assert!(!contains_plugin_link_marker(&bytes));
        bytes.extend_from_slice(PLUGIN_LINK_MARKER.as_bytes());
        bytes.extend_from_slice(b"trailing");
        assert!(contains_plugin_link_marker(&bytes));
    }

    #[test]
    fn strips_reference_types_when_the_runtime_has_no_alloc_export() {
        let wasm = module_with_sections(&[
            (
                0,
                target_features_section(&[
                    (b'+', "bulk-memory"),
                    (b'+', "reference-types"),
                    (b'+', "sign-ext"),
                ]),
            ),
            (7, export_section(&["memory"])),
        ]);

        let patched = strip_reference_types_feature_bytes(&wasm).unwrap().unwrap();
        assert_eq!(
            read_target_features(&patched),
            vec![
                (b'+', "bulk-memory".to_string()),
                (b'+', "sign-ext".to_string())
            ]
        );
    }

    #[test]
    fn keeps_reference_types_when_the_runtime_exports_the_alloc() {
        let wasm = module_with_sections(&[
            (0, target_features_section(&[(b'+', "reference-types")])),
            (7, export_section(&["__externref_table_alloc"])),
        ]);

        assert!(
            strip_reference_types_feature_bytes(&wasm)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn leaves_wasm_without_reference_types_alone() {
        let wasm = module_with_sections(&[
            (0, target_features_section(&[(b'+', "bulk-memory")])),
            (7, export_section(&["memory"])),
        ]);

        assert!(
            strip_reference_types_feature_bytes(&wasm)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn removes_global_exports_and_keeps_the_rest() {
        let mut wasm = Vec::new();
        wasm.extend_from_slice(b"\0asm\x01\0\0\0");
        // memory section: one memory, min 1 page
        wasm.extend_from_slice(&[5, 3, 1, 0, 1]);
        // global section: one immutable i32 global
        wasm.extend_from_slice(&[6, 6, 1, 0x7f, 0, 0x41, 0, 0x0b]);
        // export section: "m" memory + "g" global
        let mut body = vec![2, 1, b'm', 2, 0, 1, b'g', 3, 0];
        wasm.push(7);
        write_u32(&mut wasm, body.len() as u32);
        wasm.append(&mut body);

        let (patched, removed) = strip_global_export_bytes(&wasm).unwrap();
        assert_eq!(removed, vec!["g".to_string()]);
        assert_eq!(export_names(&patched), vec![("m".to_string(), 2)]);
    }
}
