//! What makes a downloaded FoxDen installer one to run: the release key's signature, made for a
//! newer version. The app checks it before running the installer, and the service again before
//! running it as SYSTEM.

use base64::Engine;

const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEI2OUExOEQ0OTdDRTBEMDEKUldRQkRjNlgxQmlhdHNRcDlJR2xIcVh4R1dobE1tU0JCMW0yall4U3BoRVdJcW9jTXh1WmVldVQK";
pub const MAX_INSTALLER: u64 = 200 << 20;

pub fn setup_name(version: &str) -> String {
    format!("FoxDen_{version}_x64-setup.exe")
}

fn numbers(version: &str) -> (Vec<u64>, bool) {
    let v = version.trim().trim_start_matches('v');
    let (core, pre) = match v.split_once(['-', '+']) {
        Some((c, rest)) => (c, v.as_bytes()[c.len()] == b'-' && !rest.is_empty()),
        None => (v, false),
    };
    (core.split('.').map(|n| n.parse().unwrap_or(0)).collect(), pre)
}

/// Whether `remote` is a newer release than `current`; a pre-release ranks below its release.
pub fn newer(remote: &str, current: &str) -> bool {
    let (r, r_pre) = numbers(remote);
    let (c, c_pre) = numbers(current);
    let len = r.len().max(c.len()).max(3);
    let pad = |mut v: Vec<u64>| {
        v.resize(len, 0);
        v
    };
    match pad(r).cmp(&pad(c)) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => c_pre && !r_pre,
    }
}

fn text64(b64: &str) -> Result<String, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|_| "the update signature could not be read")?;
    String::from_utf8(bytes).map_err(|_| "the update signature could not be read".into())
}

/// The installer must carry the release key's signature, made for `version`, and be an installer.
pub fn verify(data: &[u8], signature: &str, version: &str) -> Result<(), String> {
    let bad = |e: minisign_verify::Error| format!("the update signature is not valid ({e})");
    let key = minisign_verify::PublicKey::decode(&text64(PUBKEY)?).map_err(bad)?;
    let signature = minisign_verify::Signature::decode(&text64(signature)?).map_err(bad)?;
    key.verify(data, &signature, true).map_err(bad)?;
    signed_for(signature.trusted_comment(), version)?;
    if data.starts_with(b"PK") {
        return Err("the update is a zip archive, which this build cannot install".into());
    }
    Ok(())
}

/// The signer names the signed file in the trusted comment, which ties the signature to one version.
fn signed_for(trusted_comment: &str, version: &str) -> Result<(), String> {
    let want = setup_name(version);
    match trusted_comment.split('\t').find_map(|f| f.strip_prefix("file:")) {
        Some(f) if f == want => Ok(()),
        Some(f) => Err(format!("the update was signed as {f}, not {want}")),
        None => Err("the update signature does not name its file".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASED: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRQkRjNlgxQmlhdHVnd3RZaUdjeGsxL2FmUXBEYmYrcjllTkErN2huYlZtUDdqOUw1eUlEc0YwZ0pTa3FUcFFWSkJ6RTk3bXgyR0tQcytFYXdBYXlBbFdSYnZLbGJzNWdVPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk1NDUwNjU5CWZpbGU6Rm94RGVuXzAuMTguMl94NjQtc2V0dXAuZXhlCmVIekFGRWl5WU9kMnh5RUFRanRST002M3NBbDhBRUF6MGYxdkt4Vkduc1Y4bmV5eDVOcTRmYjZHVzdUQ29SSm1ENDdjajZiYkdKS0QvRlFVWHA3MUF3PT0K";

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("0.18.0", "0.17.0"));
        assert!(newer("0.17.10", "0.17.9"));
        assert!(!newer("0.17.0", "0.17.0"));
        assert!(!newer("0.16.5", "0.17.0"));
        assert!(newer("0.17.0", "0.17.0-beta"));
        assert!(!newer("0.17.0-beta", "0.17.0"));
    }

    #[test]
    fn the_signature_must_name_the_versions_installer() {
        let real = "timestamp:1795450659\tfile:FoxDen_0.18.2_x64-setup.exe";
        assert!(signed_for(real, "0.18.2").is_ok());
        assert!(signed_for(real, "0.18.3").is_err());
        assert!(signed_for("timestamp:1795450659", "0.18.2").is_err());
        assert!(signed_for("timestamp:1\tfile:FoxDen_0.18.2_x64-setup.exe.zip", "0.18.2").is_err());
    }

    #[test]
    fn a_released_signature_names_its_file() {
        let signature = minisign_verify::Signature::decode(&text64(RELEASED).unwrap()).unwrap();
        assert!(signed_for(signature.trusted_comment(), "0.18.2").is_ok());
    }

    #[test]
    fn other_bytes_than_the_signed_ones_are_refused() {
        let refused = verify(b"MZ not the installer", RELEASED, "0.18.2").unwrap_err();
        assert!(refused.contains("not valid"), "{refused}");
        assert!(verify(b"MZ", "not base64!", "0.18.2").is_err());
    }
}
