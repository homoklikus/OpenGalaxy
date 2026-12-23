//! Zakładka „Kopia instalatorów”: stan kopii instalatorów offline gier z biblioteki,
//! kolejka kopiowania, weryfikacja i ustawienia kopii (logika w `og_core::kopia`).

use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use og_core::instalacja::Postep;
use og_core::kopia::{self as kp, OpisKopii, PlanKopii, StanKopii, UstawieniaKopii};
use og_core::{Klient, sciezki};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use super::{KopiaWiersz, Okno, Wspolny, obraz, powiadom};
use crate::jezyk::{t, tf};

/// Języki instalatorów: (kod GOG, nazwa).
const JEZYKI: [(&str, &str); 14] = [
    ("en", "English"),
    ("pl", "Polski"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("ru", "Русский"),
    ("br", "Português (BR)"),
    ("cz", "Čeština"),
    ("hu", "Magyar"),
    ("tr", "Türkçe"),
    ("jp", "日本語"),
    ("ko", "한국어"),
    ("cn", "中文"),
];

// kody stanu wiersza w interfejsie
const NIEZNANY: i32 = 0;
const BRAK: i32 = 1;
const NIEPELNA: i32 = 2;
const NIEAKTUALNA: i32 = 3;
const AKTUALNA: i32 = 4;
const BEZ_INSTALATOROW: i32 = 5;
const BLAD: i32 = 6;
const SPRAWDZANIE: i32 = 7;

#[derive(Clone, Default)]
struct Wiersz {
    id: String,
    tytul: String,
    katalog: Option<PathBuf>,
    opis: Option<OpisKopii>,
    plan: Option<PlanKopii>,
    stan: i32,
    do_pobrania: u64,
    blad: Option<String>,
}

#[derive(Default)]
pub struct StanKopiiUi {
    wiersze: Vec<Wiersz>,
    /// indeksy `wiersze` po filtrze
    widok: Vec<usize>,
    filtr: i32,
    kolejka: VecDeque<String>,
    aktywny: Option<String>,
    postep: Option<Postep>,
    /// bajty do pobrania w bieżącej grze
    do_pobrania: u64,
    element: String,
    pracownik: bool,
    sprawdzanie: bool,
    pokolenie: u64,
    /// czy stan był już sprawdzany w sieci w tej sesji
    sprawdzone: bool,
}

impl StanKopiiUi {
    /// Czyści dane konta (wylogowanie) i zatrzymuje pobieranie; numer pokolenia unieważnia zadania w toku.
    pub fn wyczysc(&mut self) {
        if let Some(p) = &self.postep {
            p.anuluj();
        }
        *self = Self { pokolenie: self.pokolenie + 1, pracownik: self.pracownik, ..Default::default() };
    }
}

fn rozmiar(b: u64) -> String {
    if b >= 1 << 30 {
        format!("{:.1} GB", b as f64 / (1u64 << 30) as f64)
    } else {
        format!("{:.0} MB", b as f64 / (1u64 << 20) as f64)
    }
}

fn nazwa_systemu(s: &str) -> &str {
    match s {
        "windows" => "Windows",
        "linux" => "Linux",
        "osx" => "macOS",
        x => x,
    }
}

fn kod_stanu(s: StanKopii) -> i32 {
    match s {
        StanKopii::Brak => BRAK,
        StanKopii::Niepelna => NIEPELNA,
        StanKopii::Nieaktualna => NIEAKTUALNA,
        StanKopii::Aktualna => AKTUALNA,
        StanKopii::NiedostepnaOffline => BEZ_INSTALATOROW,
    }
}

fn ocen_wiersz(w: &mut Wiersz, ust: &UstawieniaKopii) {
    let Some(plan) = &w.plan else { return };
    let kat = kp::katalog_gry(ust, &plan.id, &plan.tytul);
    let (s, ile) = kp::ocen(&kat, w.opis.as_ref(), plan);
    w.stan = kod_stanu(s);
    w.do_pobrania = ile;
    w.blad = None;
}

/// Ustawienia kopii → właściwości okna.
pub fn wczytaj_ustawienia(okno: &Okno) {
    let u = sciezki::UstawieniaOgolne::wczytaj();
    okno.set_kopia_katalog(u.kopia_katalog().map(|p| p.display().to_string()).unwrap_or_default().into());
    let s = u.kopia_systemy();
    okno.set_kopia_windows(s.iter().any(|x| x == "windows"));
    okno.set_kopia_linux(s.iter().any(|x| x == "linux"));
    okno.set_kopia_mac(s.iter().any(|x| x == "osx"));
    okno.set_kopia_dlc(u.kopia_dlc());
    okno.set_kopia_dodatki(u.kopia_dodatki());
    let j = u.kopia_jezyk();
    okno.set_kopia_jezyk(JEZYKI.iter().position(|(k, _)| *k == j).unwrap_or(0) as i32);
    let nazwy: Vec<SharedString> = JEZYKI.iter().map(|(_, n)| SharedString::from(*n)).collect();
    okno.set_kopia_jezyki(ModelRc::new(VecModel::from(nazwy)));
}

fn zapisz_ustawienia(okno: &Okno) {
    let mut u = sciezki::UstawieniaOgolne::wczytaj();
    let kat = okno.get_kopia_katalog().trim().to_string();
    let domyslny = og_core::instalacja::katalog_instalatorow().ok().map(|p| p.display().to_string());
    u.kopia_katalog = if kat.is_empty() || Some(&kat) == domyslny.as_ref() { None } else { Some(kat) };
    let mut s = Vec::new();
    if okno.get_kopia_windows() {
        s.push("windows".to_string());
    }
    if okno.get_kopia_linux() {
        s.push("linux".to_string());
    }
    if okno.get_kopia_mac() {
        s.push("osx".to_string());
    }
    u.kopia_systemy = Some(s);
    u.kopia_jezyk = JEZYKI.get(okno.get_kopia_jezyk() as usize).map(|(k, _)| k.to_string());
    u.kopia_dlc = Some(okno.get_kopia_dlc());
    u.kopia_dodatki = Some(okno.get_kopia_dodatki());
    if let Err(e) = u.zapisz() {
        powiadom(&okno.as_weak(), tf("Settings: {}", &[&format!("{e:#}")]));
    }
}

/// Wiersze z biblioteki (gry GOG) i stan kopii z dysku, bez sieci. Zachowuje plany już pobrane.
fn odswiez_lokalnie(stan: &Wspolny) {
    let Ok(ust) = UstawieniaKopii::z_ustawien() else { return };
    let kopie = kp::skanuj(&ust.katalog);
    let mut s = stan.lock().unwrap();
    let stare: std::collections::HashMap<String, Wiersz> = s.kopia.wiersze.drain(..).map(|w| (w.id.clone(), w)).collect();
    let mut wiersze: Vec<Wiersz> = s
        .wpisy
        .iter()
        .filter(|w| w.gog)
        .map(|w| {
            let mut n = stare.get(&w.id).cloned().unwrap_or_else(|| Wiersz { id: w.id.clone(), tytul: w.tytul.clone(), ..Default::default() });
            let (kat, opis) = kopie.get(&w.id).cloned().map(|(k, o)| (Some(k), Some(o))).unwrap_or((None, None));
            n.katalog = kat;
            n.opis = opis;
            if n.plan.is_some() {
                ocen_wiersz(&mut n, &ust);
            } else if n.stan != SPRAWDZANIE {
                n.stan = NIEZNANY;
            }
            n
        })
        .collect();
    wiersze.sort_by_key(|a| a.tytul.to_lowercase());
    s.kopia.wiersze = wiersze;
}

/// Model listy i podsumowanie → okno.
fn pokaz(okno: &Okno, stan: &Wspolny) {
    let mut s = stan.lock().unwrap();
    let filtr = s.kopia.filtr;
    let widok: Vec<usize> = s
        .kopia
        .wiersze
        .iter()
        .enumerate()
        .filter(|(_, w)| match filtr {
            1 => matches!(w.stan, BRAK | NIEPELNA | BLAD),
            2 => w.stan == NIEAKTUALNA,
            3 => w.stan == AKTUALNA,
            _ => true,
        })
        .map(|(i, _)| i)
        .collect();
    let okladki: std::collections::HashMap<&str, Option<PathBuf>> = s.wpisy.iter().map(|w| (w.id.as_str(), w.okladka.clone())).collect();
    let k = &s.kopia;
    let w_kolejce: HashSet<&str> = k.kolejka.iter().map(String::as_str).collect();
    let postep_akt = match (&k.postep, k.do_pobrania) {
        (Some(p), d) if d > 0 => (p.bajty() as f32 / d as f32).min(1.0),
        _ => 0.0,
    };
    let model: Vec<KopiaWiersz> = widok
        .iter()
        .map(|&i| {
            let w = &k.wiersze[i];
            let mut opis = Vec::new();
            if let Some(o) = &w.opis {
                let sys: Vec<String> = o.systemy().iter().map(|x| nazwa_systemu(x).to_string()).collect();
                let dlc = o.elementy.iter().filter(|e| e.rodzaj == "dlc").count();
                let mut c = format!("{} · {}", if sys.is_empty() { "—".to_string() } else { sys.join(", ") }, rozmiar(o.rozmiar()));
                if dlc > 0 {
                    c.push_str(&tf(" · DLC: {}", &[&dlc]));
                }
                if let Some(d) = o.data.get(..10) {
                    c.push_str(&format!(" · {d}"));
                }
                opis.push(c);
            } else {
                opis.push(t("No backup yet").to_string());
            }
            if let Some(b) = &w.blad {
                opis.push(b.clone());
            } else if w.do_pobrania > 0 {
                opis.push(tf("to download: {}", &[&rozmiar(w.do_pobrania)]));
            }
            let aktywny = k.aktywny.as_deref() == Some(w.id.as_str());
            KopiaWiersz {
                tytul: w.tytul.clone().into(),
                okladka: obraz(&okladki.get(w.id.as_str()).cloned().flatten()),
                stan: w.stan,
                opis: opis.join(" · ").into(),
                ma_kopie: w.opis.is_some(),
                w_kolejce: w_kolejce.contains(w.id.as_str()),
                aktywny,
                postep: if aktywny { postep_akt } else { 0.0 },
            }
        })
        .collect();
    let aktualne = k.wiersze.iter().filter(|w| w.stan == AKTUALNA).count();
    let do_pobrania: u64 = k.wiersze.iter().map(|w| w.do_pobrania).sum();
    let razem: u64 = k.wiersze.iter().filter_map(|w| w.opis.as_ref()).map(|o| o.rozmiar()).sum();
    let sprawdzone = k.sprawdzone;
    let (sprawdzanie, praca) = (k.sprawdzanie, k.aktywny.is_some() || !k.kolejka.is_empty());
    let pusto = k.wiersze.is_empty();
    s.kopia.widok = widok;
    drop(s);
    okno.set_kopia_wiersze(ModelRc::new(VecModel::from(model)));
    okno.set_kopia_filtr(filtr);
    okno.set_kopia_aktualne(aktualne as i32);
    okno.set_kopia_wszystkie(stan.lock().unwrap().kopia.wiersze.len() as i32);
    okno.set_kopia_do_pobrania(if sprawdzone || do_pobrania > 0 { rozmiar(do_pobrania) } else { "—".into() }.into());
    okno.set_kopia_rozmiar(rozmiar(razem).into());
    if let Some((caly, wolne)) = UstawieniaKopii::z_ustawien().ok().and_then(|u| sciezki::dysk(&u.katalog)) {
        let zajete = caly.saturating_sub(wolne);
        okno.set_kopia_dysk_wolne(tf("{} free", &[&rozmiar(wolne)]).into());
        okno.set_kopia_dysk_zajete(if caly > 0 { zajete as f32 / caly as f32 } else { 0.0 });
        let malo = do_pobrania > wolne;
        okno.set_kopia_dysk_malo(malo);
        let mut opis = tf("{} used of {}", &[&rozmiar(zajete), &rozmiar(caly)]);
        if malo {
            opis.push_str(&format!(" · {}", tf("not enough space for the whole backup ({} to download)", &[&rozmiar(do_pobrania)])));
        }
        okno.set_kopia_dysk_opis(opis.into());
    } else {
        okno.set_kopia_dysk_wolne("—".into());
        okno.set_kopia_dysk_opis(t("The backup folder's disk is not available.").into());
        okno.set_kopia_dysk_zajete(0.0);
        okno.set_kopia_dysk_malo(false);
    }
    okno.set_kopia_sprawdzanie(sprawdzanie);
    okno.set_kopia_praca(praca);
    okno.set_kopia_podsumowanie(
        if pusto { t("Your GOG games appear here once the library has loaded (you need to be signed in).") } else { t("No games match this filter.") }.into(),
    );
}

/// Sprawdza w API GOG, co powinno być w kopii każdej gry (kilka zapytań naraz).
fn sprawdz(rt: &tokio::runtime::Handle, k: Arc<Klient>, okno: &Okno, stan: &Wspolny) {
    let Ok(ust) = UstawieniaKopii::z_ustawien() else { return };
    let (ids, pokolenie) = {
        let mut s = stan.lock().unwrap();
        if s.kopia.sprawdzanie {
            return;
        }
        s.kopia.sprawdzanie = true;
        s.kopia.pokolenie += 1;
        for w in &mut s.kopia.wiersze {
            w.stan = SPRAWDZANIE;
        }
        (s.kopia.wiersze.iter().map(|w| w.id.clone()).collect::<Vec<_>>(), s.kopia.pokolenie)
    };
    pokaz(okno, stan);
    let (o, st) = (okno.as_weak(), stan.clone());
    rt.spawn(async move {
        // bez listy posiadanych produktów kopia po cichu pominęłaby DLC
        let posiadane = match og_core::sklep::posiadane(&k).await {
            Ok(p) => Arc::new(p),
            Err(e) => {
                {
                    let mut s = st.lock().unwrap();
                    if s.kopia.pokolenie != pokolenie {
                        return;
                    }
                    s.kopia.sprawdzanie = false;
                    for w in &mut s.kopia.wiersze {
                        w.stan = BLAD;
                        w.blad = Some(format!("{e:#}"));
                    }
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ok) = o.upgrade() {
                        pokaz(&ok, &st);
                    }
                });
                return;
            }
        };
        let mut strumien = futures::stream::iter(ids.into_iter().map(|id| {
            let (k, ust, pos) = (k.clone(), ust.clone(), posiadane.clone());
            async move {
                let p = kp::plan(&k, &id, &ust, &pos).await;
                (id, p)
            }
        }))
        .buffer_unordered(6);
        let mut licznik = 0usize;
        while let Some((id, wynik)) = strumien.next().await {
            {
                let mut s = st.lock().unwrap();
                if s.kopia.pokolenie != pokolenie {
                    return;
                }
                if let Some(w) = s.kopia.wiersze.iter_mut().find(|w| w.id == id) {
                    match wynik {
                        Ok(p) => {
                            w.plan = Some(p);
                            ocen_wiersz(w, &ust);
                        }
                        Err(e) => {
                            w.stan = BLAD;
                            w.blad = Some(format!("{e:#}"));
                        }
                    }
                }
            }
            licznik += 1;
            if licznik.is_multiple_of(6) {
                let (o2, st2) = (o.clone(), st.clone());
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ok) = o2.upgrade() {
                        pokaz(&ok, &st2);
                    }
                });
            }
        }
        {
            let mut s = st.lock().unwrap();
            if s.kopia.pokolenie != pokolenie {
                return;
            }
            s.kopia.sprawdzanie = false;
            s.kopia.sprawdzone = true;
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ok) = o.upgrade() {
                pokaz(&ok, &st);
            }
        });
    });
}

/// Dodaje gry do kolejki kopiowania i uruchamia pracownika.
fn do_kolejki(rt: &tokio::runtime::Handle, k: Arc<Klient>, okno: &Okno, stan: &Wspolny, ids: Vec<String>) {
    let uruchom = {
        let mut s = stan.lock().unwrap();
        for id in ids {
            if s.kopia.aktywny.as_deref() != Some(id.as_str()) && !s.kopia.kolejka.contains(&id) {
                s.kopia.kolejka.push_back(id);
            }
        }
        let u = !s.kopia.pracownik && !s.kopia.kolejka.is_empty();
        if u {
            s.kopia.pracownik = true;
        }
        u
    };
    pokaz(okno, stan);
    if !uruchom {
        return;
    }
    let (o, st) = (okno.as_weak(), stan.clone());
    rt.spawn(async move {
        let posiadane = match og_core::sklep::posiadane(&k).await {
            Ok(p) => p,
            Err(e) => {
                {
                    let mut s = st.lock().unwrap();
                    s.kopia.kolejka.clear();
                    s.kopia.pracownik = false;
                }
                powiadom(&o, format!("{e:#}"));
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ok) = o.upgrade() {
                        pokaz(&ok, &st);
                    }
                });
                return;
            }
        };
        let mut pobrane = 0;
        loop {
            let ust = UstawieniaKopii::z_ustawien();
            let (ust, id) = {
                let mut s = st.lock().unwrap();
                match (ust, s.kopia.kolejka.pop_front()) {
                    (Ok(u), Some(id)) => (u, id),
                    // koniec pracy ustalany pod tą samą blokadą co kolejka: gra dodana chwilę później
                    // uruchomi nowego pracownika, zamiast zginąć
                    _ => {
                        s.kopia.pracownik = false;
                        break;
                    }
                }
            };
            let tytul = st.lock().unwrap().kopia.wiersze.iter().find(|w| w.id == id).map(|w| w.tytul.clone()).unwrap_or_default();
            let wynik: anyhow::Result<(PlanKopii, OpisKopii)> = async {
                let plan = kp::plan(&k, &id, &ust, &posiadane).await?;
                let kat = kp::katalog_gry(&ust, &plan.id, &plan.tytul);
                let opis = kp::wczytaj_opis(&kat);
                let (_, ile) = kp::ocen(&kat, opis.as_ref(), &plan);
                if let Some((_, wolne)) = sciezki::dysk(&kat) {
                    // zapas 1 GB
                    if ile + (1 << 30) > wolne {
                        anyhow::bail!("{}", tf("not enough free space: {} needed, {} free", &[&rozmiar(ile), &rozmiar(wolne)]));
                    }
                }
                let postep = Postep::default();
                {
                    let mut s = st.lock().unwrap();
                    s.kopia.aktywny = Some(id.clone());
                    s.kopia.postep = Some(postep.clone());
                    s.kopia.do_pobrania = ile;
                    s.kopia.element = String::new();
                }
                let st2 = st.clone();
                let opis = kp::wykonaj(&k, &plan, &ust, postep, move |e| {
                    let nazwa = if e.system.is_empty() { e.nazwa.clone() } else { format!("{} – {} {}", e.nazwa, nazwa_systemu(&e.system), e.wersja) };
                    st2.lock().unwrap().kopia.element = nazwa;
                })
                .await?;
                Ok((plan, opis))
            }
            .await;
            let anulowane = {
                let mut s = st.lock().unwrap();
                let anulowane = s.kopia.postep.as_ref().is_some_and(|p| p.anulowane());
                s.kopia.aktywny = None;
                s.kopia.postep = None;
                s.kopia.do_pobrania = 0;
                if let Some(w) = s.kopia.wiersze.iter_mut().find(|w| w.id == id) {
                    match &wynik {
                        Ok((plan, opis)) => {
                            w.katalog = Some(kp::katalog_gry(&ust, &plan.id, &plan.tytul));
                            w.opis = Some(opis.clone());
                            w.plan = Some(plan.clone());
                            ocen_wiersz(w, &ust);
                        }
                        Err(_) if anulowane => {
                            w.opis = w.katalog.as_ref().and_then(|k| kp::wczytaj_opis(k)).or(w.opis.take());
                            ocen_wiersz(w, &ust);
                        }
                        Err(e) => {
                            w.stan = BLAD;
                            w.blad = Some(format!("{e:#}"));
                        }
                    }
                }
                anulowane
            };
            if let Err(e) = &wynik
                && !anulowane {
                    powiadom(&o, tf("Downloading the backup of {} failed: {}", &[&tytul, &format!("{e:#}")]));
                }
            let (o2, st2) = (o.clone(), st.clone());
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ok) = o2.upgrade() {
                    pokaz(&ok, &st2);
                }
            });
            pobrane += wynik.is_ok() as u32;
        }
        let gotowe = st.lock().unwrap().kopia.wiersze.iter().filter(|w| w.stan == AKTUALNA).count();
        // po samych błędach i anulowaniach „zakończono” byłoby nieprawdą
        if pobrane > 0 {
            powiadom(&o, tf("Installer download finished – {} games up to date.", &[&gotowe]));
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ok) = o.upgrade() {
                pokaz(&ok, &st);
            }
        });
    });
}

/// Podpina zakładkę do okna.
pub fn podlacz(okno: &Okno, rt: &tokio::runtime::Handle, klient: Rc<RefCell<Option<Arc<Klient>>>>, stan: Wspolny) {
    wczytaj_ustawienia(okno);
    {
        let (o, st, h, kl) = (okno.as_weak(), stan.clone(), rt.clone(), klient.clone());
        okno.on_kopia_wejscie(move || {
            let Some(ok) = o.upgrade() else { return };
            odswiez_lokalnie(&st);
            pokaz(&ok, &st);
            let sprawdzone = st.lock().unwrap().kopia.sprawdzone;
            if let (false, Some(k)) = (sprawdzone, kl.borrow().clone()) {
                sprawdz(&h, k, &ok, &st);
            }
        });
    }
    {
        let (o, st, h, kl) = (okno.as_weak(), stan.clone(), rt.clone(), klient.clone());
        okno.on_kopia_sprawdz(move || {
            let Some(ok) = o.upgrade() else { return };
            odswiez_lokalnie(&st);
            match kl.borrow().clone() {
                Some(k) => sprawdz(&h, k, &ok, &st),
                None => powiadom(&o, t("Checking the backup needs you to be signed in.").into()),
            }
        });
    }
    {
        let (o, st, h, kl) = (okno.as_weak(), stan.clone(), rt.clone(), klient.clone());
        okno.on_kopia_wszystko(move || {
            let Some(ok) = o.upgrade() else { return };
            let Some(k) = kl.borrow().clone() else {
                powiadom(&o, t("Downloading needs you to be signed in.").into());
                return;
            };
            let ids: Vec<String> = st
                .lock()
                .unwrap()
                .kopia
                .wiersze
                .iter()
                .filter(|w| !matches!(w.stan, AKTUALNA | BEZ_INSTALATOROW))
                .map(|w| w.id.clone())
                .collect();
            do_kolejki(&h, k, &ok, &st, ids);
        });
    }
    {
        let (o, st, h, kl) = (okno.as_weak(), stan.clone(), rt.clone(), klient.clone());
        okno.on_kopia_kopiuj(move |i| {
            let Some(ok) = o.upgrade() else { return };
            let Some(k) = kl.borrow().clone() else {
                powiadom(&o, t("Downloading needs you to be signed in.").into());
                return;
            };
            let id = {
                let s = st.lock().unwrap();
                s.kopia.widok.get(i as usize).and_then(|&x| s.kopia.wiersze.get(x)).map(|w| w.id.clone())
            };
            if let Some(id) = id {
                do_kolejki(&h, k, &ok, &st, vec![id]);
            }
        });
    }
    {
        let (o, st) = (okno.as_weak(), stan.clone());
        okno.on_kopia_zatrzymaj(move || {
            {
                let mut s = st.lock().unwrap();
                s.kopia.kolejka.clear();
                if let Some(p) = &s.kopia.postep {
                    p.anuluj();
                }
            }
            if let Some(ok) = o.upgrade() {
                pokaz(&ok, &st);
            }
        });
    }
    {
        let (o, st) = (okno.as_weak(), stan.clone());
        okno.on_kopia_ustaw_filtr(move |f| {
            st.lock().unwrap().kopia.filtr = f;
            if let Some(ok) = o.upgrade() {
                pokaz(&ok, &st);
            }
        });
    }
    {
        let (o, st) = (okno.as_weak(), stan.clone());
        okno.on_kopia_otworz(move |i| {
            let kat = {
                let s = st.lock().unwrap();
                if i < 0 {
                    UstawieniaKopii::z_ustawien().ok().map(|u| u.katalog)
                } else {
                    s.kopia.widok.get(i as usize).and_then(|&x| s.kopia.wiersze.get(x)).and_then(|w| w.katalog.clone())
                }
            };
            if let Some(k) = kat {
                let _ = std::fs::create_dir_all(&k);
                super::otworz(k);
            } else if o.upgrade().is_some() {
                powiadom(&o, t("This game has no backup yet.").into());
            }
        });
    }
    {
        let (o, st, h) = (okno.as_weak(), stan.clone(), rt.clone());
        okno.on_kopia_weryfikuj(move |i| {
            let wiersz = {
                let s = st.lock().unwrap();
                s.kopia.widok.get(i as usize).and_then(|&x| s.kopia.wiersze.get(x)).cloned()
            };
            let Some(w) = wiersz else { return };
            let Some(kat) = w.katalog.clone() else { return };
            powiadom(&o, tf("Checking the backup of {}…", &[&w.tytul]));
            let (o, st) = (o.clone(), st.clone());
            h.spawn(async move {
                let wynik = tokio::task::spawn_blocking(move || kp::weryfikuj(&kat, |_| {})).await;
                let tekst = match wynik {
                    Ok(Ok(v)) => {
                        let zle: Vec<_> = v.iter().filter(|x| !x.ok).collect();
                        if zle.is_empty() {
                            tf("Backup of {} is intact ({} files, MD5 verified).", &[&w.tytul, &v.len()])
                        } else {
                            if let Some(x) = st.lock().unwrap().kopia.wiersze.iter_mut().find(|x| x.id == w.id) {
                                x.stan = NIEPELNA;
                                x.blad = Some(zle.iter().map(|z| format!("{}: {}", z.sciezka, z.powod)).collect::<Vec<_>>().join("; "));
                            }
                            tf("Backup of {}: {} damaged or missing files – download it again.", &[&w.tytul, &zle.len()])
                        }
                    }
                    Ok(Err(e)) => format!("{e:#}"),
                    Err(e) => format!("{e:#}"),
                };
                powiadom(&o, tekst);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ok) = o.upgrade() {
                        pokaz(&ok, &st);
                    }
                });
            });
        });
    }
    {
        let (o, st, h, kl) = (okno.as_weak(), stan.clone(), rt.clone(), klient.clone());
        okno.on_kopia_zapisz_ustawienia(move || {
            let Some(ok) = o.upgrade() else { return };
            zapisz_ustawienia(&ok);
            // nowe ustawienia zmieniają plan kopii – sprawdzamy od nowa
            {
                let mut s = st.lock().unwrap();
                s.kopia.pokolenie += 1;
                s.kopia.sprawdzanie = false;
                for w in &mut s.kopia.wiersze {
                    w.plan = None;
                    w.do_pobrania = 0;
                    w.blad = None;
                }
            }
            odswiez_lokalnie(&st);
            pokaz(&ok, &st);
            if let Some(k) = kl.borrow().clone() {
                sprawdz(&h, k, &ok, &st);
            }
        });
    }
    // postęp bieżącej kopii
    let (o, st) = (okno.as_weak(), stan.clone());
    let mut ostatnio = (0u64, std::time::Instant::now());
    let zegar = slint::Timer::default();
    zegar.start(slint::TimerMode::Repeated, Duration::from_millis(700), move || {
        let Some(ok) = o.upgrade() else { return };
        let (tytul, element, bajty, razem) = {
            let s = st.lock().unwrap();
            let Some(id) = &s.kopia.aktywny else { return };
            let tytul = s.kopia.wiersze.iter().find(|w| &w.id == id).map(|w| w.tytul.clone()).unwrap_or_default();
            (tytul, s.kopia.element.clone(), s.kopia.postep.as_ref().map(|p| p.bajty()).unwrap_or(0), s.kopia.do_pobrania)
        };
        let dt = ostatnio.1.elapsed().as_secs_f64().max(0.1);
        let predkosc = bajty.saturating_sub(ostatnio.0) as f64 / dt;
        ostatnio = (bajty, std::time::Instant::now());
        let ulamek = if razem > 0 { (bajty as f32 / razem as f32).min(1.0) } else { 0.0 };
        ok.set_kopia_biezaca(tytul.into());
        let mut opis = tf("{} of {} · {}/s", &[&rozmiar(bajty.min(razem.max(bajty))), &rozmiar(razem), &rozmiar(predkosc as u64)]);
        if !element.is_empty() {
            opis = format!("{element}\n{opis}");
        }
        ok.set_kopia_biezaca_opis(opis.into());
        ok.set_kopia_biezaca_postep(ulamek);
        if ok.get_strona() == 7 {
            pokaz(&ok, &st);
        }
    });
    std::mem::forget(zegar);
}
