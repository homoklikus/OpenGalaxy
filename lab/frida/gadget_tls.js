// frida-gadget (LD_PRELOAD) dla wszystkich procesów Wine: jawny tekst TLS -> lab/mcp/siec/frida-tls-<proces>-<pid>.jsonl
// - GnuTLS hosta (schannel Wine: Qt w GalaxyClient)
// - OpenSSL 1.1 jako PE DLL (POCO w GalaxyClientService / GalaxyCommunication / Updater), konwencja Win64
const KATALOG = typeof KATALOG_SIECI !== 'undefined' ? KATALOG_SIECI : '/tmp/opengalaxy-siec/'; // podaje watcher.cjs
let nazwa = 'proc';
if (typeof NAZWA_PROCESU !== 'undefined') nazwa = NAZWA_PROCESU; else { try { nazwa = Process.enumerateRanges('r--').filter(r => r.file && /\.exe$/i.test(r.file.path)).map(r => r.file.path.split(/[\\/]/).pop())[0] || 'nie-exe'; } catch (e) { nazwa = 'blad-nazwy'; } }
send({diag: 'nazwa', nazwa});
if (!/\.exe$/i.test(nazwa) || /^(services|winedevice|plugplay|svchost|rpcss|explorer|start|conhost)\.exe$/i.test(nazwa)) {
  // procesy systemowe Wine pomijamy
} else {
let plik; try { plik = new File(KATALOG + 'frida-tls-' + nazwa.replace(/[^A-Za-z0-9._-]/g, '_') + '-' + Process.id + '.jsonl', 'a'); send({diag: 'plik ok'}); } catch (e) { send({diag: 'plik blad', e: '' + e}); throw e; }
const zapisz = o => { o.t = Date.now(); plik.write(JSON.stringify(o) + '\n'); plik.flush(); };
function txt(p, n) {
  try { const u = new Uint8Array(p.readByteArray(Math.min(n, 65536)));
    let s = ''; for (const c of u) s += ((c >= 32 && c < 127) && c !== 92) || c === 10 || c === 13 || c === 9 ? String.fromCharCode(c) : '\\x' + c.toString(16).padStart(2, '0'); return s; } catch (e) { return '<' + e + '>'; }
}
const red = s => s.replace(/(Bearer\s+|access_token=|refresh_token=|"access_token"\s*:\s*"|"refresh_token"\s*:\s*"|"id_token"\s*:\s*"|[?&]code=|"token"\s*:\s*"|"session_id"\s*:\s*")[A-Za-z0-9._~+\/=-]{12,}/g, '$1<ukryty>');
const ev = (kier, lib, s, p, len) => zapisz({kier, lib, sesja: s.toString(), len, d: red(txt(p, len))});
function peBase(nm) {
  const r = Process.enumerateRanges({protection: 'r--', coalesce: false}).filter(x => x.file && x.file.path.toLowerCase().endsWith(nm));
  return r.length ? r.reduce((a, b) => a.base.compare(b.base) < 0 ? a : b).base : null;
}
function peExports(base) {
  const opt = base.add(base.add(0x3c).readU32() + 24); const exp = opt.add(112).readU32(); if (!exp) return {};
  const d = base.add(exp), nN = d.add(24).readU32(), aF = d.add(28).readU32(), aN = d.add(32).readU32(), aO = d.add(36).readU32(), o = {};
  for (let i = 0; i < nN; i++) o[base.add(base.add(aN + 4 * i).readU32()).readCString()] = base.add(base.add(aF + 4 * base.add(aO + 2 * i).readU16()).readU32());
  return o;
}
const zrobione = {};
function sprawdz() {
  if (!zrobione.gnutls) {
    const g = Process.enumerateModules().find(m => /^libgnutls\.so/.test(m.name));
    if (g) { zrobione.gnutls = 1;
      Interceptor.attach(g.findExportByName('gnutls_record_send'), { onEnter(a) { const l = a[2].toInt32(); if (l > 0) ev('TX', 'gnutls', a[0], a[1], l); } });
      Interceptor.attach(g.findExportByName('gnutls_record_recv'), { onEnter(a) { this.s = a[0]; this.p = a[1]; }, onLeave(r) { const l = r.toInt32(); if (l > 0) ev('RX', 'gnutls', this.s, this.p, l); } });
      zapisz({info: 'hak gnutls', proces: nazwa}); }
  }
  if (!zrobione.ossl) {
    const b = peBase('libssl-1_1-x64.dll');
    if (b) { zrobione.ossl = 1; const ex = peExports(b);
      if (ex.SSL_write) Interceptor.attach(ex.SSL_write, { onEnter() { const c = this.context; const l = c.r8.toInt32(); if (l > 0) ev('TX', 'openssl', c.rcx, c.rdx, l); } });
      if (ex.SSL_read) Interceptor.attach(ex.SSL_read, { onEnter() { const c = this.context; this.s = c.rcx; this.p = c.rdx; }, onLeave(r) { const l = r.toInt32(); if (l > 0) ev('RX', 'openssl', this.s, this.p, l); } });
      zapisz({info: 'hak openssl', proces: nazwa, base: '' + b}); }
  }
}
zapisz({info: 'start gadgeta', proces: nazwa, pid: Process.id});
// --- Blokada telemetrii: nazwy hostów nie rozwiązują się w procesach GOG (reszta systemu bez zmian)
const ZABLOKOWANE = /(^|\.)(insights-collector|galaxy-client-reports|galaxy-logs-collector|galaxy-log)\.gog\.com$/i;
const ZASLEPKA = Memory.allocUtf8String('zablokowane.invalid');
try {
  const libc = Process.getModuleByName('libc.so.6');
  const gai = libc.getExportByName('getaddrinfo');
  Interceptor.attach(gai, { onEnter(a) { try { const h = a[0].isNull() ? '' : a[0].readCString(); if (ZABLOKOWANE.test(h)) { a[0] = ZASLEPKA; zapisz({blokada: h, przez: 'getaddrinfo'}); } } catch (e) {} } });
  const ghn = libc.findExportByName('gethostbyname');
  if (ghn) Interceptor.attach(ghn, { onEnter(a) { try { const h = a[0].readCString(); if (ZABLOKOWANE.test(h)) { a[0] = ZASLEPKA; zapisz({blokada: h, przez: 'gethostbyname'}); } } catch (e) {} } });
  zapisz({info: 'blokada telemetrii aktywna', proces: nazwa});
} catch (e) { zapisz({info: 'blokada telemetrii: blad ' + e}); }

sprawdz();
setInterval(sprawdz, 1000);
}
