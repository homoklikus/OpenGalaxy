//! Katalogi danych OpenGalaxy (XDG).

use std::path::PathBuf;

use anyhow::{Context, Result};

fn katalogi() -> Result<directories::ProjectDirs> {
    directories::ProjectDirs::from("", "", "opengalaxy").context("nie można ustalić katalogu domowego")
}

/// `~/.config/opengalaxy`
pub fn konfiguracja() -> Result<PathBuf> {
    Ok(katalogi()?.config_dir().to_path_buf())
}

/// `~/.cache/opengalaxy`
pub fn pamiec_podreczna() -> Result<PathBuf> {
    Ok(katalogi()?.cache_dir().to_path_buf())
}

/// `~/.local/share/opengalaxy` (prefiksy, sesje gry)
pub fn dane() -> Result<PathBuf> {
    Ok(katalogi()?.data_dir().to_path_buf())
}

/// Plik z tokenami konta (prawa 0600).
pub fn plik_konta() -> Result<PathBuf> {
    Ok(konfiguracja()?.join("konto.json"))
}
