// Podsłuch jawnego tekstu TLS w GalaxyClient.exe pod Wine:
//  - GnuTLS hosta (schannel Wine -> Qt QSslSocket)
//  - OpenSSL 1.1 jako PE DLL (POCO NetSSL): SSL_write/SSL_read, konwencja Windows x64 (rcx, rdx, r8)
function txt(p, n) {
  try { const u = new Uint8Array(p.readByteArray(Math.min(n, 2000)));
    let s = ''; for (const c of u) s += (c >= 32 && c < 127) || c === 10 || c === 13 ? String.fromCharCode(c) : '.'; return s; } catch (e) { return '<' + e + '>'; }
}
const red = s => s.replace(/(Bearer\s+|access_token=|refresh_token=|"access_token"\s*:\s*"|"refresh_token"\s*:\s*"|code=|"token"\s*:\s*")[A-Za-z0-9._~+\/=-]{12,}/g, '$1<ukryty>');
let n = 0; const LIM = 600;
const emit = (typ, s, p, len) => { if (n++ < LIM) send({typ, s: s.toString(), len, d: red(txt(p, len))}); };

// --- moduły PE z mapowań plików
function peBase(nazwa) {
  const r = Process.enumerateRanges({protection: 'r--', coalesce: false}).filter(x => x.file && x.file.path.toLowerCase().endsWith(nazwa));
  if (!r.length) return null;
  return r.reduce((a, b) => a.base.compare(b.base) < 0 ? a : b).base;
}
function peExports(base) {
  const e_lfanew = base.add(0x3c).readU32();
  const opt = base.add(e_lfanew + 24);
  const exp = opt.add(112).readU32(); // DataDirectory[0] dla PE32+
  if (!exp) return {};
  const d = base.add(exp);
  const nNames = d.add(24).readU32(), aFun = d.add(28).readU32(), aNam = d.add(32).readU32(), aOrd = d.add(36).readU32();
  const out = {};
  for (let i = 0; i < nNames; i++) {
    const nm = base.add(base.add(aNam + 4 * i).readU32()).readCString();
    const ord = base.add(aOrd + 2 * i).readU16();
    out[nm] = base.add(base.add(aFun + 4 * ord).readU32());
  }
  return out;
}
const raport = {gnutls: false, openssl: []};
for (const dll of ['libssl-1_1-x64.dll']) {
  const b = peBase(dll);
  if (!b) { raport.openssl.push(dll + ': brak'); continue; }
  const ex = peExports(b);
  for (const [f, kier] of [['SSL_write', 'TX-ossl'], ['SSL_read', 'RX-ossl']]) {
    const a = ex[f]; if (!a) continue;
    if (kier.startsWith('TX')) Interceptor.attach(a, { onEnter() { const c = this.context; emit(kier, c.rcx, c.rdx, c.r8.toInt32()); } });
    else Interceptor.attach(a, { onEnter() { const c = this.context; this.s = c.rcx; this.p = c.rdx; }, onLeave(r) { const l = r.toInt32(); if (l > 0) emit(kier, this.s, this.p, l); } });
  }
  raport.openssl.push(dll + ' @ ' + b + ' SSL_write=' + ex['SSL_write'] + ' SSL_read=' + ex['SSL_read']);
}
const g = Process.enumerateModules().find(m => /^libgnutls\.so/.test(m.name));
if (g) {
  Interceptor.attach(g.findExportByName('gnutls_record_send'), { onEnter(a) { const l = a[2].toInt32(); if (l > 0) emit('TX-gnutls', a[0], a[1], l); } });
  Interceptor.attach(g.findExportByName('gnutls_record_recv'), { onEnter(a) { this.s = a[0]; this.p = a[1]; }, onLeave(r) { const l = r.toInt32(); if (l > 0) emit('RX-gnutls', this.s, this.p, l); } });
  raport.gnutls = true;
}
const dll = Process.enumerateRanges({protection: 'r--', coalesce: true}).filter(x => x.file && /\.dll$/i.test(x.file.path)).map(x => x.file.path.split(/[\\/]/).pop().toLowerCase());
raport.dllNet = [...new Set(dll)].filter(x => /ssl|crypto|poco|qt6network|webengine|curl|winhttp|wininet|secur32|ws2/.test(x));
send({typ: 'raport', raport});
