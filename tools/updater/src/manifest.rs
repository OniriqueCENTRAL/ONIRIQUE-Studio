// Copyright (C) 2026 ItsAlphaNeon
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! A release channel's manifest: `nightly.json` or `stable.json`, written by `tools/package/publier.sh` and signed on
//! ONIRIQUE's server (ECDSA P-256). It names the channel's newest build and, per platform, the file to download with its
//! size and SHA-256.
//!
//! ```json
//! { "channel": "nightly", "version": "2026.11.7.1", "commit": "0be813c5…", "date": "2026-11-07T03:12:44Z",
//!   "page": "https://github.com/OniriqueCENTRAL/ONIRIQUE-Studio/releases/tag/v0.1.0",
//!   "notes": ["Linux: typed notes end when their key is up", "…"],
//!   "assets": { "windows-x86_64": { "url": "https://…", "size": 52183040, "sha256": "9f2c…" }, … } }
//! ```
//!
//! Versions: a nightly is dated, `YEAR.MONTH.DAY.N` (UTC, no zero padding; `N` counts that day's nightlies from 1); a
//! tagged release (`stable`: an alpha while its major version is 0) is semantic, `MAJOR.MINOR.PATCH`. The two are never
//! compared with each other.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const NIGHTLY: &str = "nightly";
pub const STABLE: &str = "stable";

/// The product a signature is for: ONIRIQUE's key signs others too.
const PRODUCT: &str = "ONIRIQUE Studio";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub channel: String,
    pub version: String,
    #[serde(default)]
    pub commit: String,
    #[serde(default)]
    pub date: String,
    /// The release's page on GitHub.
    #[serde(default)]
    pub page: String,
    /// What changed, one line each (pull request titles).
    #[serde(default)]
    pub notes: Vec<String>,
    /// By platform (`platform()`).
    pub assets: BTreeMap<String, Asset>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    pub url: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
}

/// This build's platform, as the manifest's `assets` name it: `windows-x86_64`, `linux-x86_64`, `macos-aarch64`, ...
pub fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// Where a channel's manifest is, under `base`.
pub fn url(base: &str, channel: &str) -> Result<String, String> {
    match channel {
        STABLE | NIGHTLY => Ok(format!("{}/{channel}.json", base.trim_end_matches('/'))),
        _ => Err(format!("unknown channel {channel:?}")),
    }
}

/// The manifest in `body`, once its signature `sig` checks out against the public key `key`, and it is for `channel`.
///
/// Both are base64: `key` a P-256 key as `onirique-signer --cle-publique` prints it (SPKI), `sig` the ECDSA signature
/// (r and s) of the product's name, the version and the body's SHA-256 in lowercase hex, one per line.
pub fn verified(body: &[u8], sig: &str, key: &str, channel: &str) -> Result<Manifest, String> {
    let b64 = |s: &str, what: &str| base64::engine::general_purpose::STANDARD.decode(s.trim()).map_err(|e| format!("{what}: {e}"));
    let (key, sig) = (b64(key, "update key")?, b64(sig, "manifest signature")?);
    let m: Manifest = serde_json::from_slice(body).map_err(|e| format!("manifest: {e}"))?;
    let signed = format!("{PRODUCT}\n{}\n{}", m.version, crate::net::hex(&Sha256::digest(body)));
    // An SPKI P-256 key ends with its 65-byte point, which is what ring reads.
    let point = key.len().checked_sub(65).map(|at| &key[at..]).ok_or("update key: too short")?;
    ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_FIXED, point)
        .verify(signed.as_bytes(), &sig)
        .map_err(|_| "manifest signature does not match")?;
    if m.channel != channel {
        return Err(format!("the manifest is for the {} channel, not {channel}", m.channel));
    }
    Ok(m)
}

/// A nightly's dated version, `YEAR.MONTH.DAY.N`.
fn dated(v: &str) -> Option<[u32; 4]> {
    let parts: Vec<u32> = v.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [y, m, d, n] = parts[..] else { return None };
    ((1..=12).contains(&m) && (1..=31).contains(&d) && n >= 1).then_some([y, m, d, n])
}

/// `candidate` against `current` on `channel`.
pub fn compare(channel: &str, candidate: &str, current: &str) -> Result<Ordering, String> {
    match channel {
        NIGHTLY => {
            let bad = |v: &str| format!("{v:?} is not a nightly version (YEAR.MONTH.DAY.N)");
            Ok(dated(candidate).ok_or_else(|| bad(candidate))?.cmp(&dated(current).ok_or_else(|| bad(current))?))
        }
        STABLE => {
            let parse = |v: &str| semver::Version::parse(v.trim_start_matches('v')).map_err(|e| format!("{v:?}: {e}"));
            Ok(parse(candidate)?.cmp(&parse(current)?))
        }
        _ => Err(format!("unknown channel {channel:?}")),
    }
}

/// Whether `candidate` is newer than `current` on `channel`: never a step back, so an old manifest served again is no
/// update.
pub fn newer(channel: &str, candidate: &str, current: &str) -> Result<bool, String> {
    compare(channel, candidate, current).map(|o| o == Ordering::Greater)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nightlies_compare_by_date_then_count() {
        assert!(newer(NIGHTLY, "2026.11.7.2", "2026.11.7.1").unwrap());
        assert!(newer(NIGHTLY, "2026.11.10.1", "2026.11.7.3").unwrap(), "numbers, not text");
        assert!(newer(NIGHTLY, "2027.1.1.1", "2026.12.31.9").unwrap());
        assert!(!newer(NIGHTLY, "2026.11.7.1", "2026.11.7.1").unwrap());
        assert!(!newer(NIGHTLY, "2026.11.6.4", "2026.11.7.1").unwrap(), "never back");
    }

    #[test]
    fn nightly_versions_have_four_parts() {
        for bad in ["2026.11.7", "2026.11.7.1.1", "2026.13.1.1", "2026.11.7.0", "0.0.1", "v2026.11.7.1", ""] {
            assert!(compare(NIGHTLY, bad, "2026.11.7.1").is_err(), "{bad}");
        }
    }

    #[test]
    fn stable_versions_are_semantic() {
        assert!(newer(STABLE, "1.0.0", "0.9.12").unwrap());
        assert!(newer(STABLE, "1.10.0", "1.9.0").unwrap());
        assert!(newer(STABLE, "v1.0.1", "1.0.0").unwrap(), "a tag's v is allowed");
        assert!(newer(STABLE, "1.0.0", "1.0.0-rc.1").unwrap());
        assert!(newer(STABLE, "0.1.1", "0.1.0").unwrap(), "from alpha to alpha");
        assert!(newer(STABLE, "1.0.0", "0.12.3").unwrap(), "from an alpha on to the first stable release");
        assert!(!newer(STABLE, "0.1.0", "0.1.1").unwrap(), "never back");
        assert!(!newer(STABLE, "1.0.0", "1.0.0").unwrap());
        assert!(compare(STABLE, "2026.11.7.1", "1.0.0").is_err());
    }

    #[test]
    fn manifest_urls() {
        let base = "https://onirique.store/telechargement/studio/";
        assert_eq!(url(base, STABLE).unwrap(), "https://onirique.store/telechargement/studio/stable.json");
        assert!(url(base, "beta").is_err());
    }

    /// A manifest signed with a throwaway key (made for this test and thrown away; not the release key).
    const KEY: &str = "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE/Nj6rufkWyoK/t47sGnPy7HysT1cgBoQZ6aam+onIpbISdR7scWCwYHnkkgAqC5ViD0B1rwndDf6ITaIIEeSCA==";
    const BODY: &[u8] = br#"{"channel":"stable","version":"0.1.0","assets":{"windows-x86_64":{"url":"https://example.invalid/a.exe","size":3,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}}}"#;
    const SIG: &str = "4fNjdg0fkBaGa/1Q7893L1GYl7yf1S1puA77OSRiU/31o9zwoGosQWEX7tJqGVA7JA5y/WMiRf9vj2k/e9gang==";

    #[test]
    fn a_signed_manifest_is_read() {
        let m = verified(BODY, SIG, KEY, STABLE).unwrap();
        assert_eq!(m.version, "0.1.0");
        assert_eq!(m.assets["windows-x86_64"].size, 3);
        assert!(verified(BODY, &format!("{SIG}\n"), KEY, STABLE).is_ok(), "a signature file ends with a line break");
    }

    #[test]
    fn a_changed_or_unsigned_manifest_is_refused() {
        let changed = String::from_utf8(BODY.to_vec()).unwrap().replace("0.1.0", "0.2.0");
        assert!(verified(changed.as_bytes(), SIG, KEY, STABLE).is_err());
        let moved = String::from_utf8(BODY.to_vec()).unwrap().replace("example", "exemple");
        assert!(verified(moved.as_bytes(), SIG, KEY, STABLE).is_err());
        assert!(verified(BODY, "not a signature", KEY, STABLE).is_err());
        assert!(verified(BODY, "", KEY, STABLE).is_err());
        assert!(verified(BODY, SIG, "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEVvsyxpLYDKUldCZeCRwXWyC8IrMc5kVJ2LYyE0MsU8iSkQMLuxm3TqBCcSaxS+1AtGbwklBqtZ6GAr+Q9xlluA==", STABLE).is_err());
        assert!(verified(BODY, SIG, "", STABLE).is_err());
    }

    #[test]
    fn a_manifest_for_another_channel_is_refused() {
        assert!(verified(BODY, SIG, KEY, NIGHTLY).unwrap_err().contains("stable channel"));
    }
}
