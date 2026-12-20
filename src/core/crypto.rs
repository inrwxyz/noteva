use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use zeroize::Zeroizing;

const BACKUP_MAGIC: &[u8; 8] = b"NTVBK1\0\0";

#[derive(Serialize, Deserialize)]
struct ArchiveItem {
    rel_path: String,
    data_b64: String,
}

#[derive(Serialize, Deserialize)]
struct ArchiveBundle {
    version: u32,
    items: Vec<ArchiveItem>,
}

pub fn hash_passphrase(passphrase: &str) -> Result<String, String> {
    let mut salt_bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt_bytes);
    let salt = SaltString::encode_b64(&salt_bytes).map_err(|e| e.to_string())?;
    let argon = Argon2::default();
    let hash = argon
        .hash_password(passphrase.as_bytes(), &salt)
        .map_err(|e| e.to_string())?
        .to_string();
    Ok(hash)
}

pub fn verify_passphrase(passphrase: &str, stored_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(stored_hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(passphrase.as_bytes(), &parsed)
        .is_ok()
}

fn derive_key(passphrase: &str, salt: &[u8; 16]) -> Result<Zeroizing<[u8; 32]>, String> {
    let params = Params::new(19 * 1024, 2, 1, Some(32)).map_err(|e| e.to_string())?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = Zeroizing::new([0u8; 32]);
    argon
        .hash_password_into(passphrase.as_bytes(), salt, &mut *out)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<ArchiveItem>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files(root, &p, out);
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(root) {
                if let Ok(bytes) = fs::read(&p) {
                    out.push(ArchiveItem {
                        rel_path: rel.to_string_lossy().replace('\\', "/"),
                        data_b64: b64_encode(&bytes),
                    });
                }
            }
        }
    }
}

pub fn export_encrypted_backup(
    vault_dir: &Path,
    dest_file: &Path,
    passphrase: &str,
) -> Result<usize, String> {
    if passphrase.len() < 4 {
        return Err("Passphrase must be at least 4 characters".to_string());
    }
    let mut items = Vec::new();
    collect_files(vault_dir, vault_dir, &mut items);
    let count = items.len();
    let payload = serde_json::to_vec(&ArchiveBundle { version: 1, items })
        .map_err(|e| e.to_string())?;

    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    let mut rng = rand::thread_rng();
    rng.fill_bytes(&mut salt);
    rng.fill_bytes(&mut nonce_bytes);

    let key = derive_key(passphrase, &salt)?;
    let cipher = Aes256Gcm::new_from_slice(&*key).map_err(|e| e.to_string())?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), payload.as_ref())
        .map_err(|_| "Encryption failed".to_string())?;

    let mut blob = Vec::with_capacity(8 + 16 + 12 + ciphertext.len());
    blob.extend_from_slice(BACKUP_MAGIC);
    blob.extend_from_slice(&salt);
    blob.extend_from_slice(&nonce_bytes);
    blob.extend_from_slice(&ciphertext);

    if let Some(parent) = dest_file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(dest_file, blob).map_err(|e| e.to_string())?;
    Ok(count)
}

pub fn restore_encrypted_backup(
    backup_file: &Path,
    dest_vault_dir: &Path,
    passphrase: &str,
) -> Result<usize, String> {
    let raw = fs::read(backup_file).map_err(|e| e.to_string())?;
    if raw.len() < 36 || &raw[..8] != BACKUP_MAGIC {
        return Err("Invalid Noteva backup file".to_string());
    }
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    salt.copy_from_slice(&raw[8..24]);
    nonce_bytes.copy_from_slice(&raw[24..36]);
    let ct = &raw[36..];

    let key = derive_key(passphrase, &salt)?;
    let cipher = Aes256Gcm::new_from_slice(&*key).map_err(|e| e.to_string())?;
    let plain = cipher
        .decrypt(Nonce::from_slice(&nonce_bytes), ct)
        .map_err(|_| "Wrong passphrase or corrupted backup".to_string())?;

    let bundle: ArchiveBundle = serde_json::from_slice(&plain).map_err(|e| e.to_string())?;
    let mut restored = 0usize;
    for item in bundle.items {
        let rel = Path::new(&item.rel_path);
        // Reject traversal paths when unpacking backups.
        if rel.components().any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_))) {
            continue;
        }
        let target: PathBuf = dest_vault_dir.join(rel);
        if let Some(parent) = target.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let data = b64_decode(&item.data_b64)?;
        fs::write(&target, data).map_err(|e| e.to_string())?;
        restored += 1;
    }
    Ok(restored)
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[((n >> 18) & 63) as usize] as char);
        out.push(B64[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { B64[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn b64_val(b: u8) -> Option<u32> {
    match b {
        b'A'..=b'Z' => Some((b - b'A') as u32),
        b'a'..=b'z' => Some((b - b'a' + 26) as u32),
        b'0'..=b'9' => Some((b - b'0' + 52) as u32),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn b64_decode(input: &str) -> Result<Vec<u8>, String> {
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.len() % 4 != 0 {
        return Err("Invalid base64 length".to_string());
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        let a = b64_val(chunk[0]).ok_or("Invalid base64 byte")?;
        let b = b64_val(chunk[1]).ok_or("Invalid base64 byte")?;
        let c = if chunk[2] == b'=' { None } else { Some(b64_val(chunk[2]).ok_or("Invalid base64 byte")?) };
        let d = if chunk[3] == b'=' { None } else { Some(b64_val(chunk[3]).ok_or("Invalid base64 byte")?) };
        let n = (a << 18) | (b << 12) | (c.unwrap_or(0) << 6) | d.unwrap_or(0);
        out.push(((n >> 16) & 0xFF) as u8);
        if c.is_some() {
            out.push(((n >> 8) & 0xFF) as u8);
        }
        if d.is_some() {
            out.push((n & 0xFF) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passphrase_hash_and_verify() {
        let h = hash_passphrase("secret123").expect("hash");
        assert!(verify_passphrase("secret123", &h));
        assert!(!verify_passphrase("wrong", &h));
    }

    #[test]
    fn backup_round_trip_and_wrong_password() {
        let root = std::env::temp_dir().join(format!("noteva_crypto_test_{}", std::process::id()));
        let src = root.join("src");
        let dst = root.join("dst");
        let bak = root.join("backup.noteva");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(src.join("books").join("life")).unwrap();
        fs::write(src.join("books").join("life").join("01.md"), "Hello ==world== [[02]]").unwrap();

        let n = export_encrypted_backup(&src, &bak, "my-pass-99").expect("export");
        assert_eq!(n, 1);
        assert!(restore_encrypted_backup(&bak, &dst, "wrong-pass").is_err());

        let m = restore_encrypted_backup(&bak, &dst, "my-pass-99").expect("restore");
        assert_eq!(m, 1);
        let text = fs::read_to_string(dst.join("books").join("life").join("01.md")).unwrap();
        assert_eq!(text, "Hello ==world== [[02]]");
        let _ = fs::remove_dir_all(&root);
    }
}
