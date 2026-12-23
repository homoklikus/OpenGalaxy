//! Pobieranie i instalacja gier.
//!
//! Dwie ścieżki, zależnie od systemu wybranego przez użytkownika:
//! * **windows / osx** – content-system v2, jak GOG Galaxy: builds → manifest repozytorium (zlib JSON) →
//!   manifesty depotów → `secure_link` → fragmenty z CDN (zlib, MD5),
//! * **linux** – GOG nie publikuje buildów linuksowych w content-system (404); wersje linuksowe to instalatory
//!   MojoSetup (`.sh` = skrypt + archiwum ZIP). Pobieramy instalator i rozpakowujemy ZIP bez uruchamiania skryptu.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, anyhow, bail};
use futures::stream::{self, StreamExt, TryStreamExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Klient, sciezki};

const CONTENT_SYSTEM: &str = "https://content-system.gog.com";
const API: &str = "https://api.gog.com";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum System {
    Windows,
    Osx,
    Linux,
}

impl System {
    /// Nazwa w content-system.
    pub fn cs(self) -> &'static str {
        match self {
            System::Windows => "windows",
            System::Osx => "osx",
            System::Linux => "linux",
        }
    }
    /// Nazwa w api.gog.com (instalatory).
    pub fn api(self) -> &'static str {
        match self {
            System::Windows => "windows",
            System::Osx => "mac",
            System::Linux => "linux",
        }
    }
    pub fn z_tekstu(s: &str) -> Result<Self> {
        Ok(match s.to_lowercase().as_str() {
            "windows" | "win" => System::Windows,
            "osx" | "mac" | "macos" => System::Osx,
            "linux" => System::Linux,
            _ => bail!("nieznany system: {s} (windows, linux, osx)"),
        })
    }
}

// ---------------------------------------------------------------- dostępne systemy

#[derive(Clone, Debug, Serialize)]
pub struct Build {
    pub build_id: String,
    pub wersja: String,
    pub generacja: u8,
    pub publiczny: bool,
    pub data: String,
    pub manifest_urls: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Instalator {
    pub system: String,
    pub jezyk: String,
    pub wersja: String,
    pub rozmiar: u64,
    pub pliki: Vec<(String, u64)>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Dostepnosc {
    pub tytul: String,
    pub buildy: HashMap<String, Vec<Build>>,
    pub instalatory: Vec<Instalator>,
}

impl Dostepnosc {
    /// Systemy, dla których GOG ma instalatory offline (windows | linux | osx).
    pub fn systemy_instalatorow(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for i in &self.instalatory {
            let s = if i.system == "mac" { "osx".to_string() } else { i.system.clone() };
            if !v.contains(&s) {
                v.push(s);
            }
        }
        v
    }

    /// Języki instalatorów offline danego systemu.
    pub fn jezyki_instalatorow(&self, system: &str) -> Vec<String> {
        let system = if system == "osx" { "mac" } else { system };
        let mut v: Vec<String> = Vec::new();
        for i in self.instalatory.iter().filter(|i| i.system == system) {
            if !v.contains(&i.jezyk) {
                v.push(i.jezyk.clone());
            }
        }
        v
    }

    /// Systemy, które OpenGalaxy umie zainstalować.
    pub fn systemy(&self) -> Vec<System> {
        let mut v = Vec::new();
        if self.instalatory.iter().any(|i| i.system == "linux") {
            v.push(System::Linux);
        }
        for s in [System::Windows, System::Osx] {
            if self.buildy.get(s.cs()).is_some_and(|b| b.iter().any(|b| b.generacja == 2)) {
                v.push(s);
            }
        }
        v
    }

    /// Domyślny wybór na Linuksie: wersja linuksowa, jeśli jest, inaczej Windows.
    pub fn domyslny(&self) -> Option<System> {
        let s = self.systemy();
        [System::Linux, System::Windows, System::Osx].into_iter().find(|x| s.contains(x))
    }
}

async fn buildy(k: &Klient, id: &str, s: System) -> Result<Vec<Build>> {
    let url = format!("{CONTENT_SYSTEM}/products/{id}/os/{}/builds?generation=2", s.cs());
    let v: Value = match k.get_json(&url).await {
        Ok(v) => v,
        Err(e) if format!("{e}").contains("HTTP 404") => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    Ok(v["items"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|b| Build {
                    build_id: b["build_id"].as_str().unwrap_or_default().into(),
                    wersja: b["version_name"].as_str().unwrap_or_default().into(),
                    generacja: b["generation"].as_u64().unwrap_or(0) as u8,
                    publiczny: b["public"].as_bool().unwrap_or(false),
                    data: b["date_published"].as_str().unwrap_or_default().into(),
                    manifest_urls: b["urls"]
                        .as_array()
                        .map(|u| u.iter().filter_map(|x| x["url"].as_str().map(String::from)).collect())
                        .or_else(|| b["link"].as_str().map(|l| vec![l.to_string()]))
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default())
}

/// Co jest dostępne dla produktu na poszczególnych systemach.
pub async fn dostepnosc(k: &Klient, id: &str) -> Result<Dostepnosc> {
    let url_produktu = format!("{API}/products/{id}?expand=downloads");
    let (w, o, l, p) = tokio::try_join!(
        buildy(k, id, System::Windows),
        buildy(k, id, System::Osx),
        buildy(k, id, System::Linux),
        k.get_json::<Value>(&url_produktu)
    )?;
    let instalatory = p["downloads"]["installers"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|i| Instalator {
                    system: i["os"].as_str().unwrap_or_default().into(),
                    jezyk: i["language"].as_str().unwrap_or_default().into(),
                    wersja: i["version"].as_str().unwrap_or_default().into(),
                    rozmiar: i["total_size"].as_u64().unwrap_or(0),
                    pliki: i["files"]
                        .as_array()
                        .map(|f| {
                            f.iter()
                                .map(|x| (x["downlink"].as_str().unwrap_or_default().to_string(), x["size"].as_u64().unwrap_or(0)))
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Dostepnosc {
        tytul: p["title"].as_str().unwrap_or_default().into(),
        buildy: HashMap::from([("windows".into(), w), ("osx".into(), o), ("linux".into(), l)]),
        instalatory,
    })
}

// ---------------------------------------------------------------- wspólne

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ZnacznikInstalacji {
    pub product_id: String,
    pub tytul: String,
    pub system: String,
    pub metoda: String,
    pub wersja: String,
    pub build_id: Option<String>,
    pub jezyk: String,
    pub pliki: u64,
    pub bajty: u64,
}

pub const PLIK_ZNACZNIKA: &str = ".opengalaxy.json";

/// Gdy w katalogu leży już ta gra w wersji na inny system, nowa wersja idzie obok: „Tytuł (linux)”.
fn katalog_bez_kolizji(k: PathBuf, s: System) -> PathBuf {
    let inny = fs::read(k.join(PLIK_ZNACZNIKA))
        .ok()
        .and_then(|b| serde_json::from_slice::<ZnacznikInstalacji>(&b).ok())
        .is_some_and(|z| z.system != s.cs());
    if !inny {
        return k;
    }
    let nazwa = format!("{} ({})", k.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), s.cs());
    k.with_file_name(nazwa)
}

/// Postęp i sterowanie zadaniem pobierania: licznik bajtów, pauza, anulowanie.
/// Limit prędkości jest wspólny dla wszystkich pobierań w procesie (`ustaw_limit`).
#[derive(Clone, Default)]
pub struct Postep {
    bajty: Arc<AtomicU64>,
    pauza: Arc<std::sync::atomic::AtomicBool>,
    anuluj: Arc<std::sync::atomic::AtomicBool>,
}

/// Limit pobierania w bajtach na sekundę (0 = bez limitu) i „wiadro żetonów” wspólne dla procesu.
static LIMIT: AtomicU64 = AtomicU64::new(0);
static WIADRO: std::sync::Mutex<Option<(std::time::Instant, f64)>> = std::sync::Mutex::new(None);

/// Ustawia wspólny limit prędkości pobierania (B/s, 0 = bez limitu).
pub fn ustaw_limit(bajtow_na_sekunde: u64) {
    // ta sama wartość (odświeżanie co minutę) nie może zerować wiadra – limit byłby przekraczany
    if LIMIT.swap(bajtow_na_sekunde, Ordering::Relaxed) != bajtow_na_sekunde {
        *WIADRO.lock().unwrap() = None;
    }
}

pub fn limit() -> u64 {
    LIMIT.load(Ordering::Relaxed)
}

impl Postep {
    pub fn bajty(&self) -> u64 {
        self.bajty.load(Ordering::Relaxed)
    }
    /// Tożsamość zadania (ten sam licznik = to samo zadanie).
    pub fn id(&self) -> Arc<AtomicU64> {
        self.bajty.clone()
    }
    pub fn wstrzymaj(&self, tak: bool) {
        self.pauza.store(tak, Ordering::Relaxed);
    }
    pub fn wstrzymane(&self) -> bool {
        self.pauza.load(Ordering::Relaxed)
    }
    pub fn anuluj(&self) {
        self.anuluj.store(true, Ordering::Relaxed);
    }
    pub fn anulowane(&self) -> bool {
        self.anuluj.load(Ordering::Relaxed)
    }
    /// Odejmuje bajty, które trzeba pobrać od nowa.
    fn cofnij(&self, n: u64) {
        #[allow(deprecated)] // następca (try_update) jest dopiero w najnowszym Ruście
        let _ = self.bajty.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |x| Some(x.saturating_sub(n)));
    }
    /// Zalicza bajty, które już są na dysku; czeka podczas pauzy, błąd po anulowaniu.
    async fn przyjmij_bez_limitu(&self, n: u64) -> Result<()> {
        self.bajty.fetch_add(n, Ordering::Relaxed);
        loop {
            if self.anulowane() {
                bail!("pobieranie anulowane");
            }
            if !self.wstrzymane() {
                return Ok(());
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    }
    /// Zalicza pobrane bajty, czeka podczas pauzy, pilnuje limitu prędkości; błąd po anulowaniu.
    async fn przyjmij(&self, n: u64) -> Result<()> {
        self.przyjmij_bez_limitu(n).await?;
        let l = limit();
        if l > 0 {
            let czekaj = {
                let mut w = WIADRO.lock().unwrap();
                let teraz = std::time::Instant::now();
                let (ostatnio, zetony) = w.get_or_insert((teraz, l as f64));
                let nowe = (*zetony + teraz.duration_since(*ostatnio).as_secs_f64() * l as f64).min(l as f64) - n as f64;
                *ostatnio = teraz;
                *zetony = nowe;
                if nowe < 0.0 { -nowe / l as f64 } else { 0.0 }
            };
            if czekaj > 0.0 {
                tokio::time::sleep(std::time::Duration::from_secs_f64(czekaj)).await;
            }
        }
        Ok(())
    }
}

fn zlib(dane: &[u8]) -> Result<Vec<u8>> {
    let mut d = flate2::read::ZlibDecoder::new(dane);
    let mut out = Vec::new();
    d.read_to_end(&mut out).context("rozpakowanie zlib")?;
    Ok(out)
}

fn hex_md5(dane: &[u8]) -> String {
    format!("{:x}", md5::compute(dane))
}

/// Ścieżka z manifestu (separator `\`) → bezpieczna ścieżka względna.
pub(crate) fn sciezka_wzgledna(p: &str) -> Result<PathBuf> {
    let mut out = PathBuf::new();
    for c in p.split(['\\', '/']) {
        match c {
            "" | "." => {}
            ".." => bail!("niebezpieczna ścieżka w manifeście: {p}"),
            c => out.push(c),
        }
    }
    if out.as_os_str().is_empty() {
        bail!("pusta ścieżka w manifeście");
    }
    Ok(out)
}

async fn pobierz_bajty(k: &Klient, url: &str) -> Result<Vec<u8>> {
    let r = k.http().get(url).send().await.with_context(|| format!("GET {url}"))?;
    let s = r.status();
    if !s.is_success() {
        bail!("GET {url}: HTTP {s}");
    }
    Ok(r.bytes().await?.to_vec())
}

async fn pobierz_zlib_json(k: &Klient, urls: &[String]) -> Result<Value> {
    let mut ostatni = anyhow!("brak adresów");
    for u in urls {
        match pobierz_bajty(k, u).await {
            Ok(b) => {
                let d = zlib(&b).or_else(|_| Ok::<_, anyhow::Error>(b.clone()))?;
                return serde_json::from_slice(&d).context("manifest nie jest JSON-em");
            }
            Err(e) => ostatni = e,
        }
    }
    Err(ostatni)
}

/// `aa/bb/aabb…` – ścieżka obiektu w magazynie content-system.
fn sciezka_hash(hash: &str) -> Result<String> {
    if hash.len() < 4 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("niepoprawny identyfikator w manifeście: {hash}");
    }
    Ok(format!("{}/{}/{hash}", &hash[0..2], &hash[2..4]))
}

fn meta_url(baza: &str, hash: &str) -> Result<String> {
    Ok(format!("{baza}/content-system/v2/meta/{}", sciezka_hash(hash)?))
}

// ---------------------------------------------------------------- content-system v2 (windows, osx)

#[derive(Deserialize, Clone)]
struct Fragment {
    md5: String,
    size: u64,
    #[serde(rename = "compressedMd5")]
    compressed_md5: String,
    #[serde(rename = "compressedSize")]
    #[allow(dead_code)]
    compressed_size: u64,
}

#[derive(Deserialize, Clone)]
struct Pozycja {
    #[serde(rename = "type")]
    typ: String,
    path: String,
    #[serde(default)]
    chunks: Vec<Fragment>,
    #[serde(default)]
    flags: Vec<String>,
    #[serde(default)]
    target: Option<String>,
}

struct Cdn {
    url_format: String,
    parametry: HashMap<String, String>,
}

/// Skąd brać fragmenty: magazyn gry (podpisane adresy z secure_link) albo publiczny magazyn zależności.
enum Zrodlo {
    Gra(Magazyn),
    Zaleznosci(Vec<String>),
}

/// Magazyn gry z podpisanymi adresami. Podpis wygasa, więc przy długim pobieraniu (albo po pauzie) jest odnawiany.
struct Magazyn {
    produkt: String,
    root: String,
    adresy: tokio::sync::Mutex<(std::time::Instant, Arc<Vec<Cdn>>)>,
}

impl Magazyn {
    async fn nowy(k: &Klient, produkt: &str, root: &str) -> Result<Self> {
        let c = secure_link_z(k, produkt, root).await?;
        Ok(Self { produkt: produkt.into(), root: root.into(), adresy: tokio::sync::Mutex::new((std::time::Instant::now(), Arc::new(c))) })
    }

    /// Nowe podpisy, o ile nikt ich nie odnowił od chwili `z_kiedy` (kilka fragmentów odkrywa to naraz).
    async fn odnow(&self, k: &Klient, z_kiedy: std::time::Instant) -> Result<()> {
        let mut a = self.adresy.lock().await;
        if a.0 == z_kiedy {
            *a = (std::time::Instant::now(), Arc::new(secure_link_z(k, &self.produkt, &self.root).await?));
        }
        Ok(())
    }
}

impl Zrodlo {
    /// Adresy fragmentu i chwila wydania podpisów (magazyn gry).
    async fn adresy(&self, rel: &str) -> (Vec<String>, Option<std::time::Instant>) {
        match self {
            Zrodlo::Gra(m) => {
                let a = m.adresy.lock().await;
                (a.1.iter().map(|c| c.url(rel)).collect(), Some(a.0))
            }
            Zrodlo::Zaleznosci(bazy) => (bazy.iter().map(|b| format!("{b}/content-system/v2/dependencies/store/{rel}")).collect(), None),
        }
    }
}

impl Cdn {
    /// Adres fragmentu `aa/bb/md5` według `url_format` (fastly: ścieżka na końcu; gcore: w parametrze `path`).
    fn url(&self, rel: &str) -> String {
        let mut p = self.parametry.clone();
        let path = p.get("path").cloned().unwrap_or_default();
        p.insert("path".into(), format!("{}/{rel}", path.trim_end_matches('/')));
        let mut u = self.url_format.clone();
        for (k, v) in &p {
            u = u.replace(&format!("{{{k}}}"), v);
        }
        u
    }
}

/// `root` – inny magazyn niż pliki gry, np. `/patches/store` dla łatek.
async fn secure_link_z(k: &Klient, product_id: &str, root: &str) -> Result<Vec<Cdn>> {
    let r = if root.is_empty() { String::new() } else { format!("&root={root}") };
    let v: Value = k
        .get_json(&format!("{CONTENT_SYSTEM}/products/{product_id}/secure_link?_version=2&generation=2&path=/{r}"))
        .await?;
    let mut cdn: Vec<(i64, Cdn)> = v["urls"]
        .as_array()
        .context("secure_link bez urls")?
        .iter()
        .map(|u| {
            let prio = u["priority"].as_str().and_then(|s| s.parse().ok()).or(u["priority"].as_i64()).unwrap_or(0);
            let parametry = u["parameters"]
                .as_object()
                .map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().map(String::from).unwrap_or(v.to_string()))).collect())
                .unwrap_or_default();
            (prio, Cdn { url_format: u["url_format"].as_str().unwrap_or_default().into(), parametry })
        })
        .collect();
    cdn.sort_by_key(|a| std::cmp::Reverse(a.0));
    Ok(cdn.into_iter().map(|x| x.1).collect())
}

async fn pobierz_plik_v2(k: &Klient, zrodlo: &Zrodlo, poz: &Pozycja, cel: &Path, postep: &Postep) -> Result<u64> {
    if let Some(r) = cel.parent() {
        tokio::fs::create_dir_all(r).await?;
    }
    // przyrostek do pełnej nazwy (with_extension sklejałby goggame-X.info i goggame-X.hashdb w jeden plik)
    let mut nazwa_tmp = cel.file_name().context("ścieżka bez nazwy pliku")?.to_os_string();
    nazwa_tmp.push(".og-part");
    let tmp = cel.with_file_name(nazwa_tmp);
    let wynik = zapisz_fragmenty(k, zrodlo, poz, &tmp, postep).await;
    if wynik.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    let razem = wynik?;
    if poz.flags.iter().any(|x| x == "executable") {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755))?;
    }
    fs::rename(&tmp, cel).with_context(|| format!("zmiana nazwy {} → {}", tmp.display(), cel.display()))?;
    Ok(razem)
}

/// Czy serwer odmówił dostępu (wygasły podpis adresu).
fn odmowa(e: &anyhow::Error) -> bool {
    let t = format!("{e:#}");
    t.contains("HTTP 401") || t.contains("HTTP 403")
}

/// Pobiera jeden fragment (zlib) z magazynu, sprawdza MD5 przed i po rozpakowaniu.
async fn pobierz_fragment(k: &Klient, zrodlo: &Zrodlo, fr: &Fragment, postep: &Postep) -> Result<Vec<u8>> {
    let rel = sciezka_hash(&fr.compressed_md5)?;
    let mut dane = None;
    let mut blad = anyhow!("brak CDN");
    // wszystkie serwery, a gdy żaden nie odda fragmentu – kolejne próby po 1, 2, 4 i 8 s (chwilowy brak sieci)
    'proby: for proba in 0..5u32 {
        if postep.anulowane() {
            bail!("pobieranie anulowane");
        }
        let (adresy, z_kiedy) = zrodlo.adresy(&rel).await;
        let mut wygasl = false;
        for adres in adresy {
            match pobierz_bajty(k, &adres).await {
                Ok(b) if hex_md5(&b) == fr.compressed_md5 => {
                    dane = Some(b);
                    break 'proby;
                }
                Ok(_) => blad = anyhow!("niezgodne MD5 skompresowanego fragmentu {}", fr.compressed_md5),
                Err(e) => {
                    wygasl |= odmowa(&e);
                    blad = e;
                }
            }
        }
        if let (true, Zrodlo::Gra(m), Some(kiedy)) = (wygasl, zrodlo, z_kiedy) {
            let _ = m.odnow(k, kiedy).await;
        }
        if proba < 4 {
            tokio::time::sleep(std::time::Duration::from_secs(1 << proba)).await;
        }
    }
    let b = dane.ok_or(blad)?;
    postep.przyjmij(b.len() as u64).await?;
    let d = zlib(&b)?;
    if d.len() as u64 != fr.size || hex_md5(&d) != fr.md5 {
        bail!("fragment {} nie zgadza się po rozpakowaniu", fr.md5);
    }
    Ok(d)
}

async fn zapisz_fragmenty(k: &Klient, zrodlo: &Zrodlo, poz: &Pozycja, tmp: &Path, postep: &Postep) -> Result<u64> {
    let mut f = fs::File::create(tmp).with_context(|| format!("tworzenie {}", tmp.display()))?;
    let mut razem = 0;
    for fr in &poz.chunks {
        let d = pobierz_fragment(k, zrodlo, fr, postep).await.with_context(|| format!("plik {}", poz.path))?;
        f.write_all(&d)?;
        razem += d.len() as u64;
    }
    f.sync_all()?;
    Ok(razem)
}

// ---------------------------------------------------------------- łatki binarne (xdelta3)

/// Łatka dla jednego pliku: różnica VCDIFF między wersją zainstalowaną a nową.
struct Latka {
    /// produkt, w którego magazynie łatek leżą fragmenty
    produkt: String,
    zrodlo: PathBuf,
    /// MD5 całej różnicy
    md5: String,
    fragmenty: Vec<Fragment>,
}

#[derive(Deserialize)]
struct PozycjaLatki {
    #[serde(rename = "type")]
    typ: String,
    md5_source: String,
    path_source: String,
    path_target: String,
    #[serde(default)]
    md5: String,
    #[serde(default)]
    chunks: Vec<Fragment>,
}

/// Łatki z content-system (`products/{id}/patches`, jak w GOG Galaxy) dla plików do zapisania.
/// Łatka jest brana tylko wtedy, gdy zainstalowany plik źródłowy ma dokładnie oczekiwane MD5.
/// Zwraca: indeks zadania → łatka.
async fn przygotuj_latki(
    k: &Klient,
    produkt: &str,
    z_buildu: &str,
    do_buildu: &str,
    jezyk: &str,
    katalog: &Path,
    zadania: &[(Pozycja, bool, PathBuf)],
) -> Result<HashMap<usize, Latka>> {
    let mut wynik = HashMap::new();
    let Ok(info) = k
        .get_json::<Value>(&format!("{CONTENT_SYSTEM}/products/{produkt}/patches?_version=4&from_build_id={z_buildu}&to_build_id={do_buildu}"))
        .await
    else {
        // 404: GOG nie przygotował łatki dla tej pary buildów
        return Ok(wynik);
    };
    let link = info["link"].as_str().context("odpowiedź patches bez link")?;
    let baza = link.find("/content-system/").map(|i| link[..i].to_string()).context("nieznany adres łatki")?;
    let manifest = pobierz_zlib_json(k, &[link.to_string()]).await.context("manifest łatki")?;
    if manifest["algorithm"].as_str() != Some("xdelta3") {
        return Ok(wynik);
    }
    let mut pozycje: Vec<(String, PozycjaLatki)> = Vec::new();
    for d in manifest["depots"].as_array().into_iter().flatten() {
        let pid = d["productId"].as_str().unwrap_or_default();
        let jezyk_ok = d["languages"].as_array().is_some_and(|l| l.iter().any(|x| x.as_str() == Some("*") || x.as_str() == Some(jezyk)));
        if pid != produkt || !jezyk_ok {
            continue;
        }
        let m = d["manifest"].as_str().context("depot łatki bez manifestu")?;
        let url = format!("{baza}/content-system/v2/patches/meta/{}", sciezka_hash(m)?);
        let v = pobierz_zlib_json(k, &[url]).await.with_context(|| format!("manifest depotu łatki {m}"))?;
        let items: Vec<PozycjaLatki> = serde_json::from_value(v["depot"]["items"].clone()).unwrap_or_default();
        pozycje.extend(items.into_iter().filter(|p| p.typ == "DepotDiff").map(|p| (pid.to_string(), p)));
    }
    let klucz = |p: &str| p.replace('\\', "/").to_lowercase();
    let wg_celu: HashMap<String, usize> = zadania
        .iter()
        .enumerate()
        .map(|(i, z)| (klucz(&z.2.strip_prefix(katalog).unwrap_or(&z.2).to_string_lossy()), i))
        .collect();
    tokio::task::block_in_place(|| {
        for (pid, p) in pozycje {
            let Some(&i) = wg_celu.get(&klucz(&p.path_target)) else { continue };
            if sciezka_wzgledna(&p.path_source).is_err() {
                continue;
            }
            let Some(zrodlo) = crate::uruchamianie::rozwiaz_sciezke(katalog, &p.path_source) else { continue };
            // sprawdzamy MD5 zainstalowanego pliku – łatka pasuje tylko do dokładnie tej wersji
            if !zrodlo.is_file() || md5_pliku(&zrodlo).ok().as_deref() != Some(p.md5_source.as_str()) || p.chunks.is_empty() {
                continue;
            }
            wynik.insert(i, Latka { produkt: pid, zrodlo, md5: p.md5, fragmenty: p.chunks });
        }
    });
    Ok(wynik)
}

/// Pobiera różnicę i odtwarza z niej nowy plik; wynik musi zgadzać się z fragmentami nowej wersji (MD5).
async fn naloz_latke(k: &Klient, zrodlo_latek: &Zrodlo, l: &Latka, poz: &Pozycja, cel: &Path, postep: &Postep) -> Result<u64> {
    let mut roznica = Vec::new();
    for fr in &l.fragmenty {
        roznica.extend(pobierz_fragment(k, zrodlo_latek, fr, postep).await?);
    }
    if !l.md5.is_empty() && hex_md5(&roznica) != l.md5 {
        bail!("MD5 łatki się nie zgadza");
    }
    let mut nazwa_tmp = cel.file_name().context("ścieżka bez nazwy pliku")?.to_os_string();
    nazwa_tmp.push(".og-latka");
    let tmp = cel.with_file_name(nazwa_tmp);
    let fr: Vec<(String, u64)> = poz.chunks.iter().map(|c| (c.md5.clone(), c.size)).collect();
    let wynik = tokio::task::block_in_place(|| -> Result<u64> {
        let mut z = std::io::BufReader::new(fs::File::open(&l.zrodlo)?);
        let mut c = std::io::BufWriter::new(fs::File::create(&tmp)?);
        let n = crate::vcdiff::dekoduj(&roznica, &mut z, &mut c)?;
        c.into_inner().map_err(|e| anyhow!("{e}"))?.sync_all()?;
        if !zgodny_z_fragmentami(&tmp, &fr) {
            bail!("plik po nałożeniu łatki nie zgadza się z nową wersją");
        }
        Ok(n)
    });
    match wynik {
        Ok(n) => {
            if poz.flags.iter().any(|x| x == "executable") {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755))?;
            }
            fs::rename(&tmp, cel)?;
            Ok(n)
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Docelowa ścieżka pozycji depotu. Pliki z flagą `support` (`app\…`, `save\…`) GOG Galaxy przenosi
/// skryptem instalacyjnym do katalogu gry. Zwraca ścieżkę względną i znacznik „zapis gry” (`save\…`): takiego pliku
/// nie wolno nadpisać ani usunąć, gdy już istnieje – to postęp gracza.
fn cel_pozycji(p: &Pozycja) -> Result<(PathBuf, bool)> {
    let rel = sciezka_wzgledna(&p.path)?;
    if !p.flags.iter().any(|f| f == "support") {
        return Ok((rel, false));
    }
    let mut cz = rel.components();
    let pierwszy = cz.next().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).unwrap_or_default();
    let reszta: PathBuf = cz.collect();
    match pierwszy.as_str() {
        "app" if !reszta.as_os_str().is_empty() => Ok((reszta, false)),
        "save" if !reszta.as_os_str().is_empty() => Ok((reszta, true)),
        _ => Ok((Path::new("__support").join(rel), false)),
    }
}

/// Ujednolica wielkość liter katalogów. Windows nie rozróżnia `Data\a` i `data\b`; na Linuksie powstałyby dwa
/// katalogi, a Wine pokazałby grze tylko jeden z nich. Wygrywa pisownia już zainstalowana, potem pierwsza napotkana.
#[derive(Default)]
struct Pisownia(HashMap<String, String>);

impl Pisownia {
    /// `rel` – ścieżka względna z `/`; nazwa pliku (ostatni człon) zostaje bez zmian.
    fn popraw(&mut self, rel: &str) -> String {
        let Some((katalogi, plik)) = rel.rsplit_once('/') else { return rel.to_string() };
        let (mut klucz, mut wynik) = (String::new(), String::new());
        for c in katalogi.split('/') {
            klucz.push_str(&c.to_lowercase());
            klucz.push('/');
            wynik.push_str(self.0.entry(klucz.clone()).or_insert_with(|| c.to_string()));
            wynik.push('/');
        }
        wynik + plik
    }
}

/// Wyłączność na katalog gry: gra i jej aktualizacja (także z innego procesu) nie mogą działać naraz.
/// Blokada znika razem ze zwróconym plikiem albo z procesem. `None` – system plików nie obsługuje blokad.
pub fn zablokuj(katalog: &Path, wylacznie: bool) -> Result<Option<fs::File>> {
    let Ok(f) = fs::File::options().create(true).truncate(false).write(true).open(katalog.join(PLIK_BLOKADY)) else { return Ok(None) };
    match if wylacznie { f.try_lock() } else { f.try_lock_shared() } {
        Ok(()) => Ok(Some(f)),
        Err(fs::TryLockError::WouldBlock) if wylacznie => bail!("gra jest uruchomiona albo trwa inna operacja na jej plikach – spróbuj po jej zakończeniu"),
        Err(fs::TryLockError::WouldBlock) => bail!("trwa instalacja, aktualizacja albo sprawdzanie plików tej gry"),
        Err(fs::TryLockError::Error(_)) => Ok(None),
    }
}

const PLIK_BLOKADY: &str = ".opengalaxy.lock";

fn w_gb(b: u64) -> String {
    format!("{:.1} GB", b as f64 / (1u64 << 30) as f64)
}

/// Sprawdza wolne miejsce przed zapisem, żeby nie zapełnić dysku i nie zostawić gry w połowie.
fn sprawdz_miejsce(katalog: &Path, potrzeba: u64) -> Result<()> {
    if let Some((_, wolne)) = sciezki::dysk(katalog)
        && potrzeba > wolne {
            bail!("za mało miejsca w {}: potrzeba {}, wolne {}", katalog.display(), w_gb(potrzeba), w_gb(wolne));
        }
    Ok(())
}

/// Zależności wewnętrzne buildu (np. DOSBox) – instalowane do katalogu gry, jak w GOG Galaxy.
/// Zależności zewnętrzne (DirectX, VC++ i inne redisty Windows) pomijamy.
async fn pozycje_zaleznosci(k: &Klient, nazwy: &[String], baza_cdn: &[String]) -> Result<(Vec<Pozycja>, Vec<String>)> {
    if nazwy.is_empty() {
        return Ok((vec![], vec![]));
    }
    let repo: Value = k.get_json(&format!("{CONTENT_SYSTEM}/dependencies/repository?generation=2")).await?;
    // Bez _version=2: {"repository_manifest": url}; z _version=2: repository_manifest_urls[{url_format, parameters}]
    let mut urls: Vec<String> = repo["repository_manifest"].as_str().map(String::from).into_iter().collect();
    for u in repo["repository_manifest_urls"].as_array().into_iter().flatten() {
        if let Some(s) = u["url"].as_str() {
            urls.push(s.into());
        } else if let Some(f) = u["url_format"].as_str() {
            let mut s = f.to_string();
            for (k, v) in u["parameters"].as_object().into_iter().flatten() {
                s = s.replace(&format!("{{{k}}}"), v.as_str().unwrap_or_default());
            }
            urls.push(s);
        }
    }
    let lista = pobierz_zlib_json(k, &urls).await.context("manifest repozytorium zależności")?;
    let mut pozycje = Vec::new();
    let mut pominiete = Vec::new();
    for n in nazwy {
        let Some(d) = lista["depots"].as_array().into_iter().flatten().find(|d| d["dependencyId"].as_str() == Some(n)) else {
            pominiete.push(format!("{n} (brak w repozytorium)"));
            continue;
        };
        if !d["internal"].as_bool().unwrap_or(false) {
            pominiete.push(format!("{n} (redist Windows)"));
            continue;
        }
        let m = d["manifest"].as_str().context("zależność bez manifestu")?;
        let adresy: Vec<String> = baza_cdn
            .iter()
            .map(|b| Ok(format!("{b}/content-system/v2/dependencies/meta/{}", sciezka_hash(m)?)))
            .collect::<Result<_>>()?;
        let v = pobierz_zlib_json(k, &adresy).await.with_context(|| format!("manifest zależności {n}"))?;
        let items: Vec<Pozycja> = serde_json::from_value(v["depot"]["items"].clone())?;
        pozycje.extend(items);
    }
    Ok((pozycje, pominiete))
}

pub struct Plan {
    pub tytul: String,
    pub katalog: PathBuf,
    pub wersja: String,
    pub do_pobrania: u64,
    pub rozmiar: u64,
    pub plikow: usize,
    /// Zależności, których nie instalujemy (redisty Windows) – do poinformowania użytkownika.
    pub pominiete_zaleznosci: Vec<String>,
    /// Pliki do pobrania/zapisania (przy aktualizacji i naprawie tylko zmienione albo uszkodzone).
    pub do_zapisania: usize,
    /// Pliki z poprzedniej wersji, których nowa już nie ma – zostaną usunięte.
    pub do_usuniecia: usize,
    /// Pliki aktualizowane łatką binarną zamiast pobierania w całości.
    pub z_latek: usize,
}

// ---------------------------------------------------------------- lista zainstalowanych plików

/// Plik zainstalowany przez OpenGalaxy (`.opengalaxy-pliki.json` w katalogu gry) – podstawa aktualizacji,
/// sprawdzania plików i odinstalowania.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WpisPliku {
    /// Ścieżka względem katalogu gry, z `/`.
    pub sciezka: String,
    pub rozmiar: u64,
    /// content-system: (md5, rozmiar) kolejnych fragmentów.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fragmenty: Vec<(String, u64)>,
    /// instalator linuksowy: md5 całego pliku.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub md5: Option<String>,
    /// dowiązanie symboliczne: jego cel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

impl WpisPliku {
    /// Czy plik na dysku jest dokładnie taki, jak go zainstalowano.
    pub fn nienaruszony(&self, p: &Path) -> bool {
        if let Some(cel) = &self.link {
            return fs::read_link(p).is_ok_and(|t| t == Path::new(cel));
        }
        match &self.md5 {
            Some(m) => fs::metadata(p).is_ok_and(|x| x.len() == self.rozmiar) && md5_pliku(p).is_ok_and(|x| &x == m),
            None => zgodny_z_fragmentami(p, &self.fragmenty),
        }
    }
}

/// Czy dowiązanie `rel` → `cel` zostaje w katalogu gry.
fn link_w_katalogu(rel: &Path, cel: &str) -> bool {
    let mut glebokosc = rel.components().count() as i64 - 1;
    if cel.is_empty() || cel.starts_with('/') {
        return false;
    }
    for c in cel.split('/') {
        match c {
            "" | "." => {}
            ".." => glebokosc -= 1,
            _ => glebokosc += 1,
        }
        if glebokosc < 0 {
            return false;
        }
    }
    true
}

pub const PLIK_LISTY: &str = ".opengalaxy-pliki.json";

pub fn wczytaj_liste(katalog: &Path) -> Vec<WpisPliku> {
    fs::read(katalog.join(PLIK_LISTY)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn zapisz_liste(katalog: &Path, l: &[WpisPliku]) -> Result<()> {
    sciezki::zapisz_atomowo(&katalog.join(PLIK_LISTY), &serde_json::to_vec(l)?)
}

/// Czy plik na dysku składa się dokładnie z podanych fragmentów (md5 i rozmiary).
fn zgodny_z_fragmentami(p: &Path, fr: &[(String, u64)]) -> bool {
    let Ok(mut f) = fs::File::open(p) else { return false };
    let suma: u64 = fr.iter().map(|x| x.1).sum();
    if fs::metadata(p).map(|m| m.len()).ok() != Some(suma) {
        return false;
    }
    let mut buf = Vec::new();
    for (md5, rozm) in fr {
        buf.resize(*rozm as usize, 0);
        if f.read_exact(&mut buf).is_err() || hex_md5(&buf) != *md5 {
            return false;
        }
    }
    true
}

/// Tryb pracy nad istniejącym katalogiem gry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tryb {
    /// Nowa instalacja.
    Instalacja,
    /// Najnowsza wersja: pobiera tylko pliki zmienione względem listy, usuwa zbędne.
    Aktualizacja,
    /// Sprawdza wszystkie pliki (md5) i pobiera ponownie uszkodzone lub brakujące, w tej samej wersji.
    Naprawa,
}

/// Ile plików pobieramy naraz.
const NARAZ: usize = 8;

/// Usuwa plik z listy instalacji (nigdy poza katalogiem gry).
fn usun_z_listy(katalog: &Path, w: &WpisPliku) -> Result<bool> {
    let p = katalog.join(sciezka_wzgledna(&w.sciezka)?);
    if p.is_file() || p.is_symlink() {
        fs::remove_file(&p).with_context(|| format!("usuwanie {}", p.display()))?;
        return Ok(true);
    }
    Ok(false)
}

/// Dane klienta gry (`clientId`, `clientSecret`) z manifestu repozytorium builda – potrzebne do tokenu gry
/// (zapisy w chmurze). Dla instalacji linuksowych bierzemy build Windows (ten sam `clientId`).
pub async fn dane_klienta(k: &Klient, product_id: &str, s: System, build_id: Option<&str>) -> Result<(String, String)> {
    let s = if s == System::Linux { System::Windows } else { s };
    let bs = buildy(k, product_id, s).await?;
    let b = build_id
        .and_then(|id| bs.iter().find(|b| b.build_id == id))
        .or_else(|| bs.iter().find(|b| b.generacja == 2 && b.publiczny))
        .or_else(|| bs.first())
        .context("gra nie ma buildów w content-system")?;
    let repo = pobierz_zlib_json(k, &b.manifest_urls).await.context("manifest repozytorium")?;
    match (repo["clientId"].as_str(), repo["clientSecret"].as_str()) {
        (Some(i), Some(s)) => Ok((i.to_string(), s.to_string())),
        _ => bail!("manifest builda nie ma clientId/clientSecret (gra bez usług Galaxy)"),
    }
}

/// Instalacja z content-system v2.
pub async fn instaluj_v2(
    k: &Klient,
    product_id: &str,
    s: System,
    jezyk: &str,
    katalog_bazowy: &Path,
    postep: Postep,
    gotowy_plan: impl FnMut(&Plan),
) -> Result<ZnacznikInstalacji> {
    wykonaj_v2(k, product_id, s, jezyk, Err(katalog_bazowy), None, Tryb::Instalacja, postep, gotowy_plan).await
}

/// Instalacja konkretnego (np. starszego) buildu z content-system v2.
#[allow(clippy::too_many_arguments)]
pub async fn instaluj_v2_build(
    k: &Klient,
    product_id: &str,
    s: System,
    jezyk: &str,
    katalog_bazowy: &Path,
    build_id: &str,
    postep: Postep,
    gotowy_plan: impl FnMut(&Plan),
) -> Result<ZnacznikInstalacji> {
    wykonaj_v2(k, product_id, s, jezyk, Err(katalog_bazowy), Some(build_id), Tryb::Instalacja, postep, gotowy_plan).await
}

/// Buildy gry na system (najnowsze pierwsze).
pub async fn lista_buildow(k: &Klient, product_id: &str, s: System) -> Result<Vec<Build>> {
    buildy(k, product_id, s).await
}

/// Języki gry dostępne w najnowszym buildzie (content-system) albo w instalatorach linuksowych.
pub async fn jezyki(k: &Klient, product_id: &str, s: System) -> Result<Vec<String>> {
    if s == System::Linux {
        let d = dostepnosc(k, product_id).await?;
        return Ok(d.jezyki_instalatorow("linux"));
    }
    let b = najnowszy_build(k, product_id, s).await?;
    let repo = pobierz_zlib_json(k, &b.manifest_urls).await?;
    let baza = repo["baseProductId"].as_str().unwrap_or(product_id).to_string();
    let mut v: Vec<String> = repo["depots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["productId"].as_str() == Some(&baza))
        .flat_map(|d| d["languages"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)))
        .filter(|l| l != "*")
        .collect();
    v.sort();
    v.dedup();
    Ok(v)
}

/// Najnowszy publiczny build generacji 2.
pub async fn najnowszy_build(k: &Klient, product_id: &str, s: System) -> Result<Build> {
    buildy(k, product_id, s)
        .await?
        .into_iter()
        .find(|b| b.generacja == 2 && b.publiczny)
        .with_context(|| format!("brak publicznego buildu generacji 2 dla {}", s.cs()))
}

/// Nowsza wersja niż zainstalowana, jeśli jest: (wersja, opis).
pub async fn dostepna_aktualizacja(k: &Klient, gra: &crate::uruchamianie::Zainstalowana) -> Result<Option<String>> {
    let z = &gra.znacznik;
    match z.system.as_str() {
        "linux" => {
            let d = dostepnosc(k, &z.product_id).await?;
            let nowa = d
                .instalatory
                .iter()
                .filter(|i| i.system == "linux")
                .find(|i| i.jezyk == z.jezyk)
                .or_else(|| d.instalatory.iter().find(|i| i.system == "linux"))
                .map(|i| i.wersja.clone());
            Ok(nowa.filter(|w| *w != z.wersja))
        }
        s => {
            let b = najnowszy_build(k, &z.product_id, System::z_tekstu(s)?).await?;
            Ok((z.build_id.as_deref() != Some(b.build_id.as_str())).then_some(b.wersja))
        }
    }
}

/// Aktualizacja albo naprawa zainstalowanej gry (oba sposoby instalacji).
pub async fn aktualizuj(
    k: &Klient,
    gra: &crate::uruchamianie::Zainstalowana,
    tryb: Tryb,
    postep: Postep,
    gotowy_plan: impl FnMut(&Plan),
) -> Result<ZnacznikInstalacji> {
    let z = &gra.znacznik;
    match z.system.as_str() {
        "linux" => instaluj_linux_w(k, &z.product_id, &z.jezyk, Ok(&gra.katalog), tryb, Some(z.wersja.as_str()), postep, gotowy_plan).await,
        s => {
            let s = System::z_tekstu(s)?;
            // naprawa zostaje przy zainstalowanym buildzie, aktualizacja bierze najnowszy
            let build = if tryb == Tryb::Naprawa { z.build_id.clone() } else { None };
            wykonaj_v2(k, &z.product_id, s, &z.jezyk, Ok(&gra.katalog), build.as_deref(), tryb, postep, gotowy_plan).await
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn wykonaj_v2(
    k: &Klient,
    product_id: &str,
    s: System,
    jezyk: &str,
    // Ok(katalog gry) dla istniejącej instalacji, Err(katalog bazowy) dla nowej
    katalog: std::result::Result<&Path, &Path>,
    build_id: Option<&str>,
    tryb: Tryb,
    postep: Postep,
    mut gotowy_plan: impl FnMut(&Plan),
) -> Result<ZnacznikInstalacji> {
    let bs = buildy(k, product_id, s).await?;
    let b = match build_id {
        Some(id) => bs.iter().find(|b| b.build_id == id).with_context(|| format!("build {id} nie jest już dostępny"))?,
        None => bs
            .iter()
            .find(|b| b.generacja == 2 && b.publiczny)
            .with_context(|| format!("brak publicznego buildu generacji 2 dla {}", s.cs()))?,
    };
    let repo = pobierz_zlib_json(k, &b.manifest_urls).await.context("manifest repozytorium")?;
    let katalog_gry = repo["installDirectory"].as_str().unwrap_or(product_id).to_string();
    let katalog = match katalog {
        Ok(k) => k.to_path_buf(),
        Err(baza) => katalog_bez_kolizji(baza.join(sciezka_wzgledna(&katalog_gry)?), s),
    };
    let stara: HashMap<String, WpisPliku> = wczytaj_liste(&katalog).into_iter().map(|w| (w.sciezka.clone(), w)).collect();
    let baza_cdn: Vec<String> = b
        .manifest_urls
        .iter()
        .filter_map(|u| u.find("/content-system/").map(|i| u[..i].to_string()))
        .collect();

    // depoty produktu bazowego w wybranym języku lub językowo neutralne
    let baza_id = repo["baseProductId"].as_str().unwrap_or(product_id).to_string();
    // język: wybrany, a gdy gra go nie ma – angielski, potem pierwszy dostępny
    let jezyki_gry: Vec<String> = repo["depots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["productId"].as_str() == Some(&baza_id))
        .flat_map(|d| d["languages"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)))
        .filter(|l| l != "*")
        .collect();
    let jezyk_ef: String = if jezyki_gry.is_empty() || jezyki_gry.iter().any(|l| l == jezyk) {
        jezyk.to_string()
    } else if jezyki_gry.iter().any(|l| l == "en-US") {
        "en-US".into()
    } else {
        jezyki_gry[0].clone()
    };
    let jezyk = jezyk_ef.as_str();
    let depoty: Vec<&Value> = repo["depots"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|d| d["productId"].as_str() == Some(&baza_id))
                .filter(|d| {
                    d["languages"]
                        .as_array()
                        .is_some_and(|l| l.iter().any(|x| x.as_str() == Some("*") || x.as_str() == Some(jezyk)))
                })
                .collect()
        })
        .unwrap_or_default();
    if depoty.is_empty() {
        let jezyki: Vec<String> = repo["depots"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|d| d["languages"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)))
            .collect();
        bail!("brak depotów dla języka {jezyk}; dostępne: {jezyki:?}");
    }

    let mut pozycje: Vec<Pozycja> = Vec::new();
    for d in &depoty {
        let m = d["manifest"].as_str().context("depot bez manifestu")?;
        let urls: Vec<String> = baza_cdn.iter().map(|bz| meta_url(bz, m)).collect::<Result<_>>()?;
        let v = pobierz_zlib_json(k, &urls).await.with_context(|| format!("manifest depotu {m}"))?;
        let items: Vec<Pozycja> = serde_json::from_value(v["depot"]["items"].clone()).context("pozycje depotu")?;
        pozycje.extend(items);
    }
    // Ten sam plik może być w kilku depotach (np. neutralnym i językowym) – ostatni wygrywa, jak w Galaxy.
    let mut wg_sciezki: HashMap<String, usize> = HashMap::new();
    let mut pliki: Vec<Pozycja> = Vec::new();
    for p in pozycje.iter().filter(|p| p.typ == "DepotFile") {
        let klucz = p.path.replace('\\', "/").to_lowercase();
        match wg_sciezki.get(&klucz) {
            Some(&i) => pliki[i] = p.clone(),
            None => {
                wg_sciezki.insert(klucz, pliki.len());
                pliki.push(p.clone());
            }
        }
    }
    let nazwy_zal: Vec<String> = repo["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(String::from))
        .collect();
    let (zal, pominiete) = pozycje_zaleznosci(k, &nazwy_zal, &baza_cdn).await?;
    let zal: Vec<Pozycja> = zal.into_iter().filter(|p| p.typ == "DepotFile").collect();
    let z_gry = Zrodlo::Gra(Magazyn::nowy(k, &baza_id, "").await.context("secure_link")?);
    let z_zal = Zrodlo::Zaleznosci(baza_cdn.clone());
    // cel każdego pliku; jedna pisownia katalogów, a ten sam cel z dwóch pozycji zapisuje tylko ostatnia
    let mut pisownia = Pisownia::default();
    let mut stare_sciezki: Vec<&String> = stara.keys().collect();
    stare_sciezki.sort();
    for s in stare_sciezki {
        pisownia.popraw(s);
    }
    let mut cele: Vec<(&Pozycja, bool, String, bool)> = Vec::new();
    let mut wg_celu: HashMap<String, usize> = HashMap::new();
    for (p, zr) in pliki.iter().map(|p| (p, true)).chain(zal.iter().map(|p| (p, false))) {
        let (rel, zapis) = cel_pozycji(p)?;
        let rel = pisownia.popraw(&rel.to_string_lossy());
        match wg_celu.get(&rel.to_lowercase()) {
            Some(&i) => cele[i] = (p, zr, rel, zapis),
            None => {
                wg_celu.insert(rel.to_lowercase(), cele.len());
                cele.push((p, zr, rel, zapis));
            }
        }
    }
    // decyzja, czy plik zapisać
    let mut lista: Vec<WpisPliku> = Vec::new();
    // (pozycja, czy z magazynu gry, cel) – dane posiadane, żeby future pobierania był Send dla dowolnych czasów życia
    let mut zadania: Vec<(Pozycja, bool, PathBuf)> = Vec::new();
    tokio::task::block_in_place(|| -> Result<()> {
        for (p, zr, rel, zapis) in cele {
            let cel = katalog.join(&rel);
            let fr: Vec<(String, u64)> = p.chunks.iter().map(|c| (c.md5.clone(), c.size)).collect();
            let rozmiar = fr.iter().map(|x| x.1).sum();
            let pobierz = match (tryb, stara.get(&rel)) {
                // zapis gry: raz utworzony należy do gracza
                _ if zapis => !cel.exists(),
                (Tryb::Naprawa, _) => !zgodny_z_fragmentami(&cel, &fr),
                (_, Some(w)) if w.fragmenty == fr && fs::metadata(&cel).map(|m| m.len()).ok() == Some(rozmiar) => false,
                _ => !(cel.exists() && zgodny_z_fragmentami(&cel, &fr)),
            };
            if pobierz {
                zadania.push((p.clone(), zr, cel));
            }
            lista.push(WpisPliku { sciezka: rel, rozmiar, fragmenty: fr, md5: None, link: None });
        }
        Ok(())
    })?;
    for p in pozycje.iter().filter(|p| p.typ == "DepotLink") {
        if let Some(t) = &p.target {
            let rel = pisownia.popraw(&sciezka_wzgledna(&p.path)?.to_string_lossy());
            let cel = t.replace('\\', "/");
            if link_w_katalogu(Path::new(&rel), &cel) {
                lista.push(WpisPliku { sciezka: rel, rozmiar: 0, fragmenty: vec![], md5: None, link: Some(cel) });
            }
        }
    }
    let nowe: std::collections::HashSet<String> = lista.iter().map(|w| w.sciezka.to_lowercase()).collect();
    // porównanie bez wielkości liter: na dysku, który jej nie rozróżnia (exFAT), to ten sam plik
    let do_usuniecia: Vec<&WpisPliku> = stara.values().filter(|w| !nowe.contains(&w.sciezka.to_lowercase())).collect();
    // aktualizacja: łatki binarne zamiast całych plików, jeśli GOG je ma (jak Galaxy)
    let mut latki: HashMap<usize, Latka> = HashMap::new();
    if tryb == Tryb::Aktualizacja && !zadania.is_empty() {
        let stary_build = crate::uruchamianie::wczytaj_znacznik(&katalog).and_then(|z| z.build_id);
        if let Some(stary) = stary_build.filter(|s| *s != b.build_id) {
            latki = przygotuj_latki(k, &baza_id, &stary, &b.build_id, jezyk, &katalog, &zadania).await.unwrap_or_default();
        }
    }
    let do_pobrania: u64 = zadania
        .iter()
        .enumerate()
        .map(|(i, z)| match latki.get(&i) {
            Some(l) => l.fragmenty.iter().map(|c| c.compressed_size).sum::<u64>(),
            None => z.0.chunks.iter().map(|c| c.compressed_size).sum(),
        })
        .sum();
    let plan = Plan {
        tytul: repo["products"][0]["name"].as_str().unwrap_or(&katalog_gry).into(),
        katalog: katalog.clone(),
        wersja: b.wersja.clone(),
        do_pobrania,
        rozmiar: lista.iter().map(|w| w.rozmiar).sum(),
        plikow: lista.len(),
        pominiete_zaleznosci: pominiete,
        do_zapisania: zadania.len(),
        do_usuniecia: do_usuniecia.len(),
        z_latek: latki.len(),
    };
    gotowy_plan(&plan);

    // nowe pliki powstają obok starych i dopiero potem je zastępują – stąd zapas na równoległe zapisy
    let najwieksze: u64 = {
        let mut r: Vec<u64> = zadania.iter().map(|z| z.0.chunks.iter().map(|c| c.size).sum()).collect();
        r.sort_unstable_by_key(|x| std::cmp::Reverse(*x));
        r.iter().take(NARAZ).sum()
    };
    let przyrost: u64 = zadania
        .iter()
        .map(|z| z.0.chunks.iter().map(|c| c.size).sum::<u64>().saturating_sub(fs::metadata(&z.2).map(|m| m.len()).unwrap_or(0)))
        .sum();
    let zastepuje = zadania.iter().any(|z| z.2.exists());
    sprawdz_miejsce(&katalog, przyrost + if zastepuje { najwieksze } else { 0 })?;
    fs::create_dir_all(&katalog)?;
    let _blokada = zablokuj(&katalog, true)?;
    for p in pozycje.iter().filter(|p| p.typ == "DepotDirectory") {
        let rel = pisownia.popraw(&format!("{}/x", sciezka_wzgledna(&p.path)?.to_string_lossy()));
        fs::create_dir_all(katalog.join(rel.trim_end_matches("/x")))?;
    }
    // magazyny łatek (podpisane adresy) dla produktów, z których są łatki
    let mut magazyny_latek: HashMap<String, Zrodlo> = HashMap::new();
    for l in latki.values() {
        if !magazyny_latek.contains_key(&l.produkt)
            && let Ok(m) = Magazyn::nowy(k, &l.produkt, "/patches/store").await {
                magazyny_latek.insert(l.produkt.clone(), Zrodlo::Gra(m));
            }
    }
    let (zg, zz, ml) = (&z_gry, &z_zal, &magazyny_latek);
    let latki = Arc::new(latki);
    stream::iter(zadania.into_iter().enumerate().map(move |(i, (p, z_gry_flaga, cel)): (usize, (Pozycja, bool, PathBuf))| {
        let postep = postep.clone();
        let zr: &Zrodlo = if z_gry_flaga { zg } else { zz };
        let latki = latki.clone();
        async move {
            // gdy łatka się nie uda, pobieramy cały plik
            if let Some((l, mag)) = latki.get(&i).and_then(|l| ml.get(&l.produkt).map(|m| (l, m)))
                && let Ok(n) = naloz_latke(k, mag, l, &p, &cel, &postep).await {
                    return Ok(n);
                }
            pobierz_plik_v2(k, zr, &p, &cel, &postep).await.with_context(|| format!("plik {}", p.path))
        }
    }))
    .buffer_unordered(NARAZ)
    .try_fold(0u64, |a, b| async move { Ok(a + b) })
    .await?;
    for w in &do_usuniecia {
        usun_z_listy(&katalog, w)?;
    }
    for w in &lista {
        if let Some(t) = &w.link {
            let l = katalog.join(&w.sciezka);
            let _ = fs::remove_file(&l);
            if let Some(d) = l.parent() {
                fs::create_dir_all(d)?;
            }
            std::os::unix::fs::symlink(t, &l)?;
        }
    }
    zapisz_liste(&katalog, &lista)?;
    let bajty: u64 = plan.rozmiar;
    let z = ZnacznikInstalacji {
        product_id: product_id.into(),
        tytul: plan.tytul,
        system: s.cs().into(),
        metoda: "content-system v2".into(),
        wersja: b.wersja.clone(),
        build_id: Some(b.build_id.clone()),
        jezyk: jezyk.into(),
        pliki: lista.len() as u64,
        bajty,
    };
    sciezki::zapisz_atomowo(&katalog.join(PLIK_ZNACZNIKA), &serde_json::to_vec_pretty(&z)?)?;
    crate::uruchamianie::zarejestruj(&z.product_id, &z.system, &katalog)?;
    Ok(z)
}

// ---------------------------------------------------------------- instalator MojoSetup (linux)

/// Czy adres należy do GOG – tylko tam wysyłamy token konta (CDN-y mają podpis w samym adresie).
fn adres_gog(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| u.scheme() == "https" && u.host_str().is_some_and(|h| h == "gog.com" || h.ends_with(".gog.com")))
}

/// Pobiera plik; po zerwaniu połączenia wznawia od miejsca przerwania (nagłówek `Range`).
/// `wznow` – kontynuuje plik z poprzedniego uruchomienia (tylko gdy znamy sumę całości).
async fn pobierz_do_pliku(k: &Klient, url: &str, cel: &Path, wznow: bool, postep: &Postep) -> Result<()> {
    use reqwest::StatusCode;
    use std::io::Seek;
    if let Some(d) = cel.parent() {
        fs::create_dir_all(d)?;
    }
    let mut f = fs::File::options().create(true).write(true).truncate(!wznow).open(cel)?;
    let mut mamy = f.seek(std::io::SeekFrom::End(0))?;
    postep.przyjmij_bez_limitu(mamy).await?;
    let mut nieudane = 0u32;
    loop {
        let mut z = k.http().get(url);
        if adres_gog(url) {
            z = z.bearer_auth(k.tokeny().await?.access_token);
        }
        if mamy > 0 {
            z = z.header("Range", format!("bytes={mamy}-"));
        }
        let poczatek = mamy;
        let blad = match z.send().await {
            Err(e) => anyhow!(e),
            Ok(r) if r.status() == StatusCode::RANGE_NOT_SATISFIABLE && mamy > 0 => break, // mamy już całość
            Ok(r) if r.status().is_server_error() => anyhow!("GET {url}: HTTP {}", r.status()),
            Ok(r) if !r.status().is_success() => bail!("GET {url}: HTTP {}", r.status()),
            Ok(mut r) => {
                if mamy > 0 && r.status() != StatusCode::PARTIAL_CONTENT {
                    // serwer nie wznawia – od początku
                    f.set_len(0)?;
                    f.seek(std::io::SeekFrom::Start(0))?;
                    postep.cofnij(mamy);
                    mamy = 0;
                }
                let calosc = r.content_length().map(|n| n + mamy);
                loop {
                    match r.chunk().await {
                        Ok(Some(ch)) => {
                            f.write_all(&ch)?;
                            mamy += ch.len() as u64;
                            postep.przyjmij(ch.len() as u64).await?;
                        }
                        Ok(None) => break,
                        Err(_) => break,
                    }
                }
                if calosc.is_none_or(|c| mamy >= c) {
                    break;
                }
                anyhow!("połączenie przerwane po {mamy} bajtach")
            }
        };
        nieudane = if mamy > poczatek { 0 } else { nieudane + 1 };
        if nieudane > 5 {
            return Err(blad.context("pobieranie pliku"));
        }
        for _ in 0..(1u32 << nieudane) {
            postep.przyjmij_bez_limitu(0).await?; // anulowanie i pauza działają także w oczekiwaniu
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    }
    f.sync_all()?;
    Ok(())
}

/// Plik instalatora offline; `md5` – suma sprawdzona z danymi GOG (brak, gdy GOG jej nie podaje).
#[derive(Clone, Debug)]
pub struct PlikInstalatora {
    pub sciezka: PathBuf,
    pub md5: Option<String>,
}

/// Dekoduje `%XX` w nazwie pliku z adresu (np. `%28` → `(`).
fn dekoduj_procenty(s: &str) -> String {
    let b = s.as_bytes();
    let mut w = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len()
            && let Some(Ok(x)) = s.get(i + 1..i + 3).map(|h| u8::from_str_radix(h, 16)) {
                w.push(x);
                i += 3;
                continue;
            }
        w.push(b[i]);
        i += 1;
    }
    let n = String::from_utf8_lossy(&w).to_string();
    // bez separatorów ścieżek w nazwie
    n.replace(['/', '\\'], "_")
}

/// Pobiera oficjalne instalatory offline (np. `setup_*.exe` + `.bin` dla Windows, `.sh` dla Linux,
/// `.pkg` dla macOS) do `katalog`, sprawdzając MD5 z pliku `checksum`, gdy GOG go udostępnia.
/// Zwraca listę zapisanych plików.
pub async fn pobierz_instalator(
    k: &Klient,
    product_id: &str,
    system: &str,
    jezyk: &str,
    katalog: Option<&Path>,
    postep: Postep,
    mut rozmiar: impl FnMut(&str, u64, &Path),
) -> Result<Vec<PlikInstalatora>> {
    let d = dostepnosc(k, product_id).await?;
    let system = if system == "osx" { "mac" } else { system };
    let jez = jezyk.split('-').next().unwrap_or("en");
    let inst = d
        .instalatory
        .iter()
        .filter(|i| i.system == system)
        .find(|i| i.jezyk == jez)
        .or_else(|| d.instalatory.iter().find(|i| i.system == system && i.jezyk == "en"))
        .or_else(|| d.instalatory.iter().find(|i| i.system == system))
        .with_context(|| format!("brak instalatora offline dla systemu {system}"))?
        .clone();
    let nazwa_kat: String = d.tytul.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
    let katalog = match katalog {
        Some(k) => k.to_path_buf(),
        None => katalog_instalatorow()?,
    }
    .join(nazwa_kat.trim());
    let katalog = katalog.as_path();
    fs::create_dir_all(katalog)?;
    rozmiar(&d.tytul, inst.rozmiar, katalog);
    let mut wynik = Vec::new();
    for (i, (downlink, _)) in inst.pliki.iter().enumerate() {
        wynik.push(pobierz_z_downlinku(k, downlink, katalog, &format!("{product_id}-{i}"), &postep).await?);
    }
    Ok(wynik)
}

/// Pobiera jeden plik wskazany przez `downlink` API GOG (instalator, DLC, dodatek) do `katalog`,
/// sprawdzając MD5 z pliku `checksum`. Plik już obecny z poprawną sumą nie jest pobierany ponownie.
pub(crate) async fn pobierz_z_downlinku(k: &Klient, downlink: &str, katalog: &Path, zapasowa: &str, postep: &Postep) -> Result<PlikInstalatora> {
    fs::create_dir_all(katalog)?;
    let dl: Value = k.get_json(downlink).await.context("downlink")?;
    let url = dl["downlink"].as_str().context("downlink bez adresu")?;
    let nazwa = url::Url::parse(url)?
        .path_segments()
        .and_then(|mut s| s.next_back().map(String::from))
        .filter(|n| !n.is_empty() && !n.contains('='))
        .unwrap_or_else(|| zapasowa.to_string());
    let nazwa = dekoduj_procenty(&nazwa);
    let cel = katalog.join(&nazwa);
    let oczekiwane = match dl["checksum"].as_str().filter(|s| !s.is_empty()) {
        Some(chk) => {
            let xml = String::from_utf8_lossy(&pobierz_bajty(k, chk).await.unwrap_or_default()).to_string();
            xml.split("md5=\"").nth(1).and_then(|s| s.split('"').next()).map(String::from)
        }
        None => None,
    };
    // plik już jest i suma się zgadza – nie pobieramy ponownie
    let gotowy = cel.is_file()
        && tokio::task::block_in_place(|| oczekiwane.as_ref().is_some_and(|m| md5_pliku(&cel).ok().as_ref() == Some(m)));
    if !gotowy {
        let tymczasowy = katalog.join(format!("{nazwa}.part"));
        let przed = postep.bajty();
        // część z przerwanego pobierania można dokończyć tylko wtedy, gdy suma MD5 potwierdzi całość
        if let Err(e) = pobierz_do_pliku(k, url, &tymczasowy, oczekiwane.is_some(), postep).await {
            if !odmowa(&e) {
                return Err(e);
            }
            // podpis adresu wygasł (długa pauza) – nowy adres i dalszy ciąg
            postep.cofnij(postep.bajty().saturating_sub(przed));
            let dl: Value = k.get_json(downlink).await.context("downlink")?;
            let url = dl["downlink"].as_str().context("downlink bez adresu")?;
            pobierz_do_pliku(k, url, &tymczasowy, true, postep).await?;
        }
        if let Some(m) = &oczekiwane {
            let mm = tokio::task::block_in_place(|| md5_pliku(&tymczasowy))?;
            if &mm != m {
                let _ = fs::remove_file(&tymczasowy);
                bail!("MD5 pliku {nazwa} niezgodne ({mm} ≠ {m})");
            }
        }
        fs::rename(&tymczasowy, &cel)?;
    } else {
        postep.przyjmij_bez_limitu(fs::metadata(&cel)?.len()).await?;
    }
    #[cfg(unix)]
    if nazwa.ends_with(".sh") {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&cel, fs::Permissions::from_mode(0o755));
    }
    Ok(PlikInstalatora { sciezka: cel, md5: oczekiwane })
}

/// Nazwa katalogu gry z tytułu (bez znaków niebezpiecznych w ścieżkach).
pub fn nazwa_katalogu(tytul: &str) -> String {
    let n: String = tytul.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
    n.trim().to_string()
}

pub(crate) fn md5_pliku(p: &Path) -> Result<String> {
    let mut f = fs::File::open(p)?;
    let mut c = md5::Context::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        c.consume(&buf[..n]);
    }
    Ok(format!("{:x}", c.compute()))
}

/// Zachowany instalator wersji linuksowej (naprawa nie musi go pobierać): `~/.cache/opengalaxy/instalatory/{id}`.
fn pamiec_instalatora(product_id: &str) -> Result<PathBuf> {
    Ok(sciezki::pamiec_podreczna()?.join("instalatory").join(sciezka_wzgledna(product_id)?))
}

/// Instalacja wersji linuksowej z instalatora MojoSetup (bez uruchamiania skryptu).
pub async fn instaluj_linux(
    k: &Klient,
    product_id: &str,
    jezyk: &str,
    katalog_bazowy: &Path,
    postep: Postep,
    gotowy_plan: impl FnMut(&Plan),
) -> Result<ZnacznikInstalacji> {
    instaluj_linux_w(k, product_id, jezyk, Err(katalog_bazowy), Tryb::Instalacja, None, postep, gotowy_plan).await
}

#[allow(clippy::too_many_arguments)]
async fn instaluj_linux_w(
    k: &Klient,
    product_id: &str,
    jezyk: &str,
    katalog: std::result::Result<&Path, &Path>,
    tryb: Tryb,
    // wersja zainstalowana – naprawa wymaga tej samej
    wersja_obecna: Option<&str>,
    postep: Postep,
    mut gotowy_plan: impl FnMut(&Plan),
) -> Result<ZnacznikInstalacji> {
    let d = dostepnosc(k, product_id).await?;
    let jez = jezyk.split('-').next().unwrap_or("en");
    let inst = d
        .instalatory
        .iter()
        .filter(|i| i.system == "linux")
        .find(|i| i.jezyk == jez)
        .or_else(|| d.instalatory.iter().find(|i| i.system == "linux" && i.jezyk == "en"))
        .or_else(|| d.instalatory.iter().find(|i| i.system == "linux"))
        .context("brak instalatora linuksowego dla tej gry")?
        .clone();
    let nazwa_kat: String = d.tytul.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
    let katalog = match katalog {
        Ok(k) => k.to_path_buf(),
        Err(baza) => katalog_bez_kolizji(baza.join(nazwa_kat.trim()), System::Linux),
    };
    if tryb == Tryb::Naprawa
        && let Some(w) = wersja_obecna.filter(|w| *w != inst.wersja) {
            bail!("zainstalowana wersja {w} nie jest już dostępna (jest {}) – użyj aktualizacji", inst.wersja);
        }
    let stara = wczytaj_liste(&katalog);
    // naprawa: tylko pliki brakujące albo o innym md5
    let do_naprawy: Option<std::collections::HashSet<String>> = if tryb == Tryb::Naprawa && !stara.is_empty() {
        Some(tokio::task::block_in_place(|| {
            stara
                .iter()
                .filter(|w| !w.nienaruszony(&katalog.join(&w.sciezka)))
                .map(|w| w.sciezka.clone())
                .collect()
        }))
    } else {
        None
    };
    gotowy_plan(&Plan {
        tytul: d.tytul.clone(),
        katalog: katalog.clone(),
        wersja: inst.wersja.clone(),
        // naprawa korzysta z instalatora zachowanego w ~/.cache/opengalaxy/instalatory
        do_pobrania: if do_naprawy.is_some() { 0 } else { inst.rozmiar },
        rozmiar: inst.rozmiar,
        plikow: stara.len().max(inst.pliki.len()),
        pominiete_zaleznosci: vec![],
        do_zapisania: do_naprawy.as_ref().map(|s| s.len()).unwrap_or(stara.len().max(1)),
        do_usuniecia: 0,
        z_latek: 0,
    });
    let pominac = do_naprawy.as_ref().is_some_and(|s| s.is_empty());
    let pamiec = pamiec_instalatora(product_id)?;
    if !pominac {
        sprawdz_miejsce(&pamiec, inst.rozmiar)?;
    }
    fs::create_dir_all(&katalog)?;
    let _blokada = zablokuj(&katalog, true)?;
    let mut sciezki_inst = Vec::new();
    if !pominac {
        for (downlink, _) in &inst.pliki {
            // instalator z poprzedniego razu z poprawną sumą nie jest pobierany ponownie, przerwany – wznawiany
            sciezki_inst.push(pobierz_z_downlinku(k, downlink, &pamiec, &format!("{product_id}.sh"), &postep).await?.sciezka);
        }
        if sciezki_inst.is_empty() {
            bail!("GOG nie podał plików instalatora");
        }
        // instalatory poprzednich wersji tylko zajmują miejsce
        for e in fs::read_dir(&pamiec).into_iter().flatten().flatten() {
            if !sciezki_inst.contains(&e.path()) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    // MojoSetup: archiwum ZIP doklejone do skryptu; dane gry w data/noarch/
    let (pliki, bajty, lista) = tokio::task::spawn_blocking({
        let katalog = katalog.clone();
        let do_naprawy = do_naprawy.clone();
        let stara = stara.clone();
        let postep = postep.clone();
        move || -> Result<(u64, u64, Vec<WpisPliku>)> {
            if pominac {
                return Ok((stara.len() as u64, stara.iter().map(|w| w.rozmiar).sum(), stara));
            }
            let f = fs::File::open(&sciezki_inst[0])?;
            let mut z = zip::ZipArchive::new(f).context("instalator nie zawiera archiwum ZIP")?;
            // rozpakowana gra bywa kilka razy większa niż instalator
            let mut potrzeba = 0u64;
            for i in 0..z.len() {
                let e = z.by_index_raw(i)?;
                if let Ok(nazwa) = e.name() && let Some(rel) = nazwa.strip_prefix("data/noarch/") {
                    let jest = fs::metadata(katalog.join(rel)).map(|m| m.len()).unwrap_or(0);
                    potrzeba += e.size().saturating_sub(jest);
                }
            }
            if do_naprawy.is_none() {
                sprawdz_miejsce(&katalog, potrzeba)?;
            }
            let (mut n, mut b) = (0u64, 0u64);
            let mut lista = Vec::new();
            let mut bufor = vec![0u8; 1 << 20];
            for i in 0..z.len() {
                let mut e = z.by_index(i)?;
                let Some(nazwa) = e.enclosed_name() else { continue };
                let Ok(rel) = nazwa.strip_prefix("data/noarch") else { continue };
                if rel.as_os_str().is_empty() {
                    continue;
                }
                let rel_s = rel.to_string_lossy().to_string();
                let cel = katalog.join(rel);
                if let Some(dn) = &do_naprawy
                    && !e.is_dir() && !dn.contains(&rel_s) {
                        if let Some(w) = stara.iter().find(|w| w.sciezka == rel_s) {
                            lista.push(w.clone());
                            n += 1;
                            b += w.rozmiar;
                        }
                        continue;
                    }
                if e.is_dir() {
                    fs::create_dir_all(&cel)?;
                    continue;
                }
                if let Some(r) = cel.parent() {
                    fs::create_dir_all(r)?;
                }
                if postep.anulowane() {
                    bail!("pobieranie anulowane");
                }
                if e.is_symlink() {
                    let mut t = String::new();
                    e.by_ref().take(4096).read_to_string(&mut t)?;
                    if link_w_katalogu(rel, &t) {
                        let _ = fs::remove_file(&cel);
                        std::os::unix::fs::symlink(&t, &cel)?;
                        lista.push(WpisPliku { sciezka: rel_s, rozmiar: 0, fragmenty: vec![], md5: None, link: Some(t) });
                    }
                    continue;
                }
                // strumieniem przez plik obok: archiwa gier miewają po kilka GB, a przerwany zapis nie psuje starego pliku
                let mut nazwa_tmp = cel.file_name().context("ścieżka bez nazwy pliku")?.to_os_string();
                nazwa_tmp.push(".og-part");
                let tmp = cel.with_file_name(nazwa_tmp);
                let zapis = (|| -> Result<(u64, String)> {
                    let mut f = fs::File::create(&tmp)?;
                    let (mut suma, mut ile) = (md5::Context::new(), 0u64);
                    loop {
                        let k = e.read(&mut bufor)?;
                        if k == 0 {
                            break;
                        }
                        suma.consume(&bufor[..k]);
                        f.write_all(&bufor[..k])?;
                        ile += k as u64;
                    }
                    if let Some(m) = e.unix_mode() {
                        use std::os::unix::fs::PermissionsExt;
                        // bez setuid/setgid; właściciel zawsze może czytać i zapisywać (aktualizacje)
                        f.set_permissions(fs::Permissions::from_mode(m & 0o777 | 0o600))?;
                    }
                    fs::rename(&tmp, &cel)?;
                    Ok((ile, format!("{:x}", suma.compute())))
                })();
                let (ile, suma) = match zapis {
                    Ok(x) => x,
                    Err(e) => {
                        let _ = fs::remove_file(&tmp);
                        return Err(e.context(format!("zapis {}", cel.display())));
                    }
                };
                b += ile;
                lista.push(WpisPliku { sciezka: rel_s, rozmiar: ile, fragmenty: vec![], md5: Some(suma), link: None });
                n += 1;
            }
            // pliki starej wersji, których nowa nie ma
            if do_naprawy.is_none() {
                let nowe: std::collections::HashSet<&str> = lista.iter().map(|w| w.sciezka.as_str()).collect();
                for w in stara.iter().filter(|w| !nowe.contains(w.sciezka.as_str())) {
                    let _ = usun_z_listy(&katalog, w);
                }
            }
            Ok((n, b, lista))
        }
    })
    .await??;
    zapisz_liste(&katalog, &lista)?;
    let z = ZnacznikInstalacji {
        product_id: product_id.into(),
        tytul: d.tytul,
        system: "linux".into(),
        metoda: "instalator MojoSetup".into(),
        wersja: inst.wersja,
        build_id: None,
        jezyk: inst.jezyk,
        pliki,
        bajty,
    };
    sciezki::zapisz_atomowo(&katalog.join(PLIK_ZNACZNIKA), &serde_json::to_vec_pretty(&z)?)?;
    crate::uruchamianie::zarejestruj(&z.product_id, &z.system, &katalog)?;
    Ok(z)
}

/// Odinstalowanie: usuwa pliki z listy instalacji, znaczniki i puste katalogi; pliki dopisane albo zmienione
/// przez grę (zapisy, konfiguracja) zostają, chyba że `wszystko`. Zwraca (usunięte, pozostawione).
pub fn odinstaluj(gra: &crate::uruchamianie::Zainstalowana, wszystko: bool) -> Result<(usize, Vec<PathBuf>)> {
    let k = &gra.katalog;
    if !k.join(PLIK_ZNACZNIKA).is_file() {
        bail!("{} nie wygląda na instalację OpenGalaxy (brak {PLIK_ZNACZNIKA})", k.display());
    }
    let _blokada = zablokuj(k, true)?;
    let bez_instalatora = || {
        if gra.znacznik.system == "linux"
            && let Ok(p) = pamiec_instalatora(&gra.znacznik.product_id) {
                let _ = fs::remove_dir_all(p);
            }
    };
    let mut usuniete = 0;
    if wszystko {
        fs::remove_dir_all(k)?;
        crate::uruchamianie::wyrejestruj(&gra.katalog)?;
        bez_instalatora();
        return Ok((1, vec![]));
    }
    let lista = wczytaj_liste(k);
    if lista.is_empty() {
        bail!("brak listy plików ({PLIK_LISTY}) – instalacja sprzed tej wersji OpenGalaxy; użyj --wszystko");
    }
    for w in &lista {
        // mały plik o innej treści niż zainstalowana to zapis albo ustawienia gracza
        let p = k.join(&w.sciezka);
        let maly = fs::symlink_metadata(&p).is_ok_and(|m| m.is_file() && m.len() <= 32 << 20);
        if maly && !w.nienaruszony(&p) {
            continue;
        }
        if usun_z_listy(k, w)? {
            usuniete += 1;
        }
    }
    for n in [PLIK_LISTY, PLIK_ZNACZNIKA, PLIK_BLOKADY] {
        let _ = fs::remove_file(k.join(n));
    }
    // puste katalogi od najgłębszych
    let mut katalogi = Vec::new();
    let mut stos = vec![k.clone()];
    while let Some(d) = stos.pop() {
        if let Ok(rd) = fs::read_dir(&d) {
            for e in rd.flatten().filter(|e| e.path().is_dir() && !e.path().is_symlink()) {
                stos.push(e.path());
            }
        }
        katalogi.push(d);
    }
    katalogi.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
    for d in katalogi {
        let _ = fs::remove_dir(&d);
    }
    let mut zostalo = Vec::new();
    if k.exists() {
        let mut stos = vec![k.clone()];
        while let Some(d) = stos.pop() {
            for e in fs::read_dir(&d).into_iter().flatten().flatten() {
                // bez wchodzenia w dowiązania (mogą prowadzić poza grę albo w kółko)
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    stos.push(e.path());
                } else {
                    zostalo.push(e.path());
                }
            }
        }
    }
    bez_instalatora();
    crate::uruchamianie::wyrejestruj(&gra.katalog)?;
    Ok((usuniete, zostalo))
}

/// Ustawia limit prędkości według ustawień (z harmonogramem godzinowym) i co minutę go odświeża.
/// Wywołać raz, wewnątrz środowiska tokio.
pub fn stosuj_limit_z_ustawien() {
    let teraz = || crate::sciezki::UstawieniaOgolne::wczytaj().limit_teraz() * 1024 * 1024;
    ustaw_limit(teraz());
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            ustaw_limit(teraz());
        }
    });
}

/// Domyślny katalog bazowy instalatorów offline (zob. [`crate::sciezki::katalog_instalatorow`]).
pub fn katalog_instalatorow() -> Result<PathBuf> {
    crate::sciezki::katalog_instalatorow()
}

/// Domyślny katalog gier (zob. [`crate::sciezki::katalog_gier`]).
pub fn katalog_domyslny() -> Result<PathBuf> {
    crate::sciezki::katalog_gier()
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn procenty_w_nazwie() {
        assert_eq!(super::dekoduj_procenty("setup_x_1.7_%2828044%29.exe"), "setup_x_1.7_(28044).exe");
        assert_eq!(super::dekoduj_procenty("a%2Fb%zz%"), "a_b%zz%");
    }

    #[test]
    fn cdn_fastly_i_gcore() {
        let f = Cdn {
            url_format: "{base_url}/token=nva={expires_at}~dirs={dirs}~token={token}{path}".into(),
            parametry: HashMap::from([
                ("base_url".into(), "https://f".into()),
                ("expires_at".into(), "1".into()),
                ("dirs".into(), "4".into()),
                ("token".into(), "T".into()),
                ("path".into(), "/content-system/v2/store/9".into()),
            ]),
        };
        assert_eq!(f.url("aa/bb/x"), "https://f/token=nva=1~dirs=4~token=T/content-system/v2/store/9/aa/bb/x");
        let g = Cdn {
            url_format: "{base_url}/{path}?wsSecret={token}&wsTime={time}&prefix={prefix}".into(),
            parametry: HashMap::from([
                ("base_url".into(), "https://g".into()),
                ("path".into(), "content-system/v2/store/9".into()),
                ("token".into(), "S".into()),
                ("time".into(), "t".into()),
                ("prefix".into(), "/content-system/v2/store/9/".into()),
            ]),
        };
        assert_eq!(g.url("aa/bb/x"), "https://g/content-system/v2/store/9/aa/bb/x?wsSecret=S&wsTime=t&prefix=/content-system/v2/store/9/");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn pobieranie_wznawiane_po_zerwaniu() {
        use crate::serwer_testowy as st;
        let dane: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let (d2, licznik) = (dane.clone(), Arc::new(AtomicU64::new(0)));
        let l2 = licznik.clone();
        let url = st::uruchom(move |_, p, h, _| {
            assert!(!h.contains("authorization"), "token konta nie może trafić na obcy serwer");
            let od: usize = h.lines().find_map(|l| l.strip_prefix("range: bytes=")).and_then(|r| r.trim_end_matches('-').parse().ok()).unwrap_or(0);
            if p == "/odmowa" {
                return st::odpowiedz("403 Forbidden", "", b"");
            }
            let n = l2.fetch_add(1, Ordering::Relaxed);
            let status = if od > 0 { "206 Partial Content" } else { "200 OK" };
            let mut o = st::odpowiedz(status, "", &d2[od..]);
            if n < 2 {
                o.truncate(o.len().min(100_000)); // zerwanie w połowie
            }
            o
        })
        .await;
        let d = std::env::temp_dir().join(format!("og-pobieranie-{}", std::process::id()));
        let k = st::klient();
        let postep = Postep::default();
        pobierz_do_pliku(&k, &format!("{url}/x"), &d.join("x"), false, &postep).await.unwrap();
        assert!(fs::read(d.join("x")).unwrap() == dane);
        assert_eq!(postep.bajty(), dane.len() as u64);
        assert_eq!(licznik.load(Ordering::Relaxed), 3);
        // dokończenie pliku z poprzedniego uruchomienia
        fs::write(d.join("y"), &dane[..123_456]).unwrap();
        pobierz_do_pliku(&k, &format!("{url}/y"), &d.join("y"), true, &Postep::default()).await.unwrap();
        assert!(fs::read(d.join("y")).unwrap() == dane);
        // wygasły podpis jest rozpoznawany
        let e = pobierz_do_pliku(&k, &format!("{url}/odmowa"), &d.join("z"), false, &Postep::default()).await.unwrap_err();
        assert!(odmowa(&e));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn pisownia_katalogow() {
        let mut p = Pisownia::default();
        assert_eq!(p.popraw("Data/Sub/a.txt"), "Data/Sub/a.txt");
        assert_eq!(p.popraw("data/SUB/B.txt"), "Data/Sub/B.txt");
        assert_eq!(p.popraw("DATA/inny/c"), "Data/inny/c");
        assert_eq!(p.popraw("plik.EXE"), "plik.EXE");
    }

    #[test]
    fn pozycje_support() {
        let poz = |path: &str, flags: &[&str]| Pozycja {
            typ: "DepotFile".into(),
            path: path.into(),
            chunks: vec![],
            flags: flags.iter().map(|s| s.to_string()).collect(),
            target: None,
        };
        assert_eq!(cel_pozycji(&poz(r"save\GAME.SAV", &["support"])).unwrap(), (PathBuf::from("GAME.SAV"), true));
        assert_eq!(cel_pozycji(&poz(r"app\x\a.ini", &["support"])).unwrap(), (PathBuf::from("x/a.ini"), false));
        assert_eq!(cel_pozycji(&poz(r"save\GAME.SAV", &[])).unwrap(), (PathBuf::from("save/GAME.SAV"), false));
        assert_eq!(cel_pozycji(&poz(r"inne\a", &["support"])).unwrap(), (PathBuf::from("__support/inne/a"), false));
    }

    #[test]
    fn dowiazania_w_katalogu() {
        assert!(link_w_katalogu(Path::new("lib/a.so"), "a.so.1"));
        assert!(link_w_katalogu(Path::new("lib/a.so"), "../inne/a"));
        assert!(!link_w_katalogu(Path::new("lib/a.so"), "../../etc/passwd"));
        assert!(!link_w_katalogu(Path::new("a"), "/etc/passwd"));
    }

    #[test]
    fn token_tylko_do_gog() {
        assert!(adres_gog("https://api.gog.com/x"));
        assert!(!adres_gog("https://gog-cdn.gcdn.co/x"));
        assert!(!adres_gog("https://evilgog.com/x"));
        assert!(!adres_gog("http://api.gog.com/x"));
    }

    #[test]
    fn blokada_katalogu() {
        let d = std::env::temp_dir().join(format!("og-blokada-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let gra = zablokuj(&d, false).unwrap();
        assert!(gra.is_some() && zablokuj(&d, false).is_ok()); // dwie działające gry – w porządku
        assert!(zablokuj(&d, true).is_err()); // aktualizacja przy działającej grze – nie
        drop(gra);
        assert!(zablokuj(&d, true).is_ok());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn plik_nienaruszony() {
        let d = std::env::temp_dir().join(format!("og-plik-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let p = d.join("a");
        fs::write(&p, b"abc").unwrap();
        let w = WpisPliku { sciezka: "a".into(), rozmiar: 3, fragmenty: vec![(hex_md5(b"ab"), 2), (hex_md5(b"c"), 1)], md5: None, link: None };
        assert!(w.nienaruszony(&p));
        fs::write(&p, b"abd").unwrap();
        assert!(!w.nienaruszony(&p));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn identyfikatory_w_manifescie() {
        assert_eq!(sciezka_hash("aabbcc").unwrap(), "aa/bb/aabbcc");
        assert!(sciezka_hash("a").is_err());
        assert!(sciezka_hash("../../x").is_err());
    }

    #[test]
    fn sciezki_z_manifestu() {
        assert_eq!(sciezka_wzgledna("DOSBOX\\dosbox.exe").unwrap(), PathBuf::from("DOSBOX/dosbox.exe"));
        assert!(sciezka_wzgledna("..\\etc\\passwd").is_err());
    }
}
