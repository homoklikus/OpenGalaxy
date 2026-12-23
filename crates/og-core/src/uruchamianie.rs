//! Uruchamianie zainstalowanych gier.
//!
//! - wersja linuksowa (instalator MojoSetup): `start.sh` w katalogu gry;
//! - wersja Windows (content-system): główne zadanie `playTasks` z `goggame-{id}.info`,
//!   uruchamiane przez Wine, Protona albo umu-run – podobnie jak w Lutrisie:
//!   każda gra ma własny prefiks, runner wybierany per gra, opcjonalnie gamemode i MangoHud.
//!
//! Runnery są wykrywane w typowych miejscach: systemowe `wine`, runnery Lutrisa
//! (`~/.local/share/lutris/runners/wine`), narzędzia zgodności Steama (`compatibilitytools.d`,
//! `steamapps/common/Proton*`, także Steam z Flatpaka) i `umu-run`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::instalacja::{PLIK_ZNACZNIKA, ZnacznikInstalacji};
use crate::sciezki;

// ---------------------------------------------------------------- rejestr zainstalowanych

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Zainstalowana {
    pub katalog: PathBuf,
    pub znacznik: ZnacznikInstalacji,
}

fn plik_rejestru() -> Result<PathBuf> {
    Ok(sciezki::konfiguracja()?.join("zainstalowane.json"))
}

fn wczytaj_rejestr() -> BTreeMap<String, PathBuf> {
    plik_rejestru().map(|p| sciezki::wczytaj_json(&p)).unwrap_or_default()
}

fn zapisz_rejestr(r: &BTreeMap<String, PathBuf>) -> Result<()> {
    sciezki::zapisz_atomowo(&plik_rejestru()?, &serde_json::to_vec_pretty(r)?)
}

fn ten_sam(a: &Path, b: &Path) -> bool {
    fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf()) == fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf())
}

/// Dopisuje grę do rejestru (wołane po instalacji); klucz `{id}:{system}`, bo gra może być w kilku wersjach.
/// Gdy pod tym kluczem jest już inna, nadal istniejąca instalacja (np. druga kopia w innym katalogu),
/// zostaje pod kluczem `{id}:{system}:{n}` – nie znika z listy zainstalowanych.
pub fn zarejestruj(id: &str, system: &str, katalog: &Path) -> Result<()> {
    let _b = sciezki::blokada("rejestr")?;
    let mut r = wczytaj_rejestr();
    let klucz = format!("{id}:{system}");
    // ten sam katalog pod innym kluczem – usuwamy duplikat
    r.retain(|k, v| k == &klucz || !ten_sam(v, katalog));
    if let Some(stary) = r.get(&klucz).cloned()
        && !ten_sam(&stary, katalog) && wczytaj_znacznik(&stary).is_some() {
            let wolny = (2..).map(|n| format!("{klucz}:{n}")).find(|k| !r.contains_key(k)).unwrap();
            r.insert(wolny, stary);
        }
    r.insert(klucz, katalog.to_path_buf());
    zapisz_rejestr(&r)
}

/// Usuwa z rejestru instalację z danego katalogu (po odinstalowaniu); inne kopie tej gry zostają.
pub fn wyrejestruj(katalog: &Path) -> Result<()> {
    let _b = sciezki::blokada("rejestr")?;
    let mut r = wczytaj_rejestr();
    r.retain(|_, v| !ten_sam(v, katalog));
    zapisz_rejestr(&r)
}

pub(crate) fn wczytaj_znacznik(katalog: &Path) -> Option<ZnacznikInstalacji> {
    serde_json::from_slice(&fs::read(katalog.join(PLIK_ZNACZNIKA)).ok()?).ok()
}

/// Zainstalowane gry: z rejestru oraz z podkatalogów domyślnej biblioteki (`~/Games/OpenGalaxy`).
pub fn zainstalowane() -> Vec<Zainstalowana> {
    let mut katalogi: Vec<PathBuf> = wczytaj_rejestr().into_values().collect();
    if let Ok(baza) = crate::instalacja::katalog_domyslny()
        && let Ok(rd) = fs::read_dir(baza) {
            katalogi.extend(rd.flatten().map(|e| e.path()));
        }
    let mut wynik: BTreeMap<PathBuf, Zainstalowana> = BTreeMap::new();
    for k in katalogi {
        let kan = fs::canonicalize(&k).unwrap_or(k);
        if let Some(z) = wczytaj_znacznik(&kan) {
            wynik.insert(kan.clone(), Zainstalowana { katalog: kan, znacznik: z });
        }
    }
    let mut v: Vec<_> = wynik.into_values().collect();
    v.sort_by_key(|a| a.znacznik.tytul.to_lowercase());
    v
}

/// Gra po id, kluczu `gog_…` albo fragmencie tytułu – bez sieci. Gdy jest w kilku wersjach,
/// `system` wybiera jedną; bez niego wygrywa linux, potem windows.
pub fn znajdz(gra: &str, system: Option<&str>) -> Result<Zainstalowana> {
    let g = gra.trim();
    let id = g.strip_prefix("gog_").unwrap_or(g);
    let wszystkie: Vec<_> = zainstalowane().into_iter().filter(|z| system.is_none_or(|s| z.znacznik.system == s)).collect();
    let mut traf: Vec<_> = wszystkie.iter().filter(|z| z.znacznik.product_id == id).collect();
    if traf.is_empty() {
        let tytul: Vec<_> = wszystkie.iter().filter(|z| z.znacznik.tytul.to_lowercase().contains(&g.to_lowercase())).collect();
        let najkrotszy = tytul.iter().map(|z| z.znacznik.tytul.len()).min();
        traf = tytul.into_iter().filter(|z| Some(z.znacznik.tytul.len()) == najkrotszy).collect();
    }
    let priorytet = |s: &str| match s {
        "linux" => 0,
        "windows" => 1,
        _ => 2,
    };
    traf.sort_by_key(|z| priorytet(&z.znacznik.system));
    match traf.first() {
        Some(z) => Ok((*z).clone()),
        None => bail!(
            "brak zainstalowanej gry pasującej do „{g}”{} (zob. `og zainstalowane`)",
            system.map(|s| format!(" w wersji {s}")).unwrap_or_default()
        ),
    }
}

/// Jak [`znajdz`], ale bez zgadywania – do operacji, których nie da się cofnąć. Błąd wymienia pasujące instalacje.
pub fn znajdz_jednoznacznie(gra: &str, system: Option<&str>) -> Result<Zainstalowana> {
    let g = gra.trim();
    let id = g.strip_prefix("gog_").unwrap_or(g);
    let w: Vec<_> = zainstalowane().into_iter().filter(|z| system.is_none_or(|s| z.znacznik.system == s)).collect();
    let tytul = g.to_lowercase();
    // od najdokładniejszego dopasowania: id, cały tytuł, fragment tytułu
    let testy: [&dyn Fn(&Zainstalowana) -> bool; 3] = [
        &|z| z.znacznik.product_id == id,
        &|z| z.znacznik.tytul.to_lowercase() == tytul,
        &|z| !tytul.is_empty() && z.znacznik.tytul.to_lowercase().contains(&tytul),
    ];
    let traf = testy.iter().map(|t| w.iter().filter(|z| t(z)).collect::<Vec<_>>()).find(|v| !v.is_empty()).unwrap_or_default();
    match traf[..] {
        [z] => Ok(z.clone()),
        [] => bail!("brak zainstalowanej gry pasującej do „{g}” (zob. `og zainstalowane`)"),
        _ => bail!(
            "„{g}” pasuje do kilku instalacji – podaj id i --system:\n{}",
            traf.iter().map(|z| format!("  {} {} – {} ({})", z.znacznik.product_id, z.znacznik.system, z.znacznik.tytul, z.katalog.display())).collect::<Vec<_>>().join("\n")
        ),
    }
}

// ---------------------------------------------------------------- runnery

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rodzaj {
    Wine,
    Proton,
    Umu,
}

#[derive(Clone, Debug, Serialize)]
pub struct Runner {
    /// Nazwa do wyboru w `--runner` (np. `GE-Proton11-15-x86_64`, `wine-systemowe`).
    pub nazwa: String,
    pub rodzaj: Rodzaj,
    /// Plik wykonywalny: `bin/wine`, skrypt `proton` albo `umu-run`.
    pub plik: PathBuf,
    /// Skąd pochodzi: system, lutris, steam, steam-flatpak.
    pub zrodlo: &'static str,
}

fn dom() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn w_sciezce(nazwa: &str) -> Option<PathBuf> {
    std::env::var_os("PATH")?
        .to_str()?
        .split(':')
        .map(|d| Path::new(d).join(nazwa))
        .find(|p| p.is_file())
}

/// Klucz do sortowania „naturalnego”: GE-Proton11-15 > GE-Proton11-7.
fn klucz_wersji(s: &str) -> Vec<u64> {
    // architektura w nazwie (x86_64, amd64) to nie wersja
    let s = s.replace("x86_64", "").replace("amd64", "");
    let mut v = Vec::new();
    let mut n: Option<u64> = None;
    for c in s.chars() {
        match c.to_digit(10) {
            Some(d) => n = Some(n.unwrap_or(0).saturating_mul(10).saturating_add(d as u64)),
            None => {
                if let Some(x) = n.take() {
                    v.push(x)
                }
            }
        }
    }
    v.extend(n);
    v
}

fn runner_z_katalogu(d: &Path, zrodlo: &'static str) -> Option<Runner> {
    let nazwa = d.file_name()?.to_string_lossy().to_string();
    if d.join("proton").is_file() {
        return Some(Runner { nazwa, rodzaj: Rodzaj::Proton, plik: d.join("proton"), zrodlo });
    }
    if d.join("bin/wine").is_file() {
        return Some(Runner { nazwa, rodzaj: Rodzaj::Wine, plik: d.join("bin/wine"), zrodlo });
    }
    None
}

/// Wszystkie wykryte runnery; w każdej grupie od najnowszego.
pub fn wykryj_runnery() -> Vec<Runner> {
    let h = dom();
    let mut v = Vec::new();
    if let Some(w) = w_sciezce("wine") {
        v.push(Runner { nazwa: "wine-systemowe".into(), rodzaj: Rodzaj::Wine, plik: w, zrodlo: "system" });
    }
    if let Some(u) = w_sciezce("umu-run") {
        v.push(Runner { nazwa: "umu".into(), rodzaj: Rodzaj::Umu, plik: u, zrodlo: "system" });
    }
    let miejsca: [(PathBuf, &'static str, bool); 6] = [
        (h.join(".local/share/lutris/runners/wine"), "lutris", false),
        (h.join(".local/share/Steam/compatibilitytools.d"), "steam", false),
        (h.join(".steam/root/compatibilitytools.d"), "steam", false),
        (h.join(".local/share/Steam/steamapps/common"), "steam", true),
        (h.join(".var/app/com.valvesoftware.Steam/data/Steam/compatibilitytools.d"), "steam-flatpak", false),
        (h.join(".var/app/com.valvesoftware.Steam/data/Steam/steamapps/common"), "steam-flatpak", true),
    ];
    let mut widziane = std::collections::HashSet::new();
    for (katalog, zrodlo, tylko_proton) in miejsca {
        let Ok(rd) = fs::read_dir(&katalog) else { continue };
        let mut grupa: Vec<Runner> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| !tylko_proton || p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("Proton")))
            .filter_map(|p| runner_z_katalogu(&p, zrodlo))
            .filter(|r| widziane.insert(fs::canonicalize(&r.plik).unwrap_or(r.plik.clone())))
            .collect();
        grupa.sort_by(|a, b| klucz_wersji(&b.nazwa).cmp(&klucz_wersji(&a.nazwa)).then(b.nazwa.cmp(&a.nazwa)));
        v.extend(grupa);
    }
    v
}

/// Domyślny runner dla gier Windows: najnowszy GE-Proton, potem dowolny Proton, potem systemowe Wine.
pub fn runner_domyslny(r: &[Runner]) -> Option<&Runner> {
    let proton = |r: &&Runner| r.rodzaj == Rodzaj::Proton;
    r.iter()
        .filter(proton)
        .filter(|r| r.nazwa.starts_with("GE-Proton"))
        .max_by(|a, b| klucz_wersji(&a.nazwa).cmp(&klucz_wersji(&b.nazwa)))
        .or_else(|| r.iter().find(proton))
        .or_else(|| r.iter().find(|r| r.rodzaj == Rodzaj::Wine))
}

pub fn runner_po_nazwie<'a>(r: &'a [Runner], nazwa: &str) -> Result<&'a Runner> {
    r.iter()
        .find(|x| x.nazwa == nazwa)
        .or_else(|| r.iter().find(|x| x.nazwa.to_lowercase().contains(&nazwa.to_lowercase())))
        .with_context(|| format!("nie znaleziono runnera „{nazwa}” (zob. `og runnery`)"))
}

// ---------------------------------------------------------------- ustawienia gry

/// Ustawienia uruchamiania gry, `~/.config/opengalaxy/gry/{id}.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ustawienia {
    /// Nazwa runnera; brak = domyślny.
    pub runner: Option<String>,
    pub gamemode: bool,
    pub mangohud: bool,
    /// Dodatkowe zmienne środowiska (np. `DXVK_HUD`, `PROTON_USE_WINED3D`).
    pub srodowisko: BTreeMap<String, String>,
    /// Argumenty dopisywane na końcu.
    pub argumenty: Vec<String>,
    /// Gry DOS w wersji linux: `systemowy` (domyślnie, jeśli jest) albo `wbudowany` (DOSBox z instalatora GOG).
    pub dosbox: Option<String>,
}

fn plik_ustawien(id: &str) -> Result<PathBuf> {
    Ok(sciezki::konfiguracja()?.join("gry").join(format!("{id}.json")))
}

impl Ustawienia {
    pub fn wczytaj(id: &str) -> Ustawienia {
        plik_ustawien(id).map(|p| sciezki::wczytaj_json(&p)).unwrap_or_default()
    }
    pub fn zapisz(&self, id: &str) -> Result<()> {
        sciezki::zapisz_atomowo(&plik_ustawien(id)?, &serde_json::to_vec_pretty(self)?)
    }
}

/// Katalog prefiksu gry: `~/.local/share/opengalaxy/prefiksy/{id}`.
/// Dla Protona to katalog `compatdata` (prefiks Wine leży w `pfx/`).
pub fn katalog_prefiksu(id: &str) -> Result<PathBuf> {
    Ok(sciezki::dane()?.join("prefiksy").join(id))
}

// ---------------------------------------------------------------- goggame-{id}.info

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZadanieGry {
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "type")]
    pub typ: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub is_primary: bool,
    pub path: Option<String>,
    pub arguments: Option<String>,
    pub working_dir: Option<String>,
    pub link: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InfoGry {
    pub game_id: String,
    pub name: String,
    #[serde(default)]
    pub play_tasks: Vec<ZadanieGry>,
}

pub fn info_gry(katalog: &Path, id: &str) -> Result<InfoGry> {
    let p = rozwiaz_sciezke(katalog, &format!("goggame-{id}.info"))
        .with_context(|| format!("brak goggame-{id}.info w {}", katalog.display()))?;
    serde_json::from_slice(&fs::read(&p)?).with_context(|| format!("błędny {}", p.display()))
}

/// Ścieżka Windows (`DOSBOX\dosbox.exe`) względem katalogu gry, z dopasowaniem wielkości liter.
pub fn rozwiaz_sciezke(baza: &Path, sciezka: &str) -> Option<PathBuf> {
    let mut p = baza.to_path_buf();
    for czesc in sciezka.split(['\\', '/']).filter(|c| !c.is_empty() && *c != ".") {
        if czesc == ".." {
            p.pop();
            continue;
        }
        let dokladna = p.join(czesc);
        if dokladna.exists() {
            p = dokladna;
            continue;
        }
        let male = czesc.to_lowercase();
        p = fs::read_dir(&p).ok()?.flatten().map(|e| e.path()).find(|e| {
            e.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == male)
        })?;
    }
    Some(p)
}

/// Dzieli wiersz poleceń Windows na argumenty (cudzysłowy grupują, `\"` to cudzysłów).
pub fn podziel_argumenty(s: &str) -> Vec<String> {
    let mut wynik = Vec::new();
    let mut biezacy = String::new();
    let mut w_cudzyslowie = false;
    let mut jest = false;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\\' if it.peek() == Some(&'"') => {
                it.next();
                biezacy.push('"');
                jest = true;
            }
            '"' => {
                w_cudzyslowie = !w_cudzyslowie;
                jest = true;
            }
            c if c.is_whitespace() && !w_cudzyslowie => {
                if jest {
                    wynik.push(std::mem::take(&mut biezacy));
                    jest = false;
                }
            }
            c => {
                biezacy.push(c);
                jest = true;
            }
        }
    }
    if jest {
        wynik.push(biezacy);
    }
    wynik
}

// ---------------------------------------------------------------- plan uruchomienia

#[derive(Debug)]
pub struct PlanUruchomienia {
    pub opis: String,
    pub program: PathBuf,
    pub argumenty: Vec<String>,
    pub katalog_roboczy: PathBuf,
    pub srodowisko: Vec<(String, String)>,
    /// Nakładki przed programem (gamemoderun, mangohud).
    pub nakladki: Vec<String>,
}

impl PlanUruchomienia {
    pub fn polecenie(&self) -> Command {
        let mut wszystko: Vec<String> = self.nakladki.clone();
        wszystko.push(self.program.to_string_lossy().into());
        wszystko.extend(self.argumenty.iter().cloned());
        let mut c = Command::new(&wszystko[0]);
        c.args(&wszystko[1..]).current_dir(&self.katalog_roboczy);
        // zmienne AppImage dotyczą OpenGalaxy; gra (albo jej własny AppImage) nie może ich odziedziczyć
        for k in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
            c.env_remove(k);
        }
        for (k, v) in &self.srodowisko {
            c.env(k, v);
        }
        c
    }
}

/// Wybiera zadanie: o podanej nazwie, inaczej główne (`isPrimary`), inaczej pierwsze z kategorii `game`.
pub fn wybierz_zadanie<'a>(info: &'a InfoGry, nazwa: Option<&str>) -> Result<&'a ZadanieGry> {
    let plikowe = || info.play_tasks.iter().filter(|t| t.typ == "FileTask" && t.path.is_some());
    if let Some(n) = nazwa {
        return plikowe()
            .find(|t| t.name.to_lowercase().contains(&n.to_lowercase()))
            .with_context(|| format!("brak zadania „{n}”; dostępne: {}", plikowe().map(|t| t.name.as_str()).collect::<Vec<_>>().join(", ")));
    }
    plikowe()
        .find(|t| t.is_primary)
        .or_else(|| plikowe().find(|t| t.category == "game"))
        .context("goggame-*.info nie ma zadania uruchamiającego grę")
}

/// DOSBox zainstalowany w systemie: dosbox-staging, dosbox-x albo dosbox.
pub fn dosbox_systemowy() -> Option<PathBuf> {
    ["dosbox-staging", "dosbox-x", "dosbox"].iter().find_map(|n| w_sciezce(n))
}

/// Pliki .conf z wywołania `run_dosbox "a.conf" "b.conf"` w start.sh instalatora GOG.
fn konfiguracje_dosbox(start_sh: &str) -> Option<Vec<String>> {
    let linia = start_sh.lines().map(str::trim).find(|l| l.starts_with("run_dosbox "))?;
    let v: Vec<String> = linia.split('"').skip(1).step_by(2).map(String::from).filter(|s| !s.is_empty()).collect();
    (!v.is_empty()).then_some(v)
}

/// Biblioteki, których brakuje programowi (ldd), z uwzględnieniem dołączonego katalogu libs.
fn brakujace_biblioteki(program: &Path, libs: &Path) -> Vec<String> {
    let Ok(o) = Command::new("ldd").arg(program).env("LD_LIBRARY_PATH", libs).output() else { return vec![] };
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter(|l| l.contains("not found"))
        .filter_map(|l| l.split_whitespace().next().map(String::from))
        .collect()
}

pub fn zaplanuj(
    gra: &Zainstalowana,
    ust: &Ustawienia,
    runnery: &[Runner],
    zadanie: Option<&str>,
) -> Result<PlanUruchomienia> {
    let id = &gra.znacznik.product_id;
    let mut nakladki = Vec::new();
    if ust.gamemode {
        nakladki.push(w_sciezce("gamemoderun").context("gamemode włączony, ale brak gamemoderun")?.to_string_lossy().into());
    }
    if ust.mangohud {
        nakladki.push(w_sciezce("mangohud").context("MangoHud włączony, ale brak mangohud")?.to_string_lossy().into());
    }
    let mut srodowisko: Vec<(String, String)> = Vec::new();

    let plan = match gra.znacznik.system.as_str() {
        "linux" => {
            let start = gra.katalog.join("start.sh");
            if !start.is_file() {
                bail!("brak start.sh w {}", gra.katalog.display());
            }
            let confy = konfiguracje_dosbox(&fs::read_to_string(&start).unwrap_or_default());
            if let Some(confy) = confy {
                let wbudowany = ust.dosbox.as_deref() == Some("wbudowany");
                match dosbox_systemowy().filter(|_| !wbudowany) {
                    Some(db) => {
                        let mut argumenty = Vec::new();
                        for c in &confy {
                            argumenty.push("-conf".to_string());
                            argumenty.push(c.clone());
                        }
                        return Ok(dopisz_ustawienia(
                            PlanUruchomienia {
                                opis: format!("DOSBox systemowy ({}) z plikami .conf od GOG", db.display()),
                                program: db,
                                argumenty,
                                katalog_roboczy: gra.katalog.clone(),
                                srodowisko: vec![],
                                nakladki,
                            },
                            ust,
                        ));
                    }
                    None => {
                        let bin = gra.katalog.join("dosbox/dosbox_x86_64");
                        let braki = brakujace_biblioteki(&bin, &gra.katalog.join("dosbox/libs"));
                        if !braki.is_empty() {
                            bail!(
                                "DOSBox dołączony przez GOG wymaga starych bibliotek, których nie ma w systemie ({}).\n\
                                 Zainstaluj DOSBox (np. `sudo apt install dosbox` albo dosbox-staging) – OpenGalaxy użyje go \
                                 automatycznie z plikami .conf od GOG – albo zagraj w wersję Windows: og zainstaluj <gra> --system windows",
                                braki.join(", ")
                            );
                        }
                    }
                }
            }
            PlanUruchomienia {
                opis: "natywnie (start.sh)".into(),
                program: start,
                argumenty: vec![],
                katalog_roboczy: gra.katalog.clone(),
                srodowisko: vec![],
                nakladki,
            }
        }
        "windows" => {
            let info = info_gry(&gra.katalog, id)?;
            let t = wybierz_zadanie(&info, zadanie)?;
            let exe = rozwiaz_sciezke(&gra.katalog, t.path.as_deref().unwrap())
                .with_context(|| format!("nie ma pliku {}", t.path.as_deref().unwrap()))?;
            let roboczy = match t.working_dir.as_deref().filter(|w| !w.is_empty()) {
                Some(w) => rozwiaz_sciezke(&gra.katalog, w).unwrap_or(gra.katalog.clone()),
                None => exe.parent().unwrap_or(&gra.katalog).to_path_buf(),
            };
            let argumenty = podziel_argumenty(t.arguments.as_deref().unwrap_or(""));
            let (r, program, mut args, env) = przez_runner(gra, ust, runnery, &exe.to_string_lossy(), true)?;
            srodowisko.extend(env);
            args.extend(argumenty);
            PlanUruchomienia {
                opis: format!("{} „{}” przez {} ({})", info.name, t.name, r.nazwa, r.zrodlo),
                program,
                argumenty: args,
                katalog_roboczy: roboczy,
                srodowisko,
                nakladki,
            }
        }
        inny => bail!("wersji „{inny}” nie da się uruchomić na Linuksie – zainstaluj wersję linux albo windows"),
    };
    Ok(dopisz_ustawienia(plan, ust))
}

/// Runner, program, argumenty i środowisko.
type Wywolanie<'a> = (&'a Runner, PathBuf, Vec<String>, Vec<(String, String)>);

/// Runner i środowisko prefiksu gry Windows; `cel` – plik .exe (ścieżka uniksowa) albo polecenie Wine (`sc`, `reg`).
/// `czekaj` – Proton `waitforexitandrun` (gra) zamiast `run` (polecenia pomocnicze).
fn przez_runner<'a>(
    gra: &Zainstalowana,
    ust: &Ustawienia,
    runnery: &'a [Runner],
    cel: &str,
    czekaj: bool,
) -> Result<Wywolanie<'a>> {
    let id = &gra.znacznik.product_id;
    let r = match &ust.runner {
        Some(n) => runner_po_nazwie(runnery, n)?,
        None => runner_domyslny(runnery).context("nie znaleziono Wine ani Protona – zainstaluj wine albo GE-Proton")?,
    };
    let pref = katalog_prefiksu(id)?;
    fs::create_dir_all(&pref)?;
    let mut srodowisko: Vec<(String, String)> = vec![
        ("WINEDEBUG".into(), "-all".into()),
        // jak w Lutrisie: bez skrótów w menu systemu tworzonych przez Wine
        ("WINEDLLOVERRIDES".into(), "winemenubuilder.exe=d".into()),
    ];
    let args = match r.rodzaj {
        Rodzaj::Wine => {
            srodowisko.push(("WINEPREFIX".into(), pref.to_string_lossy().into()));
            vec![cel.to_string()]
        }
        Rodzaj::Proton => {
            let steam = dom().join(".local/share/Steam");
            srodowisko.push(("STEAM_COMPAT_DATA_PATH".into(), pref.to_string_lossy().into()));
            srodowisko.push((
                "STEAM_COMPAT_CLIENT_INSTALL_PATH".into(),
                if steam.is_dir() { steam } else { pref.clone() }.to_string_lossy().into(),
            ));
            srodowisko.push(("STEAM_COMPAT_INSTALL_PATH".into(), gra.katalog.to_string_lossy().into()));
            srodowisko.push(("SteamAppId".into(), "0".into()));
            srodowisko.push(("SteamGameId".into(), "0".into()));
            srodowisko.push(("STORE".into(), "gog".into()));
            srodowisko.push(("UMU_ID".into(), "umu-0".into()));
            vec![if czekaj { "waitforexitandrun" } else { "run" }.into(), cel.to_string()]
        }
        Rodzaj::Umu => {
            srodowisko.push(("WINEPREFIX".into(), pref.join("pfx").to_string_lossy().into()));
            srodowisko.push(("GAMEID".into(), "umu-0".into()));
            srodowisko.push(("STORE".into(), "gog".into()));
            if let Some(p) = runner_domyslny(&runnery.iter().filter(|x| x.rodzaj == Rodzaj::Proton).cloned().collect::<Vec<_>>()) {
                srodowisko.push(("PROTONPATH".into(), p.plik.parent().unwrap().to_string_lossy().into()));
            }
            vec![cel.to_string()]
        }
    };
    Ok((r, r.plik.clone(), args, srodowisko))
}

/// `drive_c` prefiksu gry (Proton i umu trzymają prefiks w `pfx/`).
pub fn drive_c(id: &str) -> Result<PathBuf> {
    let pref = katalog_prefiksu(id)?;
    Ok([pref.join("pfx/drive_c"), pref.join("drive_c")].into_iter().find(|p| p.is_dir()).unwrap_or(pref.join("pfx/drive_c")))
}

/// Uruchamia polecenie Wine w prefiksie gry tym samym runnerem co grę i czeka na koniec.
pub fn w_prefiksie(gra: &Zainstalowana, ust: &Ustawienia, runnery: &[Runner], polecenie: &[&str]) -> Result<std::process::ExitStatus> {
    let (_, program, mut args, env) = przez_runner(gra, ust, runnery, polecenie[0], false)?;
    args.extend(polecenie[1..].iter().map(|s| s.to_string()));
    let mut c = Command::new(program);
    c.args(args).current_dir(&gra.katalog).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    for (k, v) in env {
        c.env(k, v);
    }
    Ok(c.status()?)
}

/// Atrapa usługi GalaxyCommunication (tools/galaxy-service): SDK w grze musi móc ją uruchomić.
const USLUGA_EXE: &[u8] = include_bytes!("../../../tools/galaxy-service/GalaxyCommunication.exe");
pub const KATALOG_PEER_WINDOWS: &str = r"C:\ProgramData\GOG.com\Galaxy\redists\peer";

/// Przygotowuje prefiks gry dla SDK GOG Galaxy: rejestruje usługę GalaxyCommunication (atrapa – właściwą
/// usługę udaje `og` na porcie 9977) i kopiuje GalaxyPeer do `C:\ProgramData\GOG.com\Galaxy\redists`, jak Galaxy.
pub fn przygotuj_sdk(gra: &Zainstalowana, ust: &Ustawienia, runnery: &[Runner], peer: &Path) -> Result<()> {
    let id = &gra.znacznik.product_id;
    let znacznik = katalog_prefiksu(id)?.join(".opengalaxy-sdk");
    let exe_win = r"C:\ProgramData\GOG.com\Galaxy\redists\GalaxyCommunication.exe";
    if !znacznik.is_file() || !drive_c(id)?.is_dir() {
        // pierwsze polecenie tworzy też prefiks
        w_prefiksie(gra, ust, runnery, &["sc", "create", "GalaxyCommunication", "binpath=", exe_win])?;
    }
    let redists = drive_c(id)?.join("ProgramData/GOG.com/Galaxy/redists");
    fs::create_dir_all(&redists)?;
    let cel = redists.join("GalaxyCommunication.exe");
    if fs::read(&cel).ok().as_deref() != Some(USLUGA_EXE) {
        fs::write(&cel, USLUGA_EXE)?;
    }
    for e in fs::read_dir(peer)?.flatten().filter(|e| e.path().is_dir()) {
        let do_kat = redists.join("peer").join(e.file_name());
        fs::create_dir_all(&do_kat)?;
        for p in fs::read_dir(e.path())?.flatten() {
            let d = do_kat.join(p.file_name());
            if fs::metadata(&d).map(|m| m.len()).ok() != fs::metadata(p.path()).map(|m| m.len()).ok() {
                fs::copy(p.path(), d)?;
            }
        }
    }
    fs::write(znacznik, b"1")?;
    Ok(())
}

fn dopisz_ustawienia(mut plan: PlanUruchomienia, ust: &Ustawienia) -> PlanUruchomienia {
    plan.argumenty.extend(ust.argumenty.iter().cloned());
    for (k, v) in &ust.srodowisko {
        // nadpisania DLL użytkownika dochodzą do naszych, zamiast je kasować
        match plan.srodowisko.iter_mut().find(|(n, _)| n == k && k == "WINEDLLOVERRIDES") {
            Some((_, w)) => *w = format!("{w};{v}"),
            None => plan.srodowisko.push((k.clone(), v.clone())),
        }
    }
    plan
}

// ---------------------------------------------------------------- sesje gry

pub use crate::gameplay::WpisSesji as Sesja;

fn teraz() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Uruchamia grę, czeka na jej zakończenie i zapisuje sesję w `~/.local/share/opengalaxy/sesje.jsonl`.
pub fn uruchom(plan: &PlanUruchomienia, id: &str) -> Result<Sesja> {
    let start = teraz();
    let t0 = Instant::now();
    let status = plan.polecenie().status().with_context(|| format!("nie udało się uruchomić {}", plan.program.display()))?;
    let s = Sesja {
        product_id: id.into(),
        start,
        koniec: teraz(),
        sekundy: t0.elapsed().as_secs(),
        kod_wyjscia: status.code(),
        zgloszenie: None,
    };
    crate::gameplay::dopisz_sesje(&s)?;
    Ok(s)
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn argumenty_dosbox() {
        let a = podziel_argumenty(r#"-conf "..\dosbox_eob1.conf" -conf "..\dosbox_eob1_single.conf" -noconsole -c "exit""#);
        assert_eq!(a, ["-conf", r"..\dosbox_eob1.conf", "-conf", r"..\dosbox_eob1_single.conf", "-noconsole", "-c", "exit"]);
        assert_eq!(podziel_argumenty(r#"a "" b"#), ["a", "", "b"]);
    }

    #[test]
    fn start_sh_gog() {
        let s = "run_game() {\n  echo \"Running\"\n  run_dosbox \"dosbox_eob1.conf\" \"dosbox_eob1_single.conf\"\n}";
        assert_eq!(konfiguracje_dosbox(s).unwrap(), ["dosbox_eob1.conf", "dosbox_eob1_single.conf"]);
        assert!(konfiguracje_dosbox("run_scummvm \"x\"").is_none());
    }

    #[test]
    fn wersje() {
        let mut v = vec!["GE-Proton11-7-x86_64", "GE-Proton11-15-x86_64", "GE-Proton10-34"];
        v.sort_by_key(|s| std::cmp::Reverse(klucz_wersji(s)));
        assert_eq!(v, ["GE-Proton11-15-x86_64", "GE-Proton11-7-x86_64", "GE-Proton10-34"]);
    }

    #[test]
    fn sciezka_bez_wielkosci_liter() {
        let d = std::env::temp_dir().join(format!("og-test-{}", std::process::id()));
        fs::create_dir_all(d.join("DOSBox")).unwrap();
        fs::write(d.join("DOSBox/DOSBox.exe"), b"").unwrap();
        assert_eq!(rozwiaz_sciezke(&d, r"DOSBOX\dosbox.exe"), Some(d.join("DOSBox/DOSBox.exe")));
        assert_eq!(rozwiaz_sciezke(&d, r"DOSBOX\..\DOSBOX"), Some(d.join("DOSBox")));
        fs::remove_dir_all(d).unwrap();
    }
}
