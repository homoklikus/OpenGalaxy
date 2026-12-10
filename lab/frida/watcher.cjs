// Obserwator: podpina gadget_tls.js do każdego nowego procesu GOG pod Wine zaraz po starcie.
// Uruchom: node watcher.cjs   (wymaga modułu frida z REA)
const path = require('path'), fs = require('fs'), { execFileSync } = require('child_process');
// moduł frida: z lab/mcp/config.json („frida_modul” – katalog z package.json zależnym od frida, np. REA),
// ze zmiennej FRIDA_MODULE_DIR albo zwykłe require('frida')
const frida = (() => {
  let dir = process.env.FRIDA_MODULE_DIR;
  try { dir = dir || JSON.parse(require('fs').readFileSync(require('path').join(__dirname, '../mcp/config.json'), 'utf8')).frida_modul; } catch (e) {}
  return dir ? require('module').createRequire(require('path').join(dir, 'package.json'))('frida') : require('frida');
})();
// katalog na nagrania (lab/mcp/siec) przekazywany skryptom Frida jako KATALOG_SIECI
const KATALOG_SIECI = require('path').join(__dirname, '../mcp/siec/');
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
    const s = await sesja.createScript('const NAZWA_PROCESU = ' + JSON.stringify(exe) + ';\nconst KATALOG_SIECI = ' + JSON.stringify(KATALOG_SIECI) + ';\n' + fs.readFileSync(SKRYPT, 'utf8'));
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
