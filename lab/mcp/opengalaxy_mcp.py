#!/usr/bin/env python3
"""
opengalaxy-test - serwer MCP (stdio, bez zależności zewnętrznych) do analizy
oryginalnego klienta GOG Galaxy pod Wine na potrzeby projektu OpenGalaxy.

Uruchamiany przez aplikację Claude desktop jako lokalny serwer MCP.
Wszystkie dane robocze trzyma w katalogu projektu:

  <projekt>/installer/          pobrane instalatory (+ remote-config JSON)
  <projekt>/analysis/extracted/ rozpakowane instalatory (bez uruchamiania)
  <projekt>/lab/prefix/         prefiks Wine z zainstalowanym klientem
  <projekt>/lab/mcp/logi/       logi Wine, instalacji, mitmdump
  <projekt>/lab/mcp/zrzuty/     zrzuty ekranu
  <projekt>/lab/mcp/siec/       przechwycony ruch sieciowy (jsonl + treści)
"""
import base64
import hashlib
import json
import os
import shutil
import signal
import subprocess
import sys
import threading
import time
import traceback
import urllib.request

SERWER = "opengalaxy-test"
WERSJA = "0.1.0"

MCP_DIR = os.path.dirname(os.path.abspath(__file__))
PROJEKT = os.path.abspath(os.path.join(MCP_DIR, "..", ".."))
CONFIG_PATH = os.path.join(MCP_DIR, "config.json")

DOMYSLNA_KONFIGURACJA = {
    "wine": "wine",
    "wineserver": "wineserver",
    "prefiks": os.path.join(PROJEKT, "lab", "prefix"),
    "winearch": "win64",
    "WINEDEBUG": "-all",
    "pulpit_wirtualny": True,
    "rozdzielczosc": "1600x900",
    "remote_config_url": "https://remote-config.gog.com/components/webinstaller?component_version=2.0.0",
    "katalog_instalatorow": os.path.join(PROJEKT, "installer"),
    "katalog_rozpakowania": os.path.join(PROJEKT, "analysis", "extracted"),
    "proxy_port": 8899,
    "klient_argumenty": "",
}

LOGI = os.path.join(MCP_DIR, "logi")
ZRZUTY = os.path.join(MCP_DIR, "zrzuty")
SIEC = os.path.join(MCP_DIR, "siec")
for _d in (LOGI, ZRZUTY, SIEC):
    os.makedirs(_d, exist_ok=True)

NAZWA_PULPITU = "OpenGalaxy"

ZMIENNE_SESJI = ("DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR",
                 "DBUS_SESSION_BUS_ADDRESS", "XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP")


def uzupelnij_sesje():
    """Serwer startowany przez aplikację Claude może nie mieć zmiennych sesji
    graficznej - pobieramy je z menedżera użytkownika systemd (KDE/GNOME je tam
    eksportują), a w ostateczności zgadujemy z gniazd X11/xauth."""
    zrodlo = "srodowisko"
    if not os.environ.get("XDG_RUNTIME_DIR") and os.path.isdir(f"/run/user/{os.getuid()}"):
        os.environ["XDG_RUNTIME_DIR"] = f"/run/user/{os.getuid()}"
    if not os.environ.get("DISPLAY"):
        try:
            out = subprocess.run(["systemctl", "--user", "show-environment"], timeout=5,
                                 stdout=subprocess.PIPE, stderr=subprocess.DEVNULL).stdout.decode()
            for linia in out.splitlines():
                k, _, v = linia.partition("=")
                if k in ZMIENNE_SESJI and v and not os.environ.get(k):
                    os.environ[k] = v
            zrodlo = "systemctl --user"
        except Exception:  # noqa: BLE001
            pass
    if not os.environ.get("DISPLAY"):
        import glob
        gniazda = sorted(glob.glob("/tmp/.X11-unix/X*"))
        if gniazda:
            os.environ["DISPLAY"] = ":" + gniazda[0].rsplit("X", 1)[-1]
            zrodlo = "zgadniete z /tmp/.X11-unix"
    if not os.environ.get("XAUTHORITY"):
        import glob
        uid = os.getuid()
        kand = sorted(glob.glob(f"/run/user/{uid}/xauth_*") + glob.glob(f"/run/user/{uid}/.mutter-Xwaylandauth*"))
        if kand:
            os.environ["XAUTHORITY"] = kand[-1]
        elif os.path.exists(os.path.expanduser("~/.Xauthority")):
            os.environ["XAUTHORITY"] = os.path.expanduser("~/.Xauthority")
    return zrodlo


ZRODLO_SESJI = uzupelnij_sesje()
_PRZELADUJ = [False]


# --------------------------------------------------------------------------
# konfiguracja i narzędzia pomocnicze
# --------------------------------------------------------------------------

def konfiguracja():
    cfg = dict(DOMYSLNA_KONFIGURACJA)
    if os.path.exists(CONFIG_PATH):
        try:
            with open(CONFIG_PATH, encoding="utf-8") as f:
                cfg.update(json.load(f))
        except Exception as e:  # noqa: BLE001
            cfg["_blad_konfiguracji"] = str(e)
    return cfg


def zapisz_konfiguracje(zmiany):
    cur = {}
    if os.path.exists(CONFIG_PATH):
        with open(CONFIG_PATH, encoding="utf-8") as f:
            cur = json.load(f)
    cur.update(zmiany)
    with open(CONFIG_PATH, "w", encoding="utf-8") as f:
        json.dump(cur, f, indent=2, ensure_ascii=False)
    return cur


def ktore(nazwa):
    return shutil.which(nazwa)


def uruchom(cmd, env=None, timeout=60, cwd=None):
    """Krótkie polecenie synchroniczne; zwraca (kod, stdout+stderr)."""
    try:
        p = subprocess.run(cmd, env=env, cwd=cwd, timeout=timeout,
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        return p.returncode, p.stdout.decode("utf-8", "replace")
    except subprocess.TimeoutExpired as e:
        out = (e.stdout or b"").decode("utf-8", "replace")
        return -999, out + "\n[timeout]"
    except FileNotFoundError as e:
        return -998, str(e)


def srodowisko_wine(cfg, debug=None):
    env = dict(os.environ)
    env["WINEPREFIX"] = cfg["prefiks"]
    env["WINEARCH"] = cfg["winearch"]
    env["WINEDEBUG"] = debug if debug is not None else cfg["WINEDEBUG"]
    # bez okienek o Mono/Gecko przy tworzeniu prefiksu
    env.setdefault("WINEDLLOVERRIDES", "mscoree,mshtml=")
    return env


def ogon(path, linie=40):
    if not os.path.exists(path):
        return f"(brak pliku {path})"
    with open(path, "rb") as f:
        try:
            f.seek(-200_000, os.SEEK_END)
        except OSError:
            f.seek(0)
        dane = f.read().decode("utf-8", "replace").splitlines()
    return "\n".join(dane[-linie:])


def md5_pliku(path):
    h = hashlib.md5()
    with open(path, "rb") as f:
        for blok in iter(lambda: f.read(1 << 20), b""):
            h.update(blok)
    return h.hexdigest()


def znacznik():
    return time.strftime("%Y%m%d-%H%M%S")


# --------------------------------------------------------------------------
# zadania w tle (pobieranie, instalacja, procesy)
# --------------------------------------------------------------------------

ZADANIA = {}
_LICZNIK = [0]
_ZAMEK = threading.Lock()


def nowe_zadanie(rodzaj, opis):
    with _ZAMEK:
        _LICZNIK[0] += 1
        zid = f"{rodzaj}-{_LICZNIK[0]}"
        ZADANIA[zid] = {"id": zid, "rodzaj": rodzaj, "opis": opis,
                        "stan": "trwa", "start": time.time(), "postep": "",
                        "wynik": None, "log": None, "proc": None}
    return ZADANIA[zid]


def opis_zadania(z):
    d = {k: v for k, v in z.items() if k != "proc"}
    d["czas_s"] = round(time.time() - z["start"], 1)
    p = z.get("proc")
    if p is not None:
        rc = p.poll()
        d["pid"] = p.pid
        if rc is None:
            d["stan"] = "trwa"
        elif z["stan"] == "trwa":
            z["stan"] = d["stan"] = f"zakonczone (kod {rc})"
    if z.get("log"):
        d["ogon_logu"] = ogon(z["log"], 15)
    return d


def proces_w_tle(rodzaj, opis, cmd, env=None, cwd=None):
    z = nowe_zadanie(rodzaj, opis)
    log = os.path.join(LOGI, f"{z['id']}-{znacznik()}.log")
    z["log"] = log
    f = open(log, "wb")  # noqa: SIM115 - zamykany przez proces potomny
    f.write(("$ " + " ".join(cmd) + "\n").encode())
    f.flush()
    z["proc"] = subprocess.Popen(cmd, env=env, cwd=cwd, stdout=f,
                                 stderr=subprocess.STDOUT,
                                 start_new_session=True)
    return z


# --------------------------------------------------------------------------
# okna / wejście (X11: xdotool, import)
# --------------------------------------------------------------------------

def znajdz_okno(nazwa=None):
    if not ktore("xdotool"):
        return None
    wzorce = [nazwa] if nazwa else [f"{NAZWA_PULPITU} - Wine", "GOG GALAXY", "GOG Galaxy"]
    for w in wzorce:
        rc, out = uruchom(["xdotool", "search", "--onlyvisible", "--name", w], timeout=10)
        ids = [x for x in out.split() if x.isdigit()]
        if ids:
            return ids[-1]
    return None


def geometria_okna(wid):
    rc, out = uruchom(["xdotool", "getwindowgeometry", "--shell", wid], timeout=10)
    g = {}
    for linia in out.splitlines():
        if "=" in linia:
            k, v = linia.split("=", 1)
            g[k] = v
    return g


def zrzut(etykieta="zrzut", okno=None, opoznienie=0.0):
    if opoznienie:
        time.sleep(opoznienie)
    plik = os.path.join(ZRZUTY, f"{znacznik()}-{etykieta}.png")
    wid = znajdz_okno(okno)
    if ktore("import"):
        cel = wid if wid else "root"
        rc, out = uruchom(["import", "-window", cel, plik], timeout=30)
    elif ktore("spectacle"):
        rc, out = uruchom(["spectacle", "-b", "-n", "-f", "-o", plik], timeout=30)
    elif ktore("grim"):
        rc, out = uruchom(["grim", plik], timeout=30)
    else:
        return None, "brak narzędzia do zrzutów (import/spectacle/grim)"
    if not os.path.exists(plik):
        return None, f"zrzut nie powstał: {out}"
    return plik, f"okno={wid or 'cały ekran'}"


def tresc_obrazu(plik, opis):
    with open(plik, "rb") as f:
        b64 = base64.b64encode(f.read()).decode()
    return [{"type": "text", "text": f"{opis}\n{plik}"},
            {"type": "image", "data": b64, "mimeType": "image/png"}]


# --------------------------------------------------------------------------
# implementacje narzędzi
# --------------------------------------------------------------------------

def t_info(a):
    cfg = konfiguracja()
    narzedzia = {n: ktore(n) for n in [
        cfg["wine"], cfg["wineserver"], "winetricks", "xdotool", "import",
        "spectacle", "grim", "innoextract", "7z", "7zz", "mitmdump",
        "upx", "wmctrl", "strings"]}
    rc, wv = uruchom([cfg["wine"], "--version"], timeout=10)
    inst = sorted(os.listdir(cfg["katalog_instalatorow"])) if os.path.isdir(cfg["katalog_instalatorow"]) else []
    galaxy = _sciezka_klienta(cfg) or os.path.join(cfg["prefiks"], "drive_c", "Program Files", "GOG Galaxy", "GalaxyClient.exe")
    return {
        "serwer": f"{SERWER} {WERSJA}",
        "projekt": PROJEKT,
        "konfiguracja": cfg,
        "wine_wersja": wv.strip(),
        "narzedzia": narzedzia,
        "sesja": {**{k: os.environ.get(k) for k in ZMIENNE_SESJI}, "zrodlo": ZRODLO_SESJI},
        "instalatory": inst,
        "prefiks_istnieje": os.path.isdir(os.path.join(cfg["prefiks"], "drive_c")),
        "klient_zainstalowany": os.path.exists(galaxy),
        "sciezka_klienta": galaxy,
    }


def t_konfiguracja_ustaw(a):
    return zapisz_konfiguracje(a.get("zmiany") or {})


def t_instalator_sprawdz(a):
    cfg = konfiguracja()
    url = a.get("url") or cfg["remote_config_url"]
    with urllib.request.urlopen(url, timeout=30) as r:
        tekst = r.read().decode("utf-8")
    os.makedirs(cfg["katalog_instalatorow"], exist_ok=True)
    with open(os.path.join(cfg["katalog_instalatorow"], f"remote-config-webinstaller-{znacznik()}.json"), "w") as f:
        f.write(tekst)
    return json.loads(tekst)


def _pobieranie(z, url, cel, md5):
    try:
        tmp = cel + ".part"
        req = urllib.request.Request(url, headers={"User-Agent": "OpenGalaxy-lab"})
        with urllib.request.urlopen(req, timeout=60) as r, open(tmp, "wb") as f:
            calosc = int(r.headers.get("Content-Length") or 0)
            z["koncowy_url"] = r.geturl()
            pobrano = 0
            while True:
                blok = r.read(1 << 20)
                if not blok:
                    break
                f.write(blok)
                pobrano += len(blok)
                z["postep"] = f"{pobrano/1e6:.1f} / {calosc/1e6:.1f} MB" if calosc else f"{pobrano/1e6:.1f} MB"
        z["postep"] = "liczenie MD5"
        suma = md5_pliku(tmp)
        os.replace(tmp, cel)
        ok = (md5 is None) or (suma.lower() == md5.lower())
        z["wynik"] = {"plik": cel, "md5": suma, "md5_oczekiwane": md5, "md5_zgodne": ok,
                      "bajty": os.path.getsize(cel)}
        z["stan"] = "gotowe" if ok else "BLAD: niezgodne MD5"
    except Exception as e:  # noqa: BLE001
        z["stan"] = f"BLAD: {e}"


def t_instalator_pobierz(a):
    cfg = konfiguracja()
    platforma = a.get("platforma", "windows")
    rc = t_instalator_sprawdz({})
    wpis = rc["content"][platforma]
    url = wpis["downloadLink"]
    nazwa = url.rsplit("/", 1)[-1]
    cel = os.path.join(cfg["katalog_instalatorow"], nazwa)
    if os.path.exists(cel) and not a.get("wymus"):
        suma = md5_pliku(cel)
        return {"plik": cel, "juz_istnieje": True, "md5": suma,
                "md5_zgodne": suma == wpis.get("installerMd5"), "wpis": wpis}
    z = nowe_zadanie("pobieranie", nazwa)
    threading.Thread(target=_pobieranie, args=(z, url, cel, wpis.get("installerMd5")), daemon=True).start()
    return {"zadanie": z["id"], "plik": cel, "wpis": wpis,
            "uwaga": "pobieranie w tle - sprawdzaj narzędziem zadanie_stan"}


def t_instalator_rozpakuj(a):
    """Rozpakowanie bez uruchamiania instalatora (innoextract / 7z)."""
    cfg = konfiguracja()
    plik = a.get("plik")
    if not plik:
        kand = sorted(x for x in os.listdir(cfg["katalog_instalatorow"]) if x.lower().endswith(".exe"))
        if not kand:
            return {"blad": "brak instalatora w " + cfg["katalog_instalatorow"]}
        plik = os.path.join(cfg["katalog_instalatorow"], kand[-1])
    cel = os.path.join(cfg["katalog_rozpakowania"], os.path.splitext(os.path.basename(plik))[0])
    os.makedirs(cel, exist_ok=True)
    wyniki = {}
    if ktore("innoextract"):
        rc, out = uruchom(["innoextract", "-i", plik], timeout=60)
        wyniki["innoextract_info"] = out[-3000:]
        if rc == 0:
            z = proces_w_tle("rozpakowanie", f"innoextract {plik}",
                             ["innoextract", "-e", "-g", "-d", cel, plik])
            return {"zadanie": z["id"], "cel": cel, **wyniki}
    for sz in ("7zz", "7z"):
        if ktore(sz):
            z = proces_w_tle("rozpakowanie", f"{sz} {plik}", [sz, "x", "-y", f"-o{cel}", plik])
            return {"zadanie": z["id"], "cel": cel, **wyniki}
    wyniki["blad"] = ("brak innoextract/7z albo format nieobsługiwany - zainstaluj: "
                      "sudo apt install innoextract p7zip-full (albo użyj instalacja_uruchom pod Wine)")
    return wyniki


def t_prefiks_przygotuj(a):
    cfg = konfiguracja()
    if a.get("od_nowa") and os.path.isdir(cfg["prefiks"]):
        stary = cfg["prefiks"] + "-stary-" + znacznik()
        os.rename(cfg["prefiks"], stary)
    os.makedirs(cfg["prefiks"], exist_ok=True)
    env = srodowisko_wine(cfg)
    rc, out = uruchom([cfg["wine"], "wineboot", "-u"], env=env, timeout=300)
    uruchom([cfg["wineserver"], "-w"], env=env, timeout=120)
    wynik = {"kod": rc, "wyjscie": out[-2000:], "prefiks": cfg["prefiks"]}
    if a.get("windows_wersja"):
        rc2, out2 = uruchom([cfg["wine"], "winecfg", "-v", a["windows_wersja"]], env=env, timeout=120)
        wynik["winecfg"] = out2[-500:]
    if a.get("winetricks"):
        if not ktore("winetricks"):
            wynik["winetricks"] = "brak winetricks"
        else:
            z = proces_w_tle("winetricks", a["winetricks"],
                             ["winetricks", "-q"] + a["winetricks"].split(), env=env)
            wynik["winetricks_zadanie"] = z["id"]
    return wynik


def polecenie_wine(cfg, exe_i_argumenty, pulpit=None, rozdz=None):
    pulpit = cfg["pulpit_wirtualny"] if pulpit is None else pulpit
    if pulpit:
        return [cfg["wine"], "explorer", f"/desktop={NAZWA_PULPITU},{rozdz or cfg['rozdzielczosc']}"] + exe_i_argumenty
    return [cfg["wine"]] + exe_i_argumenty


def t_instalacja_uruchom(a):
    cfg = konfiguracja()
    plik = a.get("plik")
    if not plik:
        kand = sorted(x for x in os.listdir(cfg["katalog_instalatorow"]) if x.lower().startswith("setup_galaxy") and x.lower().endswith(".exe"))
        if not kand:
            return {"blad": "brak setup_galaxy_*.exe - najpierw instalator_pobierz"}
        plik = os.path.join(cfg["katalog_instalatorow"], kand[-1])
    args = [plik]
    if a.get("cicha", False):
        args += ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"]
    if a.get("argumenty"):
        args += a["argumenty"].split()
    env = srodowisko_wine(cfg, a.get("WINEDEBUG"))
    z = proces_w_tle("instalacja", os.path.basename(plik), polecenie_wine(cfg, args), env=env)
    return {"zadanie": z["id"], "log": z["log"],
            "uwaga": "obserwuj: zadanie_stan / zrzut; instalator może sam uruchomić klienta"}


def _sciezka_klienta(cfg):
    for pf in ("Program Files", "Program Files (x86)"):
        p = os.path.join(cfg["prefiks"], "drive_c", pf, "GOG Galaxy", "GalaxyClient.exe")
        if os.path.exists(p):
            return p
    return None


def _obserwator_dziala():
    for pid in os.listdir("/proc"):
        if not pid.isdigit():
            continue
        try:
            with open(f"/proc/{pid}/cmdline", "rb") as f:
                if b"watcher.cjs" in f.read():
                    return int(pid)
        except Exception:  # noqa: BLE001
            continue
    return None


def _zapewnij_obserwatora(cfg):
    """Obserwator Fridy (lab/frida/watcher.cjs): podsłuch TLS + blokada telemetrii w procesach GOG."""
    pid = _obserwator_dziala()
    if pid:
        return {"obserwator": "działa", "pid": pid}
    node = cfg.get("node") or shutil.which("node")
    katalog = os.path.join(PROJEKT, "lab", "frida")
    if not node or not os.path.exists(os.path.join(katalog, "watcher.cjs")):
        return {"obserwator": "BRAK (node lub watcher.cjs) - telemetria NIE jest blokowana"}
    z = proces_w_tle("obserwator", "watcher.cjs", [node, "watcher.cjs"], cwd=katalog)
    time.sleep(1.5)
    return {"obserwator": "uruchomiony", "pid": z["proc"].pid, "log": z["log"]}


def t_klient_uruchom(a):
    cfg = konfiguracja()
    obs = _zapewnij_obserwatora(cfg) if not a.get("bez_obserwatora") else {"obserwator": "pominięty"}
    exe = a.get("exe") or _sciezka_klienta(cfg)
    if not exe:
        return {"blad": "nie znaleziono GalaxyClient.exe w prefiksie"}
    args = [exe]
    extra = a.get("argumenty", cfg.get("klient_argumenty", ""))
    if extra:
        args += extra.split()
    env = srodowisko_wine(cfg, a.get("WINEDEBUG"))
    # Klient nie przekazuje argv do Chromium - flagi idą przez zmienną QtWebEngine.
    flagi = a.get("chromium_flagi", cfg.get("chromium_flagi", "--disable-gpu --disable-gpu-compositing --no-sandbox"))
    if a.get("przez_proxy"):
        port = cfg["proxy_port"]
        flagi += f" --proxy-server=http://127.0.0.1:{port} --ignore-certificate-errors"
        env["HTTP_PROXY"] = env["HTTPS_PROXY"] = f"http://127.0.0.1:{port}"
    env["QTWEBENGINE_CHROMIUM_FLAGS"] = flagi.strip()
    env["QTWEBENGINE_DISABLE_SANDBOX"] = "1"
    env.update(cfg.get("klient_env") or {})
    env.update(a.get("env") or {})
    polecenie = polecenie_wine(cfg, args, a.get("pulpit_wirtualny"), a.get("rozdzielczosc"))
    z = proces_w_tle("klient", os.path.basename(exe), polecenie, env=env, cwd=os.path.dirname(exe))
    # Znany problem: pierwszy start po wineserver -k potrafi zakończyć się po kilku sekundach
    # bez uruchomienia klienta - wtedy ponawiamy raz.
    for _ in range(15):
        time.sleep(1)
        if z["proc"].poll() is not None:
            break
    else:
        _ = None
    if z["proc"].poll() is not None and not a.get("bez_ponowienia"):
        z["stan"] = "przedwczesny koniec - ponowiono"
        time.sleep(2)
        z = proces_w_tle("klient", os.path.basename(exe) + " (ponowienie)", polecenie, env=env, cwd=os.path.dirname(exe))
    czekaj = float(a.get("czekaj_s", 0))
    tresc = {"zadanie": z["id"], "log": z["log"], "polecenie": " ".join(args),
             "QTWEBENGINE_CHROMIUM_FLAGS": env["QTWEBENGINE_CHROMIUM_FLAGS"], **obs}
    if czekaj:
        time.sleep(czekaj)
        plik, opis = zrzut("klient-start")
        if plik:
            return tresc_obrazu(plik, json.dumps(tresc, ensure_ascii=False) + "\n" + opis)
    return tresc


def t_wine_uruchom(a):
    """Dowolny program w prefiksie (np. regedit, cmd /c, narzędzie diagnostyczne)."""
    cfg = konfiguracja()
    args = a["polecenie"].split() if isinstance(a["polecenie"], str) else a["polecenie"]
    env = srodowisko_wine(cfg, a.get("WINEDEBUG"))
    if a.get("w_tle"):
        z = proces_w_tle("wine", " ".join(args), polecenie_wine(cfg, args, a.get("pulpit_wirtualny", False)), env=env)
        return {"zadanie": z["id"], "log": z["log"]}
    rc, out = uruchom([cfg["wine"]] + args, env=env, timeout=int(a.get("timeout_s", 60)))
    return {"kod": rc, "wyjscie": out[-8000:]}


def t_zakoncz(a):
    cfg = konfiguracja()
    rc, out = uruchom([cfg["wineserver"], "-k"], env=srodowisko_wine(cfg), timeout=30)
    uruchom([cfg["wineserver"], "-w"], env=srodowisko_wine(cfg), timeout=60)
    time.sleep(1)
    for z in ZADANIA.values():
        p = z.get("proc")
        if p is not None and p.poll() is None and z["rodzaj"] in ("klient", "instalacja", "wine"):  # obserwator zostaje
            try:
                os.killpg(p.pid, signal.SIGTERM)
            except Exception:  # noqa: BLE001
                pass
    return {"wineserver_k": rc, "wyjscie": out}


def t_stan(a):
    cfg = konfiguracja()
    rc, ps = uruchom(["ps", "-eo", "pid,etimes,args"], timeout=10)
    procesy = [l for l in ps.splitlines() if ".exe" in l.lower() or "wineserver" in l]
    wid = znajdz_okno()
    okna = []
    if ktore("xdotool"):
        rc, out = uruchom(["xdotool", "search", "--onlyvisible", "--class", "wine"], timeout=10)
        for w in out.split()[:30]:
            _, n = uruchom(["xdotool", "getwindowname", w], timeout=5)
            okna.append({"id": w, "nazwa": n.strip()})
    return {"procesy": procesy, "glowne_okno": wid,
            "geometria": geometria_okna(wid) if wid else None, "okna_wine": okna,
            "zadania": [opis_zadania(z) for z in ZADANIA.values()]}


def t_zadanie_stan(a):
    zid = a.get("id")
    if zid:
        z = ZADANIA.get(zid)
        if not z:
            return {"blad": f"brak zadania {zid}"}
        if a.get("czekaj_s"):
            koniec = time.time() + float(a["czekaj_s"])
            while time.time() < koniec:
                d = opis_zadania(z)
                if d["stan"] != "trwa":
                    break
                time.sleep(1)
        return opis_zadania(z)
    return [opis_zadania(z) for z in ZADANIA.values()]


def t_zrzut(a):
    plik, opis = zrzut(a.get("etykieta", "zrzut"), a.get("okno"), float(a.get("opoznienie_s", 0)))
    if not plik:
        return {"blad": opis}
    return tresc_obrazu(plik, opis)


def _po_akcji(a, etykieta):
    if a.get("zrzut_po"):
        plik, opis = zrzut(etykieta, None, float(a.get("opoznienie_s", 1)))
        if plik:
            return tresc_obrazu(plik, opis)
    return {"ok": True}


def t_klik(a):
    wid = znajdz_okno(a.get("okno"))
    if not wid:
        return {"blad": "nie znaleziono okna"}
    cmd = ["xdotool", "mousemove", "--window", wid, str(a["x"]), str(a["y"]), "click"]
    if a.get("podwojny"):
        cmd += ["--repeat", "2", "--delay", "80"]
    cmd.append(str(a.get("przycisk", 1)))
    rc, out = uruchom(cmd, timeout=10)
    if rc != 0:
        return {"blad": out}
    return _po_akcji(a, "klik")


def t_przewin(a):
    wid = znajdz_okno(a.get("okno"))
    if not wid:
        return {"blad": "nie znaleziono okna"}
    ile = int(a.get("ile", 3))
    przycisk = "5" if ile > 0 else "4"
    uruchom(["xdotool", "mousemove", "--window", wid, str(a["x"]), str(a["y"]),
             "click", "--repeat", str(abs(ile)), przycisk], timeout=10)
    return _po_akcji(a, "przewin")


def t_klawisze(a):
    wid = znajdz_okno(a.get("okno"))
    cmd = ["xdotool", "key", "--delay", str(a.get("odstep_ms", 60))]
    if wid:
        uruchom(["xdotool", "windowactivate", "--sync", wid], timeout=10)
    rc, out = uruchom(cmd + list(a["klawisze"]), timeout=30)
    if rc != 0:
        return {"blad": out}
    return _po_akcji(a, "klawisze")


def t_pisz(a):
    wid = znajdz_okno(a.get("okno"))
    if wid:
        uruchom(["xdotool", "windowactivate", "--sync", wid], timeout=10)
    rc, out = uruchom(["xdotool", "type", "--delay", "40", a["tekst"]], timeout=60)
    if a.get("enter"):
        uruchom(["xdotool", "key", "Return"], timeout=10)
    if rc != 0:
        return {"blad": out}
    return _po_akcji(a, "pisz")


def t_log(a):
    zid = a.get("zadanie")
    linie = int(a.get("linie", 60))
    if zid:
        z = ZADANIA.get(zid)
        if not z or not z.get("log"):
            return {"blad": "brak logu dla zadania"}
        path = z["log"]
    else:
        pliki = sorted(os.listdir(LOGI))
        if not pliki:
            return {"blad": "brak logów"}
        path = os.path.join(LOGI, pliki[-1])
    tekst = ogon(path, 100000 if a.get("szukaj") else linie)
    if a.get("szukaj"):
        import re
        rx = re.compile(a["szukaj"], re.I)
        traf = [l for l in tekst.splitlines() if rx.search(l)]
        tekst = "\n".join(traf[-linie:])
    return {"plik": path, "tekst": tekst}


# ---- sieć (mitmdump) -------------------------------------------------------

ADDON = r'''
import json, os, time, hashlib
from mitmproxy import http
OUT = os.environ["OG_SIEC_DIR"]
LOG = os.path.join(OUT, "ruch.jsonl")
TRESCI = os.path.join(OUT, "tresci")
os.makedirs(TRESCI, exist_ok=True)
MAX = 2_000_000
def _zapisz(dane, prefiks):
    if not dane:
        return None
    h = hashlib.sha1(dane).hexdigest()[:16]
    p = os.path.join(TRESCI, prefiks + "-" + h)
    if not os.path.exists(p):
        with open(p, "wb") as f:
            f.write(dane[:MAX])
    return os.path.basename(p)
def response(flow: http.HTTPFlow):
    rq, rs = flow.request, flow.response
    ct = rs.headers.get("content-type", "") if rs else ""
    tekstowa = any(x in ct for x in ("json", "text", "xml", "javascript", "x-www-form"))
    wpis = {
        "t": time.time(), "metoda": rq.method, "url": rq.pretty_url,
        "status": rs.status_code if rs else None,
        "naglowki_zadania": dict(rq.headers), "naglowki_odpowiedzi": dict(rs.headers) if rs else {},
        "typ": ct, "rozmiar": len(rs.raw_content or b"") if rs else 0,
        "tresc_zadania": _zapisz(rq.raw_content, "req"),
        "tresc_odpowiedzi": _zapisz(rs.content, "resp") if (rs and tekstowa) else None,
    }
    with open(LOG, "a", encoding="utf-8") as f:
        f.write(json.dumps(wpis, ensure_ascii=False) + "\n")
def error(flow):
    with open(LOG, "a", encoding="utf-8") as f:
        f.write(json.dumps({"t": time.time(), "url": flow.request.pretty_url, "blad": str(flow.error)}) + "\n")
def tls_failed_client(data):
    with open(LOG, "a", encoding="utf-8") as f:
        f.write(json.dumps({"t": time.time(), "tls_blad_klienta": str(getattr(data.context.server, "address", "?")),
                            "sni": getattr(data.context.client, "sni", None)}) + "\n")
'''

_PROXY = {"z": None, "dir": None}


def _rejestr_proxy(cfg, wlacz):
    env = srodowisko_wine(cfg)
    klucz = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings"
    if wlacz:
        uruchom([cfg["wine"], "reg", "add", klucz, "/v", "ProxyEnable", "/t", "REG_DWORD", "/d", "1", "/f"], env=env)
        uruchom([cfg["wine"], "reg", "add", klucz, "/v", "ProxyServer", "/t", "REG_SZ", "/d",
                 f"127.0.0.1:{cfg['proxy_port']}", "/f"], env=env)
    else:
        uruchom([cfg["wine"], "reg", "add", klucz, "/v", "ProxyEnable", "/t", "REG_DWORD", "/d", "0", "/f"], env=env)


def t_siec_start(a):
    cfg = konfiguracja()
    if not ktore("mitmdump"):
        return {"blad": "brak mitmdump (pipx install mitmproxy albo sudo apt install mitmproxy)"}
    if _PROXY["z"] and _PROXY["z"]["proc"].poll() is None:
        return {"blad": "przechwyt już działa", "katalog": _PROXY["dir"]}
    d = os.path.join(SIEC, a.get("etykieta", "sesja") + "-" + znacznik())
    os.makedirs(d, exist_ok=True)
    addon = os.path.join(MCP_DIR, "_og_addon.py")
    with open(addon, "w", encoding="utf-8") as f:
        f.write(ADDON)
    env = dict(os.environ, OG_SIEC_DIR=d)
    cmd = ["mitmdump", "-q", "--listen-host", "127.0.0.1", "-p", str(cfg["proxy_port"]),
           "--ssl-insecure", "-s", addon, "-w", os.path.join(d, "flows.mitm")]
    z = proces_w_tle("siec", "mitmdump", cmd, env=env)
    _PROXY.update(z=z, dir=d)
    if a.get("rejestr_wine", True):
        _rejestr_proxy(cfg, True)
    return {"zadanie": z["id"], "katalog": d, "port": cfg["proxy_port"],
            "uwaga": ("uruchom klienta z przez_proxy=true; TLS natywnego kodu wymaga certyfikatu "
                      "mitmproxy w magazynie Wine (siec_certyfikat) - błędy TLS też są logowane")}


def t_siec_stop(a):
    cfg = konfiguracja()
    z = _PROXY.get("z")
    if z and z["proc"].poll() is None:
        os.killpg(z["proc"].pid, signal.SIGINT)
        try:
            z["proc"].wait(10)
        except Exception:  # noqa: BLE001
            os.killpg(z["proc"].pid, signal.SIGKILL)
    _rejestr_proxy(cfg, False)
    return {"zatrzymano": bool(z), "katalog": _PROXY.get("dir")}


def t_siec_certyfikat(a):
    """Importuje CA mitmproxy do magazynu Root w prefiksie (rejestr Wine)."""
    cfg = konfiguracja()
    ca = os.path.expanduser("~/.mitmproxy/mitmproxy-ca-cert.cer")
    if not os.path.exists(ca):
        return {"blad": "brak ~/.mitmproxy/mitmproxy-ca-cert.cer - uruchom najpierw siec_start (generuje CA)"}
    der = open(ca, "rb").read()
    if der.startswith(b"-----BEGIN"):
        b = b"".join(l for l in der.splitlines() if not l.startswith(b"-----"))
        der = base64.b64decode(b)
    sha1 = hashlib.sha1(der).hexdigest().upper()
    # format bloba magazynu certyfikatów: [prop_id u32][reserved u32=1][len u32][dane]; 0x20 = CERT_CERT_PROP_ID
    import struct
    blob = struct.pack("<III", 0x20, 1, len(der)) + der
    hexblob = ",".join(f"{x:02x}" for x in blob)
    reg = ("Windows Registry Editor Version 5.00\n\n"
           f"[HKEY_LOCAL_MACHINE\\Software\\Microsoft\\SystemCertificates\\Root\\Certificates\\{sha1}]\n"
           f"\"Blob\"=hex:{hexblob}\n")
    # regedit pod Wine nie radzi sobie ze ścieżką uniksową ze spacjami - plik idzie do C:\
    p = os.path.join(cfg["prefiks"], "drive_c", "og_mitm_ca.reg")
    with open(p, "w", encoding="utf-8") as f:
        f.write(reg)
    rc, out = uruchom([cfg["wine"], "regedit", "/S", "C:\\og_mitm_ca.reg"], env=srodowisko_wine(cfg), timeout=60)
    return {"kod": rc, "sha1": sha1, "wyjscie": out[-1000:]}


def t_siec_log(a):
    d = a.get("katalog") or _PROXY.get("dir")
    if not d:
        sesje = sorted(os.listdir(SIEC))
        if not sesje:
            return {"blad": "brak sesji przechwytu"}
        d = os.path.join(SIEC, sesje[-1])
    log = os.path.join(d, "ruch.jsonl")
    if not os.path.exists(log):
        return {"katalog": d, "wpisy": [], "uwaga": "brak ruchu"}
    import re
    rx = re.compile(a["filtr"], re.I) if a.get("filtr") else None
    wpisy = []
    with open(log, encoding="utf-8") as f:
        for l in f:
            try:
                w = json.loads(l)
            except Exception:  # noqa: BLE001
                continue
            if rx and not rx.search(json.dumps(w, ensure_ascii=False)):
                continue
            if not a.get("naglowki"):
                w.pop("naglowki_zadania", None)
                w.pop("naglowki_odpowiedzi", None)
            wpisy.append(w)
    lim = int(a.get("limit", 100))
    wynik = {"katalog": d, "lacznie": len(wpisy), "wpisy": wpisy[-lim:]}
    if a.get("tresc"):
        p = os.path.join(d, "tresci", a["tresc"])
        if os.path.exists(p):
            wynik["tresc"] = open(p, "rb").read(200_000).decode("utf-8", "replace")
    return wynik


# --------------------------------------------------------------------------
# rejestr narzędzi MCP
# --------------------------------------------------------------------------

def S(props=None, req=None):
    return {"type": "object", "properties": props or {}, **({"required": req} if req else {})}


# ---- CDP (QTWEBENGINE_REMOTE_DEBUGGING) -----------------------------------

class WS:
    """Minimalny klient WebSocket (RFC 6455, tekst, bez rozszerzeń) dla CDP."""

    def __init__(self, url, timeout=15):
        import socket
        import urllib.parse
        u = urllib.parse.urlparse(url)
        self.s = socket.create_connection((u.hostname, u.port or 80), timeout=timeout)
        klucz = base64.b64encode(os.urandom(16)).decode()
        sciezka = u.path + (("?" + u.query) if u.query else "")
        self.s.sendall((f"GET {sciezka} HTTP/1.1\r\nHost: {u.hostname}:{u.port}\r\nUpgrade: websocket\r\n"
                        f"Connection: Upgrade\r\nSec-WebSocket-Key: {klucz}\r\nSec-WebSocket-Version: 13\r\n\r\n").encode())
        nag = b""
        while b"\r\n\r\n" not in nag:
            c = self.s.recv(1)
            if not c:
                raise ConnectionError("WS: brak odpowiedzi")
            nag += c
        if b" 101 " not in nag.split(b"\r\n")[0]:
            raise ConnectionError("WS: " + nag.decode(errors="replace"))
        self.nid = 0

    def _recvn(self, n):
        b = b""
        while len(b) < n:
            c = self.s.recv(n - len(b))
            if not c:
                raise ConnectionError("WS zamknięty")
            b += c
        return b

    def wyslij(self, tekst):
        import struct
        dane = tekst.encode()
        maska = os.urandom(4)
        n = len(dane)
        if n < 126:
            nag = struct.pack("!BB", 0x81, 0x80 | n)
        elif n < 65536:
            nag = struct.pack("!BBH", 0x81, 0x80 | 126, n)
        else:
            nag = struct.pack("!BBQ", 0x81, 0x80 | 127, n)
        self.s.sendall(nag + maska + bytes(b ^ maska[i % 4] for i, b in enumerate(dane)))

    def odbierz(self):
        import struct
        calosc = b""
        while True:
            b1, b2 = self._recvn(2)
            n = b2 & 0x7F
            if n == 126:
                n = struct.unpack("!H", self._recvn(2))[0]
            elif n == 127:
                n = struct.unpack("!Q", self._recvn(8))[0]
            dane = self._recvn(n)
            op = b1 & 0x0F
            if op == 8:
                raise ConnectionError("WS zamknięty przez serwer")
            if op in (9, 10):
                continue
            calosc += dane
            if b1 & 0x80:
                return calosc.decode("utf-8", "replace")

    def cdp(self, metoda, params=None, zdarzenia=None, timeout=30):
        self.nid += 1
        mid = self.nid
        self.wyslij(json.dumps({"id": mid, "method": metoda, "params": params or {}}))
        koniec = time.time() + timeout
        self.s.settimeout(timeout)
        while time.time() < koniec:
            m = json.loads(self.odbierz())
            if m.get("id") == mid:
                if "error" in m:
                    raise RuntimeError(f"CDP {metoda}: {m['error']}")
                return m.get("result", {})
            if zdarzenia is not None and "method" in m:
                zdarzenia.append(m)
        raise TimeoutError(metoda)

    def zamknij(self):
        try:
            self.s.close()
        except Exception:  # noqa: BLE001
            pass


def _cdp_adres(cfg):
    a = (cfg.get("klient_env") or {}).get("QTWEBENGINE_REMOTE_DEBUGGING", "127.0.0.1:9222")
    return a if ":" in a else "127.0.0.1:" + a


def _cdp_cele(cfg):
    with urllib.request.urlopen(f"http://{_cdp_adres(cfg)}/json/list", timeout=5) as r:
        return json.loads(r.read().decode())


def _cdp_cel(cfg, wybor):
    cele = [c for c in _cdp_cele(cfg) if c.get("webSocketDebuggerUrl")]
    if not cele:
        raise RuntimeError("brak celów CDP")
    if wybor is None:
        strony = [c for c in cele if c.get("type") == "page"]
        return (strony or cele)[0]
    if str(wybor).isdigit() and int(wybor) < len(cele):
        return cele[int(wybor)]
    for c in cele:
        if wybor in (c.get("id"), ) or wybor.lower() in (c.get("url", "") + c.get("title", "")).lower():
            return c
    raise RuntimeError(f"nie znaleziono celu '{wybor}'")


def t_cdp_cele(a):
    cfg = konfiguracja()
    try:
        cele = _cdp_cele(cfg)
    except Exception as e:  # noqa: BLE001
        return {"blad": f"CDP niedostępne na {_cdp_adres(cfg)}: {e}",
                "rada": "klient_env.QTWEBENGINE_REMOTE_DEBUGGING musi być ustawione przed startem klienta"}
    return [{"nr": i, "id": c.get("id"), "typ": c.get("type"), "tytul": c.get("title"), "url": c.get("url")}
            for i, c in enumerate(cele)]


def t_cdp_zrzut(a):
    cfg = konfiguracja()
    cel = _cdp_cel(cfg, a.get("cel"))
    ws = WS(cel["webSocketDebuggerUrl"])
    try:
        r = ws.cdp("Page.captureScreenshot", {"format": "png", "captureBeyondViewport": False})
    finally:
        ws.zamknij()
    plik = os.path.join(ZRZUTY, f"{znacznik()}-cdp-{a.get('etykieta', 'strona')}.png")
    with open(plik, "wb") as f:
        f.write(base64.b64decode(r["data"]))
    return tresc_obrazu(plik, f"CDP: {cel.get('title')} | {cel.get('url')}")


def t_cdp_js(a):
    cfg = konfiguracja()
    cel = _cdp_cel(cfg, a.get("cel"))
    ws = WS(cel["webSocketDebuggerUrl"])
    try:
        r = ws.cdp("Runtime.evaluate", {"expression": a["kod"], "returnByValue": True,
                                        "awaitPromise": bool(a.get("await", True))},
                   timeout=float(a.get("timeout_s", 30)))
    finally:
        ws.zamknij()
    return {"cel": cel.get("url"), "wynik": r.get("result", {}).get("value", r.get("result")),
            "wyjatek": r.get("exceptionDetails")}


def t_cdp_metoda(a):
    cfg = konfiguracja()
    cel = _cdp_cel(cfg, a.get("cel"))
    ws = WS(cel["webSocketDebuggerUrl"])
    try:
        return ws.cdp(a["metoda"], a.get("parametry") or {}, timeout=float(a.get("timeout_s", 30)))
    finally:
        ws.zamknij()


def t_cdp_siec(a):
    """Nagrywa ruch sieciowy celu CDP przez czas_s (Network.*) do lab/mcp/siec/cdp-*.jsonl."""
    cfg = konfiguracja()
    cel = _cdp_cel(cfg, a.get("cel"))
    ws = WS(cel["webSocketDebuggerUrl"])
    zd = []
    plik = os.path.join(SIEC, f"cdp-{a.get('etykieta', 'siec')}-{znacznik()}.jsonl")
    try:
        ws.cdp("Network.enable", {"maxPostDataSize": 65536}, zd)
        if a.get("przeladuj"):
            ws.cdp("Page.reload", {"ignoreCache": True}, zd)
        koniec = time.time() + float(a.get("czas_s", 15))
        ws.s.settimeout(1)
        while time.time() < koniec:
            try:
                zd.append(json.loads(ws.odbierz()))
            except Exception:  # noqa: BLE001
                continue
        ciala = {}
        if a.get("tresci", True):
            for e in zd:
                if e.get("method") == "Network.loadingFinished":
                    rid = e["params"]["requestId"]
                    typ = next((x["params"]["response"].get("mimeType", "") for x in zd
                                if x.get("method") == "Network.responseReceived" and x["params"]["requestId"] == rid), "")
                    if any(t in typ for t in ("json", "text", "javascript", "xml")):
                        try:
                            ws.s.settimeout(10)
                            ciala[rid] = ws.cdp("Network.getResponseBody", {"requestId": rid}, timeout=10).get("body", "")[:200000]
                        except Exception:  # noqa: BLE001
                            pass
    finally:
        ws.zamknij()
    wiersze = []
    with open(plik, "w", encoding="utf-8") as f:
        for e in zd:
            m = e.get("method", "")
            if m == "Network.requestWillBeSent":
                p = e["params"]
                w = {"rid": p["requestId"], "metoda": p["request"]["method"], "url": p["request"]["url"],
                     "naglowki": p["request"].get("headers"), "post": p["request"].get("postData")}
            elif m == "Network.responseReceived":
                p = e["params"]
                w = {"rid": p["requestId"], "status": p["response"]["status"], "url": p["response"]["url"],
                     "typ": p["response"].get("mimeType"), "naglowki_odp": p["response"].get("headers"),
                     "tresc": ciala.get(p["requestId"])}
            elif m == "Network.webSocketFrameSent" or m == "Network.webSocketFrameReceived":
                w = {"ws": m.rsplit("Frame", 1)[-1], "dane": e["params"]["response"].get("payloadData", "")[:20000]}
            elif m == "Network.loadingFailed":
                w = {"rid": e["params"]["requestId"], "blad": e["params"].get("errorText")}
            else:
                continue
            f.write(json.dumps(w, ensure_ascii=False) + "\n")
            wiersze.append(w)
    skrot = [f"{w.get('metoda', w.get('status', w.get('ws', 'ERR')))} {w.get('url', w.get('blad', ''))[:160]}"
             for w in wiersze if "metoda" in w or "blad" in w or "ws" in w]
    return {"cel": cel.get("url"), "plik": plik, "zdarzen": len(zd), "zadania": skrot[-int(a.get("limit", 80)):]}


# ---- podsłuch mostu QWebChannel (front <-> natywny klient) -----------------

HOOK_MOSTU = r"""
(() => {
  if (window.__ogMost) return {juz: true, obiekty: Object.keys(webChannel.objects)};
  const B = window.__ogMost = [];
  const MAX = 4_000_000;
  let rozmiar = 0;
  const ser = v => { try { return JSON.parse(JSON.stringify(v, (k, x) =>
      (x && typeof x === 'object' && x.__id__ !== undefined) ? {__qobject__: x.__id__} : x)); }
      catch (e) { return String(v); } };
  const push = e => { const s = JSON.stringify(e); rozmiar += s.length; if (rozmiar < MAX) B.push(e); else B.dropped = (B.dropped||0)+1; };
  const objs = webChannel.objects, stat = {};
  for (const [nazwa, o] of Object.entries(objs)) {
    stat[nazwa] = {metody: [], sygnaly: []};
    for (const k of Object.keys(o)) {
      if (k.startsWith('__') || k.includes('(') || ['unwrapQObject','unwrapProperties','propertyUpdate','signalEmitted','deleteLater','destroyed','objectNameChanged'].includes(k)) continue;
      const v = o[k];
      if (v && typeof v.connect === 'function') {
        v.connect((...a) => push({t: Date.now(), obj: nazwa, sig: k, args: ser(a)}));
        stat[nazwa].sygnaly.push(k);
      } else if (typeof v === 'function') {
        const f = v.bind(o);
        o[k] = (...a) => { const cb = typeof a[a.length-1] === 'function';
          push({t: Date.now(), obj: nazwa, call: k, args: ser(cb ? a.slice(0, -1) : a)});
          if (cb) { const user = a[a.length-1]; a[a.length-1] = r => { push({t: Date.now(), obj: nazwa, ret: k, val: ser(r)}); return user(r); }; }
          return f(...a); };
        stat[nazwa].metody.push(k);
      }
    }
  }
  return {ok: true, obiekty: stat};
})()
"""

POBIERZ_MOSTU = r"""
(() => { const B = window.__ogMost; if (!B) return null; const out = B.splice(0, B.length);
  const d = B.dropped || 0; B.dropped = 0; return {zdarzenia: out, utracone: d}; })()
"""

_RED_RX = None


def _redaguj(s):
    global _RED_RX
    import re
    if _RED_RX is None:
        _RED_RX = re.compile(r'((?:Bearer\s+)|(?:"?(?:access_token|refresh_token|token|session_id|id_token|code)"?\s*[:=]\s*"?))[A-Za-z0-9._~+/=-]{12,}')
    return _RED_RX.sub(r"\1<ukryty>", s)


def _most_plik():
    return os.path.join(SIEC, f"most-{time.strftime('%Y%m%d')}.jsonl")


def t_most_start(a):
    cfg = konfiguracja()
    cel = _cdp_cel(cfg, a.get("cel", "main.html"))
    ws = WS(cel["webSocketDebuggerUrl"])
    try:
        r = ws.cdp("Runtime.evaluate", {"expression": HOOK_MOSTU, "returnByValue": True})
    finally:
        ws.zamknij()
    return {"cel": cel.get("url"), "wynik": r.get("result", {}).get("value"), "plik": _most_plik(),
            "uwaga": "NIE przeładowuj main.html - natywny klient wysyła stan biblioteki tylko raz"}


def t_most_pobierz(a):
    """Zabiera bufor zdarzeń z przeglądarki, dopisuje surowe dane do pliku (lokalnie, gitignore),
    zwraca skrót z ukrytymi tokenami."""
    cfg = konfiguracja()
    cel = _cdp_cel(cfg, a.get("cel", "main.html"))
    ws = WS(cel["webSocketDebuggerUrl"])
    try:
        if a.get("czekaj_s"):
            time.sleep(float(a["czekaj_s"]))
        r = ws.cdp("Runtime.evaluate", {"expression": POBIERZ_MOSTU, "returnByValue": True}, timeout=60)
    finally:
        ws.zamknij()
    v = r.get("result", {}).get("value")
    if v is None:
        return {"blad": "podsłuch nie jest założony - użyj most_start"}
    zd = v["zdarzenia"]
    plik = a.get("plik") or _most_plik()
    with open(plik, "a", encoding="utf-8") as f:
        for e in zd:
            if a.get("etykieta"):
                e["etykieta"] = a["etykieta"]
            f.write(json.dumps(e, ensure_ascii=False) + "\n")
    import re
    rx = re.compile(a["filtr"], re.I) if a.get("filtr") else None
    dl = int(a.get("dlugosc", 300))
    skrot = []
    for e in zd:
        s = _redaguj(json.dumps(e, ensure_ascii=False))
        if rx and not rx.search(s):
            continue
        skrot.append(s[:dl])
    lim = int(a.get("limit", 60))
    return {"plik": plik, "zdarzen": len(zd), "utracone": v.get("utracone"), "pokazane": min(lim, len(skrot)),
            "zdarzenia": skrot[:lim]}


def t_most_analiza(a):
    """Katalog wywołań z pliku nagrań: polecenia legacy, adresy http, sygnały - z licznikami."""
    import collections
    import re
    plik = a.get("plik") or _most_plik()
    if not os.path.exists(plik):
        return {"blad": f"brak {plik}"}
    licz = collections.Counter()
    przyklady = {}
    for l in open(plik, encoding="utf-8"):
        try:
            e = json.loads(l)
        except Exception:  # noqa: BLE001
            continue
        args = e.get("args") or []
        if e.get("obj") == "http" and e.get("call"):
            url = str(args[0]) if args else "?"
            url = re.sub(r"/\d{5,}", "/{id}", url.split("?")[0])
            k = f"HTTP {e['call'].upper()} {url}"
        elif e.get("obj") == "legacy" and args and isinstance(args[0], str) and args[0].startswith("{"):
            try:
                cmd = json.loads(args[0]).get("Command") or json.loads(args[0]).get("command")
            except Exception:  # noqa: BLE001
                cmd = "?"
            k = f"{'→natywny' if e.get('call') else '←natywny'} {cmd}"
        else:
            k = f"{e.get('obj')}.{e.get('call') or e.get('sig') or e.get('ret')} ({'call' if e.get('call') else 'sig' if e.get('sig') else 'ret'})"
        licz[k] += 1
        przyklady.setdefault(k, _redaguj(json.dumps(e, ensure_ascii=False))[:int(a.get("dlugosc", 400))])
    wynik = [{"klucz": k, "ile": n, "przyklad": przyklady[k]} for k, n in licz.most_common(int(a.get("limit", 150)))]
    return {"plik": plik, "rodzajow": len(licz), "katalog": wynik}


def t_serwer_przeladuj(a):
    """Po odpowiedzi serwer wykonuje execv samego siebie (nowy kod z dysku)."""
    aktywne = [z["id"] for z in ZADANIA.values()
               if (z.get("proc") is not None and z["proc"].poll() is None) or
               (z.get("proc") is None and z["stan"] == "trwa")]
    if aktywne and not a.get("wymus"):
        return {"blad": "trwają zadania - przeładowanie je osieroci (procesy zostają, wątki pobierania giną)",
                "zadania": aktywne, "rada": "poczekaj albo wymus=true"}
    _PRZELADUJ[0] = True
    return {"ok": True, "uwaga": "serwer uruchomi się ponownie z nowym kodem"}


NARZEDZIA = {
    "most_start": (t_most_start, "Zakłada podsłuch na wszystkie obiekty QWebChannel (http, legacy, application...) w main.html BEZ przeładowania strony.",
                   S({"cel": {"type": "string"}})),
    "most_pobierz": (t_most_pobierz, "Zabiera zdarzenia mostu z przeglądarki, dopisuje surowe do lab/mcp/siec/most-<data>.jsonl, zwraca skrót (tokeny ukryte). filtr=regex, czekaj_s, etykieta.",
                     S({"cel": {"type": "string"}, "czekaj_s": {"type": "number"}, "filtr": {"type": "string"}, "limit": {"type": "integer"},
                        "dlugosc": {"type": "integer"}, "etykieta": {"type": "string"}, "plik": {"type": "string"}})),
    "most_analiza": (t_most_analiza, "Katalog wywołań z nagrania mostu: adresy HTTP (z {id}), polecenia legacy w obie strony, sygnały - liczniki i przykłady.",
                     S({"plik": {"type": "string"}, "limit": {"type": "integer"}, "dlugosc": {"type": "integer"}})),
    "cdp_cele": (t_cdp_cele, "Lista stron/ramek klienta dostępnych przez Chrome DevTools Protocol (wymaga klient_env.QTWEBENGINE_REMOTE_DEBUGGING przed startem).", S()),
    "cdp_zrzut": (t_cdp_zrzut, "Zrzut strony renderowany przez silnik (działa nawet gdy okno Wine jest czarne). cel = nr/id/fragment url lub tytułu.",
                  S({"cel": {"type": "string"}, "etykieta": {"type": "string"}})),
    "cdp_js": (t_cdp_js, "Wykonuje JavaScript w stronie (Runtime.evaluate, returnByValue).",
               S({"kod": {"type": "string"}, "cel": {"type": "string"}, "await": {"type": "boolean"}, "timeout_s": {"type": "number"}}, ["kod"])),
    "cdp_metoda": (t_cdp_metoda, "Dowolna metoda CDP, np. Input.dispatchMouseEvent, Page.navigate, DOM.getDocument.",
                   S({"metoda": {"type": "string"}, "parametry": {"type": "object"}, "cel": {"type": "string"}, "timeout_s": {"type": "number"}}, ["metoda"])),
    "cdp_siec": (t_cdp_siec, "Nagrywa ruch sieciowy strony (HTTP + ramki WebSocket, z treściami JSON) przez czas_s; przeladuj=true przeładowuje stronę.",
                 S({"cel": {"type": "string"}, "czas_s": {"type": "number"}, "przeladuj": {"type": "boolean"}, "tresci": {"type": "boolean"},
                    "etykieta": {"type": "string"}, "limit": {"type": "integer"}})),
    "serwer_przeladuj": (t_serwer_przeladuj, "Przeładowuje serwer MCP z kodu na dysku (po zmianach w opengalaxy_mcp.py) bez restartu aplikacji.",
                         {"type": "object", "properties": {"wymus": {"type": "boolean"}}}),
    "info": (t_info, "Konfiguracja, ścieżki, wykryte narzędzia (wine, xdotool, innoextract, 7z, mitmdump...), stan prefiksu i instalatorów.", S()),
    "konfiguracja_ustaw": (t_konfiguracja_ustaw, "Zmienia wpisy w lab/mcp/config.json (wine, prefiks, WINEDEBUG, rozdzielczosc, pulpit_wirtualny, proxy_port, klient_argumenty).",
                           S({"zmiany": {"type": "object"}}, ["zmiany"])),
    "instalator_sprawdz": (t_instalator_sprawdz, "Pobiera JSON remote-config webinstallera GOG (aktualna wersja, link, MD5) i zapisuje kopię w installer/.", S({"url": {"type": "string"}})),
    "instalator_pobierz": (t_instalator_pobierz, "Pobiera pełny instalator offline wskazany przez remote-config do installer/ i weryfikuje MD5 (w tle; postęp: zadanie_stan).",
                           S({"platforma": {"type": "string", "description": "windows (domyślnie) | osx"}, "wymus": {"type": "boolean"}})),
    "instalator_rozpakuj": (t_instalator_rozpakuj, "Rozpakowuje instalator BEZ uruchamiania (innoextract, zapasowo 7z) do analysis/extracted/.", S({"plik": {"type": "string"}})),
    "prefiks_przygotuj": (t_prefiks_przygotuj, "Tworzy/aktualizuje prefiks Wine (wineboot -u). Opcje: od_nowa (stary prefiks przenoszony, nie kasowany), windows_wersja (np. win10), winetricks (lista werbów).",
                          S({"od_nowa": {"type": "boolean"}, "windows_wersja": {"type": "string"}, "winetricks": {"type": "string"}})),
    "instalacja_uruchom": (t_instalacja_uruchom, "Uruchamia setup_galaxy_*.exe pod Wine w prefiksie projektu (w tle). cicha=true dodaje /VERYSILENT itd.",
                           S({"plik": {"type": "string"}, "cicha": {"type": "boolean"}, "argumenty": {"type": "string"}, "WINEDEBUG": {"type": "string"}})),
    "klient_uruchom": (t_klient_uruchom, "Uruchamia GalaxyClient.exe z prefiksu (w tle). przez_proxy=true kieruje ruch przez mitmdump (siec_start). czekaj_s>0 zwraca zrzut po starcie.",
                       S({"argumenty": {"type": "string"}, "przez_proxy": {"type": "boolean"}, "WINEDEBUG": {"type": "string"},
                          "pulpit_wirtualny": {"type": "boolean"}, "rozdzielczosc": {"type": "string"}, "czekaj_s": {"type": "number"}, "exe": {"type": "string"},
                          "chromium_flagi": {"type": "string", "description": "QTWEBENGINE_CHROMIUM_FLAGS (domyślnie --disable-gpu --disable-gpu-compositing --no-sandbox)"},
                          "env": {"type": "object", "description": "dodatkowe zmienne środowiska, np. QT_OPENGL=software"}})),
    "wine_uruchom": (t_wine_uruchom, "Uruchamia dowolne polecenie Wine w prefiksie (np. 'reg query HKCU\\\\Software\\\\GOG.com', 'cmd /c dir'). w_tle=true dla programów okienkowych.",
                     S({"polecenie": {"type": "string"}, "w_tle": {"type": "boolean"}, "timeout_s": {"type": "integer"}, "WINEDEBUG": {"type": "string"}, "pulpit_wirtualny": {"type": "boolean"}}, ["polecenie"])),
    "zakoncz": (t_zakoncz, "Kończy wszystko w prefiksie projektu (wineserver -k) i zadania klient/instalacja/wine.", S()),
    "stan": (t_stan, "Procesy .exe/wineserver, okna Wine, geometria głównego okna i lista zadań w tle.", S()),
    "zadanie_stan": (t_zadanie_stan, "Stan zadania w tle (pobieranie, instalacja, klient, siec...) lub wszystkich; czekaj_s czeka na zakończenie.",
                     S({"id": {"type": "string"}, "czekaj_s": {"type": "number"}})),
    "zrzut": (t_zrzut, "Zrzut okna (pulpit wirtualny Wine / okno GOG GALAXY / cały ekran). Współrzędne zrzutu = współrzędne dla klik.",
              S({"etykieta": {"type": "string"}, "okno": {"type": "string", "description": "fragment tytułu okna"}, "opoznienie_s": {"type": "number"}})),
    "klik": (t_klik, "Klik w (x, y) względem okna. przycisk 1/2/3, podwojny, zrzut_po.",
             S({"x": {"type": "integer"}, "y": {"type": "integer"}, "przycisk": {"type": "integer"}, "podwojny": {"type": "boolean"},
                "okno": {"type": "string"}, "zrzut_po": {"type": "boolean"}, "opoznienie_s": {"type": "number"}}, ["x", "y"])),
    "przewin": (t_przewin, "Przewija kółkiem w punkcie (x, y) okna; ile>0 w dół, <0 w górę.",
                S({"x": {"type": "integer"}, "y": {"type": "integer"}, "ile": {"type": "integer"}, "okno": {"type": "string"}, "zrzut_po": {"type": "boolean"}}, ["x", "y"])),
    "klawisze": (t_klawisze, "Naciska klawisze (nazwy xdotool: Return, Tab, ctrl+l...) po kolei w aktywowanym oknie.",
                 S({"klawisze": {"type": "array", "items": {"type": "string"}}, "odstep_ms": {"type": "integer"}, "okno": {"type": "string"}, "zrzut_po": {"type": "boolean"}}, ["klawisze"])),
    "pisz": (t_pisz, "Wpisuje tekst w aktywowanym oknie (opcjonalnie Enter).",
             S({"tekst": {"type": "string"}, "enter": {"type": "boolean"}, "okno": {"type": "string"}, "zrzut_po": {"type": "boolean"}}, ["tekst"])),
    "log": (t_log, "Ogon logu zadania (lub najnowszego logu); szukaj=regex filtruje linie (np. 'https?://').",
            S({"zadanie": {"type": "string"}, "linie": {"type": "integer"}, "szukaj": {"type": "string"}})),
    "siec_start": (t_siec_start, "Startuje przechwyt HTTP(S) przez mitmdump na 127.0.0.1:proxy_port i ustawia proxy w rejestrze Wine. Ruch -> lab/mcp/siec/<sesja>/ruch.jsonl.",
                   S({"etykieta": {"type": "string"}, "rejestr_wine": {"type": "boolean"}})),
    "siec_stop": (t_siec_stop, "Zatrzymuje mitmdump i wyłącza proxy w rejestrze Wine.", S()),
    "siec_certyfikat": (t_siec_certyfikat, "Importuje CA mitmproxy do magazynu Root prefiksu Wine (żeby natywny kod klienta ufał przechwytowi TLS).", S()),
    "siec_log": (t_siec_log, "Czyta przechwycony ruch: filtr=regex, limit, naglowki=true, tresc=<nazwa pliku z pola tresc_*> zwraca treść.",
                 S({"filtr": {"type": "string"}, "limit": {"type": "integer"}, "naglowki": {"type": "boolean"}, "tresc": {"type": "string"}, "katalog": {"type": "string"}})),
}


# --------------------------------------------------------------------------
# protokół MCP (JSON-RPC 2.0 po stdio, wiadomości rozdzielane znakiem nowej linii)
# --------------------------------------------------------------------------

def wyslij(obj):
    sys.stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def obsluz(msg):
    metoda = msg.get("method")
    mid = msg.get("id")
    if metoda == "initialize":
        wersja = (msg.get("params") or {}).get("protocolVersion", "2024-11-05")
        return {"protocolVersion": wersja, "capabilities": {"tools": {"listChanged": True}},
                "serverInfo": {"name": SERWER, "version": WERSJA},
                "instructions": "Laboratorium OpenGalaxy: oryginalny klient GOG Galaxy pod Wine w prefiksie projektu. Zacznij od narzędzia info."}
    if metoda == "ping":
        return {}
    if metoda == "tools/list":
        return {"tools": [{"name": n, "description": d, "inputSchema": s} for n, (_, d, s) in NARZEDZIA.items()]}
    if metoda == "tools/call":
        p = msg.get("params") or {}
        nazwa = p.get("name")
        if nazwa not in NARZEDZIA:
            return {"content": [{"type": "text", "text": f"nieznane narzędzie {nazwa}"}], "isError": True}
        try:
            wynik = NARZEDZIA[nazwa][0](p.get("arguments") or {})
            if isinstance(wynik, list) and wynik and isinstance(wynik[0], dict) and "type" in wynik[0]:
                return {"content": wynik}
            blad = isinstance(wynik, dict) and "blad" in wynik
            return {"content": [{"type": "text", "text": json.dumps(wynik, ensure_ascii=False, indent=1, default=str)}],
                    "isError": blad}
        except Exception as e:  # noqa: BLE001
            return {"content": [{"type": "text", "text": f"{type(e).__name__}: {e}\n{traceback.format_exc()[-2000:]}"}],
                    "isError": True}
    if mid is not None:
        raise LookupError(metoda)
    return None


def main():
    if os.environ.pop("OG_PRZELADOWANY", None):
        wyslij({"jsonrpc": "2.0", "method": "notifications/tools/list_changed"})
    for linia in sys.stdin:
        linia = linia.strip()
        if not linia:
            continue
        try:
            msg = json.loads(linia)
        except json.JSONDecodeError:
            continue
        mid = msg.get("id")
        if "method" not in msg:  # odpowiedź klienta - ignorujemy
            continue
        try:
            wynik = obsluz(msg)
            if mid is not None:
                wyslij({"jsonrpc": "2.0", "id": mid, "result": wynik})
            if _PRZELADUJ[0]:
                sys.stdout.flush()
                os.environ["OG_PRZELADOWANY"] = "1"
                os.execv(sys.executable, [sys.executable, os.path.abspath(__file__)])
        except LookupError:
            wyslij({"jsonrpc": "2.0", "id": mid, "error": {"code": -32601, "message": f"Method not found: {msg.get('method')}"}})
        except Exception as e:  # noqa: BLE001
            if mid is not None:
                wyslij({"jsonrpc": "2.0", "id": mid, "error": {"code": -32603, "message": str(e)}})


if __name__ == "__main__":
    main()
