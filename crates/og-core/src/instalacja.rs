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
        Err(e) if format!("{e}").contains("404") => return Ok(vec![]),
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
    LIMIT.store(bajtow_na_sekunde, Ordering::Relaxed);
    *WIADRO.lock().unwrap() = None;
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
    /// Zalicza pobrane bajty, czeka podczas pauzy, pilnuje limitu prędkości; błąd po anulowaniu.
    async fn przyjmij(&self, n: u64) -> Result<()> {
        self.bajty.fetch_add(n, Ordering::Relaxed);
        loop {
            if self.anulowane() {
                bail!("pobieranie anulowane");
            }
            if !self.wstrzymane() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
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
fn sciezka_wzgledna(p: &str) -> Result<PathBuf> {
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

fn meta_url(baza: &str, hash: &str) -> String {
    format!("{baza}/content-system/v2/meta/{}/{}/{hash}", &hash[0..2], &hash[2..4])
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
    Gra(Arc<Vec<Cdn>>),
    Zaleznosci(Vec<String>),
}

impl Zrodlo {
    fn adresy(&self, rel: &str) -> Vec<String> {
        match self {
            Zrodlo::Gra(c) => c.iter().map(|c| c.url(rel)).collect(),
            Zrodlo::Zaleznosci(bazy) => bazy.iter().map(|b| format!("{b}/content-system/v2/dependencies/store/{rel}")).collect(),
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

async fn secure_link(k: &Klient, product_id: &str) -> Result<Vec<Cdn>> {
    secure_link_z(k, product_id, "").await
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
    cdn.sort_by(|a, b| b.0.cmp(&a.0));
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

/// Pobiera jeden fragment (zlib) z magazynu, sprawdza MD5 przed i po rozpakowaniu.
async fn pobierz_fragment(k: &Klient, zrodlo: &Zrodlo, fr: &Fragment, postep: &Postep) -> Result<Vec<u8>> {
    let rel = format!("{}/{}/{}", &fr.compressed_md5[0..2], &fr.compressed_md5[2..4], fr.compressed_md5);
    let mut dane = None;
    let mut blad = anyhow!("brak CDN");
    for adres in zrodlo.adresy(&rel) {
        for _ in 0..3 {
            match pobierz_bajty(k, &adres).await {
                Ok(b) if hex_md5(&b) == fr.compressed_md5 => {
                    dane = Some(b);
                    break;
                }
                Ok(_) => blad = anyhow!("niezgodne MD5 skompresowanego fragmentu {}", fr.compressed_md5),
                Err(e) => blad = e,
            }
        }
        if dane.is_some() {
            break;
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
        let url = format!("{baza}/content-system/v2/patches/meta/{}/{}/{m}", &m[0..2], &m[2..4]);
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
            let Ok(rel) = sciezka_wzgledna(&p.path_source) else { continue };
            let zrodlo = katalog.join(rel);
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
/// skryptem instalacyjnym do katalogu gry; `save\…` tylko gdy pliku jeszcze nie ma (nie nadpisujemy zapisów).
/// Zwraca None, gdy pliku nie należy zapisywać.
fn cel_pozycji(katalog: &Path, p: &Pozycja) -> Result<Option<PathBuf>> {
    let rel = sciezka_wzgledna(&p.path)?;
    if !p.flags.iter().any(|f| f == "support") {
        return Ok(Some(katalog.join(rel)));
    }
    let mut cz = rel.components();
    let pierwszy = cz.next().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).unwrap_or_default();
    let reszta: PathBuf = cz.collect();
    match pierwszy.as_str() {
        "app" if !reszta.as_os_str().is_empty() => Ok(Some(katalog.join(reszta))),
        "save" if !reszta.as_os_str().is_empty() => {
            let c = katalog.join(reszta);
            Ok(if c.exists() { None } else { Some(c) })
        }
        _ => Ok(Some(katalog.join("__support").join(rel))),
    }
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
            .map(|b| format!("{b}/content-system/v2/dependencies/meta/{}/{}/{m}", &m[0..2], &m[2..4]))
            .collect();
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
}

pub const PLIK_LISTY: &str = ".opengalaxy-pliki.json";

pub fn wczytaj_liste(katalog: &Path) -> Vec<WpisPliku> {
    fs::read(katalog.join(PLIK_LISTY)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn zapisz_liste(katalog: &Path, l: &[WpisPliku]) -> Result<()> {
    fs::write(katalog.join(PLIK_LISTY), serde_json::to_vec(l)?)?;
    Ok(())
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
        let mut v: Vec<String> = d.instalatory.iter().filter(|i| i.system == "linux").map(|i| i.jezyk.clone()).collect();
        v.dedup();
        return Ok(v);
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
        let urls: Vec<String> = baza_cdn.iter().map(|bz| meta_url(bz, m)).collect();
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
    let z_gry = Zrodlo::Gra(Arc::new(secure_link(k, &baza_id).await.context("secure_link")?));
    let z_zal = Zrodlo::Zaleznosci(baza_cdn.clone());
    // cel każdego pliku i decyzja, czy go zapisać
    let mut lista: Vec<WpisPliku> = Vec::new();
    // (pozycja, czy z magazynu gry, cel) – dane posiadane, żeby future pobierania był Send dla dowolnych czasów życia
    let mut zadania: Vec<(Pozycja, bool, PathBuf)> = Vec::new();
    tokio::task::block_in_place(|| -> Result<()> {
        for (p, zr) in pliki.iter().map(|p| (p, true)).chain(zal.iter().map(|p| (p, false))) {
            let Some(cel) = cel_pozycji(&katalog, p)? else { continue };
            let rel = cel.strip_prefix(&katalog).unwrap_or(&cel).to_string_lossy().replace('\\', "/");
            let fr: Vec<(String, u64)> = p.chunks.iter().map(|c| (c.md5.clone(), c.size)).collect();
            let rozmiar = fr.iter().map(|x| x.1).sum();
            let pobierz = match (tryb, stara.get(&rel)) {
                (Tryb::Naprawa, _) => !zgodny_z_fragmentami(&cel, &fr),
                (_, Some(w)) if w.fragmenty == fr && fs::metadata(&cel).map(|m| m.len()).ok() == Some(rozmiar) => false,
                _ => !(cel.exists() && zgodny_z_fragmentami(&cel, &fr)),
            };
            if pobierz {
                zadania.push((p.clone(), zr, cel));
            }
            lista.push(WpisPliku { sciezka: rel, rozmiar, fragmenty: fr, md5: None });
        }
        Ok(())
    })?;
    let nowe: std::collections::HashSet<&str> = lista.iter().map(|w| w.sciezka.as_str()).collect();
    let do_usuniecia: Vec<&WpisPliku> = stara.values().filter(|w| !nowe.contains(w.sciezka.as_str())).collect();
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

    fs::create_dir_all(&katalog)?;
    for p in pozycje.iter().filter(|p| p.typ == "DepotDirectory") {
        fs::create_dir_all(katalog.join(sciezka_wzgledna(&p.path)?))?;
    }
    // magazyny łatek (podpisane adresy) dla produktów, z których są łatki
    let mut magazyny_latek: HashMap<String, Zrodlo> = HashMap::new();
    for l in latki.values() {
        if !magazyny_latek.contains_key(&l.produkt) {
            if let Ok(c) = secure_link_z(k, &l.produkt, "/patches/store").await {
                magazyny_latek.insert(l.produkt.clone(), Zrodlo::Gra(Arc::new(c)));
            }
        }
    }
    let (zg, zz, ml) = (&z_gry, &z_zal, &magazyny_latek);
    let latki = Arc::new(latki);
    stream::iter(zadania.into_iter().enumerate().map(move |(i, (p, z_gry_flaga, cel)): (usize, (Pozycja, bool, PathBuf))| {
        let postep = postep.clone();
        let zr: &Zrodlo = if z_gry_flaga { zg } else { zz };
        let latki = latki.clone();
        async move {
            if let Some((l, mag)) = latki.get(&i).and_then(|l| ml.get(&l.produkt).map(|m| (l, m))) {
                match naloz_latke(k, mag, l, &p, &cel, &postep).await {
                    Ok(n) => return Ok(n),
                    // łatka się nie udała – pobieramy cały plik
                    Err(_) => {}
                }
            }
            pobierz_plik_v2(k, zr, &p, &cel, &postep).await.with_context(|| format!("plik {}", p.path))
        }
    }))
    .buffer_unordered(8)
    .try_fold(0u64, |a, b| async move { Ok(a + b) })
    .await?;
    for w in &do_usuniecia {
        let p = katalog.join(&w.sciezka);
        if p.is_file() {
            fs::remove_file(&p)?;
        }
    }
    zapisz_liste(&katalog, &lista)?;
    let bajty: u64 = plan.rozmiar;
    for p in pozycje.iter().filter(|p| p.typ == "DepotLink") {
        if let Some(t) = &p.target {
            let l = katalog.join(sciezka_wzgledna(&p.path)?);
            let _ = fs::remove_file(&l);
            std::os::unix::fs::symlink(t.replace('\\', "/"), &l)?;
        }
    }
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
    fs::write(katalog.join(PLIK_ZNACZNIKA), serde_json::to_vec_pretty(&z)?)?;
    crate::uruchamianie::zarejestruj(&z.product_id, &z.system, &katalog)?;
    Ok(z)
}

// ---------------------------------------------------------------- instalator MojoSetup (linux)

async fn pobierz_do_pliku(k: &Klient, url: &str, cel: &Path, postep: &Postep) -> Result<()> {
    let t = k.tokeny().await?;
    let mut r = k.http().get(url).bearer_auth(&t.access_token).send().await?;
    let s = r.status();
    if !s.is_success() {
        bail!("GET {url}: HTTP {s}");
    }
    if let Some(d) = cel.parent() {
        fs::create_dir_all(d)?;
    }
    let mut f = fs::File::create(cel)?;
    while let Some(ch) = r.chunk().await? {
        f.write_all(&ch)?;
        postep.przyjmij(ch.len() as u64).await?;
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
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(Ok(x)) = s.get(i + 1..i + 3).map(|h| u8::from_str_radix(h, 16)) {
                w.push(x);
                i += 3;
                continue;
            }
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
    let gotowy = cel.is_file() && oczekiwane.as_ref().is_some_and(|m| md5_pliku(&cel).ok().as_ref() == Some(m));
    if !gotowy {
        let tymczasowy = katalog.join(format!("{nazwa}.part"));
        pobierz_do_pliku(k, url, &tymczasowy, postep).await?;
        if let Some(m) = &oczekiwane {
            let mm = md5_pliku(&tymczasowy)?;
            if &mm != m {
                let _ = fs::remove_file(&tymczasowy);
                bail!("MD5 pliku {nazwa} niezgodne ({mm} ≠ {m})");
            }
        }
        fs::rename(&tymczasowy, &cel)?;
    } else {
        postep.przyjmij(fs::metadata(&cel)?.len()).await?;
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
    if tryb == Tryb::Naprawa {
        if let Some(w) = wersja_obecna.filter(|w| *w != inst.wersja) {
            bail!("zainstalowana wersja {w} nie jest już dostępna (jest {}) – użyj aktualizacji", inst.wersja);
        }
    }
    let stara = wczytaj_liste(&katalog);
    // naprawa: tylko pliki brakujące albo o innym md5
    let do_naprawy: Option<std::collections::HashSet<String>> = if tryb == Tryb::Naprawa && !stara.is_empty() {
        Some(tokio::task::block_in_place(|| {
            stara
                .iter()
                .filter(|w| w.md5.as_deref().is_none_or(|m| md5_pliku(&katalog.join(&w.sciezka)).ok().as_deref() != Some(m)))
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
    let pamiec = sciezki::pamiec_podreczna()?.join("instalatory");
    let mut sciezki_inst = Vec::new();
    for (downlink, _) in &inst.pliki {
        let dl: Value = k.get_json(downlink).await.context("downlink")?;
        let url = dl["downlink"].as_str().context("downlink bez adresu")?;
        let nazwa = url::Url::parse(url)?
            .path_segments()
            .and_then(|mut s| s.next_back().map(String::from))
            .unwrap_or_else(|| format!("{product_id}.sh"));
        let cel = pamiec.join(&nazwa);
        if do_naprawy.as_ref().is_some_and(|s| s.is_empty()) {
            // wszystko w porządku – nie pobieramy
            sciezki_inst.push(cel);
            continue;
        }
        if !cel.is_file() || tryb != Tryb::Naprawa {
            pobierz_do_pliku(k, url, &cel, &postep).await?;
        }
        if let Some(chk) = dl["checksum"].as_str().filter(|s| !s.is_empty()) {
            let xml = String::from_utf8_lossy(&pobierz_bajty(k, chk).await.unwrap_or_default()).to_string();
            if let Some(m) = xml.split("md5=\"").nth(1).and_then(|s| s.split('"').next()) {
                let mm = md5_pliku(&cel)?;
                if mm != m {
                    bail!("MD5 instalatora {nazwa} niezgodne ({mm} ≠ {m})");
                }
            }
        }
        sciezki_inst.push(cel);
    }
    // MojoSetup: archiwum ZIP doklejone do skryptu; dane gry w data/noarch/
    let pominac = do_naprawy.as_ref().is_some_and(|s| s.is_empty());
    let (pliki, bajty, lista) = tokio::task::spawn_blocking({
        let katalog = katalog.clone();
        let do_naprawy = do_naprawy.clone();
        let stara = stara.clone();
        move || -> Result<(u64, u64, Vec<WpisPliku>)> {
            if pominac {
                return Ok((stara.len() as u64, stara.iter().map(|w| w.rozmiar).sum(), stara));
            }
            let f = fs::File::open(&sciezki_inst[0])?;
            let mut z = zip::ZipArchive::new(f).context("instalator nie zawiera archiwum ZIP")?;
            let (mut n, mut b) = (0u64, 0u64);
            let mut lista = Vec::new();
            for i in 0..z.len() {
                let mut e = z.by_index(i)?;
                let Some(nazwa) = e.enclosed_name() else { continue };
                let Ok(rel) = nazwa.strip_prefix("data/noarch") else { continue };
                if rel.as_os_str().is_empty() {
                    continue;
                }
                let rel_s = rel.to_string_lossy().to_string();
                let cel = katalog.join(rel);
                if let Some(dn) = &do_naprawy {
                    if !e.is_dir() && !dn.contains(&rel_s) {
                        if let Some(w) = stara.iter().find(|w| w.sciezka == rel_s) {
                            lista.push(w.clone());
                            n += 1;
                            b += w.rozmiar;
                        }
                        continue;
                    }
                }
                if e.is_dir() {
                    fs::create_dir_all(&cel)?;
                    continue;
                }
                if let Some(r) = cel.parent() {
                    fs::create_dir_all(r)?;
                }
                if e.is_symlink() {
                    let mut t = String::new();
                    e.read_to_string(&mut t)?;
                    let _ = fs::remove_file(&cel);
                    std::os::unix::fs::symlink(t, &cel)?;
                    continue;
                }
                let mut dane = Vec::with_capacity(e.size() as usize);
                e.read_to_end(&mut dane)?;
                fs::write(&cel, &dane)?;
                b += dane.len() as u64;
                if let Some(m) = e.unix_mode() {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(&cel, fs::Permissions::from_mode(m & 0o7777))?;
                }
                lista.push(WpisPliku { sciezka: rel_s, rozmiar: dane.len() as u64, fragmenty: vec![], md5: Some(hex_md5(&dane)) });
                n += 1;
            }
            // pliki starej wersji, których nowa nie ma
            if do_naprawy.is_none() {
                let nowe: std::collections::HashSet<&str> = lista.iter().map(|w| w.sciezka.as_str()).collect();
                for w in stara.iter().filter(|w| !nowe.contains(w.sciezka.as_str())) {
                    let _ = fs::remove_file(katalog.join(&w.sciezka));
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
    fs::write(katalog.join(PLIK_ZNACZNIKA), serde_json::to_vec_pretty(&z)?)?;
    crate::uruchamianie::zarejestruj(&z.product_id, &z.system, &katalog)?;
    Ok(z)
}

/// Odinstalowanie: usuwa pliki z listy instalacji, znaczniki i puste katalogi; pliki dopisane przez grę
/// (zapisy, konfiguracja) zostają, chyba że `wszystko`. Zwraca (usunięte, pozostawione).
pub fn odinstaluj(gra: &crate::uruchamianie::Zainstalowana, wszystko: bool) -> Result<(usize, Vec<PathBuf>)> {
    let k = &gra.katalog;
    if !k.join(PLIK_ZNACZNIKA).is_file() {
        bail!("{} nie wygląda na instalację OpenGalaxy (brak {PLIK_ZNACZNIKA})", k.display());
    }
    let mut usuniete = 0;
    if wszystko {
        fs::remove_dir_all(k)?;
        crate::uruchamianie::wyrejestruj(&gra.znacznik.product_id, &gra.znacznik.system)?;
        return Ok((1, vec![]));
    }
    let lista = wczytaj_liste(k);
    if lista.is_empty() {
        bail!("brak listy plików ({PLIK_LISTY}) – instalacja sprzed tej wersji OpenGalaxy; użyj --wszystko");
    }
    for w in &lista {
        let p = k.join(&w.sciezka);
        if p.is_file() || p.is_symlink() {
            fs::remove_file(&p)?;
            usuniete += 1;
        }
    }
    for n in [PLIK_LISTY, PLIK_ZNACZNIKA] {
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
                if e.path().is_dir() {
                    stos.push(e.path());
                } else {
                    zostalo.push(e.path());
                }
            }
        }
    }
    crate::uruchamianie::wyrejestruj(&gra.znacznik.product_id, &gra.znacznik.system)?;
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

    #[test]
    fn sciezki_z_manifestu() {
        assert_eq!(sciezka_wzgledna("DOSBOX\\dosbox.exe").unwrap(), PathBuf::from("DOSBOX/dosbox.exe"));
        assert!(sciezka_wzgledna("..\\etc\\passwd").is_err());
    }
}
