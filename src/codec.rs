//! The video encoder for comic clips on computers: Cisco's own build of OpenH264.
//!
//! Cisco pays the H.264 patent fees for this file only, and only if the game does not contain it, the player
//! can switch it off, and `CREDIT` stands beside that switch. So it is fetched from Cisco when the first clip
//! is made. The terms are in THIRD_PARTY_NOTICES.md.

use openh264::OpenH264API;
use std::error::Error;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Mutex;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig};

/// Cisco's terms ask for exactly these words, so they are never translated.
pub const CREDIT: &str = "OpenH264 Video Codec provided by Cisco Systems, Inc.";

const SITE: &str = "https://ciscobinary.openh264.org";

/// The build for this computer. The `openh264` crate knows the checksums of this version, and loads nothing else.
const FILE: Option<&str> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some("openh264-2.7.0-win64.dll")
} else if cfg!(all(windows, target_arch = "aarch64")) {
    Some("openh264-2.7.0-win-arm64.dll")
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some("libopenh264-2.7.0-mac-arm64.dylib")
} else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
    Some("libopenh264-2.7.0-mac-x64.dylib")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("libopenh264-2.7.0-linux64.8.so")
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    Some("libopenh264-2.7.0-linux-arm64.8.so")
} else {
    None
};

/// No build is anywhere near this big, packed or not.
const MOST: u64 = 32 << 20;

/// Whether the encoder is on this computer.
#[derive(Default)]
pub enum Codec {
    #[default]
    Unknown,
    Coming(Mutex<Receiver<Result<(), String>>>),
    Here,
}

impl Codec {
    /// True once the encoder can be used, false while it is on its way. After an error, the next call tries again.
    pub fn ready(&mut self) -> Result<bool, String> {
        match self {
            Codec::Here => return Ok(true),
            Codec::Unknown => {
                let (tell, told) = channel();
                std::thread::spawn(move || tell.send(get().map_err(|e| e.to_string())));
                *self = Codec::Coming(Mutex::new(told));
            }
            Codec::Coming(told) => {
                let news = told.get_mut().map_or(Err(TryRecvError::Disconnected), |t| t.try_recv());
                let news = match news {
                    Err(TryRecvError::Empty) => return Ok(false),
                    Err(e) => Err(e.to_string()),
                    Ok(r) => r,
                };
                *self = if news.is_ok() { Codec::Here } else { Codec::Unknown };
                return news.map(|_| true);
            }
        }
        Ok(false)
    }
}

/// Where the encoder is kept, outside the game itself.
fn place() -> Result<PathBuf, Box<dyn Error>> {
    place_in("plumlings")
}

fn place_in(folder: &str) -> Result<PathBuf, Box<dyn Error>> {
    let dir = dirs::data_local_dir().ok_or("no folder for the video encoder")?;
    Ok(dir.join(folder).join(FILE.ok_or("Cisco has no video encoder for this computer")?))
}

/// Loads the encoder. Checks first that it is a file Cisco published.
pub fn load() -> Result<OpenH264API, Box<dyn Error>> {
    match OpenH264API::from_blob_path(place()?) {
        Ok(api) => Ok(api),
        Err(e) => {
            if let Some(api) = place_in("zemmings").ok().and_then(|p| OpenH264API::from_blob_path(p).ok()) {
                return Ok(api);
            }
            Err(e.into())
        }
    }
}

/// Fetches the encoder, unless a sound copy is here already.
fn get() -> Result<(), Box<dyn Error>> {
    if load().is_ok() {
        return Ok(());
    }
    let to = place()?;
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    // Trusts whom the computer trusts, as some networks and virus scanners bring their own certificates.
    let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
    let config = ureq::Agent::config_builder().tls_config(tls).timeout_connect(Some(Duration::from_secs(15))).timeout_global(Some(Duration::from_secs(120)));
    let web = ureq::Agent::new_with_config(config.build());
    let packed = web.get(format!("{SITE}/{name}.bz2")).call()?.into_body().into_with_config().limit(MOST).read_to_vec()?;
    store(&to, &packed)?;
    load().map(|_| ()).inspect_err(|_| {
        let _ = std::fs::remove_file(&to);
    })
}

/// Unpacks a download beside its place and then moves it there, so half a file never counts.
fn store(to: &Path, packed: &[u8]) -> std::io::Result<()> {
    let mut bytes = Vec::new();
    bzip2::read::BzDecoder::new(packed).take(MOST).read_to_end(&mut bytes)?;
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let new = to.with_extension("new");
    std::fs::write(&new, bytes)?;
    std::fs::rename(&new, to)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// For the tests that need the real encoder and the internet.
    pub fn fetch() {
        get().unwrap();
    }

    #[test]
    fn the_notices_hold_ciscos_terms() {
        let notices = include_str!("../THIRD_PARTY_NOTICES.md");
        assert!(notices.contains(CREDIT) && notices.contains("separately downloaded to an end user"));
    }

    #[test]
    fn only_ciscos_own_file_is_loaded() {
        let dir = std::env::temp_dir().join(format!("plumlings-codec-{}", std::process::id()));
        let to = dir.join("encoder.so");
        let mut packed = Vec::new();
        bzip2::read::BzEncoder::new(&b"not an encoder"[..], bzip2::Compression::fast()).read_to_end(&mut packed).unwrap();
        store(&to, &packed).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"not an encoder");
        assert!(OpenH264API::from_blob_path(&to).is_err());
        assert!(store(&to, b"not packed").is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
