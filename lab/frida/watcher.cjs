// Obserwator: podpina gadget_tls.js do każdego nowego procesu GOG pod Wine zaraz po starcie.
// Uruchom: node watcher.cjs   (wymaga modułu frida z REA)
const path = require('path'), fs = require('fs'), { execFileSync } = require('child_process');
const frida = require('frida');
const SKRYPT = path.join(__dirname, 'gadget_tls.js');
const WZOR = /(GalaxyClient\.exe|GalaxyClientService\.exe|GalaxyCommunication\.exe|GalaxyUpdater\.exe|GalaxyOverlay\.exe|GOG Galaxy Notifications Renderer\.exe)/i;
const podpiete = new Map();
const log = (...a) => console.log(new Date().toISOString(), ...a);
function procesy() {
  const out = {};
  for (const pid of fs.readdirSync('/proc').filter(x => /^\d+$/.test(x))) {
    try { const c = fs.readFileSync(`/proc/${pid}/cmdline`, 'utf8').split('\0').join(' ');
      if (WZOR.test(c) && !/QtWebEngineProcess|explorer\.exe/.test(c)) out[+pid] = c.slice(0, 160); } catch (e) {}
  }
  return out;
}
async function podepnij(pid, opis) {
  podpiete.set(pid, 'trwa');
  try {
    const sesja = await frida.attach(pid);
    const exe = (opis.match(/([^\\/ ]+\.exe)/gi) || []).filter(x => !/^explorer\.exe$/i.test(x)).pop() || 'nieznany.exe';
    const s = await sesja.createScript('const NAZWA_PROCESU = ' + JSON.stringify(exe) + ';\n' + fs.readFileSync(SKRYPT, 'utf8'));
    s.message.connect(m => { if (m.type === 'error') log('blad skryptu', pid, m.description); else log('skrypt', pid, JSON.stringify(m.payload)); });
    await s.load();
    sesja.detached.connect(r => { log('odpięto', pid, r); podpiete.set(pid, 'koniec'); });
    podpiete.set(pid, sesja); log('podpięto', pid, opis);
  } catch (e) { log('nie udało się', pid, e.message); podpiete.set(pid, 'blad'); }
}
async function petla() {
  const p = procesy();
  for (const [pid, opis] of Object.entries(p)) if (!podpiete.has(+pid)) podepnij(+pid, opis);
  setTimeout(petla, 50);
}
log('obserwator start, skrypt', SKRYPT); petla();
process.on('SIGTERM', () => { log('stop'); process.exit(0); });
