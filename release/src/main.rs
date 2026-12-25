//! For the maker of Phoenix only.
//! `release key` makes the signing key once. `release sign <installer> <version> <notes.txt> <folder>` writes the
//! two files the website hands out: the installer and latest.json. The key never leaves this Windows account.
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::*;

fn crypt(b: &[u8], lock: bool) -> Option<Vec<u8>> {
    let from = CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 };
    let mut to = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    unsafe {
        let n = std::ptr::null();
        let ok = if lock { CryptProtectData(&from, n, n as _, n as _, n as _, CRYPTPROTECT_UI_FORBIDDEN, &mut to) } else { CryptUnprotectData(&from, n as *mut _, n as _, n as _, n as _, CRYPTPROTECT_UI_FORBIDDEN, &mut to) };
        if ok == 0 || to.pbData.is_null() {
            return None;
        }
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(to.pbData as _);
        Some(out)
    }
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn file() -> PathBuf {
    let dir = std::env::var_os("PHOENIX_RELEASE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").expect("no user folder")).join(".phoenix-release"));
    dir.join("signing.key")
}
fn load() -> SigningKey {
    let b = std::fs::read(file()).expect("no signing key yet, run: release key");
    let b: [u8; 32] = crypt(&b, false).and_then(|b| b.try_into().ok()).expect("this key belongs to another Windows account");
    SigningKey::from_bytes(&b)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.iter().map(|s| s.as_str()).collect::<Vec<_>>().as_slice() {
        ["key"] => {
            if !file().exists() {
                let mut b = [0u8; 32];
                assert_eq!(unsafe { BCryptGenRandom(std::ptr::null_mut(), b.as_mut_ptr(), 32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }, 0);
                std::fs::create_dir_all(file().parent().unwrap()).unwrap();
                std::fs::write(file(), crypt(&b, true).expect("Windows couldn't protect the key")).unwrap();
            }
            // only the public half is ever printed
            println!("{}", hex(load().verifying_key().as_bytes()));
        }
        ["sign", exe, version, notes, to] => {
            let b = std::fs::read(exe).expect("no installer there");
            let notes: Vec<String> = std::fs::read_to_string(notes).expect("no notes there").lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
            let name = format!("Phoenix-Setup-{version}.exe");
            let sum = hex(&Sha256::digest(&b));
            // the same text as in app/src/update.rs
            let text = format!("phoenix-update-1\n{version}\n{name}\n{}\n{sum}\n{}", b.len(), notes.join("\n"));
            let sig = hex(&load().sign(text.as_bytes()).to_bytes());
            let to = Path::new(to);
            std::fs::create_dir_all(to).unwrap();
            std::fs::write(to.join(&name), &b).unwrap();
            let v = serde_json::json!({"version": version, "file": name, "size": b.len(), "sha256": sum, "notes": notes, "sig": sig});
            std::fs::write(to.join("latest.json"), serde_json::to_vec_pretty(&v).unwrap()).unwrap();
            println!("{name}, {} bytes, signed", b.len());
        }
        _ => println!("release key\nrelease sign <installer> <version> <notes.txt> <folder>"),
    }
}