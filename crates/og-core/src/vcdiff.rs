//! Dekoder różnic VCDIFF (RFC 3284) w odmianie zapisywanej przez xdelta3 – format łatek binarnych
//! content-system GOG (`algorithm: "xdelta3"`).
//!
//! Obsługiwane: domyślna tablica kodów, okna ze źródłem (`VCD_SOURCE`), nagłówek aplikacji xdelta
//! i suma Adler-32 okna (rozszerzenie xdelta). Nieobsługiwane (błąd → wywołujący pobiera cały plik):
//! kompresja wtórna (`VCD_DECOMPRESS`), własne tablice kodów i okna kopiujące z celu (`VCD_TARGET`).

use std::io::{Read, Seek, SeekFrom, Write};

use anyhow::{Context, Result, bail};

const VCD_DECOMPRESS: u8 = 0x01;
const VCD_CODETABLE: u8 = 0x02;
const VCD_APPHEADER: u8 = 0x04;
const VCD_SOURCE: u8 = 0x01;
const VCD_TARGET: u8 = 0x02;
const VCD_ADLER32: u8 = 0x04;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Typ {
    Noop,
    Add,
    Run,
    Copy,
}

#[derive(Clone, Copy)]
struct Instr {
    typ: Typ,
    rozmiar: u32,
    tryb: u8,
}

const NOOP: Instr = Instr { typ: Typ::Noop, rozmiar: 0, tryb: 0 };

/// Domyślna tablica kodów (RFC 3284, 5.6): pary instrukcji dla każdego bajtu kodu.
fn tablica_kodow() -> Vec<(Instr, Instr)> {
    let mut t = Vec::with_capacity(256);
    let i = |typ, rozmiar, tryb| Instr { typ, rozmiar, tryb };
    t.push((i(Typ::Run, 0, 0), NOOP));
    t.push((i(Typ::Add, 0, 0), NOOP));
    for s in 1..=17 {
        t.push((i(Typ::Add, s, 0), NOOP));
    }
    for m in 0..9u8 {
        t.push((i(Typ::Copy, 0, m), NOOP));
        for s in 4..=18 {
            t.push((i(Typ::Copy, s, m), NOOP));
        }
    }
    for m in 0..6u8 {
        for a in 1..=4 {
            for c in 4..=6 {
                t.push((i(Typ::Add, a, 0), i(Typ::Copy, c, m)));
            }
        }
    }
    for m in 6..9u8 {
        for a in 1..=4 {
            t.push((i(Typ::Add, a, 0), i(Typ::Copy, 4, m)));
        }
    }
    for m in 0..9u8 {
        t.push((i(Typ::Copy, 4, m), i(Typ::Add, 1, 0)));
    }
    debug_assert_eq!(t.len(), 256);
    t
}

/// Czytnik bajtów z sekcji różnicy.
struct Czytnik<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> Czytnik<'a> {
    fn bajt(&mut self) -> Result<u8> {
        let b = *self.d.get(self.p).context("różnica VCDIFF urwana")?;
        self.p += 1;
        Ok(b)
    }
    /// Liczba w zapisie 7-bitowym (najstarsze grupy pierwsze, bit 0x80 = ciąg dalszy).
    fn liczba(&mut self) -> Result<u64> {
        let mut v: u64 = 0;
        for _ in 0..10 {
            let b = self.bajt()?;
            v = (v << 7) | (b & 0x7f) as u64;
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        bail!("zbyt długa liczba w różnicy VCDIFF")
    }
    fn wycinek(&mut self, n: usize) -> Result<&'a [u8]> {
        let w = self.d.get(self.p..self.p.checked_add(n).context("różnica VCDIFF urwana")?).context("różnica VCDIFF urwana")?;
        self.p += n;
        Ok(w)
    }
    fn koniec(&self) -> bool {
        self.p >= self.d.len()
    }
}

/// Pamięć adresów (RFC 3284, 5.1): 4 ostatnie adresy i tablica 3×256.
struct Adresy {
    blisko: [u64; 4],
    nastepny: usize,
    takie_same: [u64; 768],
}

impl Adresy {
    fn nowe() -> Self {
        Self { blisko: [0; 4], nastepny: 0, takie_same: [0; 768] }
    }
    fn dekoduj(&mut self, tu: u64, tryb: u8, adr: &mut Czytnik) -> Result<u64> {
        let a = match tryb {
            0 => adr.liczba()?,
            1 => tu.checked_sub(adr.liczba()?).context("zły adres VCDIFF")?,
            2..=5 => self.blisko[(tryb - 2) as usize] + adr.liczba()?,
            6..=8 => self.takie_same[(tryb as usize - 6) * 256 + adr.bajt()? as usize],
            _ => bail!("zły tryb adresu VCDIFF {tryb}"),
        };
        self.blisko[self.nastepny] = a;
        self.nastepny = (self.nastepny + 1) % 4;
        self.takie_same[(a % 768) as usize] = a;
        Ok(a)
    }
}

fn adler32(d: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for ch in d.chunks(5552) {
        for &x in ch {
            a += x as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

/// Odtwarza plik docelowy z pliku źródłowego i różnicy; zwraca liczbę zapisanych bajtów.
pub fn dekoduj<Z: Read + Seek, C: Write>(roznica: &[u8], zrodlo: &mut Z, cel: &mut C) -> Result<u64> {
    let mut r = Czytnik { d: roznica, p: 0 };
    if r.wycinek(3)? != [0xd6, 0xc3, 0xc4] {
        bail!("to nie jest różnica VCDIFF");
    }
    let _wersja = r.bajt()?;
    let naglowek = r.bajt()?;
    if naglowek & VCD_DECOMPRESS != 0 {
        bail!("kompresja wtórna VCDIFF nie jest obsługiwana");
    }
    if naglowek & VCD_CODETABLE != 0 {
        bail!("własna tablica kodów VCDIFF nie jest obsługiwana");
    }
    if naglowek & VCD_APPHEADER != 0 {
        let n = r.liczba()? as usize;
        r.wycinek(n)?;
    }
    let tablica = tablica_kodow();
    let mut razem = 0u64;
    let mut segment: Vec<u8> = Vec::new();
    while !r.koniec() {
        let okno = r.bajt()?;
        if okno & VCD_TARGET != 0 {
            bail!("okna VCD_TARGET nie są obsługiwane");
        }
        segment.clear();
        if okno & VCD_SOURCE != 0 {
            let dl = r.liczba()? as usize;
            let poz = r.liczba()?;
            segment.resize(dl, 0);
            zrodlo.seek(SeekFrom::Start(poz))?;
            zrodlo.read_exact(&mut segment).context("plik źródłowy krótszy niż zakłada łatka")?;
        }
        let _dl_delty = r.liczba()?;
        let dl_okna = r.liczba()? as usize;
        let wskaznik = r.bajt()?;
        if wskaznik != 0 {
            bail!("skompresowane sekcje VCDIFF nie są obsługiwane");
        }
        let dl_danych = r.liczba()? as usize;
        let dl_instr = r.liczba()? as usize;
        let dl_adr = r.liczba()? as usize;
        let suma = if okno & VCD_ADLER32 != 0 {
            let b = r.wycinek(4)?;
            Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        } else {
            None
        };
        let mut dane = Czytnik { d: r.wycinek(dl_danych)?, p: 0 };
        let mut instr = Czytnik { d: r.wycinek(dl_instr)?, p: 0 };
        let mut adr = Czytnik { d: r.wycinek(dl_adr)?, p: 0 };
        let s = segment.len() as u64;
        // rozmiar deklaruje sama różnica – uszkodzona nie może zająć całej pamięci
        let mut wyj: Vec<u8> = Vec::with_capacity(dl_okna.min(64 << 20));
        let mut pamiec = Adresy::nowe();
        while !instr.koniec() {
            let kod = instr.bajt()?;
            let (i1, i2) = tablica[kod as usize];
            for i in [i1, i2] {
                if i.typ == Typ::Noop {
                    continue;
                }
                let rozmiar = if i.rozmiar == 0 { instr.liczba()? as usize } else { i.rozmiar as usize };
                if rozmiar > dl_okna - wyj.len().min(dl_okna) {
                    bail!("różnica VCDIFF zapisuje więcej, niż zapowiada okno");
                }
                match i.typ {
                    Typ::Add => wyj.extend_from_slice(dane.wycinek(rozmiar)?),
                    Typ::Run => {
                        let b = dane.bajt()?;
                        wyj.resize(wyj.len() + rozmiar, b);
                    }
                    Typ::Copy => {
                        let tu = s + wyj.len() as u64;
                        let a = pamiec.dekoduj(tu, i.tryb, &mut adr)?;
                        if a >= tu {
                            bail!("adres kopii VCDIFF za bieżącą pozycją");
                        }
                        if a < s {
                            let a = a as usize;
                            let ze_zrodla = rozmiar.min(segment.len() - a);
                            wyj.extend_from_slice(&segment[a..a + ze_zrodla]);
                            // kopia przechodząca ze źródła w cel okna
                            for k in 0..rozmiar - ze_zrodla {
                                let b = wyj[k];
                                wyj.push(b);
                            }
                        } else {
                            // kopia z bieżącego okna celu, może się nakładać – bajt po bajcie
                            let start = (a - s) as usize;
                            for k in 0..rozmiar {
                                let b = wyj[start + k];
                                wyj.push(b);
                            }
                        }
                    }
                    Typ::Noop => {}
                }
            }
        }
        if wyj.len() != dl_okna {
            bail!("okno VCDIFF ma {} bajtów zamiast {dl_okna}", wyj.len());
        }
        if let Some(sm) = suma
            && adler32(&wyj) != sm {
                bail!("suma Adler-32 okna VCDIFF się nie zgadza");
            }
        cel.write_all(&wyj)?;
        razem += wyj.len() as u64;
    }
    Ok(razem)
}

#[cfg(test)]
mod testy {
    use super::*;
    use std::io::Cursor;

    fn liczba(v: u64) -> Vec<u8> {
        let mut b = vec![(v & 0x7f) as u8];
        let mut x = v >> 7;
        while x > 0 {
            b.insert(0, 0x80 | (x & 0x7f) as u8);
            x >>= 7;
        }
        b
    }

    #[test]
    fn tablica_ma_256_wpisow() {
        let t = tablica_kodow();
        assert_eq!(t.len(), 256);
        assert!(t[0].0.typ == Typ::Run && t[1].0.typ == Typ::Add && t[18].0.rozmiar == 17);
        assert!(t[19].0.typ == Typ::Copy && t[19].0.rozmiar == 0);
        assert!(t[255].0.typ == Typ::Copy && t[255].1.typ == Typ::Add);
    }

    #[test]
    fn prosta_roznica() {
        // źródło "hello world", cel "hello there world!!!"
        let zrodlo = b"hello world";
        let cel = b"hello there world!!!";
        // instrukcje: COPY 6 z adresu 0 (kod 19 = copy size0 mode0), ADD "there " (kod 1, rozmiar 6),
        // COPY 5 z adresu 6 (kod 19), RUN 3 '!' (kod 0)
        let mut instr = vec![19];
        instr.extend(liczba(6));
        instr.push(1);
        instr.extend(liczba(6));
        instr.push(19);
        instr.extend(liczba(5));
        instr.push(0);
        instr.extend(liczba(3));
        let dane = b"there !".to_vec();
        let mut adr = liczba(0);
        adr.extend(liczba(6));
        let mut okno = vec![VCD_SOURCE | VCD_ADLER32];
        okno.extend(liczba(zrodlo.len() as u64));
        okno.extend(liczba(0));
        let mut delta = liczba(cel.len() as u64);
        delta.push(0);
        delta.extend(liczba(dane.len() as u64));
        delta.extend(liczba(instr.len() as u64));
        delta.extend(liczba(adr.len() as u64));
        delta.extend(adler32(cel).to_be_bytes());
        delta.extend(&dane);
        delta.extend(&instr);
        delta.extend(&adr);
        okno.extend(liczba(delta.len() as u64));
        okno.extend(delta);
        let mut d = vec![0xd6, 0xc3, 0xc4, 0, VCD_APPHEADER];
        d.extend(liczba(3));
        d.extend(b"x/y");
        d.extend(okno);
        let mut wyj = Vec::new();
        let n = dekoduj(&d, &mut Cursor::new(zrodlo.to_vec()), &mut wyj).unwrap();
        assert_eq!(n as usize, cel.len());
        assert_eq!(wyj, cel);
    }
}
