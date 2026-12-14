#!/usr/bin/env python3
"""Uzupełnia kolumnę „Argumenty” w analysis/most/KATALOG.md.

Źródła:
  * nagrania mostu lab/mcp/siec/most-*.jsonl – schemat argumentów poleceń natywny → front (klucze i typy, bez wartości),
  * web/client.js GOG Galaxy – front → natywny: klucze literału obiektu w `call(EventsConst.external.client.<…>, {…})`;
    natywny → front: pola `Arguments` czytane w obsłudze polecenia (heurystyka, oznaczona).

Wartości z nagrań nie trafiają do wyniku (prywatność) – tylko nazwy pól i typy.

Użycie: python3 analysis/tools/most_argumenty.py <client.js> <nagranie.jsonl> [...]
"""
import json
import re
import sys
from pathlib import Path

KATALOG = Path("analysis/most/KATALOG.md")

# ręcznie odczytane z client.js tam, gdzie automat nie sięga (argumenty składane w kilku krokach)
RECZNIE = {
    "InstallGame": "`{GameReleaseKey, GameTitle, RelatedProducts, SelectedLanguage, SelectedPath, "
    "Optionals: {DesktopShortcut, DownloadGoodies, DisableAutoUpdating}, SelectedBuildId, SelectedDlcs?}`",
}


def typ(v, glebokosc=0):
    if isinstance(v, bool):
        return "bool"
    if isinstance(v, (int, float)):
        return "liczba"
    if isinstance(v, str):
        return "tekst"
    if v is None:
        return "null"
    if isinstance(v, list):
        if not v:
            return "[]"
        return "[" + typ(v[0], glebokosc) + "]"
    if isinstance(v, dict):
        if glebokosc >= 1:
            return "{" + ", ".join(list(v)[:8]) + ("…" if len(v) > 8 else "") + "}"
        return "{" + ", ".join(f"{k}: {typ(x, glebokosc + 1)}" for k, x in list(v.items())[:12]) + ("…" if len(v) > 12 else "") + "}"
    return "?"


def z_nagran(pliki):
    """Polecenie → schemat Arguments (natywny → front)."""
    wynik = {}
    for p in pliki:
        for linia in open(p, encoding="utf-8", errors="replace"):
            try:
                e = json.loads(linia)
            except ValueError:
                continue
            if e.get("sig") != "nativeCommandReceived" or not e.get("args") or not e["args"][0]:
                continue
            try:
                m = json.loads(e["args"][0])
            except ValueError:
                continue
            k = m.get("Command")
            a = m.get("Arguments")
            if k and k not in wynik and isinstance(a, dict):
                # klucze będące identyfikatorami gier (gog_123…) uogólniamy
                if a and all(re.match(r"^[a-z]+_\d+$", x) for x in a):
                    pierwszy = next(iter(a.values()))
                    wynik[k] = "{<GameReleaseKey>: " + typ(pierwszy, 1) + "}"
                else:
                    wynik[k] = typ(a)
    return wynik


def literal(js, start):
    """Klucze najwyższego poziomu literału obiektu zaczynającego się w js[start] == '{'."""
    if start >= len(js) or js[start] != "{":
        return None
    glebia, i, kawalek = 0, start, []
    while i < len(js):
        c = js[i]
        if c in "{[(":
            glebia += 1
        elif c in "}])":
            glebia -= 1
            if glebia == 0:
                break
        if glebia == 1:
            kawalek.append(c)
        else:
            kawalek.append(" ")
        i += 1
    tekst = "".join(kawalek)[1:]
    klucze = []
    for czesc in tekst.split(","):
        czesc = czesc.strip()
        m = re.match(r"^([A-Za-z_$][\w$]*)\s*(:|$)", czesc)
        if m:
            klucze.append(m.group(1))
        elif czesc.startswith("..."):
            klucze.append(czesc)
    return klucze


def front_do_natywnego(js):
    """Ostatni człon ścieżki EventsConst.external.client.* → opis argumentów (klucze literału, zmienna albo brak)."""
    wynik = {}
    for m in re.finditer(r"EventsConst\.external\.client\.([A-Za-z.]+)\s*(,\s*|\))", js):
        nazwa = m.group(1).split(".")[-1]
        w = wynik.setdefault(nazwa, {"klucze": set(), "zmienne": set(), "puste": False})
        if m.group(2) == ")":
            w["puste"] = True
            continue
        k = literal(js, m.end())
        if k is not None:
            w["klucze"].update(k)
        else:
            z = re.match(r"([A-Za-z_$][\w$]*)", js[m.end():])
            if z:
                # literał przypisany do tej zmiennej tuż przed wywołaniem
                przed = js[max(0, m.start() - 600):m.start()]
                d = list(re.finditer(r"\b" + re.escape(z.group(1)) + r"\s*=\s*\{", przed))
                k2 = literal(przed, d[-1].end() - 1) if d else None
                if k2:
                    w["klucze"].update(k2)
                else:
                    w["zmienne"].add(z.group(1))
    # polecenie zapisane wcześniej w zmiennej: const command=EventsConst.external.client.X; … call(command, {…})
    for m in re.finditer(r"([A-Za-z_$][\w$]*)\s*=\s*EventsConst\.external\.client\.([A-Za-z.]+)\s*[;,]", js):
        nazwa = m.group(2).split(".")[-1]
        c = re.search(r"\.call\(\s*" + re.escape(m.group(1)) + r"\s*,\s*", js[m.end():m.end() + 3000])
        if c:
            k = literal(js, m.end() + c.end())
            w = wynik.setdefault(nazwa, {"klucze": set(), "zmienne": set(), "puste": False})
            if k:
                w["klucze"].update(k)
    return wynik


def opis_f2n(w):
    if w is None:
        return "nie wywoływane w client.js"
    if w["klucze"]:
        return "`{" + ", ".join(sorted(w["klucze"])) + "}`"
    if w["zmienne"]:
        return "obiekt ze zmiennej `" + "`, `".join(sorted(w["zmienne"])[:3]) + "`"
    return "bez argumentów"


def cialo(js, start, limit=6000):
    """Treść bloku od klamry w js[start] (dopasowanie nawiasów, z limitem)."""
    glebia = 0
    for i in range(start, min(len(js), start + limit)):
        if js[i] == "{":
            glebia += 1
        elif js[i] == "}":
            glebia -= 1
            if glebia == 0:
                return js[start:i + 1]
    return js[start:start + limit]


def natywny_do_frontu(js, stala):
    """Pola argumentów czytane przez metodę zarejestrowaną `registerCommand(ApiConst.<STALA>, this.<metoda>…)`."""
    pola = set()
    metody = set(re.findall(r"registerCommand\(ApiConst\." + re.escape(stala) + r"\s*,\s*(?:this\.withChangeDetection\()?this\.([A-Za-z_$][\w$]*)", js))
    for m in metody:
        for d in re.finditer(r"[;}{,\s]" + re.escape(m) + r"\(([^)]*)\)\{", js):
            param = d.group(1).strip()
            blok = cialo(js, d.end() - 1)
            if param.startswith("{"):
                pola.update(x.split(":")[0].strip() for x in param.strip("{}").split(",") if x.strip())
                continue
            param = param.split(",")[0].split("=")[0].strip()
            if not re.match(r"^[A-Za-z_$][\w$]*$", param):
                continue
            pola.update(re.findall(r"\b" + re.escape(param) + r"(?:\?)?\.([A-Za-z_$][\w$]*)", blok))
            for dd in re.findall(r"\{([^{}=]+)\}\s*=\s*" + re.escape(param) + r"\b", blok):
                pola.update(x.split(":")[0].strip() for x in dd.split(",") if x.strip())
    pola.discard("Arguments")
    return {p for p in pola if p and not p.startswith("...") and len(p) < 40}


def main():
    js = open(sys.argv[1], encoding="utf-8", errors="replace").read()
    nagrane = z_nagran(sys.argv[2:])
    f2n = front_do_natywnego(js)
    linie = KATALOG.read_text(encoding="utf-8").splitlines()
    sekcja = None
    wynik, stat = [], {"nagrane": 0, "statycznie": 0, "brak": 0}
    for l in linie:
        if l.startswith("## Natywny"):
            sekcja = "n2f"
        elif l.startswith("## Front"):
            sekcja = "f2n"
        elif l.startswith("## "):
            sekcja = None
        m = re.match(r"^\|\s*`([^`]+)`\s*\|\s*`([^`]+)`\s*\|\s*(.*?)\s*\|\s*(.*?)\s*\|$", l)
        if m and sekcja:
            polecenie, stala, arg, _ = m.groups()
            arg = arg.strip()
            status = "statycznie"
            if sekcja == "n2f" and polecenie in nagrane:
                arg, status = "`" + nagrane[polecenie] + "`", "nagrane"
            elif sekcja == "f2n" and arg and "nagrane" in l:
                status = "nagrane"
            elif sekcja == "f2n":
                arg = RECZNIE.get(polecenie) or opis_f2n(f2n.get(stala) or f2n.get(stala[0].lower() + stala[1:]))
            elif sekcja == "n2f":
                pola = natywny_do_frontu(js, stala.replace("ApiConst.", ""))
                if not pola:
                    st = stala.replace("ApiConst.", "")
                    met = re.findall(r"registerCommand\(ApiConst\." + re.escape(st) + r"\s*,\s*(?:this\.withChangeDetection\()?(?:this\.)?([A-Za-z_$][\w$]*)", js)
                    if met:
                        bez = any(re.search(r"[;}{,\s]" + re.escape(x) + r"\(\)\{", js) for x in met)
                        arg = "bez argumentów" if bez else "przekazane w całości do `" + met[0] + "`"
                    else:
                        arg = "nieobsługiwane w client.js"
                    arg = "`{" + ", ".join(sorted(pola)) + "}` (z kodu obsługi)"
            if not arg or arg.startswith(("nie", "przekazane")):
                stat["brak"] += 1
            else:
                stat[status] += 1
            l = f"| `{polecenie}` | `{stala}` | {arg} | {status} |"
        wynik.append(l)
    tekst = "\n".join(wynik) + "\n"
    podsumowanie = (f"\n<!-- argumenty: {stat['nagrane']} z nagrań, {stat['statycznie']} z client.js, "
                    f"{stat['brak']} bez opisu (nieużywane w client.js albo przekazywane w całości) -->\n")
    tekst = re.sub(r"\n<!-- argumenty:.*?-->\n", "\n", tekst)
    tekst = tekst.replace("\n## Natywny", podsumowanie + "\n## Natywny", 1)
    KATALOG.write_text(tekst, encoding="utf-8")
    print(stat)


if __name__ == "__main__":
    main()
