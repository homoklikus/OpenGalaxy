#!/usr/bin/env python3
"""Dekoder nagrań kanału SDK (TCP 9977) z lab/frida/sdk_9977.js.

Ramka: u16 BE rozmiar nagłówka, nagłówek protobuf `gog.protocols.pb.Header`
{1 sort, 2 type, 3 size, 4 oseq, 100 rseq, 101 code, 102 description}, potem `size` bajtów treści.
Nazwy typów z galaxy.protocols.communication_service.proto (gog_protocols, CC0) – pliki .proto
podaje się jako argumenty, by dekoder znał enumy.

Użycie: sdk_dekoder.py nagranie.jsonl [plik.proto ...]
"""
import json
import re
import sys
from collections import defaultdict


def varint(b, i):
    w = s = 0
    while True:
        x = b[i]
        i += 1
        w |= (x & 0x7F) << s
        s += 7
        if x < 0x80:
            return w, i


def pola(b):
    """Surowe pola protobuf: lista (numer, typ_przewodu, wartość)."""
    i, out = 0, []
    while i < len(b):
        k, i = varint(b, i)
        n, t = k >> 3, k & 7
        if t == 0:
            v, i = varint(b, i)
        elif t == 1:
            v, i = b[i:i + 8], i + 8
        elif t == 2:
            ln, i = varint(b, i)
            v, i = b[i:i + ln], i + ln
        elif t == 5:
            v, i = b[i:i + 4], i + 4
        else:
            raise ValueError(f"typ przewodu {t}")
        out.append((n, t, v))
    return out


def pokaz(b, wciecie=2, glebokosc=0):
    try:
        p = pola(b)
    except Exception:
        return " " * wciecie + repr(bytes(b))
    linie = []
    for n, t, v in p:
        if t == 2:
            tekst = None
            try:
                s = bytes(v).decode("utf-8")
                if s.isprintable() and s:
                    tekst = s
            except UnicodeDecodeError:
                pass
            zag = None
            if glebokosc < 4 and v:
                try:
                    pola(v)
                    zag = pokaz(v, wciecie + 2, glebokosc + 1)
                except Exception:
                    pass
            if tekst is not None and (zag is None or len(tekst) > 2):
                linie.append(" " * wciecie + f"{n}: {tekst!r}")
            elif zag is not None:
                linie.append(" " * wciecie + f"{n} {{")
                linie.append(zag)
                linie.append(" " * wciecie + "}")
            else:
                linie.append(" " * wciecie + f"{n}: {bytes(v).hex()}")
        elif t == 0:
            linie.append(" " * wciecie + f"{n}: {v}")
        else:
            linie.append(" " * wciecie + f"{n}: 0x{bytes(v).hex()}")
    return "\n".join(linie)


def enumy(pliki):
    """{sort: {typ: nazwa}} – każdy plik .proto ma własne MessageSort i MessageType."""
    e = {}
    for p in pliki:
        tekst = open(p).read()
        en = {n: dict((int(v), k) for k, v in reversed(re.findall(r"(\w+)\s*=\s*(\d+)\s*;", c)))
              for n, c in re.findall(r"enum\s+(\w+)\s*\{(.*?)\}", tekst, re.S)}
        for sort in en.get("MessageSort", {}):
            e.setdefault(sort, {}).update(en.get("MessageType", {}))
    return e


def main():
    nagranie, protos = sys.argv[1], sys.argv[2:]
    typy = enumy(protos)
    strumien = defaultdict(bytearray)
    for l in open(nagranie):
        d = json.loads(l)
        strumien[(d["fd"], d["kier"])] += bytes.fromhex(d["hex"])
    for (fd, kier), b in sorted(strumien.items()):
        print(f"===== fd {fd} {kier} ({len(b)} B)")
        i = 0
        while i + 2 <= len(b):
            hl = int.from_bytes(b[i:i + 2], "big")
            h = dict((n, v) for n, t, v in pola(b[i + 2:i + 2 + hl]))
            rozm = h.get(3, 0)
            tresc = b[i + 2 + hl:i + 2 + hl + rozm]
            i += 2 + hl + rozm
            typ = typy.get(h.get(1), {}).get(h.get(2), "?")
            dod = "".join(f" {k}={h[n]}" for n, k in [(4, "oseq"), (100, "rseq"), (101, "code")] if n in h)
            print(f"[{h.get(1)}/{h.get(2)}] {typ}{dod} ({rozm} B)")
            if tresc:
                print(pokaz(tresc))


if __name__ == "__main__":
    main()
