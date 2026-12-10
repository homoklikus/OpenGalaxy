// Podpina dowolny skrypt Frida do działającego procesu: node podepnij.cjs <pid> <skrypt.js>
// Działa do SIGTERM (sesja żyje razem z tym procesem).
const fs = require('fs');
// moduł frida: z lab/mcp/config.json („frida_modul” – katalog z package.json zależnym od frida, np. REA),
// ze zmiennej FRIDA_MODULE_DIR albo zwykłe require('frida')
const frida = (() => {
  let dir = process.env.FRIDA_MODULE_DIR;
  try { dir = dir || JSON.parse(require('fs').readFileSync(require('path').join(__dirname, '../mcp/config.json'), 'utf8')).frida_modul; } catch (e) {}
  return dir ? require('module').createRequire(require('path').join(dir, 'package.json'))('frida') : require('frida');
})();
// katalog na nagrania (lab/mcp/siec) przekazywany skryptom Frida jako KATALOG_SIECI
const KATALOG_SIECI = require('path').join(__dirname, '../mcp/siec/');
const [pid, plik] = [Number(process.argv[2]), process.argv[3]];
(async () => {
  const sesja = await frida.attach(pid);
  const s = await sesja.createScript('const KATALOG_SIECI = ' + JSON.stringify(KATALOG_SIECI) + ';\n' + fs.readFileSync(plik, 'utf8'));
  s.message.connect(m => console.log(new Date().toISOString(), m.type === 'error' ? 'blad: ' + m.description : JSON.stringify(m.payload)));
  await s.load();
  sesja.detached.connect(r => { console.log('odpięto', r); process.exit(0); });
  console.log('podpięto', pid, plik);
})().catch(e => { console.error(e.message); process.exit(1); });
process.on('SIGTERM', () => process.exit(0));
