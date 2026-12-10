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

/// Ustawienia ogólne, `~/.config/opengalaxy/ustawienia.json`.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct UstawieniaOgolne {
    /// Pokazywać znajomym, w co grasz (presence.gog.com). Domyślnie wyłączone.
    pub obecnosc: bool,
    /// Zgłaszać czas gry do GOG (gameplay.gog.com), jak Galaxy. Domyślnie włączone.
    pub czas_gry: Option<bool>,
    /// Synchronizować zapisy w chmurze GOG przed grą i po niej. Domyślnie włączone.
    pub chmura: Option<bool>,
    /// Usługa SDK dla gier (osiągnięcia, statystyki) na porcie 9977. Domyślnie włączona.
    pub sdk: Option<bool>,
    /// Limit prędkości pobierania w MB/s (0 = bez limitu).
    pub limit_pobierania_mb: u64,
    /// Zamykanie okna chowa je do zasobnika systemowego (pobieranie i synchronizacja trwają dalej). Domyślnie tak.
    pub zasobnik: Option<bool>,
}

impl UstawieniaOgolne {
    pub fn wczytaj() -> Self {
        konfiguracja()
            .ok()
            .and_then(|k| std::fs::read(k.join("ustawienia.json")).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn zapisz(&self) -> Result<()> {
        let k = konfiguracja()?;
        std::fs::create_dir_all(&k)?;
        std::fs::write(k.join("ustawienia.json"), serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
    pub fn zasobnik(&self) -> bool {
        self.zasobnik.unwrap_or(true)
    }
    pub fn sdk(&self) -> bool {
        self.sdk.unwrap_or(true)
    }
    pub fn chmura(&self) -> bool {
        self.chmura.unwrap_or(true)
    }
    pub fn czas_gry(&self) -> bool {
        self.czas_gry.unwrap_or(true)
    }
}
