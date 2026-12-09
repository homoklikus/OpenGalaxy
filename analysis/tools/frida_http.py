#!/usr/bin/env python3
"""
Składa jawny tekst TLS z nagrań Fridy (lab/mcp/siec/frida-tls-*.jsonl) w pary żądanie/odpowiedź HTTP/1.1,
rozpakowuje chunked + gzip/deflate i zapisuje próbki do katalogu wyjściowego (dane osobiste -> gitignore).

Użycie: frida_http.py <katalog_nagran> <katalog_wyjsciowy> [filtr_regex_url]
"""
import gzip
import json
import os
import re
import sys
import zlib
from collections import defaultdict

RED = re.compile(rb'(Bearer\s+|access_token=|refresh_token=|"access_token"\s*:\s*"|"refresh_token"\s*:\s*"|"id_token"\s*:\s*"|[?&]code=|"session_id"\s*:\s*"|client_secret=)[A-Za-z0-9._~+/=-]{12,}')


def odkoduj(s):
    """Odwraca txt() ze skryptu Fridy: znaki drukowalne dosłownie, reszta jako \\xNN."""
    out = bytearray()
    i = 0
    while i < len(s):
        if s[i] == "\\" and i + 3 < len(s) + 0 and s[i + 1] == "x" and re.match(r"[0-9a-f]{2}", s[i + 2:i + 4]):
            out.append(int(s[i + 2:i + 4], 16))
            i += 4
        else:
            out += s[i].encode("latin-1", "replace")
            i += 1
    return bytes(out)


def czytaj_naglowki(buf):
    k = buf.find(b"\r\n\r\n")
    if k < 0:
        return None
    linie = buf[:k].split(b"\r\n")
    nag = {}
    for l in linie[1:]:
        if b":" in l:
            a, _, b = l.partition(b":")
            nag[a.strip().lower().decode("latin-1")] = b.strip().decode("latin-1")
    return linie[0].decode("latin-1"), nag, k + 4


def wytnij_cialo(buf, start, nag):
    """Zwraca (cialo, koniec) albo None gdy brakuje danych."""
    if nag.get("transfer-encoding", "").lower() == "chunked":
        i = start
        out = bytearray()
        while True:
            e = buf.find(b"\r\n", i)
            if e < 0:
                return None
            try:
                n = int(buf[i:e].split(b";")[0], 16)
            except ValueError:
                return None
            i = e + 2
            if n == 0:
                k = buf.find(b"\r\n", i)
                return (bytes(out), (k + 2) if k >= 0 else len(buf))
            if i + n > len(buf):
                return None
            out += buf[i:i + n]
            i += n + 2
    n = int(nag.get("content-length", "0") or 0)
    if start + n > len(buf):
        return None
    return (buf[start:start + n], start + n)


def rozpakuj(cialo, nag):
    enc = nag.get("content-encoding", "").lower()
    try:
        if enc == "gzip":
            return gzip.decompress(cialo)
        if enc == "deflate":
            try:
                return zlib.decompress(cialo)
            except zlib.error:
                return zlib.decompress(cialo, -15)
    except Exception as e:  # noqa: BLE001
        return b"<nie udalo sie rozpakowac: " + str(e).encode() + b">"
    return cialo


def parsuj_strumien(buf, zadanie):
    out = []
    i = 0
    while i < len(buf):
        h = czytaj_naglowki(buf[i:])
        if not h:
            break
        pierwsza, nag, off = h
        if zadanie and not re.match(r"^[A-Z]+ \S+ HTTP/1\.[01]$", pierwsza):
            break
        if not zadanie and not pierwsza.startswith("HTTP/"):
            break
        if not zadanie and (pierwsza.split(" ")[1:2] in (["304"], ["204"]) or pierwsza.split(" ")[1:2] == ["101"]):
            c = (b"", i + off)
        else:
            c = wytnij_cialo(buf, i + off, nag)
        if c is None:
            out.append((pierwsza, nag, None))
            break
        cialo, koniec = c
        out.append((pierwsza, nag, cialo))
        i = koniec
    return out


def main():
    src, dst = sys.argv[1], sys.argv[2]
    filtr = re.compile(sys.argv[3]) if len(sys.argv) > 3 else None
    os.makedirs(dst, exist_ok=True)
    indeks = []
    for nazwa in sorted(os.listdir(src)):
        if not (nazwa.startswith("frida-tls-") and nazwa.endswith(".jsonl")):
            continue
        proc = nazwa.split("-")[2]
        tx, rx = defaultdict(bytearray), defaultdict(bytearray)
        for l in open(os.path.join(src, nazwa), encoding="utf-8"):
            e = json.loads(l)
            if "kier" not in e:
                continue
            (tx if e["kier"] == "TX" else rx)[e["sesja"]] += odkoduj(e["d"])
        for s in tx:
            zad = parsuj_strumien(bytes(tx[s]), True)
            odp = parsuj_strumien(bytes(rx.get(s, b"")), False)
            for n, (z, o) in enumerate(zip(zad, odp + [None] * (len(zad) - len(odp)))):
                metoda, sciezka, _ = z[0].split(" ")
                host = z[1].get("host", "?")
                url = f"https://{host}{sciezka}"
                if filtr and not filtr.search(url):
                    continue
                wpis = {"proces": proc, "metoda": metoda, "url": RED.sub(rb"\1<ukryty>", url.encode()).decode(),
                        "naglowki_zadania": {k: (RED.sub(rb"\1<ukryty>", v.encode()).decode()) for k, v in z[1].items()},
                        "cialo_zadania": RED.sub(rb"\1<ukryty>", z[2] or b"").decode("utf-8", "replace")}
                if o:
                    cialo = rozpakuj(o[2], o[1]) if o[2] is not None else None
                    wpis["status"] = o[0]
                    wpis["naglowki_odpowiedzi"] = o[1]
                    if cialo is None:
                        wpis["cialo"] = "<niepełne w nagraniu>"
                    else:
                        cialo = RED.sub(rb"\1<ukryty>", cialo)
                        try:
                            wpis["cialo"] = json.loads(cialo)
                        except Exception:  # noqa: BLE001
                            try:  # content-system v2: manifesty meta to JSON skompresowany zlib
                                wpis["cialo"] = json.loads(zlib.decompress(o[2]))
                                wpis["kodowanie"] = "zlib"
                            except Exception:  # noqa: BLE001
                                wpis["cialo"] = cialo[:20000].decode("utf-8", "replace")
                plik = re.sub(r"[^A-Za-z0-9._-]+", "_", f"{host}{sciezka.split('?')[0]}")[:120]
                sciezka_pliku = os.path.join(dst, f"{len(indeks):04d}_{metoda}_{plik}.json")
                with open(sciezka_pliku, "w", encoding="utf-8") as f:
                    json.dump(wpis, f, ensure_ascii=False, indent=1)
                indeks.append({"plik": os.path.basename(sciezka_pliku), "metoda": metoda, "url": wpis["url"][:160],
                               "status": wpis.get("status", "-"), "rozmiar": len(json.dumps(wpis.get("cialo", "")))})
    with open(os.path.join(dst, "INDEKS.json"), "w", encoding="utf-8") as f:
        json.dump(indeks, f, ensure_ascii=False, indent=1)
    print(len(indeks), "par żądanie/odpowiedź")


if __name__ == "__main__":
    main()
