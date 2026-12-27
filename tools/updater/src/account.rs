// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The ONIRIQUE account of the builds published on onirique.store: signing in through the website (the password never
//! comes here), the licence kept in `account.json` and renewed at every start, and sending an export to ONIRIQUE CLOUD.
//!
//! - `licence --dir <folder>`: `licensed` (`name`, `until`) from the file at once, then again once the server renewed
//!   it, or `unlicensed` (`message`) when there is none, it ran out, or the server no longer knows this computer.
//!   Without a connection the licence holds until its lease ends.
//! - `link --dir <folder>`: `code` (`code`, `url`: the page to allow this computer on), then `licensed`.
//! - `logout --dir <folder>`: `unlicensed`.
//! - `upload --dir <folder> --file <sound> --title <name> [--bpm <n>]`: `progress`, then `sent` (`url`, `version`,
//!   `shared`: whether the address is a listening link).
//!
//! `--site <url>` replaces the website (for testing against another server).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::net::{hex, Net};
use crate::{emit, Opts};

const SITE: &str = "https://onirique.store";
const PRODUCT: &str = "onirique-studio";
/// The licence server's public key (https://central.onirique.store/api/public-key, "raw").
const KEY: &str = match option_env!("ONIRIQUE_LICENCE_KEY") {
    Some(k) => k,
    None => "0MFMpA4m4s4Gr6mP0MvmSH1nn1dVQe11dZ9Ym7kPC6w=",
};
/// Between two looks at whether the page was answered.
const POLL: Duration = Duration::from_secs(2);

/// Who a valid licence is for, and when its lease ends (ms since 1970).
#[derive(Debug, PartialEq)]
struct Licence {
    name: String,
    until: u64,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// `licence` (`{payload, signature}`, base64) once its signature checks out against `key` and it is for this program,
/// this computer and today.
fn read(licence: &Value, key: &str, machine: &str, now: u64) -> Result<Licence, String> {
    let b64 = |s: &str| base64::engine::general_purpose::STANDARD.decode(s.trim()).map_err(|_| "The licence is damaged.".to_string());
    let part = |k: &str| b64(licence.get(k).and_then(Value::as_str).unwrap_or(""));
    let (body, sig) = (part("payload")?, part("signature")?);
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, b64(key)?)
        .verify(&body, &sig)
        .map_err(|_| "The licence is not from ONIRIQUE.")?;
    let v: Value = serde_json::from_slice(&body).map_err(|_| "The licence is damaged.")?;
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
    if text("product") != PRODUCT || text("machine") != machine {
        return Err("The licence is for another computer.".into());
    }
    let until = v.get("leaseUntil").and_then(Value::as_u64).unwrap_or(0);
    if until <= now {
        return Err("Your account needs checking again: connect to the Internet, then sign in.".into());
    }
    Ok(Licence { name: text("name").into(), until })
}

/// This computer's fingerprint: its system's own identifier, hashed for this program alone.
fn machine() -> Result<String, String> {
    let id = machine_id().ok_or("This computer has no identifier to tie the licence to.")?;
    Ok(hex(&Sha256::digest(format!("{PRODUCT}:{}", id.trim().to_lowercase()))))
}

#[cfg(windows)]
fn machine_id() -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, value) = (wide("SOFTWARE\\Microsoft\\Cryptography"), wide("MachineGuid"));
    let mut buf = [0u16; 128];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: both names end with a zero, and `size` is the buffer's size in bytes.
    let r = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size)
    };
    let id = String::from_utf16_lossy(&buf).trim_end_matches('\0').to_string();
    (r == 0 && !id.is_empty()).then_some(id)
}

#[cfg(not(windows))]
fn machine_id() -> Option<String> {
    std::fs::read_to_string("/etc/machine-id").ok().filter(|s| !s.trim().is_empty())
}

fn file(opts: &Opts) -> Result<PathBuf, String> {
    Ok(Path::new(opts.need("--dir")?).join("account.json"))
}

/// The token and the licence kept in `path`.
fn kept(path: &Path) -> Option<(String, Value)> {
    let v: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    Some((v.get("token")?.as_str()?.to_string(), v.get("licence")?.clone()))
}

fn keep(path: &Path, token: &str, licence: &Value) -> Result<(), String> {
    let said = |e: std::io::Error| format!("{}: {e}", path.display());
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(said)?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, json!({ "token": token, "licence": licence }).to_string()).map_err(said)?;
    std::fs::rename(&tmp, path).map_err(said)
}

fn licensed(l: &Licence) {
    emit(json!({ "status": "licensed", "name": l.name, "until": l.until }));
}

fn unlicensed(message: &str) {
    emit(json!({ "status": "unlicensed", "message": message }));
}

/// An answer's own words for its error.
fn said(v: &Value) -> String {
    v.get("error").and_then(Value::as_str).unwrap_or("The server did not answer as expected: try again in a moment.").to_string()
}

pub fn licence(opts: &Opts) -> Result<(), String> {
    let path = file(opts)?;
    let machine = machine()?;
    let Some((token, old)) = kept(&path) else {
        unlicensed("");
        return Ok(());
    };
    let local = read(&old, KEY, &machine, now());
    if let Ok(l) = &local {
        licensed(l);
    }
    let site = opts.get("--site").unwrap_or(SITE);
    match Net::new().and_then(|n| n.json("POST", &format!("{site}/api/studio/licence"), Some(&token), &json!({}))) {
        Ok((200, v)) => {
            let new = v.get("licence").cloned().unwrap_or_default();
            let l = read(&new, KEY, &machine, now())?;
            keep(&path, &token, &new)?;
            licensed(&l);
        }
        Ok((401, v)) => {
            let _ = std::fs::remove_file(&path);
            unlicensed(&said(&v));
        }
        // No connection, or the server in trouble: the licence kept here answers alone.
        _ => match local {
            Ok(l) => licensed(&l),
            Err(e) => unlicensed(&e),
        },
    }
    Ok(())
}

pub fn link(opts: &Opts) -> Result<(), String> {
    let path = file(opts)?;
    let machine = machine()?;
    let site = opts.get("--site").unwrap_or(SITE);
    let net = Net::new()?;
    let name = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default();
    let (code, v) = net.json("POST", &format!("{site}/api/studio/link"), None, &json!({ "machine": machine, "name": name }))?;
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let (url, poll) = (text("url"), text("poll"));
    if code != 201 || poll.is_empty() || !url.starts_with("http") {
        return Err(said(&v));
    }
    emit(json!({ "status": "code", "code": text("code"), "url": url }));
    let mut missed = 0;
    loop {
        std::thread::sleep(POLL);
        match net.json("POST", &format!("{site}/api/studio/link/poll"), None, &json!({ "poll": poll })) {
            Ok((200, v)) if v.get("status").and_then(Value::as_str) == Some("ok") => {
                let token = v.get("token").and_then(Value::as_str).unwrap_or("");
                let new = v.get("licence").cloned().unwrap_or_default();
                let l = read(&new, KEY, &machine, now())?;
                keep(&path, token, &new)?;
                licensed(&l);
                return Ok(());
            }
            Ok((200, _)) => missed = 0,
            Ok((404, v)) => return Err(said(&v)),
            // The connection may drop for a while.
            r => {
                missed += 1;
                if missed > 30 {
                    return Err(r.map_or_else(|e| e, |(_, v)| said(&v)));
                }
            }
        }
    }
}

pub fn logout(opts: &Opts) -> Result<(), String> {
    let path = file(opts)?;
    if let Some((token, _)) = kept(&path) {
        let site = opts.get("--site").unwrap_or(SITE);
        // Without a connection this computer stays listed on the website, where it can be removed.
        let _ = Net::new().and_then(|n| n.json("POST", &format!("{site}/api/studio/logout"), Some(&token), &json!({})));
        std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    unlicensed("");
    Ok(())
}

pub fn upload(opts: &Opts) -> Result<(), String> {
    let (token, _) = kept(&file(opts)?).ok_or("Sign in to your ONIRIQUE account first.")?;
    let sound = PathBuf::from(opts.need("--file")?);
    let site = opts.get("--site").unwrap_or(SITE);
    let f = std::fs::File::open(&sound).map_err(|e| format!("{}: {e}", sound.display()))?;
    let size = f.metadata().map_err(|e| e.to_string())?.len();
    let name = sound.file_name().unwrap_or_default().to_string_lossy();
    let url = format!("{site}/api/studio/cloud?title={}&filename={}&bpm={}", escape(opts.need("--title")?), escape(&name), escape(opts.get("--bpm").unwrap_or("0")));
    let (code, v) = Net::new()?.send(&url, &token, size, Counted { f, done: 0, told: 0, size })?;
    if code != 201 {
        return Err(said(&v));
    }
    emit(json!({ "status": "sent", "url": v.get("url"), "version": v.get("version"), "shared": v.get("shared") }));
    Ok(())
}

/// A file being sent, telling how far it is.
struct Counted {
    f: std::fs::File,
    done: u64,
    told: u64,
    size: u64,
}

impl Read for Counted {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.f.read(buf)?;
        self.done += n as u64;
        if self.done - self.told >= 1 << 20 || (n == 0 && self.told != self.done) {
            self.told = self.done;
            emit(json!({ "status": "progress", "done": self.done, "total": self.size }));
        }
        Ok(n)
    }
}

/// `s` as a value of an address.
fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::KeyPair;

    /// Only a licence signed by the server's key, for this computer and not run out, opens the program.
    #[test]
    fn a_licence_is_checked() {
        let pair = ring::signature::Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        let key = b64(pair.public_key().as_ref());
        let made = |product: &str, machine: &str| {
            let body = json!({ "product": product, "machine": machine, "name": "Anne", "leaseUntil": 2_000 }).to_string();
            json!({ "payload": b64(body.as_bytes()), "signature": b64(pair.sign(body.as_bytes()).as_ref()) })
        };
        let good = made(PRODUCT, "pc");
        assert_eq!(read(&good, &key, "pc", 1_000), Ok(Licence { name: "Anne".into(), until: 2_000 }));
        assert!(read(&good, &key, "pc", 2_000).is_err(), "its lease is over");
        assert!(read(&good, &key, "another", 1_000).is_err());
        assert!(read(&made("onirique-vertige", "pc"), &key, "pc", 1_000).is_err());
        assert!(read(&good, KEY, "pc", 1_000).is_err(), "signed by someone else");
        let mut changed = good.clone();
        changed["payload"] = json!(b64(br#"{"product":"onirique-studio","machine":"pc","leaseUntil":9999999999999}"#));
        assert!(read(&changed, &key, "pc", 1_000).is_err());
        assert!(read(&json!({}), &key, "pc", 1_000).is_err());
    }

    #[test]
    fn this_computer_has_one_fingerprint() {
        let m = machine().unwrap();
        assert!(m.len() == 64 && m == machine().unwrap());
    }

    #[test]
    fn a_title_goes_in_an_address() {
        assert_eq!(escape("Été & co"), "%C3%89t%C3%A9%20%26%20co");
    }
}
