//! OpenGalaxy – interfejs graficzny (Slint). Cała logika jest w og-core; tu tylko widok i zadania w tle.

mod jedna_kopia;
mod kopia_ui;
mod jezyk;
mod zrzut;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use og_core::instalacja::{self, Postep, System, Tryb};
use og_core::uruchamianie::{self as u, Zainstalowana};
use og_core::{Klient, Tokeny, biblioteka, chmura, czat, konto, pusher, sciezki, sklep, spolecznosc};
use jezyk::{t, tf};
use slint::{ComponentHandle, Image, ModelRc, SharedString, VecModel, Weak};

slint::include_modules!();

/// Pozycja biblioteki: gra z konta i/lub instalacja.
#[derive(Clone, Default)]
struct Wpis {
    id: String,
    klucz: String,
    tytul: String,
    okladka_url: Option<String>,
    okladka: Option<PathBuf>,
    instalacje: Vec<Zainstalowana>,
    minuty: u64,
    ostatnio: Option<i64>,
    systemy: Vec<String>,
    gog: bool,
    /// Nowsza wersja dostępna dla instalacji.
    aktualizacja: Option<String>,
    /// Krótki opis (gamesdb).
    opis: String,
    /// Gatunki (nazwy do wyświetlenia, przetłumaczone).
    gatunki: Vec<String>,
    tlo_url: Option<String>,
}

#[derive(Default)]
struct Stan {
    wpisy: Vec<Wpis>,
    /// Indeksy `wpisy` w kolejności widoku.
    widok: Vec<usize>,
    kolejka: Vec<Zad>,
    /// Czy pracownik kolejki już działa.
    pracownik: bool,
    zdarzenia: Vec<String>,
    offline: bool,
    /// Liczba zdarzeń przeczytanych (otwarta strona Znajomi).
    przeczytane: usize,
    /// Prędkość pobierania (B/s) z ostatniej minuty.
    predkosci: Vec<f64>,
    /// Ścieżka pliku tła „polecanych” wg id gry.
    tla: HashMap<String, PathBuf>,
    /// Gry w banerze „Polecane”.
    polecane: Vec<String>,
    /// Znajomi w kolejności listy na stronie Znajomi.
    znajomi: Vec<spolecznosc::Znajomy>,
    /// Otwarta rozmowa: (id znajomego, id pokoju).
    czat: Option<(String, String)>,
    sklep: Sklep,
    kopia: kopia_ui::StanKopiiUi,
    /// tabele wyników otwartej strony gry: (id gry, połączenie z usługami gry, tablice)
    wyniki_gry: Option<(String, og_core::wyniki::Gra, Vec<og_core::wyniki::Tablica>)>,
    /// nazwy graczy (id konta → nazwa)
    gracze: HashMap<u64, String>,
    /// id gry, której strona jest otwarta
    strona_gry: String,
    /// Zadania w tle zalogowanego konta (powiadomienia na żywo, znajomi) – do zatrzymania przy wylogowaniu.
    zadania_konta: Vec<tokio::task::AbortHandle>,
    /// Aktualizacje, o których użytkownik już wie: (id gry, wersja).
    ogloszone: std::collections::HashSet<(String, String)>,
}

/// Stan strony sklepu.
#[derive(Default)]
struct Sklep {
    produkty: Vec<sklep::ProduktSklepu>,
    strona: u32,
    stron: u32,
    wszystkich: u64,
    gatunki: Vec<(String, String)>,
    lista_zyczen: std::collections::HashSet<String>,
    posiadane: std::collections::HashSet<String>,
    okladki: HashMap<String, PathBuf>,
    kraj_waluta: Option<(String, String)>,
    /// Numer zapytania – odpowiedzi starszych zapytań są pomijane.
    pokolenie: u64,
}

type Wspolny = Arc<Mutex<Stan>>;
/// Historia nawigacji: (strona, wybrana gra) i indeks bieżącej pozycji.
type Historia = (Vec<(i32, i32)>, usize);

#[derive(Clone, Copy, PartialEq, Eq)]
enum StanZad {
    Oczekuje,
    Pobiera,
    Gotowe,
    Blad,
    Anulowane,
}

/// Pozycja kolejki pobierania.
#[derive(Clone)]
struct Zad {
    wpis: Wpis,
    tryb: Tryb,
    system: String,
    jezyk: String,
    katalog: Option<PathBuf>,
    postep: Postep,
    stan: StanZad,
    opis: String,
    ulamek: f32,
    calosc: u64,
    /// Tylko pobranie instalatora offline (bez instalowania).
    instalator: bool,
    pobrane: u64,
    predkosc: f64,
    zostalo_s: u64,
    /// Czas zakończenia (sekundy od epoki).
    koniec: Option<i64>,
    /// Katalog wyniku (gra lub instalatory).
    katalog_wyniku: Option<PathBuf>,
}

impl Zad {
    fn wiersz(&self, pozycja: usize) -> Zadanie {
        let rodzaj = match self.tryb {
            _ if self.instalator => t("Offline installer"),
            Tryb::Instalacja => t("Installation"),
            Tryb::Aktualizacja => t("Update"),
            Tryb::Naprawa => t("File verification"),
        };
        let wstrzymane = self.stan == StanZad::Pobiera && self.postep.wstrzymane();
        let stan = match self.stan {
            StanZad::Oczekuje => t("Queued"),
            StanZad::Pobiera if wstrzymane => t("Paused"),
            StanZad::Pobiera if self.tryb == Tryb::Naprawa => t("Verifying"),
            StanZad::Pobiera => t("Downloading"),
            StanZad::Gotowe => t("Finished"),
            StanZad::Blad => t("Error"),
            StanZad::Anulowane => t("Cancelled"),
        };
        let mut podtytul = format!("{rodzaj} ({})", self.system);
        if self.calosc > 0 {
            podtytul.push_str(&format!("  •  {} / {}", mb(self.pobrane), mb(self.calosc)));
        }
        let aktywne = self.stan == StanZad::Pobiera;
        let predkosc = if aktywne && !wstrzymane && self.predkosc > 1.0 { format!("{}/s", mb_dokladnie(self.predkosc as u64)) } else { String::new() };
        let pozostalo = if aktywne && !wstrzymane && self.zostalo_s > 0 {
            tf("Remaining: {}", &[&format!("{:02}:{:02}:{:02}", self.zostalo_s / 3600, self.zostalo_s / 60 % 60, self.zostalo_s % 60)])
        } else {
            String::new()
        };
        let kiedy = self.koniec.map(kiedy).unwrap_or_default();
        Zadanie {
            tytul: self.wpis.tytul.clone().into(),
            opis: self.opis.clone().into(),
            postep: self.ulamek,
            aktywne,
            stan: stan.into(),
            oczekuje: self.stan == StanZad::Oczekuje,
            wstrzymane,
            zakonczone: matches!(self.stan, StanZad::Gotowe | StanZad::Blad | StanZad::Anulowane),
            blad: self.stan == StanZad::Blad,
            okladka: obraz(&self.wpis.okladka),
            podtytul: podtytul.into(),
            predkosc: predkosc.into(),
            pozostalo: pozostalo.into(),
            pozycja: tf("Position #{}", &[&pozycja]).into(),
            weryfikacja: self.tryb == Tryb::Naprawa,
            kiedy: kiedy.into(),
            gotowe: self.stan == StanZad::Gotowe && !self.instalator,
        }
    }
}

/// „Dzisiaj o 12:41” / data i godzina.
fn kiedy(sek: i64) -> String {
    use chrono::{Local, TimeZone};
    let Some(c) = Local.timestamp_opt(sek, 0).single() else { return String::new() };
    if c.date_naive() == Local::now().date_naive() {
        tf("Today at {}", &[&c.format("%H:%M")])
    } else {
        c.format("%Y-%m-%d %H:%M").to_string()
    }
}

fn mb_dokladnie(b: u64) -> String {
    format!("{:.1} MB", b as f64 / (1u64 << 20) as f64)
}

fn gb(b: u64) -> String {
    if b >= 1 << 40 {
        format!("{:.1} TB", b as f64 / (1u64 << 40) as f64)
    } else {
        format!("{:.1} GB", b as f64 / (1u64 << 30) as f64)
    }
}

/// Krótka nazwa gatunku (z gamesdb), przetłumaczona.
fn nazwa_gatunku(slug: &str, nazwa: &str) -> String {
    let k: &'static str = match slug {
        "role-playing-rpg" => "RPG",
        "strategy" => "Strategy",
        "real-time-strategy-rts" => "RTS",
        "turn-based-strategy-tbs" => "Turn-based strategy",
        "adventure" => "Adventure",
        "point-and-click" => "Point-and-click",
        "shooter" => "Shooter",
        "simulator" => "Simulation",
        "puzzle" => "Puzzle",
        "racing" => "Racing",
        "sport" => "Sport",
        "platform" => "Platformer",
        "indie" => "Indie",
        "arcade" => "Arcade",
        "tactical" => "Tactical",
        "hack-and-slash-beat-em-up" => "Hack and slash",
        "fighting" => "Fighting",
        "visual-novel" => "Visual novel",
        "card-board-game" => "Card & board",
        "music" => "Music",
        "quiz-trivia" => "Quiz",
        "moba" => "MOBA",
        "pinball" => "Pinball",
        _ => return nazwa.to_string(),
    };
    t(k).to_string()
}

fn mb(b: u64) -> String {
    if b >= 1 << 30 {
        format!("{:.1} GB", b as f64 / (1u64 << 30) as f64)
    } else {
        format!("{:.0} MB", b as f64 / (1u64 << 20) as f64)
    }
}

fn czas_gry(min: u64) -> String {
    if min == 0 { "—".into() } else { tf("{} h {} min", &[&(min / 60), &format!("{:02}", min % 60)]) }
}

fn data(t: Option<i64>) -> String {
    t.map(|t| chmura::iso_z_czasu(t).get(..10).unwrap_or("").to_string()).unwrap_or_else(|| "—".into())
}

/// Zdekodowane obrazy z pamięci podręcznej. Rozmiar jest ograniczony: sklep i strony gier (zrzuty po kilka MB)
/// zajmowałyby z czasem gigabajty. Obrazy widoczne na ekranie trzyma sam interfejs.
#[derive(Default)]
struct PamiecObrazow {
    obrazy: HashMap<PathBuf, (Image, usize, u64)>,
    bajty: usize,
    zegar: u64,
}

const MAX_OBRAZOW: usize = 256 << 20;

impl PamiecObrazow {
    fn daj(&mut self, p: &PathBuf) -> Image {
        self.zegar += 1;
        if let Some(o) = self.obrazy.get_mut(p) {
            o.2 = self.zegar;
            return o.0.clone();
        }
        let Ok(i) = Image::load_from_path(p) else {
            // uszkodzony plik (np. przerwany zapis) – usuwamy, zostanie pobrany ponownie
            let _ = std::fs::remove_file(p);
            return Image::default();
        };
        let r = i.size();
        let b = r.width as usize * r.height as usize * 4;
        self.obrazy.insert(p.clone(), (i.clone(), b, self.zegar));
        self.bajty += b;
        if self.bajty > MAX_OBRAZOW {
            let mut wg_uzycia: Vec<(u64, PathBuf)> = self.obrazy.iter().map(|(k, v)| (v.2, k.clone())).collect();
            wg_uzycia.sort();
            for (_, k) in wg_uzycia {
                if self.bajty <= MAX_OBRAZOW / 4 * 3 {
                    break;
                }
                if let Some(v) = self.obrazy.remove(&k) {
                    self.bajty -= v.1;
                }
            }
        }
        i
    }
}

thread_local! {
    static OBRAZY: RefCell<PamiecObrazow> = RefCell::default();
}

fn obraz(p: &Option<PathBuf>) -> Image {
    let Some(p) = p else { return Image::default() };
    OBRAZY.with(|o| o.borrow_mut().daj(p))
}

/// Otwiera adres albo katalog w domyślnym programie; wątek odbiera kod wyjścia, żeby nie zostawał proces zombie.
fn otworz(cel: impl AsRef<std::ffi::OsStr>) {
    if let Ok(mut p) = std::process::Command::new("xdg-open").arg(cel).spawn() {
        std::thread::spawn(move || p.wait());
    }
}

/// Komunikat błędu `og` z dziennika uruchomienia (anyhow: „Error: …” i przyczyny).
fn blad_z_dziennika(tekst: &str) -> Option<String> {
    let i = tekst.rfind("Error: ")?;
    let w: Vec<&str> = tekst[i + 7..].lines().map(str::trim).filter(|l| !l.is_empty() && *l != "Caused by:").take(3).collect();
    Some(w.join(" – ").chars().take(300).collect())
}

/// Uruchamia grę przez `og graj`, a po jej zakończeniu odświeża bibliotekę (czas gry) albo pokazuje, czemu nie ruszyła.
fn uruchom_gre(okno: &Weak<Okno>, stan: &Wspolny, rt: &tokio::runtime::Handle, k: Option<Arc<Klient>>, id: String, tytul: String, system: &str) {
    let mut c = std::process::Command::new(og_bin());
    c.args(["graj", &id, "--system", system]);
    // dziennik ostatniego uruchomienia: ~/.local/share/opengalaxy/logi/{id}.log
    let dziennik = sciezki::dane().ok().map(|d| d.join("logi").join(format!("{id}.log")));
    let plik = dziennik.as_ref().and_then(|p| {
        std::fs::create_dir_all(p.parent()?).ok()?;
        std::fs::File::create(p).ok()
    });
    if let Some(f) = plik
        && let Ok(f2) = f.try_clone() {
            c.stdout(f).stderr(f2);
        }
    let mut p = match c.spawn() {
        Ok(p) => p,
        Err(e) => return powiadom(okno, tf("Cannot run og: {}", &[&e])),
    };
    powiadom(okno, tf("Starting {}…", &[&tytul]));
    let (o, st, rt) = (okno.clone(), stan.clone(), rt.clone());
    std::thread::spawn(move || {
        if !p.wait().is_ok_and(|s| s.success()) {
            let powod = dziennik.and_then(|p| std::fs::read(p).ok()).and_then(|b| blad_z_dziennika(&String::from_utf8_lossy(&b)));
            powiadom(&o, tf("{} could not be started: {}", &[&tytul, &powod.unwrap_or_else(|| "?".into())]));
        }
        if k.as_ref().is_none_or(|k| !k.zamkniety()) {
            rt.spawn(przeladuj(k, o, st));
        }
    });
}

/// Koniec sesji konta: zatrzymuje zadania w tle i usuwa z pamięci jego dane (gry, znajomych, rozmowy, sklep).
fn zakoncz_sesje(okno: &Okno, stan: &Wspolny, k: Option<Arc<Klient>>) {
    if let Some(k) = k {
        k.zamknij();
    }
    {
        let mut s = stan.lock().unwrap();
        for z in s.zadania_konta.drain(..) {
            z.abort();
        }
        for z in s.kolejka.iter().filter(|z| z.stan == StanZad::Pobiera) {
            z.postep.wstrzymaj(false);
            z.postep.anuluj();
        }
        s.kolejka.retain(|z| z.stan == StanZad::Pobiera);
        s.wpisy.clear();
        s.widok.clear();
        s.polecane.clear();
        s.zdarzenia.clear();
        s.przeczytane = 0;
        s.znajomi.clear();
        s.czat = None;
        s.wyniki_gry = None;
        s.gracze.clear();
        s.strona_gry.clear();
        s.sklep = Sklep { pokolenie: s.sklep.pokolenie + 1, ..Default::default() };
        s.kopia.wyczysc();
    }
    okno.set_uzytkownik("".into());
    okno.set_konto_email("".into());
    okno.set_ma_awatar(false);
    okno.set_awatar(Image::default());
    okno.set_znajomi(ModelRc::new(VecModel::from(Vec::<ZnajomyWiersz>::new())));
    okno.set_czat_wiadomosci(ModelRc::new(VecModel::from(Vec::<WiadomoscCzatu>::new())));
    okno.set_czat_znajomy(-1);
    okno.set_sklep_produkty(ModelRc::new(VecModel::from(Vec::<ProduktKafel>::new())));
    odswiez_widok(okno, stan);
}

/// Wartość `Exec=` w pliku .desktop: cudzysłów i znaki specjalne ze specyfikacji freedesktop.
fn exec_desktop(p: &std::path::Path) -> String {
    let mut w = String::from("\"");
    for c in p.display().to_string().chars() {
        match c {
            // specyfikacja: znak poprzedza `\`, a sam `\` w pliku .desktop zapisuje się podwójnie
            '"' | '`' | '$' => w.push_str(&format!("\\\\{c}")),
            '\\' => w.push_str("\\\\\\\\"),
            '%' => w.push_str("%%"),
            c => w.push(c),
        }
    }
    w + "\""
}

fn kafel(w: &Wpis) -> GraKafel {
    let inst = w.instalacje.first();
    GraKafel {
        id: w.id.clone().into(),
        klucz: w.klucz.clone().into(),
        tytul: w.tytul.clone().into(),
        okladka: obraz(&w.okladka),
        zainstalowana: inst.is_some(),
        system: inst.map(|i| i.znacznik.system.clone()).unwrap_or_default().into(),
        wersja: inst.map(|i| i.znacznik.wersja.clone()).unwrap_or_else(|| "—".into()).into(),
        rozmiar: inst.map(|i| mb(i.znacznik.bajty)).unwrap_or_else(|| "—".into()).into(),
        czas: czas_gry(w.minuty).into(),
        ostatnio: data(w.ostatnio).into(),
        systemy: if w.systemy.is_empty() { "—".into() } else { w.systemy.join(", ").into() },
        aktualizacja: w.aktualizacja.is_some(),
        czas_minuty: w.minuty as i32,
        opis: w.opis.clone().into(),
        tagi: ModelRc::new(VecModel::from(w.gatunki.iter().take(3).map(SharedString::from).collect::<Vec<_>>())),
        gog: w.gog,
    }
}

/// Przebudowuje widok (filtr, wyszukiwanie) – wątek interfejsu.
fn odswiez_widok(okno: &Okno, stan: &Wspolny) {
    let mut s = stan.lock().unwrap();
    let filtr = okno.get_filtr();
    let szukaj = okno.get_szukaj().to_lowercase();
    let gatunek = okno.get_gatunek().to_string();
    let mut widok: Vec<usize> = (0..s.wpisy.len())
        .filter(|&i| {
            let w = &s.wpisy[i];
            let inst = !w.instalacje.is_empty();
            (filtr == 0 || (filtr == 1 && inst) || (filtr == 2 && !inst) || (filtr == 3 && w.aktualizacja.is_some()))
                && (szukaj.is_empty() || w.tytul.to_lowercase().contains(&szukaj))
                && (gatunek.is_empty() || w.gatunki.contains(&gatunek))
        })
        .collect();
    // gatunki: trzy najczęstsze jako filtry, reszta w „Więcej”
    let mut liczniki: HashMap<&str, usize> = HashMap::new();
    for w in &s.wpisy {
        for g in &w.gatunki {
            *liczniki.entry(g.as_str()).or_default() += 1;
        }
    }
    let mut gat: Vec<(&str, usize)> = liczniki.into_iter().collect();
    gat.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let glowne: Vec<SharedString> = gat.iter().take(3).map(|g| g.0.into()).collect();
    let reszta: Vec<SharedString> = gat.iter().skip(3).map(|g| g.0.into()).collect();
    okno.set_gatunki(ModelRc::new(VecModel::from(glowne)));
    okno.set_gatunki_wiecej(ModelRc::new(VecModel::from(reszta)));
    let rozmiar = |w: &Wpis| w.instalacje.first().map(|i| i.znacznik.bajty).unwrap_or(0);
    match okno.get_sortowanie() {
        1 => widok.sort_by_key(|&i| s.wpisy[i].tytul.to_lowercase()),
        2 => widok.sort_by_key(|&i| std::cmp::Reverse(s.wpisy[i].tytul.to_lowercase())),
        3 => widok.sort_by_key(|&i| (std::cmp::Reverse(rozmiar(&s.wpisy[i])), s.wpisy[i].tytul.to_lowercase())),
        4 => widok.sort_by_key(|&i| (std::cmp::Reverse(s.wpisy[i].minuty), s.wpisy[i].tytul.to_lowercase())),
        _ => widok.sort_by_key(|&i| {
            (s.wpisy[i].instalacje.is_empty(), std::cmp::Reverse(s.wpisy[i].ostatnio.unwrap_or(0)), s.wpisy[i].tytul.to_lowercase())
        }),
    }
    okno.set_licz_wszystkie(s.wpisy.len() as i32);
    okno.set_konto_gier(s.wpisy.iter().filter(|w| w.gog).count() as i32);
    okno.set_licz_zainstalowane(s.wpisy.iter().filter(|w| !w.instalacje.is_empty()).count() as i32);
    okno.set_licz_aktualizacje(s.wpisy.iter().filter(|w| w.aktualizacja.is_some()).count() as i32);
    let model: Vec<GraKafel> = widok.iter().map(|&i| kafel(&s.wpisy[i])).collect();
    let zainst = s.wpisy.iter().filter(|w| !w.instalacje.is_empty()).count();
    okno.set_podsumowanie(
        format!(
            "{}{}",
            tf("{} games • {} installed • DRM-free ownership from GOG", &[&s.wpisy.len(), &zainst]),
            if s.offline { t(" • offline mode") } else { "" }
        )
        .into(),
    );
    // zachowaj zaznaczenie po id
    let wybrany_id = usize::try_from(okno.get_wybrana()).ok().and_then(|i| s.widok.get(i)).map(|&i| s.wpisy[i].id.clone());
    s.widok = widok;
    let nowy = wybrany_id.and_then(|id| s.widok.iter().position(|&i| s.wpisy[i].id == id)).map(|x| x as i32).unwrap_or(-1);
    let pusty = model.is_empty();
    let pol: Vec<Polecana> = s
        .polecane
        .iter()
        .filter_map(|id| {
            let i = s.wpisy.iter().position(|w| &w.id == id)?;
            let w = &s.wpisy[i];
            Some(Polecana {
                indeks: s.widok.iter().position(|&j| j == i).map(|x| x as i32).unwrap_or(-1),
                tytul: w.tytul.clone().into(),
                opis: w.opis.clone().into(),
                tlo: obraz(&s.tla.get(id).cloned()),
                zainstalowana: !w.instalacje.is_empty(),
            })
        })
        .collect();
    okno.set_polecane(ModelRc::new(VecModel::from(pol)));
    okno.set_gry(ModelRc::new(VecModel::from(model)));
    okno.set_wybrana(nowy);
    // panel gry zawsze pokazuje którąś grę
    if nowy < 0 && !pusty && okno.get_strona() <= 1 {
        okno.set_wybrana(0);
        let o = okno.as_weak();
        slint::Timer::single_shot(Duration::ZERO, move || {
            if let Some(ok) = o.upgrade() {
                ok.invoke_wybierz(0);
            }
        });
    }
    let mut poz = 0;
    let z: Vec<Zadanie> = s
        .kolejka
        .iter()
        .filter(|z| matches!(z.stan, StanZad::Oczekuje | StanZad::Pobiera))
        .map(|z| {
            poz += 1;
            z.wiersz(poz)
        })
        .collect();
    okno.set_zadania(ModelRc::new(VecModel::from(z)));
    let u: Vec<Zadanie> = s.kolejka.iter().filter(|z| !matches!(z.stan, StanZad::Oczekuje | StanZad::Pobiera)).rev().map(|z| z.wiersz(0)).collect();
    let razem: u64 = s.kolejka.iter().filter(|z| z.stan == StanZad::Gotowe).map(|z| z.calosc).sum();
    okno.set_ukonczone_opis(tf("{} items  •  {} in total", &[&u.len(), &gb(razem)]).into());
    okno.set_ukonczone(ModelRc::new(VecModel::from(u)));
    let aktywne = s.kolejka.iter().filter(|z| z.stan == StanZad::Pobiera).count();
    let czeka = s.kolejka.iter().filter(|z| z.stan == StanZad::Oczekuje).count();
    let wer = s.kolejka.iter().filter(|z| z.stan == StanZad::Pobiera && z.tryb == Tryb::Naprawa).count();
    okno.set_kolejka_opis(tf("{} items  •  {} downloading, {} verifying, {} queued", &[&(aktywne + czeka), &(aktywne - wer), &wer, &czeka]).into());
    if okno.get_strona() == 3 {
        s.przeczytane = s.zdarzenia.len();
    }
    okno.set_nieprzeczytane(s.zdarzenia.len().saturating_sub(s.przeczytane) as i32);
    let e: Vec<SharedString> = s.zdarzenia.iter().rev().take(40).map(|x| x.into()).collect();
    okno.set_zdarzenia(ModelRc::new(VecModel::from(e)));
}

/// Indeks w kolejce n-tego zadania aktywnego (lista „Kolejka”) albo zakończonego (lista „Ukończone”).
fn indeks_w_kolejce(s: &Stan, n: i32, zakonczone: bool) -> Option<usize> {
    let pasuje = |z: &Zad| matches!(z.stan, StanZad::Oczekuje | StanZad::Pobiera) != zakonczone;
    let idx: Vec<usize> = (0..s.kolejka.len()).filter(|&i| pasuje(&s.kolejka[i])).collect();
    if zakonczone { idx.into_iter().rev().nth(n as usize) } else { idx.into_iter().nth(n as usize) }
}

fn w_interfejsie(okno: &Weak<Okno>, stan: &Wspolny, f: impl FnOnce(&Okno) + Send + 'static) {
    let (o, s) = (okno.clone(), stan.clone());
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ok) = o.upgrade() {
            f(&ok);
            odswiez_widok(&ok, &s);
        }
    });
}

fn powiadom(okno: &Weak<Okno>, tekst: String) {
    let o = okno.clone();
    let t2 = tekst.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ok) = o.upgrade() {
            ok.set_powiadomienie(t2.into());
        }
    });
    let o = okno.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ok) = o.upgrade()
                && ok.get_powiadomienie().as_str() == tekst {
                    ok.set_powiadomienie("".into());
                }
        });
    });
}

/// Biblioteka z konta + instalacje (bez sieci: same instalacje).
async fn wczytaj(k: Option<&Klient>) -> Result<Vec<Wpis>> {
    let zainst = u::zainstalowane();
    let mut wpisy: Vec<Wpis> = Vec::new();
    if let Some(k) = k {
        let (gry, _) = biblioteka::biblioteka(k).await?;
        for g in biblioteka::posiadane_gry(&gry) {
            let Some(o) = &g.opis else { continue };
            let id = g.wydanie.external_id.clone();
            let gog = g.wydanie.platform_id == "gog";
            wpisy.push(Wpis {
                id: id.clone(),
                klucz: g.klucz.clone(),
                tytul: o.tytul.clone(),
                okladka_url: o.okladka.clone(),
                okladka: None,
                instalacje: if gog { zainst.iter().filter(|z| z.znacznik.product_id == id).cloned().collect() } else { vec![] },
                minuty: g.czas.as_ref().map(|c| c.minuty).unwrap_or(0),
                ostatnio: g.czas.as_ref().and_then(|c| c.ostatnio),
                systemy: o.systemy.clone(),
                gog,
                aktualizacja: None,
                opis: o.opis.clone(),
                gatunki: o.gatunki.iter().map(|(s, n)| nazwa_gatunku(s, n)).collect(),
                tlo_url: o.tlo.clone(),
            });
        }
    }
    for z in &zainst {
        if !wpisy.iter().any(|w| w.gog && w.id == z.znacznik.product_id) {
            wpisy.push(Wpis {
                id: z.znacznik.product_id.clone(),
                klucz: format!("gog_{}", z.znacznik.product_id),
                tytul: z.znacznik.tytul.clone(),
                instalacje: zainst.iter().filter(|x| x.znacznik.product_id == z.znacznik.product_id).cloned().collect(),
                gog: true,
                ..Default::default()
            });
        }
    }
    // okładki z pamięci podręcznej
    let kat = sciezki::pamiec_podreczna()?.join("okladki");
    for w in &mut wpisy {
        if let Some(u) = &w.okladka_url {
            let p = kat.join(format!("{:x}.img", md5::compute(u.replace(".webp", ".jpg"))));
            if p.is_file() {
                w.okladka = Some(p);
            }
        }
    }
    Ok(wpisy)
}

/// Nazwa, adres e-mail i awatar zalogowanego użytkownika (embed.gog.com/userData.json).
async fn konto_uzytkownika(k: Arc<Klient>, o: Weak<Okno>) {
    let Ok(v) = k.get_json::<serde_json::Value>("https://embed.gog.com/userData.json").await else { return };
    let (nazwa, email) = if anonim() {
        ("Player".to_string(), String::new())
    } else {
        (v["username"].as_str().unwrap_or_default().to_string(), v["email"].as_str().unwrap_or_default().to_string())
    };
    let awatar = match v["avatar"].as_str().filter(|a| a.starts_with("https://images.gog.com/") && !anonim()) {
        Some(a) => obraz_z_sieci(k.http(), &format!("{a}.jpg")).await,
        None => None,
    };
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ok) = o.upgrade().filter(|_| !k.zamkniety()) {
            ok.set_uzytkownik(nazwa.into());
            ok.set_konto_email(email.into());
            if awatar.is_some() {
                ok.set_awatar(obraz(&awatar));
                ok.set_ma_awatar(true);
            }
        }
    });
}

/// Baner „Polecane”: ostatnio grane (najpierw zainstalowane) gry z grafiką tła.
async fn pobierz_polecane(k: Arc<Klient>, okno: Weak<Okno>, stan: Wspolny) {
    let mut kandydaci: Vec<(bool, i64, u64, String, String)> = stan
        .lock()
        .unwrap()
        .wpisy
        .iter()
        .filter_map(|w| Some((w.instalacje.is_empty(), -w.ostatnio.unwrap_or(0), u64::MAX - w.minuty, w.id.clone(), w.tlo_url.clone()?)))
        .collect();
    kandydaci.sort();
    let mut ids = Vec::new();
    for (_, _, _, id, url) in kandydaci.into_iter().take(4) {
        if let Some(p) = obraz_z_sieci(k.http(), &url).await {
            let mut s = stan.lock().unwrap();
            s.tla.insert(id.clone(), p);
            ids.push(id);
        }
    }
    stan.lock().unwrap().polecane = ids;
    w_interfejsie(&okno, &stan, |_| {});
}

/// Pobiera brakujące okładki (w tle) i co kilka sztuk odświeża widok.
async fn pobierz_okladki(k: Arc<Klient>, okno: Weak<Okno>, stan: Wspolny) {
    let Ok(kat) = sciezki::pamiec_podreczna().map(|p| p.join("okladki")) else { return };
    let _ = std::fs::create_dir_all(&kat);
    let braki: Vec<(String, String)> = {
        let s = stan.lock().unwrap();
        s.wpisy.iter().filter(|w| w.okladka.is_none()).filter_map(|w| Some((w.id.clone(), w.okladka_url.clone()?))).collect()
    };
    use futures::StreamExt;
    let (k, kat) = (&k, &kat);
    let mut strumien = futures::stream::iter(braki)
        .map(|(id, url)| async move {
            // og-core podaje okładkę gamesdb w WebP; serwer obrazów GOG oddaje też JPG
            let url = url.replace(".webp", ".jpg");
            let p = kat.join(format!("{:x}.img", md5::compute(&url)));
            if !p.is_file() {
                let b = k.http().get(&url).send().await.ok()?.error_for_status().ok()?.bytes().await.ok()?;
                sciezki::zapisz_atomowo(&p, &b).ok()?;
            }
            Some((id, p))
        })
        .buffer_unordered(8);
    let mut n = 0;
    while let Some(w) = strumien.next().await {
        let Some((id, p)) = w else { continue };
        for w in stan.lock().unwrap().wpisy.iter_mut().filter(|w| w.id == id) {
            w.okladka = Some(p.clone());
        }
        n += 1;
        if n % 8 == 0 {
            w_interfejsie(&okno, &stan, |_| {});
        }
    }
    w_interfejsie(&okno, &stan, |_| {});
}

fn wpis_wybrany(stan: &Wspolny, i: i32) -> Option<Wpis> {
    let s = stan.lock().unwrap();
    let idx = *s.widok.get(usize::try_from(i).ok()?)?;
    s.wpisy.get(idx).cloned()
}

fn og_bin() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("og")))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("og"))
}

async fn przeladuj(k: Option<Arc<Klient>>, okno: Weak<Okno>, stan: Wspolny) {
    w_interfejsie(&okno, &stan, |o| o.set_ladowanie(true));
    match wczytaj(k.as_deref()).await {
        Ok(_) if k.as_ref().is_some_and(|k| k.zamkniety()) => {} // w międzyczasie wylogowano
        Ok(w) => {
            {
                let mut s = stan.lock().unwrap();
                s.wpisy = w;
                s.offline = k.is_none();
            }
            w_interfejsie(&okno, &stan, |o| o.set_ladowanie(false));
            if let Some(k) = k {
                // aktualizacje zainstalowanych gier w tle
                let (k2, o2, s2) = (k.clone(), okno.clone(), stan.clone());
                tokio::spawn(async move {
                    let inst: Vec<(String, Zainstalowana)> = s2
                        .lock()
                        .unwrap()
                        .wpisy
                        .iter()
                        .flat_map(|w| w.instalacje.iter().map(|i| (w.id.clone(), i.clone())))
                        .collect();
                    let ust = sciezki::UstawieniaOgolne::wczytaj();
                    let auto = ust.auto_aktualizacje;
                    let mut nowe = Vec::new();
                    for (id, g) in inst {
                        if let Ok(Some(wersja)) = instalacja::dostepna_aktualizacja(&k2, &g).await {
                            if s2.lock().unwrap().ogloszone.insert((id.clone(), wersja.clone())) {
                                nowe.push(format!("{} {wersja}", g.znacznik.tytul));
                            }
                            let mut do_aktualizacji = None;
                            for w in s2.lock().unwrap().wpisy.iter_mut().filter(|w| w.id == id) {
                                w.aktualizacja = Some(wersja.clone());
                                do_aktualizacji = Some(w.clone());
                            }
                            // raz na sesję: nieudana aktualizacja nie wraca do kolejki w pętli
                            let juz = s2.lock().unwrap().kolejka.iter().any(|z| z.wpis.id == id && z.system == g.znacznik.system && z.tryb == Tryb::Aktualizacja);
                            if auto && !juz && let Some(w) = do_aktualizacji {
                                let zad = nowe_zad(w, Tryb::Aktualizacja, g.znacznik.system.clone(), "en-US".into(), None, false);
                                dodaj_zad_bez_przelaczania(&tokio::runtime::Handle::current(), k2.clone(), o2.clone(), s2.clone(), zad);
                            }
                        }
                    }
                    if !nowe.is_empty() && !auto && ust.powiadomienia_aktualizacje() {
                        powiadom(&o2, tf("Updates available: {}", &[&nowe.join(", ")]));
                    }
                    w_interfejsie(&o2, &s2, |_| {});
                });
                pobierz_polecane(k.clone(), okno.clone(), stan.clone()).await;
                pobierz_okladki(k, okno, stan).await;
            }
        }
        Err(_) if k.as_ref().is_some_and(|k| k.zamkniety()) => {}
        Err(e) => {
            // bez sieci nadal pokazujemy zainstalowane gry, żeby dało się w nie grać
            if stan.lock().unwrap().wpisy.is_empty()
                && let Ok(w) = wczytaj(None).await {
                    let mut s = stan.lock().unwrap();
                    s.wpisy = w;
                    s.offline = true;
                }
            w_interfejsie(&okno, &stan, |o| o.set_ladowanie(false));
            powiadom(&okno, tf("Library: {}", &[&format!("{e:#}")]));
        }
    }
}

/// Dodaje zadanie do kolejki pobierania i budzi pracownika (jedno pobieranie naraz, w kolejności kolejki).
#[allow(clippy::too_many_arguments)]
fn do_kolejki_z(
    rt: &tokio::runtime::Handle,
    k: Arc<Klient>,
    okno: Weak<Okno>,
    stan: Wspolny,
    wpis: Wpis,
    tryb: Tryb,
    system: String,
    jezyk: String,
    katalog: Option<PathBuf>,
) {
    dodaj_zad(rt, k, okno, stan, nowe_zad(wpis, tryb, system, jezyk, katalog, false));
}

fn nowe_zad(wpis: Wpis, tryb: Tryb, system: String, jezyk: String, katalog: Option<PathBuf>, instalator: bool) -> Zad {
    Zad {
        wpis,
        tryb,
        system,
        jezyk,
        katalog,
        postep: Postep::default(),
        stan: StanZad::Oczekuje,
        opis: t("Waiting for its turn…").into(),
        ulamek: 0.0,
        calosc: 0,
        instalator,
        pobrane: 0,
        predkosc: 0.0,
        zostalo_s: 0,
        koniec: None,
        katalog_wyniku: None,
    }
}

fn dodaj_zad(rt: &tokio::runtime::Handle, k: Arc<Klient>, okno: Weak<Okno>, stan: Wspolny, zad: Zad) {
    dodaj_zad_z(rt, k, okno, stan, zad, true);
}

/// Jak `dodaj_zad`, ale bez przełączania na stronę Pobieranie (np. automatyczne aktualizacje).
fn dodaj_zad_bez_przelaczania(rt: &tokio::runtime::Handle, k: Arc<Klient>, okno: Weak<Okno>, stan: Wspolny, zad: Zad) {
    dodaj_zad_z(rt, k, okno, stan, zad, false);
}

fn dodaj_zad_z(rt: &tokio::runtime::Handle, k: Arc<Klient>, okno: Weak<Okno>, stan: Wspolny, zad: Zad, pokaz: bool) {
    let start = {
        let mut s = stan.lock().unwrap();
        if s.kolejka.iter().any(|z| {
            z.wpis.id == zad.wpis.id
                && z.system == zad.system
                && z.instalator == zad.instalator
                && matches!(z.stan, StanZad::Oczekuje | StanZad::Pobiera)
        }) {
            false
        } else {
            s.kolejka.push(zad);
            !std::mem::replace(&mut s.pracownik, true)
        }
    };
    if pokaz {
        w_interfejsie(&okno, &stan, |o| o.set_strona(2));
    } else {
        w_interfejsie(&okno, &stan, |_| {});
    }
    if start {
        rt.spawn(pracownik_kolejki(k, okno, stan));
    }
}

fn do_kolejki(rt: &tokio::runtime::Handle, k: Arc<Klient>, okno: Weak<Okno>, stan: Wspolny, wpis: Wpis, tryb: Tryb, system: String) {
    do_kolejki_z(rt, k, okno, stan, wpis, tryb, system, "en-US".into(), None);
}

async fn pracownik_kolejki(k: Arc<Klient>, okno: Weak<Okno>, stan: Wspolny) {
    loop {
        let nastepne = {
            let mut s = stan.lock().unwrap();
            match s.kolejka.iter().position(|z| z.stan == StanZad::Oczekuje) {
                Some(i) => {
                    s.kolejka[i].stan = StanZad::Pobiera;
                    s.kolejka[i].opis = t("Preparing…").into();
                    Some(s.kolejka[i].clone())
                }
                None => {
                    s.pracownik = false;
                    None
                }
            }
        };
        let Some(z) = nastepne else { break };
        wykonaj_zadanie(k.clone(), okno.clone(), stan.clone(), z).await;
    }
}

fn zmien_zad(stan: &Wspolny, postep: &Postep, f: impl FnOnce(&mut Zad)) {
    let mut s = stan.lock().unwrap();
    if let Some(z) = s.kolejka.iter_mut().find(|z| Arc::ptr_eq(&z.postep.id(), &postep.id())) {
        f(z);
    }
}

async fn wykonaj_zadanie(k: Arc<Klient>, okno: Weak<Okno>, stan: Wspolny, z: Zad) {
    let postep = z.postep.clone();
    let calosc = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let (p2, c2, s2, o2) = (postep.clone(), calosc.clone(), stan.clone(), okno.clone());
    let raport = tokio::spawn(async move {
        let mut poprzednio = (std::time::Instant::now(), 0u64);
        loop {
            tokio::time::sleep(Duration::from_millis(700)).await;
            let c = c2.load(std::sync::atomic::Ordering::Relaxed);
            let b = p2.bajty();
            let teraz = std::time::Instant::now();
            let predkosc = (b.saturating_sub(poprzednio.1)) as f64 / teraz.duration_since(poprzednio.0).as_secs_f64().max(0.01);
            poprzednio = (teraz, b);
            if c > 0 {
                zmien_zad(&s2, &p2, |z| {
                    z.calosc = c;
                    z.pobrane = b;
                    z.ulamek = (b as f32 / c as f32).min(1.0);
                    z.predkosc = if p2.wstrzymane() { 0.0 } else { predkosc };
                    z.zostalo_s = if predkosc > 1.0 { ((c.saturating_sub(b)) as f64 / predkosc) as u64 } else { 0 };
                    z.opis = String::new();
                });
                w_interfejsie(&o2, &s2, |_| {});
            }
        }
    });
    let plan = |p: &instalacja::Plan| {
        calosc.store(p.do_pobrania.max(1), std::sync::atomic::Ordering::Relaxed);
    };
    let wpis = &z.wpis;
    if z.instalator {
        let c3 = calosc.clone();
        let w = instalacja::pobierz_instalator(&k, &wpis.id, &z.system, &z.jezyk, z.katalog.as_deref(), postep.clone(), |_, r, _| {
            c3.store(r.max(1), std::sync::atomic::Ordering::Relaxed);
        })
        .await;
        raport.abort();
        let anulowane = postep.anulowane();
        let opis = match &w {
            Ok(p) => tf(
                "Done: {} file(s), MD5 verified: {}, in {}",
                &[
                    &p.len(),
                    &p.iter().filter(|x| x.md5.is_some()).count(),
                    &p.first().and_then(|x| x.sciezka.parent()).map(|x| x.display().to_string()).unwrap_or_default(),
                ],
            ),
            Err(_) if anulowane => t("Cancelled.").into(),
            Err(e) => tf("Error: {}", &[&format!("{e:#}")]),
        };
        let kat = w.as_ref().ok().and_then(|p| p.first().and_then(|x| x.sciezka.parent().map(PathBuf::from)));
        zmien_zad(&stan, &postep, |zz| {
            zz.stan = if w.is_ok() { StanZad::Gotowe } else if anulowane { StanZad::Anulowane } else { StanZad::Blad };
            zz.ulamek = if w.is_ok() { 1.0 } else { zz.ulamek };
            zz.opis = opis.clone();
            zz.koniec = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).ok();
            zz.katalog_wyniku = kat.clone();
            zz.predkosc = 0.0;
        });
        if let Ok(p) = &w
            && let Some(kat) = p.first().and_then(|x| x.sciezka.parent())
        {
            otworz(kat);
        }
        if !anulowane && sciezki::UstawieniaOgolne::wczytaj().powiadomienia_pobieranie() {
            powiadom(&okno, format!("{}: {opis}", wpis.tytul));
        }
        w_interfejsie(&okno, &stan, |_| {});
        return;
    }
    let wynik = match z.tryb {
        Tryb::Instalacja => {
            let baza = z.katalog.clone().unwrap_or_else(|| instalacja::katalog_domyslny().unwrap_or_else(|_| PathBuf::from(".")));
            match System::z_tekstu(&z.system) {
                Ok(System::Linux) => instalacja::instaluj_linux(&k, &wpis.id, &z.jezyk, &baza, postep.clone(), plan).await,
                Ok(s) => instalacja::instaluj_v2(&k, &wpis.id, s, &z.jezyk, &baza, postep.clone(), plan).await,
                Err(e) => Err(e),
            }
        }
        tryb => match wpis.instalacje.iter().find(|i| i.znacznik.system == z.system).or(wpis.instalacje.first()) {
            Some(g) => instalacja::aktualizuj(&k, g, tryb, postep.clone(), plan).await,
            None => Err(anyhow::anyhow!(t("the game is not installed"))),
        },
    };
    raport.abort();
    let anulowane = postep.anulowane();
    let opis = match &wynik {
        Ok(w) => tf("Done: {} {} ({}), {} files, {}", &[&w.tytul, &w.wersja, &w.system, &w.pliki, &mb(w.bajty)]),
        Err(_) if anulowane => t("Cancelled – installing again continues with the files already downloaded.").into(),
        Err(e) => tf("Error: {}", &[&format!("{e:#}")]),
    };
    let kat = wynik.as_ref().ok().and_then(|w| u::zainstalowane().into_iter().find(|g| g.znacznik.product_id == w.product_id && g.znacznik.system == w.system).map(|g| g.katalog));
    zmien_zad(&stan, &postep, |zz| {
        zz.stan = if wynik.is_ok() { StanZad::Gotowe } else if anulowane { StanZad::Anulowane } else { StanZad::Blad };
        zz.ulamek = if wynik.is_ok() { 1.0 } else { zz.ulamek };
        zz.opis = opis.clone();
        zz.koniec = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).ok();
        zz.katalog_wyniku = kat.clone();
        zz.predkosc = 0.0;
    });
    if !anulowane && sciezki::UstawieniaOgolne::wczytaj().powiadomienia_pobieranie() {
        powiadom(&okno, format!("{}: {opis}", wpis.tytul));
    }
    przeladuj(Some(k), okno, stan).await;
}

/// Plik obrazu z pamięci podręcznej (pobiera, jeśli trzeba).
async fn obraz_z_sieci(http: &reqwest::Client, url: &str) -> Option<PathBuf> {
    let kat = sciezki::pamiec_podreczna().ok()?.join("obrazy");
    let _ = std::fs::create_dir_all(&kat);
    let p = kat.join(format!("{:x}.img", md5::compute(url)));
    if !p.is_file() {
        let b = http.get(url).send().await.ok()?.error_for_status().ok()?.bytes().await.ok()?;
        sciezki::zapisz_atomowo(&p, &b).ok()?;
    }
    Some(p)
}

/// Lista „najważniejszych cech” ze sklepu: pozycje listy, tytuł do dwukropka lub pierwszego zdania.
fn cechy_z_tekstu(tekst: &str) -> Vec<Cecha> {
    tekst
        .lines()
        .map(|l| l.trim().trim_start_matches(['-', '•', '*', '–']).trim())
        .filter(|l| l.len() > 3)
        .take(4)
        .map(|l| {
            let (a, b) = match l.split_once(": ").or_else(|| l.split_once(" – ")).or_else(|| l.split_once(" - ")) {
                Some((a, b)) if a.chars().count() < 70 => (a.to_string(), b.to_string()),
                _ => match l.split_once(". ") {
                    Some((a, b)) if a.chars().count() < 90 => (format!("{a}."), b.to_string()),
                    _ => (l.to_string(), String::new()),
                },
            };
            Cecha { tytul: a.into(), opis: b.into() }
        })
        .collect()
}

fn wynik_tekst(w: i64, wyswietlanie: i32) -> String {
    match wyswietlanie {
        2 => format!("{}:{:02}", w / 60, w % 60),
        3 => format!("{}:{:02}.{:03}", w / 60000, (w / 1000) % 60, w % 1000),
        _ => w.to_string(),
    }
}

/// Wpisy jednej tablicy wyników na stronie gry: 10 najlepszych i miejsce gracza.
async fn wczytaj_tablice(_rt: &tokio::runtime::Handle, k: Arc<Klient>, o: Weak<Okno>, st: Wspolny, i: i32) {
    let Some((g, tab)) = st.lock().unwrap().wyniki_gry.as_ref().and_then(|(_, g, ts)| ts.get(i as usize).map(|x| (g.clone(), x.clone()))) else { return };
    let o0 = o.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ok) = o0.upgrade() {
            ok.set_sg_wyniki_opis(t("Loading leaderboard…").into());
        }
    });
    let (mut wpisy, razem) = g.wpisy(&k, tab.id, "range_start=0&range_end=9").await.unwrap_or_default();
    let moje: u64 = g.uid.parse().unwrap_or(0);
    let (ja, _) = g.wpisy(&k, tab.id, &format!("user={}&count_before=0&count_after=0", g.uid)).await.unwrap_or_default();
    let moj = ja.into_iter().find(|w| w.uid == moje);
    if let Some(m) = &moj
        && !wpisy.iter().any(|w| w.uid == moje) {
            wpisy.push(m.clone());
        }
    // nazwy graczy (z pamięci albo users.gog.com)
    let brak: Vec<u64> = {
        let s = st.lock().unwrap();
        wpisy.iter().map(|w| w.uid).filter(|u| !s.gracze.contains_key(u)).collect()
    };
    for u in brak {
        if let Ok(v) = k.get_json::<serde_json::Value>(&format!("{}/users/{u}", og_core::stale::USERS)).await
            && let Some(n) = v["username"].as_str() {
                st.lock().unwrap().gracze.insert(u, n.to_string());
            }
    }
    let wiersze: Vec<WpisWyniku> = {
        let s = st.lock().unwrap();
        wpisy
            .iter()
            .map(|w| WpisWyniku {
                miejsce: format!("{}.", w.miejsce).into(),
                gracz: if w.uid == moje {
                    t("You").into()
                } else {
                    s.gracze.get(&w.uid).cloned().unwrap_or_else(|| "—".into()).into()
                },
                wynik: wynik_tekst(w.wynik, tab.wyswietlanie).into(),
                ja: w.uid == moje,
            })
            .collect()
    };
    let aktualna = st.lock().unwrap().wyniki_gry.as_ref().is_some_and(|(_, _, ts)| ts.get(i as usize).is_some_and(|x| x.id == tab.id));
    if !aktualna {
        return;
    }
    let opis = match &moj {
        Some(m) => tf("{} entries · your rank: {}", &[&razem, &m.miejsce]),
        None if razem == 0 => t("No scores yet.").to_string(),
        None => tf("{} entries · you have no score here yet", &[&razem]),
    };
    let _ = slint::invoke_from_event_loop(move || {
        // użytkownik mógł w międzyczasie wybrać inną tablicę
        if let Some(ok) = o.upgrade().filter(|ok| ok.get_sg_tablica() == i) {
            ok.set_sg_wyniki(ModelRc::new(VecModel::from(wiersze)));
            ok.set_sg_wyniki_opis(opis.into());
        }
    });
}

/// Strona gry: opis, zrzuty, DLC, dziennik zmian.
fn otworz_strone(rt: &tokio::runtime::Handle, k: Option<Arc<Klient>>, okno: &Okno, stan: &Wspolny, i: i32) {
    let Some(w) = wpis_wybrany(stan, i) else { return };
    okno.set_strona(5);
    okno.set_sg_zakladka(0);
    okno.set_sg_zrzut(0);
    okno.set_sg_tytul(w.tytul.clone().into());
    okno.set_sg_okladka(obraz(&w.okladka));
    let tlo = stan.lock().unwrap().tla.get(&w.id).cloned();
    okno.set_sg_tlo(obraz(&tlo.or_else(|| w.okladka.clone())));
    okno.set_sg_opis_krotki(w.opis.chars().take(260).collect::<String>().into());
    okno.set_sg_cechy_lista(ModelRc::new(VecModel::from(Vec::<Cecha>::new())));
    okno.set_sg_tagi_lista(ModelRc::new(VecModel::from(w.gatunki.iter().map(SharedString::from).collect::<Vec<_>>())));
    okno.set_sg_opis("".into());
    okno.set_sg_cechy("".into());
    okno.set_sg_tagi("".into());
    okno.set_sg_info("".into());
    okno.set_sg_dziennik("".into());
    okno.set_sg_zrzuty(ModelRc::new(VecModel::from(Vec::<Image>::new())));
    okno.set_sg_dlc(ModelRc::new(VecModel::from(Vec::<DlcWiersz>::new())));
    okno.set_sg_tablice(ModelRc::new(VecModel::from(Vec::<SharedString>::new())));
    okno.set_sg_tablica(0);
    okno.set_sg_wyniki(ModelRc::new(VecModel::from(Vec::<WpisWyniku>::new())));
    okno.set_sg_wyniki_opis("".into());
    {
        let mut s = stan.lock().unwrap();
        s.wyniki_gry = None;
        s.strona_gry = w.id.clone();
    }
    if let Some(k) = k.clone().filter(|_| w.gog) {
        // tabele wyników (tylko gry z usługami Galaxy)
        let (o, st, id, h) = (okno.as_weak(), stan.clone(), w.id.clone(), rt.clone());
        rt.spawn(async move {
            let Ok((cid, sek)) = instalacja::dane_klienta(&k, &id, System::Windows, None).await else { return };
            let Ok(g) = og_core::wyniki::polacz(&k, &cid, &sek).await else { return };
            let Ok(tablice) = g.tablice(&k, &[]).await else { return };
            if tablice.is_empty() {
                return;
            }
            let nazwy: Vec<SharedString> = tablice.iter().map(|t| SharedString::from(if t.nazwa.is_empty() { &t.klucz } else { &t.nazwa })).collect();
            {
                let mut s = st.lock().unwrap();
                // użytkownik zdążył przejść do innej gry
                if s.strona_gry != id {
                    return;
                }
                s.wyniki_gry = Some((id, g, tablice));
            }
            let (o2, st2) = (o.clone(), st.clone());
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ok) = o2.upgrade() {
                    ok.set_sg_tablice(ModelRc::new(VecModel::from(nazwy)));
                }
            });
            wczytaj_tablice(&h, k, o, st2, 0).await;
        });
    }
    let Some(k) = k.filter(|_| w.gog) else {
        okno.set_sg_opis(t("Details are available for GOG games after signing in.").into());
        return;
    };
    okno.set_sg_ladowanie(true);
    let o = okno.as_weak();
    // odpowiedzi dla gry, której strony już nie ma na ekranie, są pomijane
    let (st, id) = (stan.clone(), w.id.clone());
    let aktualna = move || st.lock().unwrap().strona_gry == id;
    rt.spawn(async move {
        let wynik = og_core::sklep::szczegoly(&k, &w.id, jezyk::locale_gog()).await;
        if !aktualna() {
            return;
        }
        // najpierw teksty, obrazy potem
        let s = match wynik {
            Ok(s) => s,
            Err(e) => {
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ok) = o.upgrade() {
                        ok.set_sg_ladowanie(false);
                        ok.set_sg_opis(tf("Could not load the game page: {}", &[&format!("{e:#}")]).into());
                    }
                });
                return;
            }
        };
        let (tlo_url, zrzuty_url) = (s.tlo.clone(), s.zrzuty.clone());
        let o2 = o.clone();
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ok) = o2.upgrade() else { return };
            ok.set_sg_ladowanie(false);
            let mut info = Vec::new();
            if let Some(d) = &s.data_wydania {
                info.push(tf("Released {}", &[d]));
            }
            if !s.producenci.is_empty() {
                info.push(s.producenci.join(", "));
            }
            if let Some(w) = &s.wydawca {
                info.push(tf("publisher {}", &[w]));
            }
            info.push(t("Owned on GOG • DRM-free").into());
            ok.set_sg_info(info.join("  •  ").into());
            ok.set_sg_opis(s.opis.into());
            ok.set_sg_cechy_lista(ModelRc::new(VecModel::from(cechy_z_tekstu(&s.cechy))));
            ok.set_sg_cechy(s.cechy.into());
            if !s.tagi.is_empty() {
                ok.set_sg_tagi_lista(ModelRc::new(VecModel::from(s.tagi.iter().take(6).map(SharedString::from).collect::<Vec<_>>())));
            }
            ok.set_sg_tagi(s.tagi.join("  ·  ").into());
            ok.set_sg_dziennik(s.dziennik.into());
            let d: Vec<DlcWiersz> = s.dlc.into_iter().map(|d| DlcWiersz { tytul: d.tytul.into(), posiadane: d.posiadane }).collect();
            ok.set_sg_dlc(ModelRc::new(VecModel::from(d)));
        });
        if let Some(u) = tlo_url
            && let Some(p) = obraz_z_sieci(k.http(), &u).await
            && aktualna() {
                let o3 = o.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ok) = o3.upgrade() {
                        ok.set_sg_tlo(obraz(&Some(p)));
                    }
                });
            }
        use futures::StreamExt;
        let pliki: Vec<Option<PathBuf>> = futures::stream::iter(zrzuty_url.into_iter().take(20))
            .map(|u| {
                let k = k.clone();
                async move { obraz_z_sieci(k.http(), &u).await }
            })
            .buffered(6)
            .collect()
            .await;
        if !aktualna() {
            return;
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ok) = o.upgrade() {
                let z: Vec<Image> = pliki.into_iter().flatten().map(|p| obraz(&Some(p))).collect();
                ok.set_sg_zrzuty(ModelRc::new(VecModel::from(z)));
            }
        });
    });
}

/// Języki w oknie instalacji; polski, potem angielski na początku, jeśli są.
fn ustaw_jezyki(ok: &Okno, mut j: Vec<String>) {
    if j.is_empty() {
        j.push("en-US".into());
    }
    j.sort_by_key(|x| match x.as_str() {
        "pl-PL" | "pl" => 0,
        "en-US" | "en" => 1,
        _ => 2,
    });
    ok.set_dlg_jezyki(ModelRc::new(VecModel::from(j.into_iter().map(SharedString::from).collect::<Vec<_>>())));
    ok.set_dlg_jezyk_indeks(0);
}

/// Wartości listy „Limit prędkości” (MB/s, 0 = bez limitu) – w tej kolejności co w interfejsie.
const LIMITY_MB: [u64; 7] = [0, 1, 2, 5, 10, 25, 50];

/// Wolne i zajęte miejsce na dysku z domyślnym katalogiem gier.
fn odswiez_dysk(okno: &Okno) {
    let Ok(kat) = instalacja::katalog_domyslny() else { return };
    let Some((razem, wolne)) = sciezki::dysk(&kat) else { return };
    let zajete = razem.saturating_sub(wolne);
    okno.set_dysk_wolne(tf("{} free", &[&gb(wolne)]).into());
    okno.set_dysk_opis(tf("{} used of {}", &[&gb(zajete), &gb(razem)]).into());
    okno.set_dysk_zajete(if razem > 0 { zajete as f32 / razem as f32 } else { 0.0 });
}

/// Plik autostartu (XDG) uruchamiający OpenGalaxy w zasobniku.
fn ustaw_autostart(wlacz: bool) -> Result<()> {
    let kat = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .ok_or_else(|| anyhow::anyhow!("no HOME"))?
        .join("autostart");
    let plik = kat.join("opengalaxy.desktop");
    if wlacz {
        std::fs::create_dir_all(&kat)?;
        let exe = sciezki::plik_programu().ok_or_else(|| anyhow::anyhow!("no executable path"))?;
        std::fs::write(
            &plik,
            format!(
                "[Desktop Entry]\nType=Application\nName=OpenGalaxy\nComment=GOG client for Linux\nExec={} --zasobnik\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
                exec_desktop(&exe)
            ),
        )?;
    } else if plik.exists() {
        std::fs::remove_file(&plik)?;
    }
    Ok(())
}

fn wczytaj_ustawienia(okno: &Okno) {
    let u = sciezki::UstawieniaOgolne::wczytaj();
    instalacja::ustaw_limit(u.limit_teraz() * 1024 * 1024);
    okno.set_ust_auto_aktualizacje(u.auto_aktualizacje);
    okno.set_ust_harmonogram(u.limit_od.is_some() && u.limit_do.is_some());
    okno.set_ust_limit_od(u.limit_od.unwrap_or(22) as i32);
    okno.set_ust_limit_do(u.limit_do.unwrap_or(8) as i32);
    okno.set_ust_pow_pobieranie(u.powiadomienia_pobieranie());
    okno.set_ust_pow_aktualizacje(u.powiadomienia_aktualizacje());
    okno.set_ust_pow_chmura(u.powiadomienia_chmura());
    okno.set_ust_autostart(u.autostart as i32);
    okno.set_ust_start_strona(u.strona_startowa.min(2) as i32);
    okno.set_ust_katalog_instalatorow(if anonim() { "~/Games/OpenGalaxy/Installers".into() } else { instalacja::katalog_instalatorow().map(|p| p.display().to_string()).unwrap_or_default().into() });
    odswiez_dysk(okno);
    okno.set_limit_indeks(LIMITY_MB.iter().position(|&x| x == u.limit_pobierania_mb).unwrap_or(0) as i32);
    okno.set_ust_czas_gry(u.czas_gry());
    okno.set_ust_chmura(u.chmura());
    okno.set_ust_sdk(u.sdk());
    okno.set_ust_obecnosc(u.obecnosc);
    okno.set_ust_zasobnik(u.zasobnik());
    okno.set_ust_katalog(if anonim() { "~/Games/OpenGalaxy".into() } else { instalacja::katalog_domyslny().map(|p| p.display().to_string()).unwrap_or_default().into() });
    let mut r: Vec<SharedString> = vec![t("default").into()];
    r.extend(u::wykryj_runnery().into_iter().map(|r| SharedString::from(r.nazwa)));
    okno.set_runnery(ModelRc::new(VecModel::from(r)));
}

/// Switches the interface language (Slint `@tr` texts and Rust texts).
fn wybierz_jezyk(okno: &Okno, j: &str) {
    jezyk::ustaw(j);
    okno.set_jezyk_pl(j == "pl");
    // "" selects the English source texts
    if let Err(e) = slint::select_bundled_translation(if j == "en" { "" } else { j }) {
        eprintln!("translation {j}: {e:?}");
    }
    okno.set_ust_jezyk_indeks(jezyk::JEZYKI.iter().position(|x| *x == j).unwrap_or(0) as i32);
}

fn szczegoly(rt: &tokio::runtime::Handle, k: Option<Arc<Klient>>, okno: &Okno, stan: &Wspolny, i: i32) {
    let Some(w) = wpis_wybrany(stan, i) else { return };
    // chmura: stan ostatniej synchronizacji
    let st = sciezki::dane().map(|d| d.join("chmura").join(format!("{}.json", w.id))).ok();
    let zsync = st.as_ref().and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok());
    okno.set_szczegoly_chmura_ok(zsync.is_some());
    okno.set_szczegoly_chmura_stan(
        if zsync.is_some() {
            t("Up to date")
        } else if !sciezki::UstawieniaOgolne::wczytaj().chmura() {
            t("Off")
        } else {
            t("Not synced yet")
        }
        .into(),
    );
    let chm = match zsync {
        Some(c) => tf(
            "Last sync: {}",
            &[&chmura::iso_z_czasu(c.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)).replace('T', " ").get(..16).unwrap_or("").to_string()],
        ),
        None if w.instalacje.iter().any(|i| i.znacznik.system == "windows") => t("Syncs the next time you start the game.").into(),
        None => t("Not synced.").into(),
    };
    okno.set_szczegoly_chmura(chm.into());
    okno.set_szczegoly_osiagniecia("…".into());
    okno.set_osg_zdobyte(0);
    okno.set_osg_wszystkie(0);
    okno.set_osg_ikony(ModelRc::new(VecModel::from(Vec::<Image>::new())));
    // runner tej gry
    let ust = u::Ustawienia::wczytaj(&w.id);
    let runnery = okno.get_runnery();
    let idx = ust.runner.and_then(|r| (0..slint::Model::row_count(&runnery)).find(|&j| slint::Model::row_data(&runnery, j).is_some_and(|x| x == r.as_str())));
    okno.set_runner_indeks(idx.unwrap_or(0) as i32);
    let systemy_dom: Vec<SharedString> = vec!["linux".into(), "windows".into()];
    okno.set_systemy_wybranej(ModelRc::new(VecModel::from(systemy_dom)));
    okno.set_system_indeks(0);
    let Some(k) = k else {
        okno.set_szczegoly_osiagniecia(t("Offline mode.").into());
        return;
    };
    let o = okno.as_weak();
    let s = stan.clone();
    // odpowiedź może przyjść, gdy zaznaczona jest już inna gra
    let id = w.id.clone();
    let zaznaczona = move |ok: &Okno| wpis_wybrany(&s, ok.get_wybrana()).is_some_and(|x| x.id == id);
    rt.spawn(async move {
        // dostępne systemy instalacji
        if w.gog && w.instalacje.is_empty()
            && let Ok(d) = instalacja::dostepnosc(&k, &w.id).await {
                let sys: Vec<String> = d.systemy().iter().map(|x| x.cs().to_string()).collect();
                let (o2, z) = (o.clone(), zaznaczona.clone());
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ok) = o2.upgrade().filter(z) {
                        let m: Vec<SharedString> = sys.iter().map(|x| x.into()).collect();
                        ok.set_systemy_wybranej(ModelRc::new(VecModel::from(m)));
                        ok.set_system_indeks(0);
                    }
                });
            }
        // osiągnięcia
        let tekst = if !w.gog {
            t("A game from another platform.").to_string()
        } else {
            match instalacja::dane_klienta(&k, &w.id, System::Windows, None).await {
                Ok((cid, _)) => {
                    let uid = k.tokeny().await.map(|t| t.user_id).unwrap_or_default();
                    match k.get_json::<serde_json::Value>(&format!("https://gameplay.gog.com/clients/{cid}/users/{uid}/achievements")).await {
                        Ok(v) => {
                            let l = v["items"].as_array().cloned().unwrap_or_default();
                            if l.is_empty() {
                                t("The game has no GOG achievements.").into()
                            } else {
                                let zdobyte: Vec<&serde_json::Value> = l.iter().filter(|a| a["date_unlocked"].is_string()).collect();
                                let z = zdobyte.len();
                                let adresy: Vec<String> = zdobyte.iter().filter_map(|a| a["image_url_unlocked"].as_str().map(String::from)).take(5).collect();
                                let mut pliki = Vec::new();
                                for u in adresy {
                                    if let Some(p) = obraz_z_sieci(k.http(), &u).await {
                                        pliki.push(p);
                                    }
                                }
                                let (o3, wszystkie, zz) = (o.clone(), l.len(), zaznaczona.clone());
                                let _ = slint::invoke_from_event_loop(move || {
                                    if let Some(ok) = o3.upgrade().filter(zz) {
                                        ok.set_osg_zdobyte(z as i32);
                                        ok.set_osg_wszystkie(wszystkie as i32);
                                        let ik: Vec<Image> = pliki.into_iter().map(|p| obraz(&Some(p))).collect();
                                        ok.set_osg_ikony(ModelRc::new(VecModel::from(ik)));
                                    }
                                });
                                format!("{z} / {} ({:.0}%)", l.len(), z as f64 * 100.0 / l.len() as f64)
                            }
                        }
                        Err(_) => t("No data.").into(),
                    }
                }
                Err(_) => t("The game does not use Galaxy services.").into(),
            }
        };
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ok) = o.upgrade().filter(zaznaczona) {
                ok.set_szczegoly_osiagniecia(tekst.into());
            }
        });
    });
}

fn znajomi_i_pusher(rt: &tokio::runtime::Handle, k: Arc<Klient>, okno: Weak<Okno>, stan: Wspolny) {
    let (k2, o2) = (k.clone(), okno.clone());
    let s2 = stan.clone();
    let odswiez_znajomych = move || {
        let (k, o, st) = (k2.clone(), o2.clone(), s2.clone());
        async move {
            if let Ok(l) = spolecznosc::znajomi(&k).await {
                let mut wiersze = Vec::new();
                for z in &l {
                    let gra = match &z.obecnosc.gra {
                        Some(g) => spolecznosc::tytul_gry(&k, g).await.unwrap_or_else(|| g.clone()),
                        None => String::new(),
                    };
                    let awatar = match &z.awatar {
                        Some(a) => obraz_z_sieci(k.http(), &a.replace("{formatter}", "").replace("{ext}", "jpg")).await,
                        None => None,
                    };
                    wiersze.push((z.nazwa.clone(), z.obecnosc.stan.clone(), gra, z.obecnosc.stan != "offline", z.nieprzeczytane, awatar));
                }
                st.lock().unwrap().znajomi = l;
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ok) = o.upgrade() {
                        let m: Vec<ZnajomyWiersz> = wiersze
                            .into_iter()
                            .map(|(n, s, g, on, nie, aw)| ZnajomyWiersz {
                                nazwa: n.into(),
                                stan: opis_stanu(&s).into(),
                                gra: g.into(),
                                online: on,
                                nieprzeczytane: nie as i32,
                                ma_awatar: aw.is_some(),
                                awatar: obraz(&aw),
                            })
                            .collect();
                        ok.set_znajomi(ModelRc::new(VecModel::from(m)));
                    }
                });
            }
        }
    };
    let pierwsze = odswiez_znajomych.clone();
    let wspolny = stan.clone();
    let z1 = rt.spawn(async move { pierwsze().await }).abort_handle();
    let z2 = rt.spawn(async move {
        while !k.zamkniety() {
            let (s, o, odsw) = (stan.clone(), okno.clone(), odswiez_znajomych.clone());
            let mut do_odswiezenia = false;
            let _ = pusher::sluchaj(&k, pusher::TEMATY, |z| {
                let opis = opis_zdarzenia(&z, &s.lock().unwrap().znajomi);
                if z.temat.starts_with("presence") || z.temat.starts_with("friends") || z.temat.starts_with("chat") {
                    do_odswiezenia = true;
                }
                if z.temat.starts_with("chat")
                    && let Some((_, pokoj)) = s.lock().unwrap().czat.clone() {
                        tokio::spawn(wczytaj_rozmowe(k.clone(), o.clone(), s.clone(), pokoj, false));
                    }
                // własne wiadomości (z innego urządzenia) i zdarzenia techniczne nie trafiają do listy
                if let Some((opis, dymek)) = opis {
                    {
                        let mut s = s.lock().unwrap();
                        s.zdarzenia.push(opis.clone());
                        // lista pokazuje ostatnie 40; program potrafi działać w zasobniku tygodniami
                        if s.zdarzenia.len() > 400 {
                            s.zdarzenia.drain(..200);
                            s.przeczytane = s.przeczytane.saturating_sub(200);
                        }
                    }
                    if dymek {
                        powiadom(&o, opis);
                    }
                }
                w_interfejsie(&o, &s, |_| {});
                if do_odswiezenia {
                    let f = odsw.clone();
                    tokio::spawn(async move { f().await });
                    do_odswiezenia = false;
                }
            })
            .await;
            tokio::time::sleep(Duration::from_secs(10)).await;
        }
    });
    wspolny.lock().unwrap().zadania_konta.extend([z1, z2.abort_handle()]);
}

/// Zdarzenie z serwera powiadomień w języku interfejsu: (tekst, czy pokazać dymek).
/// `None` – zdarzenie bez znaczenia dla użytkownika (np. jego własna wiadomość).
fn opis_zdarzenia(z: &pusher::Zdarzenie, znajomi: &[spolecznosc::Znajomy]) -> Option<(String, bool)> {
    let klucz = z.tresc["key"].as_str().unwrap_or("");
    let d = &z.tresc["data"];
    let tekst = |v: &serde_json::Value| v.as_str().map(String::from).unwrap_or_else(|| if v.is_null() { String::new() } else { v.to_string() });
    let nazwa = |id: &str| znajomi.iter().find(|f| f.id == id).map(|f| f.nazwa.clone()).unwrap_or_else(|| id.to_string());
    if z.temat.starts_with("chat") {
        if klucz.contains("ForSender") {
            return None;
        }
        let od = [&d["sender"]["username"], &d["sender_username"], &d["from"]["username"], &d["username"]]
            .into_iter()
            .map(tekst)
            .find(|x| !x.is_empty())
            .unwrap_or_else(|| nazwa(&tekst(&d["from_user_id"])));
        let tresc = tekst(&d["message_content"]);
        if tresc.is_empty() {
            return None;
        }
        return Some((tf("{}: {}", &[&od, &tresc]), true));
    }
    match z.temat.as_str() {
        "presence" => {
            let id = tekst(&d["user_id"]);
            let st = opis_stanu(d["presence"].as_str().unwrap_or("offline"));
            Some((tf("{} is now {}", &[&nazwa(&id), &st]), false))
        }
        "own_presence" => None,
        t if t.starts_with("friends") => Some((t_zdarzenie_znajomych(klucz), true)),
        "user_notification" | "announcement" => {
            let tytul = [&d["title"], &d["subject"], &d["message"]].into_iter().map(tekst).find(|x| !x.is_empty()).unwrap_or_default();
            Some((if tytul.is_empty() { t("New GOG notification").to_string() } else { tytul }, true))
        }
        "gameplay" => None,
        _ => None,
    }
}

fn t_zdarzenie_znajomych(klucz: &str) -> String {
    let k = klucz.to_lowercase();
    if k.contains("invit") {
        t("New friend invitation").into()
    } else if k.contains("remov") || k.contains("delet") {
        t("A friend was removed").into()
    } else {
        t("Your friends list changed").into()
    }
}

/// Po oddaniu wskaźnika menedżerowi okien (przeciąganie, zmiana rozmiaru) zwolnienie przycisku
/// myszy nie dociera już do aplikacji. Bez tego Slint uważałby przycisk za wciąż wciśnięty
/// i kierował wszystkie kolejne kliknięcia do paska tytułu – okno przestawałoby reagować.
fn zwolnij_wskaznik(ok: &Okno) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let o = ok.as_weak();
    slint::Timer::single_shot(Duration::from_millis(1), move || {
        if let Some(ok) = o.upgrade() {
            let w = ok.window();
            w.dispatch_event(WindowEvent::PointerReleased { position: slint::LogicalPosition::new(-1.0, -1.0), button: PointerEventButton::Left });
            w.dispatch_event(WindowEvent::PointerExited);
        }
    });
}

fn opis_stanu(s: &str) -> &'static str {
    match s {
        "online" => t("online"),
        "away" => t("away"),
        _ => t("offline"),
    }
}

/// Wiadomości otwartej rozmowy; oznacza je jako przeczytane.
async fn wczytaj_rozmowe(k: Arc<Klient>, okno: Weak<Okno>, stan: Wspolny, pokoj: String, pokaz_ladowanie: bool) {
    if pokaz_ladowanie {
        w_interfejsie(&okno, &stan, |o| o.set_czat_ladowanie(true));
    }
    let moj = k.tokeny().await.map(|t| t.user_id).unwrap_or_default();
    let wynik = czat::wiadomosci(&k, &pokoj, None).await;
    // rozmowa mogła się zmienić w międzyczasie
    if stan.lock().unwrap().czat.as_ref().map(|c| &c.1) != Some(&pokoj) {
        return;
    }
    match wynik {
        Ok(l) => {
            let ostatnia = l.last().filter(|w| w.od_id != moj).map(|w| w.id.clone());
            let rt = tokio::runtime::Handle::current();
            let mut poprzedni_dzien = String::new();
            let wiersze: Vec<(String, bool, String, String, String)> = l
                .iter()
                .map(|w| {
                    let (dzien, godz) = czas_wiadomosci(w.data);
                    let nowy = if dzien != poprzedni_dzien { dzien.clone() } else { String::new() };
                    poprzedni_dzien = dzien;
                    (w.tresc.clone(), w.od_id == moj, godz, w.od_nazwa.clone(), nowy)
                })
                .collect();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ok) = okno.upgrade() {
                    let m: Vec<WiadomoscCzatu> = wiersze
                        .into_iter()
                        .map(|(t, moja, c, n, d)| WiadomoscCzatu { tresc: t.into(), moja, czas: c.into(), nadawca: n.into(), nowy_dzien: d.into() })
                        .collect();
                    ok.set_czat_wiadomosci(ModelRc::new(VecModel::from(m)));
                    ok.set_czat_ladowanie(false);
                    ok.set_czat_stan("".into());
                    // przeczytane tylko wtedy, gdy rozmowa jest naprawdę na ekranie (nie w tle ani w zasobniku)
                    if let Some(id) = ostatnia
                        && ok.get_strona() == 3 && ok.window().is_visible() {
                            rt.spawn(async move { czat::przeczytane(&k, &pokoj, &id).await });
                        }
                }
            });
        }
        Err(e) => w_interfejsie(&okno, &stan, move |o| {
            o.set_czat_ladowanie(false);
            o.set_czat_stan(tf("Chat: {}", &[&format!("{e:#}")]).into());
        }),
    }
}

/// („Dzisiaj” / data, godzina) z czasu wiadomości (sekundy od epoki).
fn czas_wiadomosci(sek: i64) -> (String, String) {
    use chrono::{Local, TimeZone};
    match Local.timestamp_opt(sek, 0).single() {
        Some(l) => {
            let dzien = if l.date_naive() == Local::now().date_naive() { t("Today").to_string() } else { l.format("%Y-%m-%d").to_string() };
            (dzien, l.format("%H:%M").to_string())
        }
        None => (String::new(), String::new()),
    }
}

/// Kafle sklepu z bieżącego stanu (wątek interfejsu).
fn sklep_widok(okno: &Okno, stan: &Wspolny) {
    let s = stan.lock().unwrap();
    let sk = &s.sklep;
    let m: Vec<ProduktKafel> = sk
        .produkty
        .iter()
        .map(|p| ProduktKafel {
            tytul: p.tytul.clone().into(),
            okladka: obraz(&sk.okladki.get(&p.id).cloned()),
            cena: p.cena.clone().into(),
            cena_bazowa: p.cena_bazowa.clone().into(),
            znizka: p.znizka.clone().into(),
            darmowa: p.darmowa,
            posiadana: sk.posiadane.contains(&p.id),
            na_liscie: sk.lista_zyczen.contains(&p.id),
            wkrotce: p.wkrotce,
        })
        .collect();
    okno.set_sklep_produkty(ModelRc::new(VecModel::from(m)));
    okno.set_sklep_opis(tf("{} games", &[&sk.wszystkich]).into());
    okno.set_sklep_wiecej(sk.strona < sk.stron);
    let g: Vec<SharedString> = sk.gatunki.iter().map(|g| g.1.clone().into()).collect();
    okno.set_sklep_gatunki(ModelRc::new(VecModel::from(g)));
    // baner: pierwsza przeceniona gra z tłem, inaczej pierwsza na liście
    let baner = sk.produkty.iter().position(|p| !p.znizka.is_empty() && sk.okladki.contains_key(&format!("tlo:{}", p.id)));
    let baner = baner.or_else(|| sk.produkty.iter().position(|p| sk.okladki.contains_key(&format!("tlo:{}", p.id))));
    okno.set_sklep_baner(baner.map(|b| b as i32).unwrap_or(-1));
    if let Some(b) = baner {
        okno.set_sklep_baner_tlo(obraz(&sk.okladki.get(&format!("tlo:{}", sk.produkty[b].id)).cloned()));
    }
    let w = okno.get_sklep_wybrany();
    if w >= 0
        && let Some(p) = sk.produkty.get(w as usize) {
            okno.set_sp_posiadana(sk.posiadane.contains(&p.id));
            okno.set_sp_na_liscie(sk.lista_zyczen.contains(&p.id));
        }
}

/// Wczytuje stronę katalogu (od nowa albo kolejną) i okładki.
fn sklep_wczytaj(rt: &tokio::runtime::Handle, k: Arc<Klient>, okno: &Okno, stan: &Wspolny, od_nowa: bool) {
    let gatunek = {
        let s = stan.lock().unwrap();
        usize::try_from(okno.get_sklep_gatunek()).ok().and_then(|i| s.sklep.gatunki.get(i)).map(|g| g.0.clone()).unwrap_or_default()
    };
    let kolejnosc = match okno.get_sklep_kolejnosc() {
        1 => sklep::Kolejnosc::Bestsellery,
        2 => sklep::Kolejnosc::Promocje,
        3 => sklep::Kolejnosc::Nowosci,
        _ => sklep::Kolejnosc::NaCzasie,
    };
    let fraza = okno.get_szukaj().to_string();
    let (strona, pokolenie) = {
        let mut s = stan.lock().unwrap();
        s.sklep.pokolenie += 1;
        (if od_nowa { 1 } else { s.sklep.strona + 1 }, s.sklep.pokolenie)
    };
    if od_nowa {
        okno.set_sklep_wybrany(-1);
        okno.set_sklep_produkty(ModelRc::new(VecModel::from(Vec::<ProduktKafel>::new())));
    }
    okno.set_sklep_ladowanie(true);
    okno.set_sklep_blad("".into());
    let (o, st) = (okno.as_weak(), stan.clone());
    rt.spawn(async move {
        // kraj i waluta konta, posiadane gry, lista życzeń – raz na sesję
        let kw = st.lock().unwrap().sklep.kraj_waluta.clone();
        let kw = match kw {
            Some(x) => x,
            None => {
                let (x, pos, lz) = if anonim() {
                    (Ok(("US".to_string(), "USD".to_string())), Default::default(), Default::default())
                } else {
                    (
                        sklep::kraj_i_waluta(&k).await,
                        sklep::posiadane(&k).await.unwrap_or_default(),
                        sklep::lista_zyczen(&k).await.unwrap_or_default(),
                    )
                };
                let mut s = st.lock().unwrap();
                s.sklep.posiadane = pos;
                s.sklep.lista_zyczen = lz;
                // po błędzie ceny w USD tylko w tym zapytaniu – następne spróbuje ponownie
                s.sklep.kraj_waluta = x.as_ref().ok().cloned();
                x.unwrap_or_else(|_| ("US".into(), "USD".into()))
            }
        };
        let z = sklep::ZapytanieKatalogu { fraza, kolejnosc, gatunek, strona, kraj: kw.0, waluta: kw.1, jezyk: jezyk::locale_gog().into() };
        let wynik = sklep::katalog(&k, &z).await;
        {
            let mut s = st.lock().unwrap();
            if s.sklep.pokolenie != pokolenie {
                return;
            }
            if let Ok(w) = &wynik {
                if od_nowa {
                    s.sklep.produkty.clear();
                }
                s.sklep.produkty.extend(w.produkty.iter().cloned());
                s.sklep.strona = strona;
                s.sklep.stron = w.stron;
                s.sklep.wszystkich = w.wszystkich;
                if !w.gatunki.is_empty() && s.sklep.gatunki.is_empty() {
                    s.sklep.gatunki = w.gatunki.clone();
                }
            }
        }
        let blad = wynik.as_ref().err().map(|e| tf("Store: {}", &[&format!("{e:#}")]));
        let (o2, st2) = (o.clone(), st.clone());
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ok) = o2.upgrade() {
                ok.set_sklep_ladowanie(false);
                if let Some(b) = blad {
                    ok.set_sklep_blad(b.into());
                }
                sklep_widok(&ok, &st2);
            }
        });
        // okładki i tła (pierwsze kilka), z odświeżaniem co kilka sztuk
        let Ok(w) = wynik else { return };
        use futures::StreamExt;
        let mut zadania: Vec<(String, String)> = w.produkty.iter().filter_map(|p| Some((p.id.clone(), p.okladka.clone()?))).collect();
        if od_nowa {
            zadania.extend(w.produkty.iter().take(6).filter_map(|p| Some((format!("tlo:{}", p.id), p.tlo.clone()?))));
        }
        let mut strumien = futures::stream::iter(zadania)
            .map(|(klucz, url)| {
                let k = k.clone();
                async move { (klucz, obraz_z_sieci(k.http(), &url).await) }
            })
            .buffer_unordered(8);
        let mut n = 0;
        while let Some((klucz, plik)) = strumien.next().await {
            if let Some(p) = plik {
                let mut s = st.lock().unwrap();
                if s.sklep.pokolenie != pokolenie {
                    return;
                }
                s.sklep.okladki.insert(klucz, p);
            }
            n += 1;
            if n % 8 == 0 {
                let (o3, st3) = (o.clone(), st.clone());
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ok) = o3.upgrade() {
                        sklep_widok(&ok, &st3);
                    }
                });
            }
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ok) = o.upgrade() {
                sklep_widok(&ok, &st);
            }
        });
    });
}

/// Szczegóły wybranego produktu w prawym panelu sklepu.
fn sklep_szczegoly(rt: &tokio::runtime::Handle, k: Option<Arc<Klient>>, okno: &Okno, stan: &Wspolny, i: i32) {
    let p = {
        let s = stan.lock().unwrap();
        let Some(p) = s.sklep.produkty.get(i as usize).cloned() else { return };
        okno.set_sp_posiadana(s.sklep.posiadane.contains(&p.id));
        okno.set_sp_na_liscie(s.sklep.lista_zyczen.contains(&p.id));
        okno.set_sp_okladka(obraz(&s.sklep.okladki.get(&format!("poz:{}", p.id)).or(s.sklep.okladki.get(&p.id)).cloned()));
        p
    };
    let lub = |v: &[String]| if v.is_empty() { "—".to_string() } else { v.join(", ") };
    okno.set_sp_tytul(p.tytul.clone().into());
    okno.set_sp_cena(p.cena.clone().into());
    okno.set_sp_cena_bazowa(p.cena_bazowa.clone().into());
    okno.set_sp_znizka(p.znizka.clone().into());
    okno.set_sp_darmowa(p.darmowa);
    okno.set_sp_producent(lub(&p.producenci).into());
    okno.set_sp_wydawca(lub(&p.wydawcy).into());
    okno.set_sp_data(if p.data_wydania.is_empty() { "—".into() } else { p.data_wydania.clone().into() });
    okno.set_sp_systemy(lub(&p.systemy).into());
    okno.set_sp_ocena(p.ocena.map(|o| tf("{} / 5 ({} reviews)", &[&format!("{o:.1}"), &p.ocen])).unwrap_or_else(|| "—".into()).into());
    let mut widziane = std::collections::HashSet::new();
    let g: Vec<SharedString> = p.gatunki.iter().chain(p.tagi.iter())
        .filter(|t| widziane.insert(t.to_lowercase()))
        .take(8).map(SharedString::from).collect();
    okno.set_sp_gatunki(ModelRc::new(VecModel::from(wiersze_tagow(&g, 304.0))));
    okno.set_sp_cechy(ModelRc::new(VecModel::from(p.cechy.iter().map(SharedString::from).collect::<Vec<_>>())));
    // pozioma okładka w lepszej jakości
    let (Some(k), Some(url)) = (k, p.okladka_pozioma.clone()) else { return };
    let (o, st, id) = (okno.as_weak(), stan.clone(), p.id.clone());
    rt.spawn(async move {
        if let Some(plik) = obraz_z_sieci(k.http(), &url).await {
            st.lock().unwrap().sklep.okladki.insert(format!("poz:{id}"), plik.clone());
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ok) = o.upgrade()
                    && ok.get_sklep_wybrany() == i {
                        ok.set_sp_okladka(obraz(&Some(plik)));
                    }
            });
        }
    });
}

/// Ikona w zasobniku systemowym (StatusNotifierItem przez D-Bus – KDE, GNOME z rozszerzeniem AppIndicator).
struct Zasobnik {
    okno: Weak<Okno>,
}

fn pokaz_okno(o: &Weak<Okno>, strona: Option<i32>) {
    let o = o.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ok) = o.upgrade() {
            if let Some(s) = strona {
                ok.set_strona(s);
            }
            let _ = ok.show();
            ok.window().set_minimized(false);
        }
    });
}

/// Ikona aplikacji (logo OpenGalaxy) w kilku rozmiarach.
const IKONY_APLIKACJI: [(u32, &[u8]); 5] = [
    (32, include_bytes!("../ikony-aplikacji/opengalaxy-32.png")),
    (48, include_bytes!("../ikony-aplikacji/opengalaxy-48.png")),
    (64, include_bytes!("../ikony-aplikacji/opengalaxy-64.png")),
    (128, include_bytes!("../ikony-aplikacji/opengalaxy-128.png")),
    (256, include_bytes!("../ikony-aplikacji/opengalaxy-256.png")),
];

/// PNG (RGBA) → ARGB32 dla StatusNotifierItem.
fn ikona_argb(png_dane: &[u8]) -> Option<ksni::Icon> {
    let mut dek = png::Decoder::new(std::io::Cursor::new(png_dane));
    dek.set_transformations(png::Transformations::EXPAND);
    let mut r = dek.read_info().ok()?;
    let mut bufor = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut bufor).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    let data = bufor[..info.buffer_size()].as_chunks::<4>().0.iter().flat_map(|p| [p[3], p[0], p[1], p[2]]).collect();
    Some(ksni::Icon { width: info.width as i32, height: info.height as i32, data })
}

/// Ikona w motywie hicolor i wpis .desktop w katalogu użytkownika – dzięki nim pasek zadań
/// (Wayland: app_id „opengalaxy”) i menu aplikacji pokazują logo OpenGalaxy.
fn zainstaluj_integracje_pulpitu() -> Result<()> {
    let dane = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .ok_or_else(|| anyhow::anyhow!("no HOME"))?;
    for (r, png) in IKONY_APLIKACJI {
        let kat = dane.join(format!("icons/hicolor/{r}x{r}/apps"));
        let plik = kat.join("opengalaxy.png");
        if std::fs::read(&plik).ok().as_deref() != Some(png) {
            std::fs::create_dir_all(&kat)?;
            std::fs::write(&plik, png)?;
        }
    }
    let exe = sciezki::plik_programu().ok_or_else(|| anyhow::anyhow!("no executable path"))?;
    let wpis = format!(
        "[Desktop Entry]\nType=Application\nName=OpenGalaxy\nGenericName=GOG client\nComment=GOG client for Linux\nComment[pl]=Klient GOG dla Linuksa\nExec={}\nIcon=opengalaxy\nTerminal=false\nCategories=Game;\nStartupWMClass=opengalaxy\n",
        exec_desktop(&exe)
    );
    let kat = dane.join("applications");
    let plik = kat.join("opengalaxy.desktop");
    if std::fs::read_to_string(&plik).ok().as_deref() != Some(wpis.as_str()) {
        std::fs::create_dir_all(&kat)?;
        std::fs::write(&plik, wpis)?;
    }
    Ok(())
}

impl ksni::Tray for Zasobnik {
    fn id(&self) -> String {
        "opengalaxy".into()
    }
    fn title(&self) -> String {
        "OpenGalaxy".into()
    }
    fn icon_name(&self) -> String {
        "opengalaxy".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        IKONY_APLIKACJI.iter().filter(|(r, _)| *r <= 64).filter_map(|(_, png)| ikona_argb(png)).collect()
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        pokaz_okno(&self.okno, None);
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        vec![
            StandardItem {
                label: t("Show OpenGalaxy").into(),
                activate: Box::new(|t: &mut Self| pokaz_okno(&t.okno, None)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: t("Library").into(),
                activate: Box::new(|t: &mut Self| pokaz_okno(&t.okno, Some(0))),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: t("Downloads").into(),
                activate: Box::new(|t: &mut Self| pokaz_okno(&t.okno, Some(2))),
                ..Default::default()
            }
            .into(),
            ksni::MenuItem::Separator,
            StandardItem {
                label: t("Quit").into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|_: &mut Self| {
                    let _ = slint::invoke_from_event_loop(|| {
                        let _ = slint::quit_event_loop();
                    });
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

fn main() -> Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let h = rt.handle().clone();
    let zrzut = zrzut::z_otoczenia();
    if zrzut.is_none() {
        let _ = slint::set_xdg_app_id("opengalaxy");
        // wersja przenośna niczego nie zapisuje poza swoim katalogiem, chyba że poproszono o --integracja
        let integracja = std::env::args().any(|a| a == "--integracja");
        if (sciezki::katalog_przenosny().is_none() || integracja)
            && let Err(e) = zainstaluj_integracje_pulpitu() {
                eprintln!("desktop integration: {e:#}");
            }
        if integracja {
            // tylko ikona i wpis w menu aplikacji
            return Ok(());
        }
    }
    // jedna kopia programu: kolejne uruchomienie tylko pokazuje okno działającej
    let gniazdo = if zrzut.is_none() {
        match jedna_kopia::zajmij() {
            jedna_kopia::Wynik::Dziala => {
                eprintln!("OpenGalaxy is already running – showing its window.");
                return Ok(());
            }
            jedna_kopia::Wynik::Pierwsza(g) => g,
        }
    } else {
        None
    };
    if let Some(z) = &zrzut {
        slint::platform::set_platform(Box::new(zrzut::Platforma::nowa(z))).map_err(|e| anyhow::anyhow!("{e:?}"))?;
    }
    let okno = Okno::new()?;
    let stan: Wspolny = Arc::new(Mutex::new(Stan::default()));
    let klient: Rc<RefCell<Option<Arc<Klient>>>> = Rc::new(RefCell::new(None));

    {
        // OPENGALAXY_JEZYK=pl|en wymusza język bez zmiany ustawień (np. do zrzutów)
        let wymuszony = std::env::var("OPENGALAXY_JEZYK").ok();
        let j = jezyk::domyslny(wymuszony.as_deref().or(sciezki::UstawieniaOgolne::wczytaj().jezyk_interfejsu.as_deref()));
        wybierz_jezyk(&okno, j);
    }
    wczytaj_ustawienia(&okno);
    kopia_ui::podlacz(&okno, &h, klient.clone(), stan.clone());
    match sciezki::UstawieniaOgolne::wczytaj().strona_startowa {
        1 => okno.set_strona(2),
        2 => {
            okno.set_strona(1);
            okno.set_filtr(1);
        }
        _ => {}
    }
    {
        let _w = h.enter();
        instalacja::stosuj_limit_z_ustawien();
    }
    okno.set_wersja(og_core::samoaktualizacja::wersja_biezaca().into());
    {
        let (o, h2) = (okno.as_weak(), h.clone());
        okno.on_sprawdz_wersje(move || {
            let o = o.clone();
            if let Some(ok) = o.upgrade() {
                ok.set_stan_wersji(t("Checking…").into());
            }
            h2.spawn(async move {
                use og_core::samoaktualizacja as s;
                let tekst = match Klient::nowy_http() {
                    Err(e) => format!("{e:#}"),
                    Ok(http) => match s::sprawdz(&http).await {
                        Ok(None) => {
                            let o2 = o.clone();
                            let _ = slint::invoke_from_event_loop(move || {
                                if let Some(ok) = o2.upgrade() {
                                    ok.set_wersja_aktualna(true);
                                }
                            });
                            t("You have the latest version.").to_string()
                        }
                        Ok(Some(w)) => match s::zainstaluj(&http, &w, None).await {
                            Ok(_) => tf("Installed {} – restart OpenGalaxy.", &[&w.wersja]),
                            Err(e) => tf("Version {} is available, installation failed: {}", &[&w.wersja, &format!("{e:#}")]),
                        },
                        Err(e) => tf("Could not check: {}", &[&format!("{e:#}")]),
                    },
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ok) = o.upgrade() {
                        ok.set_stan_wersji(tekst.into());
                    }
                });
            });
        });
    }
    let start = |okno: &Okno, k: Option<Arc<Klient>>| {
        okno.set_zalogowany(true);
        stan.lock().unwrap().offline = k.is_none();
        if let Some(k) = &k {
            let (kk, o) = (k.clone(), okno.as_weak());
            h.spawn(konto_uzytkownika(kk, o));
            znajomi_i_pusher(&h, k.clone(), okno.as_weak(), stan.clone());
        } else {
            okno.set_uzytkownik("offline".into());
        }
        h.spawn(przeladuj(k, okno.as_weak(), stan.clone()));
    };

    match Tokeny::wczytaj() {
        Ok(Some(_)) => {
            let k = Arc::new(Klient::z_dysku()?);
            *klient.borrow_mut() = Some(k.clone());
            start(&okno, Some(k));
        }
        Ok(None) => {}
        // uszkodzony plik konta: strona logowania z wyjaśnieniem zamiast cichego zakończenia programu
        Err(e) => okno.set_komunikat_logowania(tf("Sign in again: {}", &[&format!("{e:#}")]).into()),
    }

    okno.on_otworz_przegladarke(|| {
        otworz(konto::url_logowania());
    });
    {
        let (o, h2, kl, st) = (okno.as_weak(), h.clone(), klient.clone(), stan.clone());
        let trwa = Rc::new(std::cell::Cell::new(false));
        okno.on_zaloguj(move |kod| {
            let o = o.clone();
            let kod = match konto::kod_z_wejscia(&kod) {
                Ok(k) => k,
                Err(e) => {
                    if let Some(ok) = o.upgrade() {
                        ok.set_komunikat_logowania(format!("{e:#}").into());
                    }
                    return;
                }
            };
            if trwa.replace(true) {
                return;
            }
            if let Some(ok) = o.upgrade() {
                ok.set_komunikat_logowania(t("Signing in…").into());
            }
            // w tle – powolna sieć nie może zamrozić okna
            let zadanie = h2.spawn(async move {
                let t = konto::wymien_kod(&Klient::nowy_http()?, &kod).await?;
                t.zapisz()?;
                Klient::z_dysku()
            });
            let (kl, st, h2, trwa) = (kl.clone(), st.clone(), h2.clone(), trwa.clone());
            let _ = slint::spawn_local(async move {
                let wynik = zadanie.await.unwrap_or_else(|e| Err(e.into()));
                trwa.set(false);
                match wynik {
                    Ok(k) => {
                        let k = Arc::new(k);
                        let poprzedni = kl.replace(Some(k.clone()));
                        if let Some(ok) = o.upgrade() {
                            zakoncz_sesje(&ok, &st, poprzedni);
                            ok.set_komunikat_logowania("".into());
                            ok.set_zalogowany(true);
                            st.lock().unwrap().offline = false;
                            h2.spawn(konto_uzytkownika(k.clone(), o.clone()));
                            znajomi_i_pusher(&h2, k.clone(), o.clone(), st.clone());
                            h2.spawn(przeladuj(Some(k), o.clone(), st.clone()));
                        }
                    }
                    Err(e) => {
                        if let Some(ok) = o.upgrade() {
                            ok.set_komunikat_logowania(tf("Sign-in failed: {}", &[&format!("{e:#}")]).into());
                        }
                    }
                }
            });
        });
    }
    {
        let (o, h2, st) = (okno.as_weak(), h.clone(), stan.clone());
        okno.on_offline(move || {
            if let Some(ok) = o.upgrade() {
                ok.set_zalogowany(true);
                ok.set_uzytkownik("offline".into());
            }
            st.lock().unwrap().offline = true;
            h2.spawn(przeladuj(None, o.clone(), st.clone()));
        });
    }
    {
        let (o, kl, st) = (okno.as_weak(), klient.clone(), stan.clone());
        okno.on_wyloguj(move || {
            // najpierw klient: odświeżenie tokenu w tle zapisałoby konto z powrotem na dysk
            let k = kl.take();
            if let Some(ok) = o.upgrade() {
                zakoncz_sesje(&ok, &st, k);
                ok.set_zalogowany(false);
            }
            if let Err(e) = Tokeny::usun() {
                powiadom(&o, tf("Settings: {}", &[&format!("{e:#}")]));
            }
        });
    }
    {
        // historia nawigacji: (strona, wybrana gra), indeks bieżącej pozycji
        let historia: Rc<RefCell<Historia>> = Rc::new(RefCell::new((vec![(0, -1)], 0)));
        let przejdz = |ok: &Okno, (strona, wybrana): (i32, i32)| {
            match strona {
                0 | 1 => {
                    ok.set_strona(strona);
                    ok.set_filtr(strona);
                    ok.invoke_filtruj();
                }
                5 if wybrana >= 0 => ok.invoke_otworz_strone(wybrana),
                5 => ok.set_strona(0),
                s => ok.set_strona(s),
            }
        };
        let odswiez_przyciski = |ok: &Okno, h: &Historia| {
            ok.set_mozna_wstecz(h.1 > 0);
            ok.set_mozna_dalej(h.1 + 1 < h.0.len());
        };
        {
            let (o, h) = (okno.as_weak(), historia.clone());
            okno.on_zmiana_strony(move |strona| {
                let Some(ok) = o.upgrade() else { return };
                if strona == 6 && slint::Model::row_count(&ok.get_sklep_produkty()) == 0 {
                    ok.invoke_sklep_szukaj();
                }
                if strona == 7 {
                    ok.invoke_kopia_wejscie();
                }
                let mut h = h.borrow_mut();
                if h.0.get(h.1).is_some_and(|x| x.0 == strona) {
                    // przejście z historii (wstecz/dalej) – nie zapisujemy ponownie
                } else {
                    let i = h.1 + 1;
                    h.0.truncate(i);
                    h.0.push((strona, ok.get_wybrana()));
                    if h.0.len() > 50 {
                        h.0.remove(0);
                    }
                    h.1 = h.0.len() - 1;
                }
                odswiez_przyciski(&ok, &h);
            });
        }
        for kierunek in [-1i32, 1] {
            let (o, h) = (okno.as_weak(), historia.clone());
            let f = move || {
                let Some(ok) = o.upgrade() else { return };
                let cel = {
                    let mut h = h.borrow_mut();
                    let i = h.1 as i32 + kierunek;
                    if i < 0 || i as usize >= h.0.len() {
                        return;
                    }
                    h.1 = i as usize;
                    odswiez_przyciski(&ok, &h);
                    h.0[h.1]
                };
                przejdz(&ok, cel);
            };
            if kierunek < 0 { okno.on_wstecz(f) } else { okno.on_dalej(f) }
        }
    }
    {
        let (o, st) = (okno.as_weak(), stan.clone());
        okno.on_ustaw_jezyk(move |i| {
            let Some(ok) = o.upgrade() else { return };
            let j = jezyk::JEZYKI.get(i as usize).copied().unwrap_or("en");
            let mut u = sciezki::UstawieniaOgolne::wczytaj();
            u.jezyk_interfejsu = Some(j.to_string());
            if let Err(e) = u.zapisz() {
                powiadom(&o, tf("Settings: {}", &[&format!("{e:#}")]));
            }
            wybierz_jezyk(&ok, j);
            wczytaj_ustawienia(&ok);
            odswiez_widok(&ok, &st);
        });
    }
    {
        let (o, st) = (okno.as_weak(), stan.clone());
        okno.on_filtruj(move || {
            if let Some(ok) = o.upgrade() {
                ok.set_wybrana(-1);
                odswiez_widok(&ok, &st);
            }
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_wybierz(move |i| {
            if let Some(ok) = o.upgrade() {
                szczegoly(&h2, kl.borrow().clone(), &ok, &st, i);
            }
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_otworz_strone(move |i| {
            if let Some(ok) = o.upgrade() {
                otworz_strone(&h2, kl.borrow().clone(), &ok, &st, i);
            }
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_sg_wybierz_tablice(move |i| {
            if let Some(k) = kl.borrow().clone() {
                let (o, st, h3) = (o.clone(), st.clone(), h2.clone());
                h2.spawn(async move { wczytaj_tablice(&h3, k, o, st, i).await });
            }
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_odswiez(move || {
            h2.spawn(przeladuj(kl.borrow().clone(), o.clone(), st.clone()));
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_graj(move |i| {
            let Some(w) = wpis_wybrany(&st, i) else { return };
            let Some(g) = w.instalacje.first() else {
                powiadom(&o, tf("{} is not installed.", &[&w.tytul]));
                return;
            };
            uruchom_gre(&o, &st, &h2, kl.borrow().clone(), w.id.clone(), w.tytul.clone(), &g.znacznik.system);
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_zainstaluj(move |i, system| {
            let (Some(w), Some(k)) = (wpis_wybrany(&st, i), kl.borrow().clone()) else {
                powiadom(&o, t("Installing requires signing in.").into());
                return;
            };
            if !w.gog {
                powiadom(&o, t("This game is from another platform – only GOG games can be installed.").into());
                return;
            }
            do_kolejki(&h2, k, o.clone(), st.clone(), w, Tryb::Instalacja, system.to_string());
        });
    }
    for (tryb, nazwa) in [(Tryb::Naprawa, "sprawdz"), (Tryb::Aktualizacja, "aktualizuj")] {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        let f = move |i: i32| {
            let (Some(w), Some(k)) = (wpis_wybrany(&st, i), kl.borrow().clone()) else { return };
            let sys = w.instalacje.first().map(|g| g.znacznik.system.clone()).unwrap_or_default();
            if tryb == Tryb::Aktualizacja {
                let (o2, st2, w2, h3) = (o.clone(), st.clone(), w.clone(), h2.clone());
                h2.spawn(async move {
                    let g = w2.instalacje.first().cloned();
                    if let Some(g) = g { match instalacja::dostepna_aktualizacja(&k, &g).await {
                        Ok(Some(_)) => do_kolejki(&h3, k, o2, st2, w2, Tryb::Aktualizacja, sys),
                        Ok(None) => powiadom(&o2, tf("{} is up to date ({}).", &[&w2.tytul, &g.znacznik.wersja])),
                        Err(e) => powiadom(&o2, tf("Update: {}", &[&format!("{e:#}")])),
                    } }
                });
            } else {
                do_kolejki(&h2, k, o.clone(), st.clone(), w, tryb, sys);
            }
        };
        if nazwa == "sprawdz" { okno.on_sprawdz(f) } else { okno.on_aktualizuj(f) }
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        // instalacja, o którą pyta okno potwierdzenia (zaznaczenie na liście może się w tym czasie zmienić)
        let wskazana: Rc<RefCell<Option<Zainstalowana>>> = Rc::default();
        {
            let (o, st, wskazana) = (o.clone(), st.clone(), wskazana.clone());
            okno.on_odinstaluj_zapytaj(move |i| {
                let (Some(ok), Some(w)) = (o.upgrade(), wpis_wybrany(&st, i)) else { return };
                let Some(g) = w.instalacje.first() else { return };
                ok.set_usun_tytul(format!("{} ({})", w.tytul, g.znacznik.system).into());
                ok.set_usun_katalog(g.katalog.display().to_string().into());
                *wskazana.borrow_mut() = Some(g.clone());
                ok.set_usun_widoczny(true);
            });
        }
        okno.on_odinstaluj(move || {
            let Some(g) = wskazana.take() else { return };
            let (o, st, k) = (o.clone(), st.clone(), kl.borrow().clone());
            // w tle: usuwanie dużej gry trwa
            h2.spawn(async move {
                let tytul = g.znacznik.tytul.clone();
                let wynik = tokio::task::spawn_blocking(move || instalacja::odinstaluj(&g, false)).await.unwrap_or_else(|e| Err(e.into()));
                match wynik {
                    Ok((n, zostalo)) => powiadom(
                        &o,
                        format!(
                            "{}{}",
                            tf("Uninstalled {}: {} files", &[&tytul, &n]),
                            if zostalo.is_empty() { String::new() } else { tf(", {} files created by the game remain (saves)", &[&zostalo.len()]) }
                        ),
                    ),
                    Err(e) => powiadom(&o, tf("Uninstall: {}", &[&format!("{e:#}")])),
                }
                przeladuj(k, o, st).await;
            });
        });
    }
    {
        let o = okno.as_weak();
        let st = stan.clone();
        okno.on_akcja_kafla(move |i| {
            let Some(ok) = o.upgrade() else { return };
            let Some(w) = wpis_wybrany(&st, i) else { return };
            ok.set_wybrana(i);
            ok.invoke_wybierz(i);
            if w.instalacje.is_empty() { ok.invoke_dlg_otworz(i, false) } else { ok.invoke_graj(i) }
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_dlg_otworz(move |i, tylko_instalator| {
            let (Some(ok), Some(w)) = (o.upgrade(), wpis_wybrany(&st, i)) else { return };
            if !w.gog {
                powiadom(&o, t("This game is from another platform – only GOG games can be installed.").into());
                return;
            }
            let Some(k) = kl.borrow().clone() else {
                powiadom(&o, t("Installing requires signing in.").into());
                return;
            };
            ok.set_dlg_instalator(tylko_instalator);
            ok.set_dlg_tytul(w.tytul.clone().into());
            let kat = if tylko_instalator { instalacja::katalog_instalatorow() } else { instalacja::katalog_domyslny() };
            ok.set_dlg_katalog(kat.map(|p| p.display().to_string()).unwrap_or_default().into());
            ok.set_dlg_systemy(ModelRc::new(VecModel::from(Vec::<SharedString>::new())));
            ok.set_dlg_jezyki(ModelRc::new(VecModel::from(Vec::<SharedString>::new())));
            ok.set_dlg_info(t("Checking available versions…").into());
            ok.set_dlg_widoczny(true);
            let o2 = o.clone();
            h2.spawn(async move {
                let (systemy, info, jezyki) = match instalacja::dostepnosc(&k, &w.id).await {
                    Ok(d) if tylko_instalator => {
                        let s = d.systemy_instalatorow();
                        let j = s.first().map(|x| d.jezyki_instalatorow(x)).unwrap_or_default();
                        let info = if s.is_empty() {
                            t("GOG offers no offline installers for this game.").to_string()
                        } else {
                            t("Official GOG installers (e.g. setup_*.exe + .bin, .sh, .pkg), verified with MD5. They go to a subfolder named after the game.").to_string()
                        };
                        (s, info, j)
                    }
                    Ok(d) => {
                        let s: Vec<String> = d.systemy().iter().map(|x| x.cs().to_string()).collect();
                        let info = if s.is_empty() { t("No version that can be installed on Linux.").to_string() } else { t("linux – native version; windows – via Wine/Proton; osx – files only.").to_string() };
                        let j = match s.first().map(|x| System::z_tekstu(x)) {
                            Some(Ok(sy)) => instalacja::jezyki(&k, &w.id, sy).await.unwrap_or_default(),
                            _ => vec![],
                        };
                        (s, info, j)
                    }
                    Err(e) => (vec![], tf("Error: {}", &[&format!("{e:#}")]), vec![]),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    // okno mogło w międzyczasie zostać otwarte dla innej gry
                    if let Some(ok) = o2.upgrade().filter(|ok| ok.get_dlg_tytul() == w.tytul.as_str() && ok.get_dlg_instalator() == tylko_instalator) {
                        ustaw_jezyki(&ok, jezyki);
                        ok.set_dlg_systemy(ModelRc::new(VecModel::from(systemy.into_iter().map(SharedString::from).collect::<Vec<_>>())));
                        ok.set_dlg_system_indeks(0);
                        ok.set_dlg_info(info.into());
                    }
                });
            });
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_dlg_system(move |sys| {
            let (Some(k), Some(ok)) = (kl.borrow().clone(), o.upgrade()) else { return };
            let Some(w) = wpis_wybrany(&st, ok.get_wybrana()) else { return };
            let tylko_instalator = ok.get_dlg_instalator();
            let o2 = o.clone();
            h2.spawn(async move {
                let jezyki = if tylko_instalator {
                    instalacja::dostepnosc(&k, &w.id).await.map(|d| d.jezyki_instalatorow(&sys)).unwrap_or_default()
                } else {
                    match System::z_tekstu(&sys) {
                        Ok(s) => instalacja::jezyki(&k, &w.id, s).await.unwrap_or_default(),
                        Err(_) => vec![],
                    }
                };
                let _ = slint::invoke_from_event_loop(move || {
                    let wybrany = |ok: &Okno| slint::Model::row_data(&ok.get_dlg_systemy(), ok.get_dlg_system_indeks() as usize);
                    if let Some(ok) = o2.upgrade().filter(|ok| ok.get_dlg_tytul() == w.tytul.as_str() && wybrany(ok).as_ref() == Some(&sys)) {
                        ustaw_jezyki(&ok, jezyki);
                    }
                });
            });
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_dlg_potwierdz(move || {
            let (Some(ok), Some(k)) = (o.upgrade(), kl.borrow().clone()) else { return };
            let Some(w) = wpis_wybrany(&st, ok.get_wybrana()) else { return };
            let model = |m: ModelRc<SharedString>, i: i32| slint::Model::row_data(&m, i as usize).map(|x| x.to_string());
            let Some(system) = model(ok.get_dlg_systemy(), ok.get_dlg_system_indeks()) else { return };
            let jezyk = model(ok.get_dlg_jezyki(), ok.get_dlg_jezyk_indeks()).unwrap_or_else(|| "en-US".into());
            let kat = ok.get_dlg_katalog().to_string();
            let katalog = (!kat.trim().is_empty()).then(|| PathBuf::from(kat.trim()));
            ok.set_dlg_widoczny(false);
            if ok.get_dlg_instalator() {
                dodaj_zad(&h2, k, o.clone(), st.clone(), nowe_zad(w, Tryb::Instalacja, system, jezyk, katalog, true));
            } else {
                do_kolejki_z(&h2, k, o.clone(), st.clone(), w, Tryb::Instalacja, system, jezyk, katalog);
            }
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_synchronizuj(move |i| {
            let (Some(w), Some(k)) = (wpis_wybrany(&st, i), kl.borrow().clone()) else { return };
            let Some(g) = w.instalacje.iter().find(|g| g.znacznik.system == "windows").cloned() else { return };
            let o2 = o.clone();
            powiadom(&o, tf("{}: syncing saves…", &[&w.tytul]));
            h2.spawn(async move {
                let wynik = async {
                    let (c, lok) = chmura::dla_gry(&k, &g).await?;
                    if lok.is_empty() {
                        return Ok::<String, anyhow::Error>(t("the game has no GOG cloud saves").into());
                    }
                    let r = chmura::synchronizuj(&c, &g.znacznik.product_id, &lok, chmura::Tryb::Obie, false).await?;
                    Ok(tf("uploaded {}, downloaded {}, conflicts {}, unchanged {}", &[&r.wyslane.len(), &r.pobrane.len(), &r.konflikty.len(), &r.bez_zmian]))
                }
                .await;
                powiadom(&o2, format!("{}: {}", w.tytul, wynik.unwrap_or_else(|e| tf("cloud: {}", &[&format!("{e:#}")]))));
            });
        });
    }
    {
        let (o, st) = (okno.as_weak(), stan.clone());
        okno.on_zadanie_pauza(move |i| {
            let s = st.lock().unwrap();
            if let Some(z) = indeks_w_kolejce(&s, i, false).and_then(|i| s.kolejka.get(i))
                && z.stan == StanZad::Pobiera {
                    z.postep.wstrzymaj(!z.postep.wstrzymane());
                }
            drop(s);
            if let Some(ok) = o.upgrade() {
                odswiez_widok(&ok, &st);
            }
        });
    }
    {
        let (o, st) = (okno.as_weak(), stan.clone());
        okno.on_zadanie_anuluj(move |i| {
            {
                let mut s = st.lock().unwrap();
                let Some(i) = indeks_w_kolejce(&s, i, false) else { return };
                match s.kolejka.get(i).map(|z| z.stan) {
                    Some(StanZad::Pobiera) => {
                        s.kolejka[i].postep.wstrzymaj(false);
                        s.kolejka[i].postep.anuluj();
                    }
                    Some(StanZad::Oczekuje) | Some(StanZad::Gotowe) | Some(StanZad::Blad) | Some(StanZad::Anulowane) => {
                        s.kolejka.remove(i);
                    }
                    None => {}
                }
            }
            if let Some(ok) = o.upgrade() {
                odswiez_widok(&ok, &st);
            }
        });
    }
    {
        let (o, st) = (okno.as_weak(), stan.clone());
        okno.on_zadanie_wyzej(move |i| {
            {
                let mut s = st.lock().unwrap();
                let Some(i) = indeks_w_kolejce(&s, i, false) else { return };
                // przesuwa oczekujące zadanie przed poprzednie oczekujące
                if s.kolejka.get(i).is_some_and(|z| z.stan == StanZad::Oczekuje)
                    && let Some(j) = (0..i).rev().find(|&j| s.kolejka[j].stan == StanZad::Oczekuje) {
                        let z = s.kolejka.remove(i);
                        s.kolejka.insert(j, z);
                    }
            }
            if let Some(ok) = o.upgrade() {
                odswiez_widok(&ok, &st);
            }
        });
    }
    {
        let (o, st) = (okno.as_weak(), stan.clone());
        okno.on_wszystkie_pauza(move |tak| {
            for z in st.lock().unwrap().kolejka.iter().filter(|z| z.stan == StanZad::Pobiera) {
                z.postep.wstrzymaj(tak);
            }
            if let Some(ok) = o.upgrade() {
                odswiez_widok(&ok, &st);
            }
        });
    }
    {
        let (o, st) = (okno.as_weak(), stan.clone());
        okno.on_wyczysc_ukonczone(move || {
            st.lock().unwrap().kolejka.retain(|z| matches!(z.stan, StanZad::Oczekuje | StanZad::Pobiera));
            if let Some(ok) = o.upgrade() {
                odswiez_widok(&ok, &st);
            }
        });
    }
    {
        let st = stan.clone();
        okno.on_otworz_folder_ukonczonego(move |i| {
            let s = st.lock().unwrap();
            if let Some(k) = indeks_w_kolejce(&s, i, true).and_then(|i| s.kolejka[i].katalog_wyniku.clone()) {
                otworz(k);
            }
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_graj_ukonczone(move |i| {
            let (id, tytul, system) = {
                let s = st.lock().unwrap();
                let Some(z) = indeks_w_kolejce(&s, i, true).map(|i| &s.kolejka[i]) else { return };
                (z.wpis.id.clone(), z.wpis.tytul.clone(), z.system.clone())
            };
            uruchom_gre(&o, &st, &h2, kl.borrow().clone(), id, tytul, &system);
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_otworz_czat(move |i| {
            let Some(k) = kl.borrow().clone() else { return };
            let Some(z) = st.lock().unwrap().znajomi.get(i as usize).cloned() else { return };
            if let Some(ok) = o.upgrade() {
                ok.set_czat_znajomy(i);
                ok.set_czat_wiadomosci(ModelRc::new(VecModel::from(Vec::<WiadomoscCzatu>::new())));
                ok.set_czat_stan("".into());
            }
            let (o2, st2) = (o.clone(), st.clone());
            h2.spawn(async move {
                let pokoj = match z.pokoj.clone() {
                    Some(p) => Ok(p),
                    None => czat::pokoj_ze_znajomym(&k, &z.id, &z.nazwa).await,
                };
                match pokoj {
                    Ok(p) => {
                        st2.lock().unwrap().czat = Some((z.id.clone(), p.clone()));
                        wczytaj_rozmowe(k.clone(), o2.clone(), st2.clone(), p, true).await;
                        // licznik nieprzeczytanych na liście
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(ok) = o2.upgrade() {
                                let m = ok.get_znajomi();
                                if let Some(mut w) = slint::Model::row_data(&m, i as usize) {
                                    w.nieprzeczytane = 0;
                                    slint::Model::set_row_data(&m, i as usize, w);
                                }
                            }
                        });
                    }
                    Err(e) => w_interfejsie(&o2, &st2, move |ok| ok.set_czat_stan(tf("Chat: {}", &[&format!("{e:#}")]).into())),
                }
            });
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_wyslij_wiadomosc(move |tekst| {
            let tekst = tekst.trim().to_string();
            let (Some(k), false) = (kl.borrow().clone(), tekst.is_empty()) else { return };
            let Some((_, pokoj)) = st.lock().unwrap().czat.clone() else { return };
            if let Some(ok) = o.upgrade() {
                ok.set_czat_tekst("".into());
            }
            let (o2, st2) = (o.clone(), st.clone());
            h2.spawn(async move {
                match czat::wyslij(&k, &pokoj, &tekst).await {
                    Ok(_) => wczytaj_rozmowe(k, o2, st2, pokoj, false).await,
                    Err(e) => w_interfejsie(&o2, &st2, move |ok| {
                        ok.set_czat_tekst(tekst.into());
                        ok.set_czat_stan(tf("Message not sent: {}", &[&format!("{e:#}")]).into());
                    }),
                }
            });
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_sklep_szukaj(move || {
            let (Some(ok), Some(k)) = (o.upgrade(), kl.borrow().clone()) else {
                if let Some(ok) = o.upgrade() {
                    ok.set_sklep_blad(t("The store needs you to be signed in.").into());
                }
                return;
            };
            sklep_wczytaj(&h2, k, &ok, &st, true);
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_sklep_wczytaj_wiecej(move || {
            if let (Some(ok), Some(k)) = (o.upgrade(), kl.borrow().clone()) {
                sklep_wczytaj(&h2, k, &ok, &st, false);
            }
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_sklep_wybierz(move |i| {
            if let Some(ok) = o.upgrade() {
                sklep_szczegoly(&h2, kl.borrow().clone(), &ok, &st, i);
            }
        });
    }
    {
        let st = stan.clone();
        okno.on_sklep_kup(move |i| {
            if let Some(p) = st.lock().unwrap().sklep.produkty.get(i as usize).filter(|p| p.link.starts_with("https://")) {
                otworz(&p.link);
            }
        });
    }
    {
        let (o, st, h2, kl) = (okno.as_weak(), stan.clone(), h.clone(), klient.clone());
        okno.on_sklep_serce(move |i| {
            let Some(k) = kl.borrow().clone() else { return };
            let Some((id, dodaj)) = ({
                let s = st.lock().unwrap();
                s.sklep.produkty.get(i as usize).map(|p| (p.id.clone(), !s.sklep.lista_zyczen.contains(&p.id)))
            }) else {
                return;
            };
            let (o2, st2) = (o.clone(), st.clone());
            h2.spawn(async move {
                match sklep::ustaw_na_liscie_zyczen(&k, &id, dodaj).await {
                    Ok(()) => {
                        {
                            let mut s = st2.lock().unwrap();
                            if dodaj {
                                s.sklep.lista_zyczen.insert(id);
                            } else {
                                s.sklep.lista_zyczen.remove(&id);
                            }
                        }
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(ok) = o2.upgrade() {
                                sklep_widok(&ok, &st2);
                            }
                        });
                    }
                    Err(e) => powiadom(&o2, tf("Wishlist: {}", &[&format!("{e:#}")])),
                }
            });
        });
    }
    {
        let (o, st) = (okno.as_weak(), stan.clone());
        okno.on_sklep_w_bibliotece(move |i| {
            let Some(ok) = o.upgrade() else { return };
            let Some(id) = st.lock().unwrap().sklep.produkty.get(i as usize).map(|p| p.id.clone()) else { return };
            ok.set_szukaj("".into());
            ok.set_gatunek("".into());
            ok.set_filtr(0);
            ok.set_strona(0);
            odswiez_widok(&ok, &st);
            let poz = {
                let s = st.lock().unwrap();
                s.widok.iter().position(|&j| s.wpisy[j].id == id)
            };
            if let Some(p) = poz {
                ok.set_wybrana(p as i32);
                ok.invoke_wybierz(p as i32);
            }
        });
    }
    okno.on_otworz_katalog(|k| {
        let p = PathBuf::from(k.as_str());
        let _ = std::fs::create_dir_all(&p);
        otworz(p);
    });
    okno.on_zarzadzaj_kontem(|| {
        otworz("https://www.gog.com/account/settings");
    });
    okno.on_utworz_konto(|| {
        otworz("https://www.gog.com/");
    });
    // łączna prędkość pobierania i wykres z ostatniej minuty
    let zegar_predkosci = slint::Timer::default();
    {
        let (o, st) = (okno.as_weak(), stan.clone());
        zegar_predkosci.start(slint::TimerMode::Repeated, Duration::from_secs(1), move || {
            let Some(ok) = o.upgrade() else { return };
            let mut s = st.lock().unwrap();
            let v: f64 = s.kolejka.iter().filter(|z| z.stan == StanZad::Pobiera && !z.postep.wstrzymane()).map(|z| z.predkosc).sum();
            if s.predkosci.is_empty() {
                s.predkosci = vec![0.0; 60];
            }
            s.predkosci.push(v);
            while s.predkosci.len() > 60 {
                s.predkosci.remove(0);
            }
            let max = s.predkosci.iter().cloned().fold(1.0, f64::max);
            let mut sciezka = String::new();
            for (i, p) in s.predkosci.iter().enumerate() {
                let x = i as f64 * 280.0 / 59.0;
                let y = 38.0 - p / max * 34.0;
                sciezka.push_str(&format!("{}{x:.1} {y:.1} ", if i == 0 { "M " } else { "L " }));
            }
            ok.set_predkosc_wypelnienie(format!("{sciezka}L 280 40 L 0 40 Z").into());
            ok.set_predkosc_wykres(sciezka.into());
            ok.set_predkosc_teraz(format!("{}/s", mb_dokladnie(v as u64)).into());
        });
    }
    {
        let o = okno.as_weak();
        okno.on_ustaw_limit(move |i| {
            let mb = LIMITY_MB.get(i as usize).copied().unwrap_or(0);
            let mut u = sciezki::UstawieniaOgolne::wczytaj();
            u.limit_pobierania_mb = mb;
            instalacja::ustaw_limit(u.limit_teraz() * 1024 * 1024);
            if let Err(e) = u.zapisz() {
                powiadom(&o, tf("Settings: {}", &[&format!("{e:#}")]));
            }
        });
    }
    {
        let st = stan.clone();
        okno.on_otworz_folder(move |i| {
            if let Some(g) = wpis_wybrany(&st, i).and_then(|w| w.instalacje.first().cloned()) {
                otworz(&g.katalog);
            }
        });
    }
    {
        let o = okno.as_weak();
        okno.on_zapisz_ustawienia(move || {
            let Some(ok) = o.upgrade() else { return };
            let mut u = sciezki::UstawieniaOgolne::wczytaj();
            u.czas_gry = Some(ok.get_ust_czas_gry());
            u.chmura = Some(ok.get_ust_chmura());
            u.sdk = Some(ok.get_ust_sdk());
            u.obecnosc = ok.get_ust_obecnosc();
            u.zasobnik = Some(ok.get_ust_zasobnik());
            u.auto_aktualizacje = ok.get_ust_auto_aktualizacje();
            u.powiadomienia_pobieranie = Some(ok.get_ust_pow_pobieranie());
            u.powiadomienia_aktualizacje = Some(ok.get_ust_pow_aktualizacje());
            u.powiadomienia_chmura = Some(ok.get_ust_pow_chmura());
            u.strona_startowa = ok.get_ust_start_strona().clamp(0, 2) as u8;
            let autostart = ok.get_ust_autostart() == 1;
            if autostart != u.autostart
                && let Err(e) = ustaw_autostart(autostart) {
                    powiadom(&o, tf("Settings: {}", &[&format!("{e:#}")]));
                }
            u.autostart = autostart;
            (u.limit_od, u.limit_do) = if ok.get_ust_harmonogram() {
                (Some(ok.get_ust_limit_od().clamp(0, 23) as u8), Some(ok.get_ust_limit_do().clamp(0, 23) as u8))
            } else {
                (None, None)
            };
            instalacja::ustaw_limit(u.limit_teraz() * 1024 * 1024);
            if let Err(e) = u.zapisz() {
                powiadom(&o, tf("Settings: {}", &[&format!("{e:#}")]));
            }
        });
    }
    {
        let (o, st) = (okno.as_weak(), stan.clone());
        okno.on_ustaw_runner(move |i, nazwa| {
            let Some(w) = wpis_wybrany(&st, i) else { return };
            let mut us = u::Ustawienia::wczytaj(&w.id);
            us.runner = if nazwa == t("default") { None } else { Some(nazwa.to_string()) };
            match us.zapisz(&w.id) {
                Ok(()) => powiadom(&o, format!("{}: runner {}", w.tytul, nazwa)),
                Err(e) => powiadom(&o, format!("{e:#}")),
            }
        });
    }

    // zasobnik: zamknięcie okna je chowa (gdy włączone i zasobnik działa)
    // okno bez ramki systemowej: przeciąganie, przyciski i zmiana rozmiaru
    {
        use slint::winit_030::{WinitWindowAccessor, winit::window::ResizeDirection};
        let o = okno.as_weak();
        okno.on_okno_przeciagnij(move || {
            if let Some(ok) = o.upgrade() {
                ok.window().with_winit_window(|w| {
                    let _ = w.drag_window();
                });
                zwolnij_wskaznik(&ok);
            }
        });
        let o = okno.as_weak();
        okno.on_okno_minimalizuj(move || {
            if let Some(ok) = o.upgrade() {
                ok.window().set_minimized(true);
            }
        });
        let o = okno.as_weak();
        okno.on_okno_maksymalizuj(move || {
            if let Some(ok) = o.upgrade() {
                let m = !ok.window().is_maximized();
                ok.window().set_maximized(m);
                ok.set_zmaksymalizowane(m);
            }
        });
        let o = okno.as_weak();
        okno.on_okno_zamknij(move || {
            if let Some(ok) = o.upgrade() {
                ok.window().dispatch_event(slint::platform::WindowEvent::CloseRequested);
            }
        });
        let o = okno.as_weak();
        okno.on_okno_rozmiar(move |k| {
            let kierunek = match k {
                0 => ResizeDirection::North,
                1 => ResizeDirection::South,
                2 => ResizeDirection::West,
                3 => ResizeDirection::East,
                4 => ResizeDirection::NorthWest,
                5 => ResizeDirection::NorthEast,
                6 => ResizeDirection::SouthWest,
                _ => ResizeDirection::SouthEast,
            };
            if let Some(ok) = o.upgrade() {
                ok.window().with_winit_window(|w| {
                    let _ = w.drag_resize_window(kierunek);
                });
                zwolnij_wskaznik(&ok);
            }
        });
        // stan maksymalizacji może zmienić też system (np. skrót klawiszowy)
        let o = okno.as_weak();
        let zegar_okna = slint::Timer::default();
        zegar_okna.start(slint::TimerMode::Repeated, Duration::from_millis(500), move || {
            if let Some(ok) = o.upgrade() {
                let m = ok.window().is_maximized();
                if ok.get_zmaksymalizowane() != m {
                    ok.set_zmaksymalizowane(m);
                }
            }
        });
        std::mem::forget(zegar_okna);
    }
    if let Some(z) = zrzut {
        // tryb zrzutu: bez zasobnika, po czasie strona/gra i render do PNG
        if std::env::var_os("OPENGALAXY_ZRZUT_CZAT").is_some() {
            // otwiera istniejącą rozmowę (bez tworzenia nowych pokojów)
            let (o, st) = (okno.as_weak(), stan.clone());
            slint::Timer::single_shot(z.czas.saturating_sub(Duration::from_secs(7)), move || {
                let i = st.lock().unwrap().znajomi.iter().position(|z| z.pokoj.is_some());
                if let (Some(ok), Some(i)) = (o.upgrade(), i) {
                    ok.invoke_otworz_czat(i as i32);
                }
            });
        }
        if let Some(zk) = std::env::var("OPENGALAXY_ZRZUT_ZAKLADKA").ok().and_then(|v| v.parse::<i32>().ok()) {
            let o = okno.as_weak();
            slint::Timer::single_shot(z.czas.saturating_sub(Duration::from_secs(1)), move || {
                if let Some(ok) = o.upgrade() {
                    ok.set_sg_zakladka(zk);
                }
            });
        }
        if z.strona == Some(7) {
            // kopia instalatorów: wcześniej, żeby zdążyło się sprawdzić stan kopii
            let o = okno.as_weak();
            slint::Timer::single_shot(z.czas.saturating_sub(Duration::from_secs(20)), move || {
                if let Some(ok) = o.upgrade() {
                    ok.set_strona(7);
                }
            });
        }
        if let Some(i) = std::env::var("OPENGALAXY_ZRZUT_SKLEP").ok().and_then(|v| v.parse::<i32>().ok()) {
            // zaznacza produkt w sklepie (prawy panel)
            let o = okno.as_weak();
            slint::Timer::single_shot(z.czas.saturating_sub(Duration::from_secs(1)), move || {
                if let Some(ok) = o.upgrade() {
                    ok.set_sklep_wybrany(i);
                    ok.invoke_sklep_wybierz(i);
                }
            });
        }
        let o = okno.as_weak();
        let st_z = stan.clone();
        slint::Timer::single_shot(z.czas.saturating_sub(Duration::from_secs(4)), move || {
            // OPENGALAXY_ZRZUT_TYTUL=<fragment> – gra wskazana tytułem zamiast indeksu
            let z = match std::env::var("OPENGALAXY_ZRZUT_TYTUL").ok().map(|t| t.to_lowercase()) {
                Some(f) => {
                    let s = st_z.lock().unwrap();
                    let i = s.widok.iter().position(|&x| s.wpisy.get(x).is_some_and(|w| w.tytul.to_lowercase().contains(&f)));
                    zrzut::Ustawienia { gra: i.map(|i| i as i32).or(z.gra), ..z.clone() }
                }
                None => z.clone(),
            };
            if let Some(ok) = o.upgrade() {
                // OPENGALAXY_ZRZUT_AKCJA=usun|wyloguj – okno potwierdzenia odinstalowania albo wylogowanie
                match std::env::var("OPENGALAXY_ZRZUT_AKCJA").as_deref() {
                    Ok("usun") => ok.invoke_odinstaluj_zapytaj(ok.get_wybrana()),
                    Ok("wyloguj") => ok.invoke_wyloguj(),
                    _ => {}
                }
                if std::env::var_os("OPENGALAXY_ZRZUT_LOGOWANIE").is_some() {
                    ok.set_zalogowany(false);
                }
                if let Some(s) = z.strona {
                    ok.set_strona(s);
                }
                if let Some(g) = z.gra {
                    ok.set_wybrana(g);
                    ok.invoke_wybierz(g);
                    if z.strona == Some(5) {
                        ok.invoke_otworz_strone(g);
                    }
                }
            }
        });
        okno.show()?;
        slint::run_event_loop()?;
        drop(rt);
        return Ok(());
    }
    let zasobnik_dziala = Arc::new(std::sync::atomic::AtomicBool::new(false));
    {
        let (o, zd) = (okno.as_weak(), zasobnik_dziala.clone());
        h.spawn(async move {
            use ksni::TrayMethods;
            match (Zasobnik { okno: o }).spawn().await {
                Ok(uchwyt) => {
                    zd.store(true, std::sync::atomic::Ordering::Relaxed);
                    // uchwyt musi żyć tak długo jak program
                    std::future::pending::<()>().await;
                    drop(uchwyt);
                }
                Err(e) => eprintln!("System tray unavailable: {e}"),
            }
        });
    }
    {
        let zd = zasobnik_dziala.clone();
        okno.window().on_close_requested(move || {
            if zd.load(std::sync::atomic::Ordering::Relaxed) && sciezki::UstawieniaOgolne::wczytaj().zasobnik() {
                slint::CloseRequestResponse::HideWindow
            } else {
                let _ = slint::quit_event_loop();
                slint::CloseRequestResponse::HideWindow
            }
        });
    }
    if let Some(g) = gniazdo {
        let o = okno.as_weak();
        jedna_kopia::nasluchuj(g, move || pokaz_okno(&o, None));
    }
    if std::env::args().any(|a| a == "--zasobnik") {
        // start w zasobniku; bez zasobnika okno pokazuje się po chwili
        let (o, zd) = (okno.as_weak(), zasobnik_dziala.clone());
        slint::Timer::single_shot(Duration::from_secs(4), move || {
            if !zd.load(std::sync::atomic::Ordering::Relaxed)
                && let Some(ok) = o.upgrade() {
                    let _ = ok.show();
                }
        });
    } else {
        okno.show()?;
    }
    slint::run_event_loop_until_quit()?;
    drop(rt);
    Ok(())
}

/// Układa chipy tagów w wiersze mieszczące się w danej szerokości (Slint nie ma
/// układu z zawijaniem). Szerokość szacowana z liczby znaków przy czcionce 11 px.
fn wiersze_tagow(tagi: &[SharedString], szerokosc: f32) -> Vec<WierszTagow> {
    let mut wiersze: Vec<Vec<SharedString>> = Vec::new();
    let mut zajete = 0.0f32;
    for t in tagi {
        let w = t.chars().count() as f32 * 6.8 + 20.0;
        match wiersze.last_mut() {
            Some(r) if zajete + 6.0 + w <= szerokosc => { r.push(t.clone()); zajete += 6.0 + w; }
            _ => { wiersze.push(vec![t.clone()]); zajete = w; }
        }
    }
    wiersze.into_iter().map(|r| WierszTagow { tagi: ModelRc::new(VecModel::from(r)) }).collect()
}

/// Tryb zrzutów do dokumentacji (OPENGALAXY_ZRZUT_ANONIM): bez nazwy konta,
/// e-maila, awatara, posiadanych gier i lokalnych ścieżek; sklep w USD.
fn anonim() -> bool {
    std::env::var_os("OPENGALAXY_ZRZUT").is_some() && std::env::var_os("OPENGALAXY_ZRZUT_ANONIM").is_some()
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn powod_z_dziennika() {
        let d = "Uruchamiam X\nError: nie znaleziono Wine\n\nCaused by:\n    brak pliku\n";
        assert_eq!(blad_z_dziennika(d).unwrap(), "nie znaleziono Wine – brak pliku");
        assert!(blad_z_dziennika("Koniec gry").is_none());
    }

    #[test]
    fn exec_w_pliku_desktop() {
        assert_eq!(exec_desktop(std::path::Path::new("/a b/og")), "\"/a b/og\"");
        assert_eq!(exec_desktop(std::path::Path::new("/50%/$x")), "\"/50%%/\\\\$x\"");
    }
}
