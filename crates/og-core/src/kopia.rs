//! Kopia zapasowa instalatorów offline gier z biblioteki – na wypadek, gdyby GOG przestał działać.
//!
//! Dla każdej gry katalog `<katalog kopii>/<Tytuł>/` zawiera oficjalne instalatory offline wybranych
//! systemów (ten sam układ co instalatory pobierane z okna instalacji), posiadane DLC w `DLC/<Tytuł DLC>/`,
//! dodatki (podręczniki, muzyka, grafiki) w `Extras/` oraz opis kopii `kopia.json`: wersje i sumy MD5
//! plików. Na tej podstawie stan kopii (brak / niepełna / nieaktualna / aktualna) da się ocenić bez sieci
//! co do zawartości, a z planem z API GOG – także co do aktualności.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Klient;
use crate::instalacja::{Postep, md5_pliku, nazwa_katalogu, pobierz_z_downlinku};

pub const PLIK_OPISU: &str = "kopia.json";
const API: &str = "https://api.gog.com";

/// Ustawienia kopii (z [`crate::sciezki::UstawieniaOgolne`]).
#[derive(Clone, Debug)]
pub struct UstawieniaKopii {
    pub katalog: PathBuf,
    /// windows | linux | osx
    pub systemy: Vec<String>,
    /// preferowany język instalatorów (kod GOG)
    pub jezyk: String,
    pub dlc: bool,
    pub dodatki: bool,
}

impl UstawieniaKopii {
    pub fn z_ustawien() -> Result<Self> {
        let u = crate::sciezki::UstawieniaOgolne::wczytaj();
        Ok(Self {
            katalog: u.kopia_katalog().context("brak katalogu kopii")?,
            systemy: u.kopia_systemy(),
            jezyk: u.kopia_jezyk(),
            dlc: u.kopia_dlc(),
            dodatki: u.kopia_dodatki(),
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlikKopii {
    /// ścieżka względem katalogu gry
    pub sciezka: String,
    pub rozmiar: u64,
    pub md5: Option<String>,
}

/// Jeden element kopii: instalator danego systemu, instalator DLC albo dodatek.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ElementKopii {
    /// "instalator" | "dlc" | "dodatek"
    pub rodzaj: String,
    pub produkt: String,
    pub nazwa: String,
    pub system: String,
    pub jezyk: String,
    pub wersja: String,
    pub pliki: Vec<PlikKopii>,
}

impl ElementKopii {
    fn klucz(&self) -> (String, String, String, String) {
        klucz(&self.rodzaj, &self.produkt, &self.system, if self.rodzaj == "dodatek" { &self.nazwa } else { "" })
    }
}

fn klucz(rodzaj: &str, produkt: &str, system: &str, nazwa: &str) -> (String, String, String, String) {
    (rodzaj.into(), produkt.into(), system.into(), nazwa.into())
}

/// Opis kopii gry (`kopia.json`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OpisKopii {
    pub id: String,
    pub tytul: String,
    /// czas ostatniej zmiany (RFC 3339)
    pub data: String,
    pub elementy: Vec<ElementKopii>,
}

impl OpisKopii {
    pub fn rozmiar(&self) -> u64 {
        self.elementy.iter().flat_map(|e| &e.pliki).map(|p| p.rozmiar).sum()
    }
    pub fn systemy(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for e in self.elementy.iter().filter(|e| e.rodzaj == "instalator") {
            if !v.contains(&e.system) {
                v.push(e.system.clone());
            }
        }
        v
    }
}

/// Co powinno być w kopii według API GOG.
#[derive(Clone, Debug)]
pub struct ElementPlanu {
    pub rodzaj: String,
    pub produkt: String,
    pub nazwa: String,
    pub system: String,
    pub jezyk: String,
    pub wersja: String,
    pub rozmiar: u64,
    pub downlinki: Vec<String>,
    /// podkatalog względem katalogu gry ("" | "DLC/<tytuł>" | "Extras")
    pub podkatalog: String,
}

impl ElementPlanu {
    fn klucz(&self) -> (String, String, String, String) {
        klucz(&self.rodzaj, &self.produkt, &self.system, if self.rodzaj == "dodatek" { &self.nazwa } else { "" })
    }
}

#[derive(Clone, Debug)]
pub struct PlanKopii {
    pub id: String,
    pub tytul: String,
    pub elementy: Vec<ElementPlanu>,
}

impl PlanKopii {
    pub fn rozmiar(&self) -> u64 {
        self.elementy.iter().map(|e| e.rozmiar).sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StanKopii {
    /// nie ma nic w kopii
    Brak,
    /// część elementów jest (np. tylko jeden system albo przerwane pobieranie)
    Niepelna,
    /// GOG ma nowszą wersję któregoś instalatora
    Nieaktualna,
    Aktualna,
    /// gra nie ma instalatorów offline dla wybranych systemów
    NiedostepnaOffline,
}

/// Katalog kopii gry.
/// Dwie gry o tym samym tytule (oryginał i remaster) nie mogą dzielić katalogu – druga dostaje id w nazwie.
pub fn katalog_gry(ust: &UstawieniaKopii, id: &str, tytul: &str) -> PathBuf {
    let k = ust.katalog.join(nazwa_katalogu(tytul));
    if wczytaj_opis(&k).is_some_and(|o| o.id != id) { ust.katalog.join(format!("{} ({id})", nazwa_katalogu(tytul))) } else { k }
}

/// Ścieżka pliku z opisu kopii; `None`, gdy (uszkodzony albo podrobiony) opis wskazuje poza katalog gry.
fn plik_kopii(katalog_gry: &Path, p: &PlikKopii) -> Option<PathBuf> {
    crate::instalacja::sciezka_wzgledna(&p.sciezka).ok().map(|s| katalog_gry.join(s))
}

/// Wczytuje opis kopii z katalogu gry.
pub fn wczytaj_opis(katalog_gry: &Path) -> Option<OpisKopii> {
    serde_json::from_slice(&fs::read(katalog_gry.join(PLIK_OPISU)).ok()?).ok()
}

fn zapisz_opis(katalog_gry: &Path, opis: &OpisKopii) -> Result<()> {
    fs::create_dir_all(katalog_gry)?;
    crate::sciezki::zapisz_atomowo(&katalog_gry.join(PLIK_OPISU), &serde_json::to_vec_pretty(opis)?)
}

/// Wszystkie kopie w katalogu kopii: id produktu → (katalog gry, opis).
pub fn skanuj(katalog: &Path) -> HashMap<String, (PathBuf, OpisKopii)> {
    let mut m = HashMap::new();
    for e in fs::read_dir(katalog).into_iter().flatten().flatten() {
        let p = e.path();
        if let Some(o) = wczytaj_opis(&p) {
            m.insert(o.id.clone(), (p, o));
        }
    }
    m
}

fn system_api(s: &str) -> &str {
    if s == "osx" { "mac" } else { s }
}

fn system_nasz(s: &str) -> String {
    if s == "mac" { "osx".into() } else { s.into() }
}

/// Instalatory z `downloads.installers` dla wybranych systemów, w preferowanym języku
/// (inaczej angielskim, inaczej pierwszym dostępnym).
fn instalatory(v: &Value, produkt: &str, rodzaj: &str, podkatalog: &str, ust: &UstawieniaKopii) -> Vec<ElementPlanu> {
    let lista = v["downloads"]["installers"].as_array().cloned().unwrap_or_default();
    let mut wynik = Vec::new();
    for s in &ust.systemy {
        let sa = system_api(s);
        let ze_systemu: Vec<&Value> = lista.iter().filter(|i| i["os"].as_str() == Some(sa)).collect();
        let jez = |j: &str| ze_systemu.iter().find(|i| i["language"].as_str() == Some(j)).copied();
        let Some(i) = jez(&ust.jezyk).or_else(|| jez("en")).or_else(|| ze_systemu.first().copied()) else { continue };
        wynik.push(ElementPlanu {
            rodzaj: rodzaj.into(),
            produkt: produkt.into(),
            nazwa: i["name"].as_str().unwrap_or_default().into(),
            system: system_nasz(sa),
            jezyk: i["language"].as_str().unwrap_or_default().into(),
            wersja: i["version"].as_str().unwrap_or_default().into(),
            rozmiar: i["total_size"].as_u64().unwrap_or(0),
            downlinki: i["files"].as_array().into_iter().flatten().filter_map(|f| f["downlink"].as_str().map(String::from)).collect(),
            podkatalog: podkatalog.into(),
        });
    }
    wynik
}

/// Plan kopii gry z API GOG. `posiadane` – id posiadanych produktów (dla DLC).
pub async fn plan(k: &Klient, id: &str, ust: &UstawieniaKopii, posiadane: &HashSet<String>) -> Result<PlanKopii> {
    let v: Value = k.get_json(&format!("{API}/products/{id}?expand=downloads,expanded_dlcs")).await?;
    let tytul = v["title"].as_str().unwrap_or(id).to_string();
    let mut elementy = instalatory(&v, id, "instalator", "", ust);
    if ust.dlc {
        for d in v["expanded_dlcs"].as_array().into_iter().flatten() {
            let did = d["id"].as_u64().map(|n| n.to_string()).unwrap_or_default();
            if did.is_empty() || !posiadane.contains(&did) {
                continue;
            }
            let dt = d["title"].as_str().unwrap_or(&did).to_string();
            elementy.extend(instalatory(d, &did, "dlc", &format!("DLC/{}", nazwa_katalogu(&dt)), ust));
        }
    }
    if ust.dodatki {
        for b in v["downloads"]["bonus_content"].as_array().into_iter().flatten() {
            elementy.push(ElementPlanu {
                rodzaj: "dodatek".into(),
                produkt: id.into(),
                nazwa: b["name"].as_str().unwrap_or_default().into(),
                system: String::new(),
                jezyk: String::new(),
                wersja: b["total_size"].as_u64().unwrap_or(0).to_string(),
                rozmiar: b["total_size"].as_u64().unwrap_or(0),
                downlinki: b["files"].as_array().into_iter().flatten().filter_map(|f| f["downlink"].as_str().map(String::from)).collect(),
                podkatalog: "Extras".into(),
            });
        }
    }
    Ok(PlanKopii { id: id.into(), tytul, elementy })
}

/// Czy element z opisu jest kompletny na dysku (pliki istnieją i mają zapisany rozmiar).
fn kompletny(katalog_gry: &Path, e: &ElementKopii) -> bool {
    !e.pliki.is_empty() && e.pliki.iter().all(|p| plik_kopii(katalog_gry, p).and_then(|s| fs::metadata(s).ok()).is_some_and(|m| m.len() == p.rozmiar))
}

/// Ocena kopii względem planu; zwraca stan i liczbę bajtów do pobrania.
pub fn ocen(katalog_gry: &Path, opis: Option<&OpisKopii>, plan: &PlanKopii) -> (StanKopii, u64) {
    if plan.elementy.iter().all(|e| e.rodzaj == "dodatek") {
        return (StanKopii::NiedostepnaOffline, 0);
    }
    let mapa: HashMap<_, &ElementKopii> = opis.map(|o| o.elementy.iter().map(|e| (e.klucz(), e)).collect()).unwrap_or_default();
    let (mut ok, mut stare, mut brak, mut do_pobrania) = (0, 0, 0, 0u64);
    for e in &plan.elementy {
        match mapa.get(&e.klucz()) {
            // zmiana języka kopii: instalator w poprzednim języku nie wystarcza
            Some(m) if m.jezyk != e.jezyk => {
                brak += 1;
                do_pobrania += e.rozmiar;
            }
            Some(m) if m.wersja == e.wersja && kompletny(katalog_gry, m) => ok += 1,
            Some(m) if m.wersja != e.wersja && kompletny(katalog_gry, m) => {
                stare += 1;
                do_pobrania += e.rozmiar;
            }
            _ => {
                brak += 1;
                do_pobrania += e.rozmiar;
            }
        }
    }
    let stan = if stare > 0 {
        StanKopii::Nieaktualna
    } else if brak == 0 {
        StanKopii::Aktualna
    } else if ok == 0 {
        StanKopii::Brak
    } else {
        StanKopii::Niepelna
    };
    (stan, do_pobrania)
}

/// Ocena bez sieci: na podstawie samego opisu (czy wszystkie zapisane pliki są na dysku).
pub fn ocen_bez_sieci(katalog_gry: &Path, opis: Option<&OpisKopii>) -> Option<StanKopii> {
    let o = opis?;
    if o.elementy.is_empty() {
        return Some(StanKopii::Brak);
    }
    Some(if o.elementy.iter().all(|e| kompletny(katalog_gry, e)) { StanKopii::Aktualna } else { StanKopii::Niepelna })
}

/// Tworzy albo uzupełnia kopię gry według planu. Elementy aktualne zostają, brakujące i nieaktualne są
/// pobierane (z kontrolą MD5); pliki starszych wersji z poprzedniego opisu są usuwane dopiero po
/// pobraniu i sprawdzeniu nowych. Pliki spoza opisu nie są ruszane.
/// `element` – wywoływane przed każdym pobieranym elementem (nazwa, rozmiar).
pub async fn wykonaj(k: &Klient, plan: &PlanKopii, ust: &UstawieniaKopii, postep: Postep, mut element: impl FnMut(&ElementPlanu)) -> Result<OpisKopii> {
    let kat = katalog_gry(ust, &plan.id, &plan.tytul);
    fs::create_dir_all(&kat)?;
    let stary = wczytaj_opis(&kat).unwrap_or_default();
    let stare: HashMap<_, &ElementKopii> = stary.elementy.iter().map(|e| (e.klucz(), e)).collect();
    let mut nowe: Vec<ElementKopii> = Vec::new();
    let mut zrobione: HashSet<_> = HashSet::new();
    for e in &plan.elementy {
        if let Some(m) = stare.get(&e.klucz()).filter(|m| m.wersja == e.wersja && m.jezyk == e.jezyk && kompletny(&kat, m)) {
            nowe.push((*m).clone());
            zrobione.insert(e.klucz());
            continue;
        }
        element(e);
        let pod = kat.join(&e.podkatalog);
        let mut pliki = Vec::new();
        for (i, d) in e.downlinki.iter().enumerate() {
            let p = pobierz_z_downlinku(k, d, &pod, &format!("{}-{}-{i}", e.produkt, e.system), &postep).await?;
            let wzgl = p.sciezka.strip_prefix(&kat).unwrap_or(&p.sciezka).to_string_lossy().to_string();
            pliki.push(PlikKopii { rozmiar: fs::metadata(&p.sciezka)?.len(), md5: p.md5, sciezka: wzgl });
        }
        nowe.push(ElementKopii {
            rodzaj: e.rodzaj.clone(),
            produkt: e.produkt.clone(),
            nazwa: e.nazwa.clone(),
            system: e.system.clone(),
            jezyk: e.jezyk.clone(),
            wersja: e.wersja.clone(),
            pliki,
        });
        zrobione.insert(e.klucz());
        // zapis postępu: nowe elementy + stare jeszcze nieprzetworzone
        let mut czesciowy = nowe.clone();
        czesciowy.extend(stary.elementy.iter().filter(|s| !zrobione.contains(&s.klucz())).cloned());
        zapisz_opis(&kat, &OpisKopii { id: plan.id.clone(), tytul: plan.tytul.clone(), data: teraz(), elementy: czesciowy })?;
    }
    // stare pliki, których nie ma w nowym opisie (poprzednie wersje, odznaczone systemy)
    let w_nowym: HashSet<&str> = nowe.iter().flat_map(|e| &e.pliki).map(|p| p.sciezka.as_str()).collect();
    let usun: Vec<&PlikKopii> = stary.elementy.iter().flat_map(|e| &e.pliki).filter(|p| !w_nowym.contains(p.sciezka.as_str())).collect();
    // odznaczone systemy/DLC/dodatki zostają – usuwamy tylko pliki elementów, które mają nowszą wersję
    let nowsze: HashSet<_> = nowe.iter().map(|e| e.klucz()).collect();
    let mut zachowane: Vec<ElementKopii> = stary.elementy.iter().filter(|s| !nowsze.contains(&s.klucz())).cloned().collect();
    let zachowane_pliki: HashSet<String> = zachowane.iter().flat_map(|e| &e.pliki).map(|p| p.sciezka.clone()).collect();
    for p in usun {
        if !zachowane_pliki.contains(&p.sciezka) && let Some(s) = plik_kopii(&kat, p) {
            let _ = fs::remove_file(s);
        }
    }
    nowe.append(&mut zachowane);
    let opis = OpisKopii { id: plan.id.clone(), tytul: plan.tytul.clone(), data: teraz(), elementy: nowe };
    zapisz_opis(&kat, &opis)?;
    Ok(opis)
}

/// Wynik weryfikacji pliku kopii.
#[derive(Clone, Debug)]
pub struct WynikPliku {
    pub sciezka: String,
    pub ok: bool,
    pub powod: String,
}

/// Sprawdza pliki kopii gry: obecność, rozmiar i MD5 (gdy znane). Wolne – liczy sumy całych plików.
pub fn weryfikuj(katalog_gry: &Path, mut postep: impl FnMut(&str)) -> Result<Vec<WynikPliku>> {
    let opis = wczytaj_opis(katalog_gry).context("brak opisu kopii")?;
    let mut w = Vec::new();
    for p in opis.elementy.iter().flat_map(|e| &e.pliki) {
        postep(&p.sciezka);
        let Some(sciezka) = plik_kopii(katalog_gry, p) else {
            w.push(WynikPliku { sciezka: p.sciezka.clone(), ok: false, powod: "niedozwolona ścieżka w opisie kopii".into() });
            continue;
        };
        let (ok, powod) = match fs::metadata(&sciezka) {
            Err(_) => (false, "brak pliku".to_string()),
            Ok(m) if m.len() != p.rozmiar => (false, format!("rozmiar {} zamiast {}", m.len(), p.rozmiar)),
            Ok(_) => match &p.md5 {
                Some(m) => match md5_pliku(&sciezka) {
                    Ok(x) if &x == m => (true, String::new()),
                    Ok(x) => (false, format!("MD5 {x} zamiast {m}")),
                    Err(e) => (false, format!("{e:#}")),
                },
                None => (true, String::new()),
            },
        };
        w.push(WynikPliku { sciezka: p.sciezka.clone(), ok, powod });
    }
    Ok(w)
}

fn teraz() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

#[cfg(test)]
mod testy {
    use super::*;

    fn element(rodzaj: &str, system: &str, wersja: &str, plik: &str, rozmiar: u64) -> ElementKopii {
        ElementKopii {
            rodzaj: rodzaj.into(),
            produkt: "1".into(),
            nazwa: "x".into(),
            system: system.into(),
            jezyk: "en".into(),
            wersja: wersja.into(),
            pliki: vec![PlikKopii { sciezka: plik.into(), rozmiar, md5: None }],
        }
    }

    fn plan(wersja: &str) -> PlanKopii {
        PlanKopii {
            id: "1".into(),
            tytul: "Gra".into(),
            elementy: vec![ElementPlanu {
                rodzaj: "instalator".into(),
                produkt: "1".into(),
                nazwa: "x".into(),
                system: "windows".into(),
                jezyk: "en".into(),
                wersja: wersja.into(),
                rozmiar: 3,
                downlinki: vec![],
                podkatalog: String::new(),
            }],
        }
    }

    #[test]
    fn ocena_kopii() {
        let d = std::env::temp_dir().join(format!("og-kopia-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("setup.exe"), b"abc").unwrap();
        let opis = OpisKopii { id: "1".into(), tytul: "Gra".into(), data: String::new(), elementy: vec![element("instalator", "windows", "1.0", "setup.exe", 3)] };
        assert_eq!(ocen(&d, None, &plan("1.0")).0, StanKopii::Brak);
        assert_eq!(ocen(&d, Some(&opis), &plan("1.0")), (StanKopii::Aktualna, 0));
        assert_eq!(ocen(&d, Some(&opis), &plan("1.1")), (StanKopii::Nieaktualna, 3));
        assert_eq!(ocen_bez_sieci(&d, Some(&opis)), Some(StanKopii::Aktualna));
        fs::remove_file(d.join("setup.exe")).unwrap();
        assert_eq!(ocen(&d, Some(&opis), &plan("1.0")).0, StanKopii::Brak);
        assert_eq!(ocen_bez_sieci(&d, Some(&opis)), Some(StanKopii::Niepelna));
        let _ = fs::remove_dir_all(&d);

        let mut inny = opis.clone();
        inny.elementy[0].jezyk = "de".into();
        assert_eq!(ocen(&d, Some(&inny), &plan("1.0")).0, StanKopii::Brak);
        assert!(plik_kopii(&d, &PlikKopii { sciezka: "../x".into(), rozmiar: 0, md5: None }).is_none());
    }
}
