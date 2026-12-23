//! Zapisy w chmurze (cloudstorage.gog.com) – odtworzone z nagrań GOG Galaxy (GalaxyCommunication).
//!
//! - lokalizacje: `remote-config.gog.com/components/galaxy_client/clients/{clientId}?component_version=2.1.13`
//!   → `content.{Windows|MacOS}.cloudStorage{enabled, locations[{name, location}]}`, np. `<?INSTALL?>/cloud_saves`;
//! - token gry: `auth.gog.com/token?client_id=<gry>&client_secret=<gry>&grant_type=refresh_token&refresh_token=<użytkownika>&without_new_session=1`
//!   (stary refresh_token użytkownika pozostaje ważny);
//! - lista: `GET cloudstorage.gog.com/v1/{uid}/{clientId}?limit=10000` → `[{name: "<lokalizacja>/<ścieżka>", hash, bytes, last_modified}]`;
//! - pobranie: `GET …/{name}` → treść gzip (`Content-Encoding: gzip`), `X-Object-Meta-LocalLastModified` = czas modyfikacji u nadawcy;
//! - wysłanie: `PUT …/{name}`, treść gzip (nagłówek bez czasu, OS = 0x0b), `Etag` = MD5 skompresowanej treści,
//!   `X-Object-Meta-LocalLastModified: 2026-12-10T00:18:28+00:00` → 201; potem
//!   `POST …/v1/{uid}/{clientId}` z `X-Container-Meta-LocalLastModified-{nazwa}` i `…-{hex(nazwa)}` (data HTTP) → 204.
//!
//! OpenGalaxy synchronizuje ostrożnie: nigdy nie kasuje plików ani w chmurze, ani na dysku. Przy konflikcie
//! (zmiana po obu stronach od ostatniej synchronizacji) wygrywa nowszy plik, a przegrany zostaje obok jako kopia.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Klient, sciezki, stale};

const CLOUDSTORAGE: &str = "https://cloudstorage.gog.com/v1";
const REMOTE_CONFIG: &str = "https://remote-config.gog.com/components/galaxy_client/clients";

// ---------------------------------------------------------------- czas

fn dni_od_epoki(r: i64, m: i64, d: i64) -> i64 {
    // algorytm „days from civil” (H. Hinnant)
    let r = if m <= 2 { r - 1 } else { r };
    let era = r.div_euclid(400);
    let yoe = r - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// `2026-12-10T00:18:28+00:00` (także z ułamkiem sekund i `Z`) → sekundy uniksowe.
pub fn czas_iso(s: &str) -> Option<i64> {
    let s = s.trim();
    let (data, reszta) = s.split_once('T')?;
    let mut dp = data.split('-').map(|x| x.parse::<i64>().ok());
    let (r, m, d) = (dp.next()??, dp.next()??, dp.next()??);
    let godz: String = reszta.chars().take_while(|c| c.is_ascii_digit() || *c == ':').collect();
    let mut tp = godz.split(':').map(|x| x.parse::<i64>().ok());
    let (h, mi, se) = (tp.next()??, tp.next()??, tp.next().flatten().unwrap_or(0));
    let strefa = &reszta[godz.len()..];
    let strefa = strefa.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let przes = match strefa.chars().next() {
        Some(z @ ('+' | '-')) => {
            let hm: Vec<i64> = strefa[1..].split(':').filter_map(|x| x.parse().ok()).collect();
            let v = hm.first().copied().unwrap_or(0) * 3600 + hm.get(1).copied().unwrap_or(0) * 60;
            if z == '-' { -v } else { v }
        }
        _ => 0,
    };
    Some(dni_od_epoki(r, m, d) * 86400 + h * 3600 + mi * 60 + se - przes)
}

/// Sekundy uniksowe → `2026-12-10T00:18:28+00:00` (format Galaxy).
pub fn iso_z_czasu(t: i64) -> String {
    let dni = t.div_euclid(86400);
    let sek = t.rem_euclid(86400);
    // odwrotność dni_od_epoki
    let z = dni + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let r = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{r:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}+00:00", sek / 3600, sek % 3600 / 60, sek % 60)
}

fn mtime(p: &Path) -> Option<i64> {
    let t = fs::metadata(p).ok()?.modified().ok()?;
    Some(t.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64)
}

fn ustaw_mtime(p: &Path, t: i64) {
    if let Ok(f) = fs::File::options().write(true).open(p) {
        let _ = f.set_modified(UNIX_EPOCH + Duration::from_secs(t.max(0) as u64));
    }
}

// ---------------------------------------------------------------- lokalizacje

#[derive(Clone, Debug, Serialize)]
pub struct Lokalizacja {
    pub nazwa: String,
    /// Zapis z remote-config, np. `<?INSTALL?>/cloud_saves`.
    pub wzor: String,
    /// Katalog na dysku; `None` gdy wymaga prefiksu Wine, który jeszcze nie istnieje.
    pub katalog: Option<PathBuf>,
    /// Pliki dostarczone z grą (ścieżka → wpis instalacji): dopóki są niezmienione, nie są zapisem gracza.
    #[serde(skip)]
    pub fabryczne: std::sync::Arc<std::collections::HashMap<PathBuf, crate::instalacja::WpisPliku>>,
}

/// Lokalizacje zapisów gry z remote-config (platforma `Windows` albo `MacOS`).
pub async fn lokalizacje_zdalne(k: &Klient, client_id: &str, platforma: &str) -> Result<Vec<(String, String)>> {
    let v: Value = k.get_json(&format!("{REMOTE_CONFIG}/{client_id}?component_version=2.1.13")).await?;
    let cs = &v["content"][platforma]["cloudStorage"];
    if cs["enabled"].as_bool() != Some(true) {
        return Ok(vec![]);
    }
    Ok(cs["locations"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|l| Some((l["name"].as_str()?.to_string(), l["location"].as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default())
}

/// Katalog użytkownika w prefiksie Wine (`drive_c/users/<nazwa>`; Proton: `steamuser`).
fn katalog_uzytkownika(drive_c: &Path) -> Option<PathBuf> {
    let users = drive_c.join("users");
    let steam = users.join("steamuser");
    if steam.is_dir() {
        return Some(steam);
    }
    fs::read_dir(&users)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_dir() && p.file_name().is_some_and(|n| n != "Public"))
}

/// Rozwija wzór lokalizacji do katalogu na dysku. `drive_c` – prefiks gry Windows (jeśli istnieje).
pub fn rozwin(wzor: &str, katalog_gry: &Path, drive_c: Option<&Path>) -> Option<PathBuf> {
    let w = wzor.replace('\\', "/");
    let (znacznik, reszta) = match w.strip_prefix("<?") {
        Some(r) => {
            let (z, reszta) = r.split_once("?>")?;
            (Some(z.to_string()), reszta.trim_start_matches('/').to_string())
        }
        None => (None, w.clone()),
    };
    let uzytk = || drive_c.and_then(katalog_uzytkownika);
    let baza = match znacznik.as_deref() {
        None => return None, // ścieżki bezwzględne Windows bez znacznika – nieobsługiwane
        Some("INSTALL") => katalog_gry.to_path_buf(),
        Some("SAVED_GAMES") => uzytk()?.join("Saved Games"),
        Some("DOCUMENTS") => uzytk()?.join("Documents"),
        Some("APPLICATION_DATA_LOCAL") => uzytk()?.join("AppData/Local"),
        Some("APPLICATION_DATA_LOCAL_LOW") => uzytk()?.join("AppData/LocalLow"),
        Some("APPLICATION_DATA_ROAMING") => uzytk()?.join("AppData/Roaming"),
        Some(_) => return None,
    };
    let mut p = baza;
    for czesc in reszta.split('/').filter(|c| !c.is_empty()) {
        // istniejący katalog o innej wielkości liter (Windows nie rozróżnia)
        let dokladna = p.join(czesc);
        p = if dokladna.exists() {
            dokladna
        } else {
            fs::read_dir(&p)
                .ok()
                .and_then(|rd| {
                    rd.flatten().map(|e| e.path()).find(|e| {
                        e.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(czesc))
                    })
                })
                .unwrap_or(dokladna)
        };
    }
    Some(p)
}

// ---------------------------------------------------------------- stan synchronizacji

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct StanPliku {
    /// Etag (MD5 treści gzip) w chmurze po ostatniej synchronizacji.
    hash: String,
    /// Czas modyfikacji pliku lokalnego po ostatniej synchronizacji.
    mtime: i64,
}

fn plik_stanu(id: &str) -> Result<PathBuf> {
    Ok(sciezki::dane()?.join("chmura").join(format!("{id}.json")))
}

fn wczytaj_stan(id: &str) -> BTreeMap<String, StanPliku> {
    plik_stanu(id).ok().and_then(|p| fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn zapisz_stan(id: &str, s: &BTreeMap<String, StanPliku>) -> Result<()> {
    let p = plik_stanu(id)?;
    sciezki::zapisz_atomowo(&p, &serde_json::to_vec_pretty(s)?)
}

// ---------------------------------------------------------------- usługa

#[derive(Clone, Debug, Deserialize)]
struct Obiekt {
    name: String,
    hash: String,
    #[serde(default)]
    last_modified: String,
}

/// Połączenie z chmurą jednej gry (token gry).
pub struct Chmura {
    http: reqwest::Client,
    /// Wysyłanie dużych zapisów na wolnym łączu trwa dłużej niż zwykły limit ciszy serwera.
    wysylka: reqwest::Client,
    token: String,
    baza: String,
}

impl Chmura {
    pub async fn polacz(k: &Klient, client_id: &str, client_secret: &str) -> Result<Self> {
        let t = crate::konto::token_gry(k, client_id, client_secret).await?;
        let wysylka = reqwest::Client::builder()
            .user_agent(stale::USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(1800))
            .build()?;
        Ok(Self { http: k.http().clone(), wysylka, token: t.access_token, baza: format!("{CLOUDSTORAGE}/{}/{client_id}", t.user_id) })
    }

    async fn lista(&self) -> Result<Vec<Obiekt>> {
        let r = self
            .http
            .get(format!("{}?limit=10000", self.baza))
            .bearer_auth(&self.token)
            .header("Accept", "application/json")
            .send()
            .await?;
        if !r.status().is_success() {
            bail!("lista zapisów: HTTP {}", r.status());
        }
        Ok(r.json().await?)
    }

    /// Pobiera obiekt: (treść po rozpakowaniu, czas modyfikacji u nadawcy).
    async fn pobierz(&self, nazwa: &str) -> Result<(Vec<u8>, Option<i64>)> {
        let r = self.http.get(format!("{}/{}", self.baza, sciezka_url(nazwa))).bearer_auth(&self.token).send().await?;
        if !r.status().is_success() {
            bail!("pobranie {nazwa}: HTTP {}", r.status());
        }
        let czas = r.headers().get("x-object-meta-locallastmodified").and_then(|v| v.to_str().ok()).and_then(czas_iso);
        // reqwest rozpakowuje Content-Encoding: gzip sam; gdyby serwer oddał gzip bez nagłówka – rozpakuj tu
        let b = r.bytes().await?.to_vec();
        let b = if b.starts_with(&[0x1f, 0x8b]) { rozpakuj(&b).unwrap_or(b) } else { b };
        Ok((b, czas))
    }

    /// Wysyła plik jak Galaxy; zwraca Etag.
    async fn wyslij(&self, nazwa: &str, tresc: &[u8], czas: i64) -> Result<String> {
        let gz = spakuj(tresc)?;
        let etag = format!("{:x}", md5::compute(&gz));
        let r = self
            .wysylka
            .put(format!("{}/{}", self.baza, sciezka_url(nazwa)))
            .bearer_auth(&self.token)
            .header("Content-Type", "application/octet-stream")
            .header("Content-Encoding", "gzip")
            .header("Etag", &etag)
            .header("X-Object-Meta-LocalLastModified", iso_z_czasu(czas))
            .body(gz)
            .send()
            .await?;
        if !r.status().is_success() {
            bail!("wysłanie {nazwa}: HTTP {}", r.status());
        }
        Ok(r.headers().get("etag").and_then(|v| v.to_str().ok()).map(|s| s.trim_matches('"').to_string()).unwrap_or(etag))
    }

    /// Metadane kontenera po wysłaniu (jak Galaxy): czas ostatniej zmiany lokalizacji.
    async fn oznacz_lokalizacje(&self, nazwa: &str, czas: i64) -> Result<()> {
        let data = httpdate::fmt_http_date(UNIX_EPOCH + Duration::from_secs(czas.max(0) as u64));
        let hex: String = nazwa.bytes().map(|b| format!("{b:02x}")).collect();
        let r = self
            .http
            .post(&self.baza)
            .bearer_auth(&self.token)
            .header(format!("X-Container-Meta-LocalLastModified-{nazwa}"), &data)
            .header(format!("X-Container-Meta-LocalLastModified-{hex}"), &data)
            .send()
            .await?;
        if !r.status().is_success() {
            bail!("metadane kontenera: HTTP {}", r.status());
        }
        Ok(())
    }
}

/// Miejsce na dysku dla pliku z chmury: nazwa z serwera nie może wyjść poza katalog zapisów, a istniejące
/// katalogi są dopasowywane bez rozróżniania wielkości liter.
fn cel_pobrania(katalog: &Path, rel: &str) -> Result<PathBuf> {
    let rel = crate::instalacja::sciezka_wzgledna(rel)?;
    let nazwa = rel.file_name().context("ścieżka bez nazwy pliku")?;
    let mut p = katalog.to_path_buf();
    for c in rel.parent().into_iter().flat_map(|r| r.components()) {
        let c = c.as_os_str().to_string_lossy();
        p = crate::uruchamianie::rozwiaz_sciezke(&p, &c).unwrap_or_else(|| p.join(c.as_ref()));
    }
    Ok(p.join(nazwa))
}

fn sciezka_url(nazwa: &str) -> String {
    nazwa.split('/').map(|c| url::form_urlencoded::byte_serialize(c.as_bytes()).collect::<String>().replace('+', "%20")).collect::<Vec<_>>().join("/")
}

/// gzip jak w Galaxy: bez nazwy i czasu, OS = 0x0b (NTFS).
fn spakuj(b: &[u8]) -> Result<Vec<u8>> {
    let mut e = flate2::GzBuilder::new().mtime(0).operating_system(0x0b).write(Vec::new(), flate2::Compression::default());
    e.write_all(b)?;
    Ok(e.finish()?)
}

fn rozpakuj(b: &[u8]) -> Result<Vec<u8>> {
    let mut v = Vec::new();
    flate2::read::GzDecoder::new(b).read_to_end(&mut v)?;
    Ok(v)
}

// ---------------------------------------------------------------- synchronizacja

#[derive(Debug, Default)]
pub struct Raport {
    pub wyslane: Vec<String>,
    pub pobrane: Vec<String>,
    pub konflikty: Vec<String>,
    pub bez_zmian: usize,
    pub pominiete_lokalizacje: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tryb {
    /// W obie strony (domyślnie).
    Obie,
    /// Tylko z chmury na dysk (przed grą bez wysyłania).
    TylkoPobierz,
    /// Tylko z dysku do chmury.
    TylkoWyslij,
}

fn pliki_lokalne(katalog: &Path) -> Vec<(String, PathBuf)> {
    let mut v = Vec::new();
    let mut stos = vec![katalog.to_path_buf()];
    while let Some(d) = stos.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let nazwa = e.file_name().to_string_lossy().to_string();
            // dowiązania do katalogów (częste w prefiksach Wine) mogą wyprowadzać poza zapisy albo tworzyć pętlę
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stos.push(p);
            } else if p.is_file() && !nazwa.contains(".og-konflikt-") && !nazwa.ends_with(".og-part")
                && let Ok(rel) = p.strip_prefix(katalog) {
                    v.push((rel.to_string_lossy().replace('\\', "/"), p));
                }
        }
    }
    v
}

/// Galaxy oznacza plik usunięty z chmury, wysyłając w jego miejsce pusty plik (gzip pustej treści).
const PUSTY_GALAXY: &str = "aadd86936a80ee8a369579c3926f1b3c";

fn usuniety(o: &Obiekt) -> bool {
    o.hash == PUSTY_GALAXY || spakuj(b"").is_ok_and(|g| o.hash == format!("{:x}", md5::compute(g)))
}

/// Dopasowuje pliki lokalne do nazw w chmurze bez rozróżniania wielkości liter (Windows ich nie rozróżnia,
/// więc `SAVE1.DAT` i `save1.dat` to ten sam zapis). Klucz wyniku: nazwa z chmury, a gdy jej nie ma – lokalna.
fn dopasuj_nazwy<'a>(lokalne: Vec<(String, PathBuf)>, zdalne: impl Iterator<Item = &'a String> + Clone) -> BTreeMap<String, PathBuf> {
    let dokladne: BTreeSet<&String> = zdalne.clone().collect();
    let male: BTreeMap<String, &String> = zdalne.map(|n| (n.to_lowercase(), n)).collect();
    let mut m = BTreeMap::new();
    let (te_same, inne): (Vec<_>, Vec<_>) = lokalne.into_iter().partition(|(n, _)| dokladne.contains(n));
    m.extend(te_same);
    for (n, p) in inne {
        match male.get(&n.to_lowercase()).filter(|z| !m.contains_key(z.as_str())) {
            Some(z) => m.insert(z.to_string(), p),
            None => m.insert(n, p),
        };
    }
    m
}

/// Synchronizuje lokalizacje gry. `sucho` – tylko raport, bez zmian.
pub async fn synchronizuj(c: &Chmura, id: &str, lokalizacje: &[Lokalizacja], tryb: Tryb, sucho: bool) -> Result<Raport> {
    // `og graj` i przycisk w interfejsie nie mogą synchronizować tej samej gry naraz
    let nazwa = format!("chmura-{id}");
    let _blokada = tokio::task::spawn_blocking(move || sciezki::blokada(&nazwa)).await??;
    let mut stan = wczytaj_stan(id);
    let przed = stan.clone();
    let wynik = synchronizuj_z(c, &mut stan, lokalizacje, tryb, sucho).await;
    // także po błędzie w połowie: to, co się udało, jest już zsynchronizowane
    if stan != przed && !sucho {
        zapisz_stan(id, &stan)?;
    }
    wynik
}

async fn synchronizuj_z(
    c: &Chmura,
    stan: &mut BTreeMap<String, StanPliku>,
    lokalizacje: &[Lokalizacja],
    tryb: Tryb,
    sucho: bool,
) -> Result<Raport> {
    let mut raport = Raport::default();
    let zdalne = c.lista().await?;

    for lok in lokalizacje {
        let Some(katalog) = &lok.katalog else {
            raport.pominiete_lokalizacje.push(format!("{} ({})", lok.nazwa, lok.wzor));
            continue;
        };
        if !sucho {
            fs::create_dir_all(katalog)?;
        }
        let przedrostek = format!("{}/", lok.nazwa);
        let zdalne_lok: BTreeMap<String, &Obiekt> =
            zdalne.iter().filter_map(|o| Some((o.name.strip_prefix(&przedrostek)?.to_string(), o))).collect();
        let lokalne = dopasuj_nazwy(pliki_lokalne(katalog), zdalne_lok.keys());
        let wszystkie: BTreeSet<&String> = zdalne_lok.keys().chain(lokalne.keys()).collect();
        let mut najnowszy_wyslany = 0i64;

        for rel in wszystkie {
            let klucz = format!("{przedrostek}{rel}");
            let st = stan.get(&klucz).cloned();
            let lok_p = lokalne.get(rel);
            // plik usunięty w chmurze na innym komputerze: traktujemy jak nieobecny, lokalny zostaje
            let skasowany = zdalne_lok.get(rel).filter(|o| usuniety(o));
            let zd = if skasowany.is_some() { None } else { zdalne_lok.get(rel) };
            let lok_t = lok_p.and_then(|p| mtime(p));
            let zmieniony_lok = match (&st, lok_t) {
                (Some(s), Some(t)) => s.mtime != t,
                (None, Some(_)) => true,
                (_, None) => false,
            };
            let zmieniony_zd = match (&st, zd) {
                (Some(s), Some(o)) => s.hash != o.hash,
                (None, Some(_)) => true,
                (_, None) => false,
            };
            // decyzja
            enum Akcja {
                Wyslij,
                Pobierz,
                Konflikt,
                Nic,
            }
            let akcja = match (lok_p.is_some(), zd.is_some()) {
                // znacznik usunięcia i niezmieniony plik: nie przywracamy go w chmurze, dopóki gracz nie zapisze gry
                (true, false) if skasowany.is_some() && st.is_some() && !zmieniony_lok => Akcja::Nic,
                (true, false) => Akcja::Wyslij,
                (false, true) => Akcja::Pobierz, // brak lokalnie: przywracamy, nigdy nie kasujemy w chmurze
                (true, true) => match (zmieniony_lok, zmieniony_zd) {
                    (false, false) => Akcja::Nic,
                    (true, false) => Akcja::Wyslij,
                    (false, true) => Akcja::Pobierz,
                    (true, true) => Akcja::Konflikt,
                },
                (false, false) => Akcja::Nic,
            };
            // plik w postaci dostarczonej z grą (świeża instalacja) to nie postęp gracza – chmura ma pierwszeństwo
            let fabryczny = matches!(akcja, Akcja::Wyslij | Akcja::Konflikt)
                && lok_p.is_some_and(|p| lok.fabryczne.get(p).is_some_and(|w| w.nienaruszony(p)));
            // pusty plik (np. po awarii albo przepełnieniu dysku) nie zastępuje zapisu w chmurze; dla Galaxy
            // oznaczałby zresztą usunięcie
            let pusty = lok_p.is_some_and(|p| fs::metadata(p).is_ok_and(|m| m.len() == 0));
            let akcja = match (akcja, tryb) {
                (Akcja::Wyslij | Akcja::Konflikt, _) if (fabryczny || pusty) && zd.is_some() => Akcja::Pobierz,
                (Akcja::Wyslij, _) if fabryczny || pusty => Akcja::Nic,
                (a, _) => a,
            };
            let akcja = match (akcja, tryb) {
                (Akcja::Wyslij, Tryb::TylkoPobierz) | (Akcja::Pobierz, Tryb::TylkoWyslij) => Akcja::Nic,
                (a, _) => a,
            };
            match akcja {
                Akcja::Nic => raport.bez_zmian += 1,
                Akcja::Wyslij => {
                    let p = lok_p.unwrap();
                    let t = lok_t.unwrap_or(0);
                    if !sucho {
                        let etag = c.wyslij(&klucz, &fs::read(p)?, t).await?;
                        stan.insert(klucz.clone(), StanPliku { hash: etag, mtime: t });
                        najnowszy_wyslany = najnowszy_wyslany.max(t);
                    }
                    raport.wyslane.push(klucz);
                }
                Akcja::Pobierz => {
                    let o = zd.unwrap();
                    if !sucho {
                        let (tresc, czas) = c.pobierz(&o.name).await?;
                        if tresc.is_empty() {
                            // znacznik usunięcia zapisany w inny sposób – nigdy nie nadpisujemy zapisu pustym plikiem
                            raport.bez_zmian += 1;
                            continue;
                        }
                        let cel = match lok_p {
                            Some(p) => p.clone(),
                            None => cel_pobrania(katalog, rel)?,
                        };
                        let r = cel.parent().context("ścieżka zapisu bez katalogu")?;
                        fs::create_dir_all(r)?;
                        let tmp = r.join(format!("{}.og-part", cel.file_name().context("ścieżka bez nazwy pliku")?.to_string_lossy()));
                        fs::write(&tmp, &tresc)?;
                        if let Some(t) = czas.or_else(|| czas_iso(&o.last_modified)) {
                            ustaw_mtime(&tmp, t);
                        }
                        fs::rename(&tmp, &cel)?;
                        stan.insert(klucz.clone(), StanPliku { hash: o.hash.clone(), mtime: mtime(&cel).unwrap_or(0) });
                    }
                    raport.pobrane.push(klucz);
                }
                Akcja::Konflikt => {
                    let p = lok_p.unwrap();
                    let o = zd.unwrap();
                    if sucho {
                        raport.konflikty.push(klucz);
                        continue;
                    }
                    let (tresc, czas) = c.pobierz(&o.name).await?;
                    let lokalna = fs::read(p)?;
                    let t_lok = lok_t.unwrap_or(0);
                    if tresc == lokalna {
                        // ta sama treść – tylko odnotuj
                        stan.insert(klucz.clone(), StanPliku { hash: o.hash.clone(), mtime: t_lok });
                        raport.bez_zmian += 1;
                        continue;
                    }
                    let t_zd = czas.or_else(|| czas_iso(&o.last_modified)).unwrap_or(0);
                    let kopia = |p: &Path, kto: &str| {
                        p.with_file_name(format!("{}.og-konflikt-{kto}-{}", p.file_name().unwrap().to_string_lossy(), teraz()))
                    };
                    // tryby jednostronne nie ruszają drugiej strony; konflikt zostaje do pełnej synchronizacji
                    let dozwolone = match tryb {
                        Tryb::Obie => true,
                        Tryb::TylkoPobierz => t_lok < t_zd,
                        Tryb::TylkoWyslij => t_lok >= t_zd,
                    };
                    if tresc.is_empty() || !dozwolone {
                        if !tresc.is_empty() {
                            raport.konflikty.push(klucz);
                        } else {
                            raport.bez_zmian += 1;
                        }
                        continue;
                    }
                    if t_lok >= t_zd {
                        // lokalny nowszy: kopia chmurowej obok, wysyłamy lokalny
                        let k = kopia(p, "chmura");
                        fs::write(&k, &tresc)?;
                        ustaw_mtime(&k, t_zd);
                        let etag = c.wyslij(&klucz, &lokalna, t_lok).await?;
                        stan.insert(klucz.clone(), StanPliku { hash: etag, mtime: t_lok });
                        najnowszy_wyslany = najnowszy_wyslany.max(t_lok);
                    } else {
                        // chmurowy nowszy: lokalny zostaje jako kopia
                        fs::rename(p, kopia(p, "dysk"))?;
                        fs::write(p, &tresc)?;
                        ustaw_mtime(p, t_zd);
                        stan.insert(klucz.clone(), StanPliku { hash: o.hash.clone(), mtime: mtime(p).unwrap_or(0) });
                    }
                    raport.konflikty.push(klucz);
                }
            }
        }
        if najnowszy_wyslany > 0 {
            c.oznacz_lokalizacje(&lok.nazwa, najnowszy_wyslany).await?;
        }
    }
    Ok(raport)
}

fn teraz() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// ---------------------------------------------------------------- gra zainstalowana przez OpenGalaxy

/// Połączenie z chmurą i lokalizacje zapisów zainstalowanej gry (wersja Windows).
pub async fn dla_gry(k: &Klient, gra: &crate::uruchamianie::Zainstalowana) -> Result<(Chmura, Vec<Lokalizacja>)> {
    use crate::instalacja::{self, System};
    let z = &gra.znacznik;
    let (s, platforma) = match z.system.as_str() {
        "windows" => (System::Windows, "Windows"),
        inny => bail!(
            "zapisy w chmurze GOG opisują ścieżki wersji Windows i macOS; dla wersji „{inny}” OpenGalaxy ich nie synchronizuje"
        ),
    };
    let (cid, sekret) = instalacja::dane_klienta(k, &z.product_id, s, z.build_id.as_deref()).await?;
    let wzory = lokalizacje_zdalne(k, &cid, platforma).await?;
    let pref = crate::uruchamianie::katalog_prefiksu(&z.product_id)?;
    let fabryczne = std::sync::Arc::new(
        instalacja::wczytaj_liste(&gra.katalog).into_iter().map(|w| (gra.katalog.join(&w.sciezka), w)).collect::<std::collections::HashMap<_, _>>(),
    );
    let drive_c = [pref.join("pfx/drive_c"), pref.join("drive_c")].into_iter().find(|p| p.is_dir());
    let lok = wzory
        .into_iter()
        .map(|(nazwa, wzor)| {
            let katalog = rozwin(&wzor, &gra.katalog, drive_c.as_deref());
            Lokalizacja { nazwa, wzor, katalog, fabryczne: fabryczne.clone() }
        })
        .collect();
    Ok((Chmura::polacz(k, &cid, &sekret).await?, lok))
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn czasy() {
        assert_eq!(czas_iso("2026-12-10T00:18:28+00:00"), Some(1796861908));
        assert_eq!(czas_iso("2026-12-10T00:19:02.138710+00:00"), Some(1796861942));
        assert_eq!(czas_iso("2026-12-10T01:18:28+01:00"), Some(1796861908));
        assert_eq!(iso_z_czasu(1796861908), "2026-12-10T00:18:28+00:00");
        assert_eq!(iso_z_czasu(0), "1970-01-01T00:00:00+00:00");
    }

    #[test]
    fn gzip_jak_galaxy() {
        // nagranie: „OpenGalaxy test zapisu w chmurze\n” → Etag 9b70a4abebf1ce7d90a91552471e7548
        let gz = spakuj(b"OpenGalaxy test zapisu w chmurze\n").unwrap();
        assert_eq!(&gz[..10], &[0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0x0b]);
        assert_eq!(rozpakuj(&gz).unwrap(), b"OpenGalaxy test zapisu w chmurze\n");
        assert_eq!(format!("{:x}", md5::compute(&gz)), "9b70a4abebf1ce7d90a91552471e7548");
    }

    type Magazyn = std::sync::Arc<std::sync::Mutex<BTreeMap<String, (Vec<u8>, i64)>>>;

    /// Chmura w pamięci: lista, pobieranie i wysyłanie jak w cloudstorage.gog.com.
    async fn chmura_testowa() -> (Chmura, Magazyn) {
        use crate::serwer_testowy as st;
        let m: Magazyn = Default::default();
        let m2 = m.clone();
        let baza = st::uruchom(move |met, p, h, tresc| {
            let mut m = m2.lock().unwrap();
            let nazwa = p.strip_prefix("/k").unwrap_or("").trim_start_matches('/').to_string();
            match met {
                "GET" if nazwa.is_empty() || nazwa.starts_with('?') => {
                    let l: Vec<Value> = m
                        .iter()
                        .map(|(n, (t, c))| serde_json::json!({"name": n, "hash": format!("{:x}", md5::compute(t)), "last_modified": iso_z_czasu(*c)}))
                        .collect();
                    st::odpowiedz("200 OK", "", serde_json::to_string(&l).unwrap().as_bytes())
                }
                "GET" => {
                    let (t, c) = &m[&nazwa];
                    st::odpowiedz("200 OK", &format!("Content-Encoding: gzip\r\nX-Object-Meta-LocalLastModified: {}\r\n", iso_z_czasu(*c)), t)
                }
                "PUT" => {
                    let c = h.lines().find_map(|l| l.strip_prefix("x-object-meta-locallastmodified: ")).and_then(|s| czas_iso(&s.to_uppercase())).unwrap();
                    m.insert(nazwa, (tresc.to_vec(), c));
                    st::odpowiedz("201 Created", "", b"")
                }
                _ => st::odpowiedz("204 No Content", "", b""),
            }
        })
        .await;
        let http = reqwest::Client::builder().gzip(true).build().unwrap();
        (Chmura { http: http.clone(), wysylka: http, token: "t".into(), baza: format!("{baza}/k") }, m)
    }

    #[tokio::test]
    async fn synchronizacja_nie_gubi_zapisow() {
        let (c, m) = chmura_testowa().await;
        let d = std::env::temp_dir().join(format!("og-sync-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let zapisz = |n: &str, t: &[u8], czas: i64| {
            fs::write(d.join(n), t).unwrap();
            ustaw_mtime(&d.join(n), czas);
        };
        let w_chmurze = |n: &str| m.lock().unwrap().get(n).map(|x| rozpakuj(&x.0).unwrap());
        let do_chmury = |n: &str, t: &[u8], czas: i64| m.lock().unwrap().insert(n.into(), (spakuj(t).unwrap(), czas));
        let fabryczny = crate::instalacja::WpisPliku { sciezka: "F.SAV".into(), rozmiar: 3, fragmenty: vec![], md5: Some(format!("{:x}", md5::compute(b"fab"))), link: None };
        let lok = [Lokalizacja {
            nazwa: "s".into(),
            wzor: String::new(),
            katalog: Some(d.clone()),
            fabryczne: std::sync::Arc::new([(d.join("F.SAV"), fabryczny)].into()),
        }];
        let mut stan = BTreeMap::new();

        // zwykła wymiana w obie strony
        zapisz("a.sav", b"moj", 1000);
        do_chmury("s/b.sav", b"zdalny", 2000);
        // plik fabryczny po świeżej instalacji jest nowszy, ale postęp gracza leży w chmurze
        zapisz("F.SAV", b"fab", 9000);
        do_chmury("s/F.SAV", b"postep", 3000);
        let r = synchronizuj_z(&c, &mut stan, &lok, Tryb::Obie, false).await.unwrap();
        assert_eq!((r.wyslane.len(), r.pobrane.len(), r.konflikty.len()), (1, 2, 0));
        assert_eq!(w_chmurze("s/a.sav").unwrap(), b"moj");
        assert_eq!(fs::read(d.join("b.sav")).unwrap(), b"zdalny");
        assert_eq!(fs::read(d.join("F.SAV")).unwrap(), b"postep");
        assert_eq!(w_chmurze("s/F.SAV").unwrap(), b"postep");

        // ponownie: nic do zrobienia
        let r = synchronizuj_z(&c, &mut stan, &lok, Tryb::Obie, false).await.unwrap();
        assert_eq!((r.wyslane.len(), r.pobrane.len(), r.bez_zmian), (0, 0, 3));

        // usunięty na innym komputerze (pusty plik): lokalny zapis zostaje i nie wraca do chmury
        do_chmury("s/a.sav", b"", 5000);
        // pusty plik lokalny (awaria) nie niszczy zapisu w chmurze – jest z niej przywracany
        zapisz("b.sav", b"", 6000);
        let r = synchronizuj_z(&c, &mut stan, &lok, Tryb::Obie, false).await.unwrap();
        assert_eq!(fs::read(d.join("a.sav")).unwrap(), b"moj");
        assert_eq!(w_chmurze("s/a.sav").unwrap(), b"");
        assert_eq!(fs::read(d.join("b.sav")).unwrap(), b"zdalny");
        assert_eq!(r.wyslane.len(), 0);

        // konflikt: nowszy wygrywa, starszy zostaje obok; tryb jednostronny nie wysyła
        zapisz("b.sav", b"lokalny2", 8000);
        do_chmury("s/b.sav", b"zdalny2", 7000);
        let r = synchronizuj_z(&c, &mut stan, &lok, Tryb::TylkoPobierz, false).await.unwrap();
        assert_eq!((r.wyslane.len(), r.konflikty.len()), (0, 1));
        assert_eq!(w_chmurze("s/b.sav").unwrap(), b"zdalny2");
        synchronizuj_z(&c, &mut stan, &lok, Tryb::Obie, false).await.unwrap();
        assert_eq!(w_chmurze("s/b.sav").unwrap(), b"lokalny2");
        let kopie: Vec<_> = fs::read_dir(&d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".og-konflikt-chmura")).collect();
        assert_eq!(fs::read(kopie[0].path()).unwrap(), b"zdalny2");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn znacznik_usuniecia() {
        let o = |h: &str| Obiekt { name: "saves/a".into(), hash: h.into(), last_modified: String::new() };
        assert!(usuniety(&o(PUSTY_GALAXY)));
        assert!(usuniety(&o(&format!("{:x}", md5::compute(spakuj(b"").unwrap())))));
        assert!(!usuniety(&o("9b70a4abebf1ce7d90a91552471e7548")));
    }

    #[test]
    fn nazwy_bez_wielkosci_liter() {
        let z = ["saves/Save1.dat".to_string(), "b.sav".to_string()];
        let l = vec![("SAVES/SAVE1.DAT".to_string(), PathBuf::from("/x/1")), ("b.sav".into(), "/x/2".into()), ("B.SAV".into(), "/x/3".into())];
        let m = dopasuj_nazwy(l, z.iter());
        assert_eq!(m["saves/Save1.dat"], PathBuf::from("/x/1"));
        assert_eq!(m["b.sav"], PathBuf::from("/x/2"));
        assert_eq!(m["B.SAV"], PathBuf::from("/x/3"));
    }

    #[test]
    fn plik_z_chmury_zostaje_w_katalogu() {
        let d = std::env::temp_dir().join(format!("og-chmura-{}", std::process::id()));
        fs::create_dir_all(d.join("Saves")).unwrap();
        assert_eq!(cel_pobrania(&d, "saves/a.sav").unwrap(), d.join("Saves/a.sav"));
        assert_eq!(cel_pobrania(&d, "/etc/passwd").unwrap(), d.join("etc/passwd"));
        assert!(cel_pobrania(&d, "../../x").is_err());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn wzory() {
        let g = Path::new("/gry/EoB");
        assert_eq!(rozwin("<?INSTALL?>/cloud_saves", g, None), Some(g.join("cloud_saves")));
        assert_eq!(rozwin("<?SAVED_GAMES?>/X", g, None), None);
        assert_eq!(sciezka_url("saves/A B.SAV"), "saves/A%20B.SAV");
    }
}
