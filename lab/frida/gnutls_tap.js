// Podsłuch jawnego tekstu TLS z Qt/schannel pod Wine: gnutls_record_send/recv w libgnutls hosta.
const mods = Process.enumerateModules().filter(m => /gnutls|libssl|libcrypto|secur32|schannel/i.test(m.name)).map(m => m.name + ' @ ' + m.base);
send({typ: 'moduly', mods});
function txt(p, n) {
  try { const u = new Uint8Array(p.readByteArray(Math.min(n, 1500)));
    let s = ''; for (const c of u) s += (c >= 32 && c < 127) || c === 10 || c === 13 ? String.fromCharCode(c) : '.'; return s; } catch (e) { return '<' + e + '>'; }
}
const red = s => s.replace(/(Bearer\s+|access_token=|refresh_token=|"access_token"\s*:\s*"|"refresh_token"\s*:\s*"|code=)[A-Za-z0-9._~+\/=-]{12,}/g, '$1<ukryty>');
let n = 0;
const g = Process.enumerateModules().find(m => /^libgnutls\.so/.test(m.name));
if (!g) { send({typ: 'blad', msg: 'brak libgnutls'}); }
else {
  const snd = g.findExportByName('gnutls_record_send');
  const rcv = g.findExportByName('gnutls_record_recv');
  Interceptor.attach(snd, { onEnter(a) { const len = a[2].toInt32(); if (len > 0 && n < 400) { n++; send({typ: 'TX', s: a[0].toString(), len, d: red(txt(a[1], len))}); } } });
  Interceptor.attach(rcv, { onEnter(a) { this.p = a[1]; this.s = a[0]; }, onLeave(r) { const len = r.toInt32(); if (len > 0 && n < 400) { n++; send({typ: 'RX', s: this.s.toString(), len, d: red(txt(this.p, len))}); } } });
  send({typ: 'ok', snd: '' + snd, rcv: '' + rcv});
}
