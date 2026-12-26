use crate::core::atomic::{write_atomic, write_atomic_with_prev};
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
const BOOK_ENC_MAGIC: &[u8; 8] = b"NTVB1\0\0\0";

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

pub fn generate_salt() -> [u8; 16] {
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    salt
}

pub fn hash_passphrase(passphrase: &str) -> Result<String, String> {
    let salt_bytes = generate_salt();
    let salt = SaltString::encode_b64(&salt_bytes).map_err(|e| e.to_string())?;
    let argon = Argon2::default();
    let hash = argon
        .hash_password(passphrase.as_bytes(), &salt)
        .map_err(|e| e.to_string())?
        .to_string();
    Ok(hash)
}

pub fn verify_passphrase(passphrase: &str, stored_hash: &str) -> bool {
    let trimmed = stored_hash.trim();
    if trimmed.is_empty() {
        return false;
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let Ok(parsed) = PasswordHash::new(trimmed) else {
            return false;
        };
        Argon2::default()
            .verify_password(passphrase.as_bytes(), &parsed)
            .is_ok()
    }));
    result.unwrap_or(false)
}

pub fn derive_key(passphrase: &str, salt: &[u8; 16]) -> Result<Zeroizing<[u8; 32]>, String> {
    let params = Params::new(19 * 1024, 2, 1, Some(32)).map_err(|e| e.to_string())?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = Zeroizing::new([0u8; 32]);
    argon
        .hash_password_into(passphrase.as_bytes(), salt, &mut *out)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

pub fn is_book_enc_blob(raw: &[u8]) -> bool {
    raw.len() >= 20 && &raw[..8] == BOOK_ENC_MAGIC
}

pub fn encrypt_bytes_with_key(key: &[u8; 32], plain: &[u8]) -> Result<Vec<u8>, String> {
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| e.to_string())?;
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plain)
        .map_err(|_| "Encryption failed".to_string())?;
    let mut out = Vec::with_capacity(8 + 12 + ct.len());
    out.extend_from_slice(BOOK_ENC_MAGIC);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    Ok(out)
}

pub fn decrypt_bytes_with_key(key: &[u8; 32], blob: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    if !is_book_enc_blob(blob) {
        return Err("Invalid encrypted file header".to_string());
    }
    let mut nonce_bytes = [0u8; 12];
    nonce_bytes.copy_from_slice(&blob[8..20]);
    let ct = &blob[20..];
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| e.to_string())?;
    let plain = cipher
        .decrypt(Nonce::from_slice(&nonce_bytes), ct)
        .map_err(|_| "Wrong passphrase or corrupted encrypted file".to_string())?;
    Ok(Zeroizing::new(plain))
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<ArchiveItem>) -> Result<(), String> {
    let rd = fs::read_dir(dir).map_err(|e| format!("Cannot read {}: {e}", dir.display()))?;
    for entry in rd {
        let entry = entry.map_err(|e| format!("Directory entry error: {e}"))?;
        let p = entry.path();
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name == ".git" || name == ".trash" || name.ends_with(".tmp") || name.ends_with(".rekey.bak") {
            continue;
        }
        if p.is_dir() {
            collect_files(root, &p, out)?;
        } else if p.is_file() {
            let rel = p
                .strip_prefix(root)
                .map_err(|e| format!("Path error for {}: {e}", p.display()))?;
            let bytes = fs::read(&p).map_err(|e| format!("Cannot read {}: {e}", p.display()))?;
            out.push(ArchiveItem {
                rel_path: rel.to_string_lossy().replace('\\', "/"),
                data_b64: b64_encode(&bytes),
            });
        }
    }
    Ok(())
}

pub fn export_encrypted_backup(
    source_dir: &Path,
    dest_file: &Path,
    passphrase: &str,
) -> Result<usize, String> {
    if passphrase.len() < 4 {
        return Err("Passphrase must be at least 4 characters".to_string());
    }
    let mut items = Vec::new();
    collect_files(source_dir, source_dir, &mut items)?;
    let count = items.len();
    let payload = serde_json::to_vec(&ArchiveBundle { version: 1, items })
        .map_err(|e| e.to_string())?;

    let salt = generate_salt();
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);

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
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    write_atomic_with_prev(dest_file, &blob)?;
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
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let data = b64_decode(&item.data_b64)?;
        write_atomic(&target, &data)?;
        restored += 1;
    }
    Ok(restored)
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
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

pub fn b64_decode(input: &str) -> Result<Vec<u8>, String> {
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !bytes.len().is_multiple_of(4) {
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
        assert!(!verify_passphrase("secret123", ""));
        assert!(!verify_passphrase("secret123", "not-a-real-argon-hash"));
    }

    #[test]
    fn per_file_key_encryption_round_trip() {
        let salt = generate_salt();
        let k1 = derive_key("book-pass-1", &salt).unwrap();
        let k2 = derive_key("book-pass-2", &salt).unwrap();
        let blob = encrypt_bytes_with_key(&k1, b"Private chapter text").unwrap();
        assert!(is_book_enc_blob(&blob));
        assert!(decrypt_bytes_with_key(&k2, &blob).is_err());
        let plain = decrypt_bytes_with_key(&k1, &blob).unwrap();
        assert_eq!(&*plain, b"Private chapter text");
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

        // Second export preserves the prior verified archive as backup.prev.noteva.
        fs::write(src.join("books").join("life").join("01.md"), "Updated chapter").unwrap();
        let n2 = export_encrypted_backup(&src, &bak, "my-pass-99").expect("export 2");
        assert_eq!(n2, 1);
        let prev = root.join("backup.prev.noteva");
        assert!(prev.is_file());

        let m = restore_encrypted_backup(&bak, &dst, "my-pass-99").expect("restore");
        assert_eq!(m, 1);
        let text = fs::read_to_string(dst.join("books").join("life").join("01.md")).unwrap();
        assert_eq!(text, "Updated chapter");
        let dst_prev = root.join("dst_prev");
        assert_eq!(restore_encrypted_backup(&prev, &dst_prev, "my-pass-99").unwrap(), 1);
        assert_eq!(
            fs::read_to_string(dst_prev.join("books").join("life").join("01.md")).unwrap(),
            "Hello ==world== [[02]]"
        );
        let _ = fs::remove_dir_all(&root);
    }
}
