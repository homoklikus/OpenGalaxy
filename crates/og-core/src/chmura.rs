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

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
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
    fs::create_dir_all(p.parent().unwrap())?;
    fs::write(p, serde_json::to_vec_pretty(s)?)?;
    Ok(())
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
    token: String,
    baza: String,
}

impl Chmura {
    pub async fn polacz(k: &Klient, client_id: &str, client_secret: &str) -> Result<Self> {
        let t = k.tokeny().await?;
        let url = format!(
            "{}/token?client_id={client_id}&client_secret={client_secret}&grant_type=refresh_token&refresh_token={}&without_new_session=1",
            stale::AUTH,
            t.refresh_token
        );
        let r = k.http().get(&url).send().await.context("token gry")?;
        if !r.status().is_success() {
            bail!("token gry: HTTP {}", r.status());
        }
        let v: Value = r.json().await?;
        let token = v["access_token"].as_str().context("token gry: brak access_token")?.to_string();
        Ok(Self { http: k.http().clone(), token, baza: format!("{CLOUDSTORAGE}/{}/{client_id}", t.user_id) })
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
            .http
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
            if p.is_dir() {
                stos.push(p);
            } else if p.is_file() && !p.to_string_lossy().contains(".og-konflikt-") {
                if let Ok(rel) = p.strip_prefix(katalog) {
                    v.push((rel.to_string_lossy().replace('\\', "/"), p));
                }
            }
        }
    }
    v
}

/// Synchronizuje lokalizacje gry. `sucho` – tylko raport, bez zmian.
pub async fn synchronizuj(c: &Chmura, id: &str, lokalizacje: &[Lokalizacja], tryb: Tryb, sucho: bool) -> Result<Raport> {
    let mut raport = Raport::default();
    let zdalne = c.lista().await?;
    let mut stan = wczytaj_stan(id);
    let mut zmiana_stanu = false;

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
        let lokalne: BTreeMap<String, PathBuf> = pliki_lokalne(katalog).into_iter().collect();
        let wszystkie: BTreeSet<&String> = zdalne_lok.keys().chain(lokalne.keys()).collect();
        let mut najnowszy_wyslany = 0i64;

        for rel in wszystkie {
            let klucz = format!("{przedrostek}{rel}");
            let st = stan.get(&klucz).cloned();
            let lok_p = lokalne.get(rel);
            let zd = zdalne_lok.get(rel);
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
                        zmiana_stanu = true;
                        najnowszy_wyslany = najnowszy_wyslany.max(t);
                    }
                    raport.wyslane.push(klucz);
                }
                Akcja::Pobierz => {
                    let o = zd.unwrap();
                    if !sucho {
                        let (tresc, czas) = c.pobierz(&o.name).await?;
                        let cel = katalog.join(rel);
                        fs::create_dir_all(cel.parent().unwrap())?;
                        let tmp = cel.with_file_name(format!("{}.og-part", cel.file_name().unwrap().to_string_lossy()));
                        fs::write(&tmp, &tresc)?;
                        if let Some(t) = czas.or_else(|| czas_iso(&o.last_modified)) {
                            ustaw_mtime(&tmp, t);
                        }
                        fs::rename(&tmp, &cel)?;
                        stan.insert(klucz.clone(), StanPliku { hash: o.hash.clone(), mtime: mtime(&cel).unwrap_or(0) });
                        zmiana_stanu = true;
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
                        zmiana_stanu = true;
                        raport.bez_zmian += 1;
                        continue;
                    }
                    let t_zd = czas.or_else(|| czas_iso(&o.last_modified)).unwrap_or(0);
                    let kopia = |p: &Path, kto: &str| {
                        p.with_file_name(format!("{}.og-konflikt-{kto}-{}", p.file_name().unwrap().to_string_lossy(), teraz()))
                    };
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
                    zmiana_stanu = true;
                    raport.konflikty.push(klucz);
                }
            }
        }
        if najnowszy_wyslany > 0 {
            c.oznacz_lokalizacje(&lok.nazwa, najnowszy_wyslany).await?;
        }
    }
    if zmiana_stanu {
        zapisz_stan(id, &stan)?;
    }
    Ok(raport)
}

fn teraz() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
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

    #[test]
    fn wzory() {
        let g = Path::new("/gry/EoB");
        assert_eq!(rozwin("<?INSTALL?>/cloud_saves", g, None), Some(g.join("cloud_saves")));
        assert_eq!(rozwin("<?SAVED_GAMES?>/X", g, None), None);
        assert_eq!(sciezka_url("saves/A B.SAV"), "saves/A%20B.SAV");
    }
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
    let drive_c = [pref.join("pfx/drive_c"), pref.join("drive_c")].into_iter().find(|p| p.is_dir());
    let lok = wzory
        .into_iter()
        .map(|(nazwa, wzor)| {
            let katalog = rozwin(&wzor, &gra.katalog, drive_c.as_deref());
            Lokalizacja { nazwa, wzor, katalog }
        })
        .collect();
    Ok((Chmura::polacz(k, &cid, &sekret).await?, lok))
}
