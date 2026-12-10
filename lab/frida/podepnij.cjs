// Podpina dowolny skrypt Frida do działającego procesu: node podepnij.cjs <pid> <skrypt.js>
// Działa do SIGTERM (sesja żyje razem z tym procesem).
const fs = require('fs');
const frida = require('frida');
const [pid, plik] = [Number(process.argv[2]), process.argv[3]];
(async () => {
  const sesja = await frida.attach(pid);
  const s = await sesja.createScript(fs.readFileSync(plik, 'utf8'));
  s.message.connect(m => console.log(new Date().toISOString(), m.type === 'error' ? 'blad: ' + m.description : JSON.stringify(m.payload)));
  await s.load();
  sesja.detached.connect(r => { console.log('odpięto', r); process.exit(0); });
  console.log('podpięto', pid, plik);
})().catch(e => { console.error(e.message); process.exit(1); });
process.on('SIGTERM', () => process.exit(0));
