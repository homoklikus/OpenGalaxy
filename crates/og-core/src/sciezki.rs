//! Katalogi danych OpenGalaxy.
//!
//! Zwykle według XDG (`~/.config/opengalaxy`, `~/.cache/opengalaxy`, `~/.local/share/opengalaxy`,
//! gry w `~/Games/OpenGalaxy`). W wersji przenośnej wszystko trafia do katalogu programu:
//! obok pliku AppImage (zmienna `APPIMAGE`) albo obok programu, gdy leży tam plik `portable`.
//! Układ: `config/`, `cache/`, `data/`, `Games/`, `Installers/`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result};

fn katalogi() -> Result<directories::ProjectDirs> {
    directories::ProjectDirs::from("", "", "opengalaxy").context("nie można ustalić katalogu domowego")
}

/// Plik, który uruchamia użytkownik: AppImage (gdy działamy z niego) albo bieżący program.
pub fn plik_programu() -> Option<PathBuf> {
    match std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()) {
        Some(p) => Some(p),
        None => std::env::current_exe().ok(),
    }
}

/// Czy działamy z pliku AppImage.
pub fn z_appimage() -> bool {
    std::env::var_os("APPIMAGE").map(PathBuf::from).is_some_and(|p| p.is_file())
}

fn wykryj_przenosny() -> Option<PathBuf> {
    if z_appimage() {
        return plik_programu()?.parent().map(Path::to_path_buf);
    }
    let kat = std::env::current_exe().ok()?.parent()?.to_path_buf();
    kat.join("portable").is_file().then_some(kat)
}

/// Katalog wersji przenośnej (z plikiem AppImage albo z plikiem `portable`), jeśli nią jesteśmy.
pub fn katalog_przenosny() -> Option<&'static Path> {
    static K: OnceLock<Option<PathBuf>> = OnceLock::new();
    K.get_or_init(wykryj_przenosny).as_deref()
}

fn wybierz(przenosny: &str, xdg: impl FnOnce(&directories::ProjectDirs) -> &Path) -> Result<PathBuf> {
    match katalog_przenosny() {
        Some(k) => Ok(k.join(przenosny)),
        None => Ok(xdg(&katalogi()?).to_path_buf()),
    }
}

/// `~/.config/opengalaxy` (przenośnie: `<katalog>/config`)
pub fn konfiguracja() -> Result<PathBuf> {
    wybierz("config", |d| d.config_dir())
}

/// `~/.cache/opengalaxy` (przenośnie: `<katalog>/cache`)
pub fn pamiec_podreczna() -> Result<PathBuf> {
    wybierz("cache", |d| d.cache_dir())
}

/// `~/.local/share/opengalaxy` – prefiksy, sesje gry (przenośnie: `<katalog>/data`)
pub fn dane() -> Result<PathBuf> {
    wybierz("data", |d| d.data_dir())
}

/// Domyślny katalog gier: `~/Games/OpenGalaxy` (przenośnie: `<katalog>/Games`).
pub fn katalog_gier() -> Result<PathBuf> {
    if let Some(k) = katalog_przenosny() {
        return Ok(k.join("Games"));
    }
    let dom = directories::BaseDirs::new().context("brak katalogu domowego")?.home_dir().to_path_buf();
    Ok(dom.join("Games").join("OpenGalaxy"))
}

/// Domyślny katalog instalatorów offline: `~/Games/OpenGalaxy/Installers` (przenośnie: `<katalog>/Installers`).
pub fn katalog_instalatorow() -> Result<PathBuf> {
    if let Some(k) = katalog_przenosny() {
        return Ok(k.join("Installers"));
    }
    Ok(katalog_gier()?.join("Installers"))
}

/// Zapis przez plik tymczasowy i zmianę nazwy: przerwany zapis (awaria, pełny dysk) nie niszczy poprzedniej
/// treści, a inny proces nigdy nie zobaczy pliku w połowie.
pub fn zapisz_atomowo(p: &Path, dane: &[u8]) -> Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU32, Ordering};
    static NR: AtomicU32 = AtomicU32::new(0);
    if let Some(k) = p.parent() {
        std::fs::create_dir_all(k)?;
    }
    let nazwa = p.file_name().context("ścieżka bez nazwy pliku")?.to_string_lossy();
    let tmp = p.with_file_name(format!(".{nazwa}.{}-{}.tmp", std::process::id(), NR.fetch_add(1, Ordering::Relaxed)));
    let zapis = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(dane)?;
        f.sync_all()?;
        std::fs::rename(&tmp, p)
    };
    zapis().inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
    .with_context(|| format!("zapis {}", p.display()))
}

/// Czyta plik JSON z ustawieniami. Uszkodzony plik zostaje obok jako `….uszkodzony` (następny zapis by go nadpisał).
pub fn wczytaj_json<T: serde::de::DeserializeOwned + Default>(p: &Path) -> T {
    let Ok(b) = std::fs::read(p) else { return T::default() };
    serde_json::from_slice(&b).unwrap_or_else(|e| {
        let kopia = p.with_extension("json.uszkodzony");
        eprintln!("{}: {e} – używam wartości domyślnych, kopia w {}", p.display(), kopia.display());
        let _ = std::fs::copy(p, kopia);
        T::default()
    })
}

/// Blokada między procesami (`og` i interfejs), zwalniana po upuszczeniu pliku. Czeka na swoją kolej.
pub fn blokada(nazwa: &str) -> Result<std::fs::File> {
    let k = konfiguracja()?;
    std::fs::create_dir_all(&k)?;
    let f = std::fs::File::options().create(true).truncate(false).write(true).open(k.join(format!(".{nazwa}.lock")))?;
    // system plików bez blokad: działamy jak dotąd, bez niej
    let _ = f.lock();
    Ok(f)
}

/// Pojemność i wolne miejsce (bajty) dysku z podaną ścieżką; nieistniejąca ścieżka – najbliższy katalog nadrzędny.
pub fn dysk(p: &Path) -> Option<(u64, u64)> {
    let mut k = p.to_path_buf();
    while !k.exists() {
        k = k.parent()?.to_path_buf();
    }
    let s = rustix::fs::statvfs(&k).ok()?;
    Some((s.f_blocks * s.f_frsize, s.f_bavail * s.f_frsize))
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
    /// Automatycznie kolejkować aktualizacje zainstalowanych gier. Domyślnie wyłączone.
    #[serde(default)]
    pub auto_aktualizacje: bool,
    /// Limit prędkości obowiązuje tylko w godzinach [od, do) czasu lokalnego (np. 8–22);
    /// brak = przez całą dobę.
    #[serde(default)]
    pub limit_od: Option<u8>,
    #[serde(default)]
    pub limit_do: Option<u8>,
    /// Język interfejsu graficznego: "pl" | "en"; brak = według języka systemu.
    #[serde(default)]
    pub jezyk_interfejsu: Option<String>,
    /// Powiadomienia w interfejsie: pobieranie, aktualizacje, zapisy w chmurze (domyślnie tak).
    #[serde(default)]
    pub powiadomienia_pobieranie: Option<bool>,
    #[serde(default)]
    pub powiadomienia_aktualizacje: Option<bool>,
    #[serde(default)]
    pub powiadomienia_chmura: Option<bool>,
    /// Uruchamiaj OpenGalaxy (w zasobniku) po zalogowaniu do systemu.
    #[serde(default)]
    pub autostart: bool,
    /// Strona po uruchomieniu: 0 biblioteka, 1 pobieranie, 2 zainstalowane.
    #[serde(default)]
    pub strona_startowa: u8,
    /// Kopia instalatorów offline: katalog (brak = katalog instalatorów offline).
    #[serde(default)]
    pub kopia_katalog: Option<String>,
    /// Systemy w kopii: "windows" | "linux" | "osx" (brak = windows i linux).
    #[serde(default)]
    pub kopia_systemy: Option<Vec<String>>,
    /// Preferowany język instalatorów w kopii (kod GOG, np. "pl"; brak = "en").
    #[serde(default)]
    pub kopia_jezyk: Option<String>,
    /// Dodawać do kopii posiadane DLC (domyślnie tak) i dodatki – podręczniki, muzykę itp. (domyślnie tak).
    #[serde(default)]
    pub kopia_dlc: Option<bool>,
    #[serde(default)]
    pub kopia_dodatki: Option<bool>,
}

impl UstawieniaOgolne {
    pub fn wczytaj() -> Self {
        konfiguracja().map(|k| wczytaj_json(&k.join("ustawienia.json"))).unwrap_or_default()
    }
    pub fn zapisz(&self) -> Result<()> {
        zapisz_atomowo(&konfiguracja()?.join("ustawienia.json"), &serde_json::to_vec_pretty(self)?)
    }
    /// Limit (MB/s) obowiązujący o danej godzinie lokalnej, z uwzględnieniem harmonogramu.
    pub fn limit_o_godzinie(&self, godzina: u8) -> u64 {
        match (self.limit_od, self.limit_do) {
            (Some(od), Some(d)) if od != d => {
                let w_oknie = if od < d { godzina >= od && godzina < d } else { godzina >= od || godzina < d };
                if w_oknie { self.limit_pobierania_mb } else { 0 }
            }
            _ => self.limit_pobierania_mb,
        }
    }
    /// Limit (MB/s) obowiązujący teraz.
    pub fn limit_teraz(&self) -> u64 {
        use chrono::Timelike;
        self.limit_o_godzinie(chrono::Local::now().hour() as u8)
    }
    pub fn powiadomienia_pobieranie(&self) -> bool {
        self.powiadomienia_pobieranie.unwrap_or(true)
    }
    pub fn powiadomienia_aktualizacje(&self) -> bool {
        self.powiadomienia_aktualizacje.unwrap_or(true)
    }
    pub fn powiadomienia_chmura(&self) -> bool {
        self.powiadomienia_chmura.unwrap_or(true)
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
    pub fn kopia_katalog(&self) -> Option<PathBuf> {
        match self.kopia_katalog.as_deref().filter(|k| !k.trim().is_empty()) {
            Some(k) => Some(PathBuf::from(k)),
            None => katalog_instalatorow().ok(),
        }
    }
    pub fn kopia_systemy(&self) -> Vec<String> {
        self.kopia_systemy.clone().unwrap_or_else(|| vec!["windows".into(), "linux".into()])
    }
    pub fn kopia_jezyk(&self) -> String {
        self.kopia_jezyk.clone().filter(|j| !j.is_empty()).unwrap_or_else(|| "en".into())
    }
    pub fn kopia_dlc(&self) -> bool {
        self.kopia_dlc.unwrap_or(true)
    }
    pub fn kopia_dodatki(&self) -> bool {
        self.kopia_dodatki.unwrap_or(true)
    }
}

#[cfg(test)]
mod testy {
    use super::UstawieniaOgolne;

    #[test]
    fn zapis_atomowy_i_uszkodzony_plik() {
        let d = std::env::temp_dir().join(format!("og-sciezki-{}", std::process::id()));
        let p = d.join("a/x.json");
        super::zapisz_atomowo(&p, b"[1,2]").unwrap();
        assert_eq!(super::wczytaj_json::<Vec<i32>>(&p), [1, 2]);
        assert_eq!(std::fs::read_dir(d.join("a")).unwrap().count(), 1); // bez plików tymczasowych
        std::fs::write(&p, b"[1,").unwrap();
        assert!(super::wczytaj_json::<Vec<i32>>(&p).is_empty());
        assert_eq!(std::fs::read(d.join("a/x.json.uszkodzony")).unwrap(), b"[1,");
        assert!(super::dysk(&d.join("nie/ma")).is_some_and(|(r, w)| r >= w && r > 0));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn harmonogram_limitu() {
        let mut u = UstawieniaOgolne { limit_pobierania_mb: 5, ..Default::default() };
        assert_eq!(u.limit_o_godzinie(3), 5);
        (u.limit_od, u.limit_do) = (Some(8), Some(22));
        assert_eq!(u.limit_o_godzinie(8), 5);
        assert_eq!(u.limit_o_godzinie(21), 5);
        assert_eq!(u.limit_o_godzinie(22), 0);
        assert_eq!(u.limit_o_godzinie(3), 0);
        (u.limit_od, u.limit_do) = (Some(22), Some(6));
        assert_eq!(u.limit_o_godzinie(23), 5);
        assert_eq!(u.limit_o_godzinie(2), 5);
        assert_eq!(u.limit_o_godzinie(12), 0);
    }
}
