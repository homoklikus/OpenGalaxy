// Podsłuch kanału SDK gra ↔ GalaxyCommunication (TCP 127.0.0.1:9977).
// Wine wykonuje operacje na gniazdach po stronie uniksowej (ntdll.so → libc sendmsg/recvmsg),
// więc przechwytujemy libc i filtrujemy deskryptory, których lokalny albo zdalny port to 9977.
// Wynik: lab/mcp/siec/sdk-<pid>.jsonl, {kier: TX|RX, fd, len, hex, t}.
const PORT = 9977;
const PLIK = (typeof KATALOG_SIECI !== 'undefined' ? KATALOG_SIECI : '/tmp/') + 'sdk-' + Process.id + '.jsonl'; // podaje podepnij.cjs
const f = new File(PLIK, 'a');
const libc = Process.getModuleByName('libc.so.6');
const fn = (n, r, a) => new NativeFunction(libc.getExportByName(n), r, a);
const getsockname = fn('getsockname', 'int', ['int', 'pointer', 'pointer']);
const getpeername = fn('getpeername', 'int', ['int', 'pointer', 'pointer']);
const pamiec = new Map();

function port(f2, fd) {
  const sa = Memory.alloc(128), len = Memory.alloc(4);
  len.writeU32(128);
  if (f2(fd, sa, len) !== 0) return -1;
  const rodz = sa.readU16();
  if (rodz !== 2 && rodz !== 10) return -1; // AF_INET, AF_INET6
  return (sa.add(2).readU8() << 8) | sa.add(3).readU8();
}
function nasz(fd) {
  if (pamiec.has(fd)) return pamiec.get(fd);
  const t = port(getsockname, fd) === PORT || port(getpeername, fd) === PORT;
  pamiec.set(fd, t);
  return t;
}
function hex(p, n) {
  const b = new Uint8Array(p.readByteArray(n));
  let s = '';
  for (let i = 0; i < b.length; i++) s += (b[i] < 16 ? '0' : '') + b[i].toString(16);
  return s;
}
function zapisz(kier, fd, kawalki) {
  let h = '', n = 0;
  for (const [p, l] of kawalki) { if (l > 0) { h += hex(p, l); n += l; } }
  if (n > 0) { f.write(JSON.stringify({ kier, fd, len: n, hex: h, t: Date.now() }) + '\n'); f.flush(); }
}
// iovec z msghdr, obcięte do liczby bajtów faktycznie przesłanych
function iov(msg, ile) {
  const iovp = msg.add(16).readPointer(), cnt = msg.add(24).readU64().toNumber(), out = [];
  for (let i = 0; i < cnt && ile > 0; i++) {
    const base = iovp.add(i * 16).readPointer(), len = iovp.add(i * 16 + 8).readU64().toNumber();
    const n = Math.min(len, ile); out.push([base, n]); ile -= n;
  }
  return out;
}
// nowe połączenie może dostać numer starego deskryptora
Interceptor.attach(libc.getExportByName('close'), { onEnter(a) { pamiec.delete(a[0].toInt32()); } });
Interceptor.attach(libc.getExportByName('sendmsg'), {
  onEnter(a) { this.fd = a[0].toInt32(); this.msg = a[1]; },
  onLeave(r) { const n = r.toInt32(); if (n > 0 && nasz(this.fd)) zapisz('TX', this.fd, iov(this.msg, n)); },
});
Interceptor.attach(libc.getExportByName('recvmsg'), {
  onEnter(a) { this.fd = a[0].toInt32(); this.msg = a[1]; },
  onLeave(r) { const n = r.toInt32(); if (n > 0 && nasz(this.fd)) zapisz('RX', this.fd, iov(this.msg, n)); },
});
for (const [nazwa, kier] of [['send', 'TX'], ['recv', 'RX'], ['write', 'TX'], ['read', 'RX']]) {
  Interceptor.attach(libc.getExportByName(nazwa), {
    onEnter(a) { this.fd = a[0].toInt32(); this.buf = a[1]; },
    onLeave(r) {
      const n = r.toInt32();
      if (n > 0 && this.fd > 2 && nasz(this.fd)) zapisz(kier, this.fd, [[this.buf, n]]);
    },
  });
}
send({ sdk: 'podsłuch 9977 aktywny', plik: PLIK });
