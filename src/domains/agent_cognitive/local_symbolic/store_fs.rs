use super::{KnowledgePackage, MAX_ID_BYTES, MAX_PACKAGE_BYTES};
use crate::shared_kernel::crypto::sha256_hex;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

pub(super) fn parse_package(bytes: &[u8]) -> Result<KnowledgePackage, String> {
    if bytes.is_empty() || bytes.len() > MAX_PACKAGE_BYTES {
        return Err("knowledge_package_size_invalid".into());
    }
    serde_json::from_slice(bytes).map_err(|_| "knowledge_package_invalid".to_string())
}

pub(super) fn package_fingerprint(package: &KnowledgePackage) -> Result<String, String> {
    let bytes = serde_json::to_vec(package).map_err(|_| "knowledge_package_invalid".to_string())?;
    Ok(sha256_hex(&bytes))
}

pub(super) fn read_bounded(path: &Path) -> Result<Vec<u8>, String> {
    let metadata = fs::metadata(path).map_err(io_message)?;
    if !metadata.is_file() || metadata.len() as usize > MAX_PACKAGE_BYTES {
        return Err("knowledge_package_size_invalid".into());
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    fs::File::open(path)
        .map_err(io_message)?
        .take((MAX_PACKAGE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(io_message)?;
    if bytes.len() > MAX_PACKAGE_BYTES {
        return Err("knowledge_package_size_invalid".into());
    }
    Ok(bytes)
}

pub(super) fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(io_message)?;
    file.write_all(bytes).map_err(io_message)?;
    file.sync_all().map_err(io_message)
}

pub(super) fn ensure_inside_root(root: &Path, target: &Path) -> Result<(), String> {
    let root = fs::canonicalize(root).map_err(io_message)?;
    let target = fs::canonicalize(target).map_err(io_message)?;
    if target.starts_with(root) {
        Ok(())
    } else {
        Err("knowledge_path_outside_root".into())
    }
}

pub(super) fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_ID_BYTES
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
        && value.as_bytes()[0].is_ascii_alphabetic()
}

pub(super) fn valid_fingerprint(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(super) fn io_message(error: std::io::Error) -> String {
    format!("knowledge_io:{}", error.kind())
}
