#!/usr/bin/env python3
"""Schematy punktów API GOG z próbek żądanie–odpowiedź (frida_http.py) → analysis/api/SCHEMATY_API.md.

Dla każdego punktu (metoda + host + ścieżka z {id}/{hash}): autoryzacja, parametry zapytania, pola treści żądania,
kody odpowiedzi, stronicowanie i schemat odpowiedzi – same nazwy pól i typy, bez wartości (prywatność).

Użycie: python3 analysis/tools/api_schematy.py <katalog_próbek> [...]
"""
import json
import re
import sys
from collections import defaultdict
from pathlib import Path
from urllib.parse import parse_qs, urlparse

WYJSCIE = Path("analysis/api/SCHEMATY_API.md")
STRONICOWANIE = {"page", "pages", "limit", "total_pages", "totalPages", "total_count", "totalCount", "next_page_token",
                 "page_token", "nextPageToken", "offset", "productCount", "currentPage", "next", "previous", "_links"}


def szablon(host, sciezka):
    s = sciezka
    if host.startswith("cloudstorage"):
        s = re.sub(r"^(/v1/[^/]+/[^/]+)/.+$", r"\1/{ścieżka pliku}", s)
    if "cdn" in host or host.startswith("images") or "statics" in host:
        s = re.sub(r"/token=[^/]+", "/{token}", s)
        s = re.sub(r"/[0-9a-f]{2}/[0-9a-f]{2}/[0-9a-f]{32}(?:_[\w.]+)?$", "/{aa}/{bb}/{hash}", s)
        s = re.sub(r"/[0-9a-f]{40,}[^/]*$", "/{plik}", s)
        s = re.sub(r"/[\w%().-]+\.(?:exe|bin|sh|pkg|zip|pdf|png|jpg|webp|ico|html)$", "/{plik}", s)
    s = re.sub(r"/[a-z]+_\d+(?=/|$)", "/{grk}", s)
    s = re.sub(r"/\d{2,}(?=/|$)", "/{id}", s)
    s = re.sub(r"/[0-9a-f]{32}(?=/|$)", "/{hash}", s)
    s = re.sub(r"/[a-z]{2}-[A-Z][A-Za-z]{1,3}(?=\.|/|$)", "/{locale}", s)
    s = re.sub(r"/\d+\.\d+\.\d+(?=/|$)", "/{wersja}", s)
    s = re.sub(r"/[0-9a-f]{2}/[0-9a-f]{2}/\{hash\}", "/{aa}/{bb}/{hash}", s)
    return s


def typ(v, g=0, max_g=2):
    if isinstance(v, bool):
        return "bool"
    if isinstance(v, (int, float)):
        return "liczba"
    if isinstance(v, str):
        return "tekst"
    if v is None:
        return "null"
    if isinstance(v, list):
        return "[" + (typ(v[0], g, max_g) if v else "") + "]"
    if isinstance(v, dict):
        if not v:
            return "{}"
        # słowniki o kluczach-identyfikatorach (np. {"123": …}) uogólniamy
        if all(re.match(r"^[\w-]*\d{3,}[\w-]*$", k) for k in v):
            return "{<id>: " + typ(next(iter(v.values())), g + 1, max_g) + "}"
        if g >= max_g:
            return "{" + ", ".join(list(v)[:10]) + ("…" if len(v) > 10 else "") + "}"
        return "{" + ", ".join(f"{k}: {typ(x, g + 1, max_g)}" for k, x in list(v.items())[:16]) + ("…" if len(v) > 16 else "") + "}"
    return "?"


def autoryzacja(p):
    h = {k.lower(): v for k, v in (p.get("naglowki_zadania") or {}).items()}
    a = h.get("authorization", "")
    proces = p.get("proces", "")
    if a.lower().startswith("bearer"):
        return "Bearer – token gry" if "Communication" in proces else "Bearer – token użytkownika"
    if "secure_link" in p.get("url", "") or "token=" in p.get("url", ""):
        return "podpisany adres"
    return "brak"


def main():
    punkty = defaultdict(lambda: {"n": 0, "auth": set(), "param": set(), "cialo": None, "status": defaultdict(int),
                                  "odp": None, "strony": set(), "proces": set()})
    for kat in sys.argv[1:]:
        for f in sorted(Path(kat).glob("*.json")):
            try:
                p = json.loads(f.read_text(encoding="utf-8"))
            except (ValueError, UnicodeDecodeError):
                continue
            if not isinstance(p, dict):
                continue
            u = urlparse(p.get("url", ""))
            if not u.netloc:
                continue
            klucz = (p.get("metoda", "?"), u.netloc, szablon(u.netloc, u.path))
            d = punkty[klucz]
            d["n"] += 1
            d["auth"].add(autoryzacja(p))
            d["proces"].add(p.get("proces", "?"))
            q = parse_qs(u.query)
            d["param"].update(q)
            d["strony"].update(STRONICOWANIE & set(q))
            kod = re.search(r"\b(\d{3})\b", str(p.get("status", "")))
            d["status"][kod.group(1) if kod else "?"] += 1
            c = p.get("cialo_zadania")
            if c and d["cialo"] is None:
                try:
                    d["cialo"] = typ(json.loads(c), max_g=1)
                except (ValueError, TypeError):
                    d["cialo"] = "tekst/formularz"
            o = p.get("cialo")
            if isinstance(o, (dict, list)) and o:
                if d["odp"] is None or (isinstance(o, dict) and len(o) > len(d["odp"][1])):
                    d["odp"] = (typ(o), o if isinstance(o, dict) else {})
                if isinstance(o, dict):
                    d["strony"].update(STRONICOWANIE & set(o))
    linie = [
        "# Schematy API GOG (z nagrań GOG Galaxy 2.1.13.83)",
        "",
        "Generowane przez `analysis/tools/api_schematy.py` z próbek `frida_http.py` (jawny tekst TLS z Fridy).",
        "Tylko nazwy pól i typy – bez wartości. `{id}` = liczba, `{hash}` = 32 znaki hex.",
        "",
        f"Punktów: {len(punkty)}. Autoryzacja: *token użytkownika* = Bearer z logowania klienta Galaxy "
        "(client_id 46899977096215655), *token gry* = Bearer z wymiany refresh tokenu na client_id gry "
        "(usługa SDK). Stronicowanie = pola/parametry rozpoznane jako stronicujące.",
        "",
    ]
    for (m, host, sciezka), d in sorted(punkty.items(), key=lambda x: (x[0][1], x[0][2], x[0][0])):
        linie.append(f"### {m} `{host}{sciezka}`")
        linie.append("")
        linie.append(f"- nagrań: {d['n']} ({', '.join(sorted(d['proces']))}); kody: "
                     + ", ".join(f"{k}×{v}" for k, v in sorted(d["status"].items())))
        linie.append(f"- autoryzacja: {', '.join(sorted(d['auth']))}")
        if d["param"]:
            linie.append(f"- parametry: `{'`, `'.join(sorted(d['param']))}`")
        if d["cialo"]:
            linie.append(f"- treść żądania: `{d['cialo']}`")
        if d["strony"]:
            linie.append(f"- stronicowanie: `{'`, `'.join(sorted(d['strony']))}`")
        if d["odp"]:
            linie.append(f"- odpowiedź: `{d['odp'][0]}`")
        linie.append("")
    WYJSCIE.write_text("\n".join(linie), encoding="utf-8")
    print(len(punkty), "punktów")


if __name__ == "__main__":
    main()
