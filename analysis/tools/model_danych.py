#!/usr/bin/env python3
"""Model danych GOG Galaxy → analysis/MODEL_DANYCH.md.

  * schemat baz storage (galaxy-2.0.db, etags.db, jobs.db…) – tabele, kolumny, klucze; bez wierszy,
  * typy kawałków danych gier (GamePieceTypes) i schemat każdego kawałka z nagrań mostu (`GamesPiecesData`),
  * reguły biblioteki: z czego klient składa listę gier.

Tylko struktura (nazwy, typy) – żadnych wartości z bazy ani z nagrań.

Użycie: python3 analysis/tools/model_danych.py <katalog storage> <nagranie mostu.jsonl> [...]
"""
import json
import shutil
import sqlite3
import sys
import tempfile
from pathlib import Path

WYJSCIE = Path("analysis/MODEL_DANYCH.md")


def typ(v, g=0):
    if isinstance(v, bool):
        return "bool"
    if isinstance(v, (int, float)):
        return "liczba"
    if isinstance(v, str):
        return "tekst"
    if v is None:
        return "null"
    if isinstance(v, list):
        return "[" + (typ(v[0], g) if v else "") + "]"
    if isinstance(v, dict):
        if not v:
            return "{}"
        if g >= 2:
            return "{" + ", ".join(list(v)[:10]) + ("…" if len(v) > 10 else "") + "}"
        return "{" + ", ".join(f"{k}: {typ(x, g + 1)}" for k, x in list(v.items())[:14]) + ("…" if len(v) > 14 else "") + "}"
    return "?"


def schemat_bazy(plik):
    """(tabela, [(kolumna, typ, pk)], [klucze obce]) dla każdej tabeli; kopia, by nie blokować działającego klienta."""
    with tempfile.TemporaryDirectory() as t:
        kopia = Path(t) / plik.name
        shutil.copy(plik, kopia)
        for dod in ("-wal", "-shm"):
            if Path(str(plik) + dod).exists():
                shutil.copy(str(plik) + dod, str(kopia) + dod)
        c = sqlite3.connect(kopia)
        tabele = [r[0] for r in c.execute("select name from sqlite_master where type='table' and name not like 'sqlite_%' order by name")]
        wynik = []
        for tab in tabele:
            kol = [(r[1], r[2] or "?", r[5]) for r in c.execute(f'pragma table_info("{tab}")')]
            fk = [f"{r[3]} → {r[2]}.{r[4]}" for r in c.execute(f'pragma foreign_key_list("{tab}")')]
            wynik.append((tab, kol, fk))
        typy = []
        if "GamePieceTypes" in tabele:
            typy = [r[0] for r in c.execute("select type from GamePieceTypes order by type")]
        c.close()
    return wynik, typy


def kawalki(pliki):
    """Typ kawałka → schemat wartości z nagrań GamesPiecesData."""
    wynik = {}
    for p in pliki:
        for linia in open(p, encoding="utf-8", errors="replace"):
            try:
                e = json.loads(linia)
                m = json.loads(e["args"][0]) if e.get("sig") == "nativeCommandReceived" and e.get("args") and e["args"][0] else None
            except (ValueError, KeyError, TypeError):
                continue
            if not m or m.get("Command") != "GamesPiecesData":
                continue
            for gra in (m.get("Arguments") or {}).values():
                if not isinstance(gra, dict):
                    continue
                for k, v in gra.items():
                    if v not in (None, {}, []) and (k not in wynik or len(json.dumps(v)) > len(json.dumps(wynik[k]))):
                        wynik[k] = v
    return {k: typ(v) for k, v in wynik.items()}


def main():
    storage = Path(sys.argv[1])
    linie = ["# Model danych GOG Galaxy 2.1.13.83", "",
             "Generowane przez `analysis/tools/model_danych.py` z baz `C:\\ProgramData\\GOG.com\\Galaxy\\storage` laboratorium",
             "i nagrań mostu. Tylko struktura – bez danych.", ""]
    typy_kawalkow = []
    for plik in sorted(storage.glob("*.db")):
        tabele, typy = schemat_bazy(plik)
        typy_kawalkow = typy_kawalkow or typy
        linie += [f"## Baza `{plik.name}` ({len(tabele)} tabel)", ""]
        for tab, kol, fk in tabele:
            k = ", ".join(f"{n}{' 🔑' if pk else ''} {t}" for n, t, pk in kol)
            linie.append(f"- **{tab}**: {k}" + (f"; FK: {'; '.join(fk)}" if fk else ""))
        linie.append("")
    schematy = kawalki(sys.argv[2:])
    linie += ["## Kawałki danych gry (`GamesPiecesData`)", "",
              "Front dostaje dane gry kawałkami: `{\"Command\":\"GamesPiecesData\",\"Arguments\":{\"<GameReleaseKey>\":{\"<typ>\":…}}}`.",
              "Te same kawałki leżą w bazie: `GamePieces` (wartość JSON) z typem z `GamePieceTypes`, kluczem gry `releaseKey`",
              "i użytkownikiem. Lista typów z bazy; schemat wartości z nagrań (jeśli wystąpił).", ""]
    wszystkie = sorted(set(typy_kawalkow) | set(schematy))
    for t in wszystkie:
        linie.append(f"- `{t}`" + (f": `{schematy[t]}`" if t in schematy else " – w bazie, nie wystąpił w nagraniach"))
    linie += ["", "## Jak klient składa bibliotekę", "",
              "Z nagrań i własnej implementacji (`og-core`):",
              "- lista wydań: `galaxy-library.gog.com/users/{id}/releases` (gry GOG i podłączonych platform: `platform_id`,",
              "  `external_id`, `hidden`, `date_created`, `owned_since`, `certificate`), stronicowanie `limit`/`total_count`;",
              "  w bazie trafia do `LibraryReleases` (użytkownik + `releaseKey` = `<platforma>_<id>`);",
              "- opis gry: `gamesdb.gog.com/platforms/{platforma}/external_releases/{id}` → kawałki `meta`, `images`, `title`…;",
              "- czas gry: `gameplay.gog.com/users/{id}/external_game_time_stats` (stronicowanie po `page_token`) → `myPlayTime`,",
              "  `myLastPlayedDate`;",
              "- widoczność na liście: kawałki `isVisibleInLibrary`, `isDlc`, `myIsHidden`;",
              "- zainstalowane gry GOG: `InstalledBaseProducts` (ścieżka, build, gałąź, język) + kawałek `localState`.", ""]
    WYJSCIE.write_text("\n".join(linie), encoding="utf-8")
    print(len(wszystkie), "typów kawałków")


if __name__ == "__main__":
    main()
