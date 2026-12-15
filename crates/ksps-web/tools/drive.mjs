// Drives the web build in a real headed Chromium with WebGPU (after the W0
// spike's spikes/web0/tools/drive.mjs, with its shader-error hook).
//
// Needs, already running (a failure-path run: no pack, or a damaged copy): the pack (python tools/deploy/serve_pack.py, port
// 8787) and the page (trunk serve --release in crates/ksps-web, port 8080).
//
//   node crates/ksps-web/tools/drive.mjs <playwright-module-dir> <outdir> [chrome exe] [--measure=A,B] [--tag=x]
//
// Checks, with no click anywhere: the page reaches a ride at SEBASTIAN, keys
// reach the rider, Esc opens the pause menu, a beach switch completes, no
// WGSL error, the pack's brotli files arrive decoded. Prints a JSON summary;
// screenshots go to <outdir>.
import { createRequire } from 'module';
const require = createRequire(process.argv[2] + '/');
const { chromium } = require('playwright');
const out = process.argv[3];
const exe = process.argv[4] && !process.argv[4].startsWith('--') ? process.argv[4] : undefined;
const measure = (process.argv.find(a => a.startsWith('--measure=')) || '').slice(10);
// --tag=x names the screenshots web-x-*.png (a failure-path run, say).
const tag = (process.argv.find(a => a.startsWith('--tag=')) || '').slice(6);
const shot = (name) => out + '/web-' + (tag ? tag + '-' : '') + name + '.png';
const page_url = 'http://127.0.0.1:8080/?pack=http://127.0.0.1:8787' + (measure ? '&measure=' + measure : '');

const b = await chromium.launch({ headless: false, executablePath: exe,
  args: ['--enable-unsafe-webgpu', '--enable-features=Vulkan,WebGPU', '--use-angle=d3d11', '--ignore-gpu-blocklist'] });
const p = await b.newPage({ viewport: { width: 1280, height: 720 } });
const logs = [];
p.on('console', m => logs.push(m.type() + ': ' + m.text()));
p.on('pageerror', e => logs.push('PAGEERROR ' + e));
await p.addInitScript(() => {
  // Bevy only reports "invalid due to a previous error"; log the WGSL messages.
  const orig = GPUDevice.prototype.createShaderModule;
  GPUDevice.prototype.createShaderModule = function (d) {
    const m = orig.call(this, d);
    m.getCompilationInfo().then(i => { for (const x of i.messages) console.log('WGSLMSG ' + x.type + ' L' + x.lineNum + ': ' + x.message); });
    return m;
  };
});
const r = { url: page_url };
const t0 = Date.now();
await p.goto(page_url);
const state = () => p.evaluate(() => window.__ksps || null);
const text = () => p.evaluate(() => document.getElementById('boot').hidden ? null : document.getElementById('boot-text').textContent);
async function until(pred, ms) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const s = await state();
    if (pred(s)) return s;
    const t = await text();
    if (t && /stopped|WebGPU|reach|damaged|not in|could not/.test(t)) { r.stopped = t; return null; }
    await p.waitForTimeout(250);
  }
  return null;
}
try {
  r.adapter = await p.evaluate(async () => {
    const a = await navigator.gpu?.requestAdapter();
    return a ? [...a.features].filter(f => f.includes('compression')) : null;
  });
  const ride = await until(s => s && s.tick > 0, 600000);
  r.firstRideMs = ride ? Date.now() - t0 : null;
  r.beach = ride && ride.beach;
  r.focus = await p.evaluate(() => document.activeElement && document.activeElement.id);
  r.brotli = await p.evaluate(() => performance.getEntriesByType('resource').filter(e => e.name.includes('/f/'))
    .map(e => ({ n: e.name.split('/').pop(), enc: e.encodedBodySize, dec: e.decodedBodySize }))
    .sort((a, b) => b.dec - a.dec).slice(0, 3));
  r.wasm = await p.evaluate(() => performance.getEntriesByType('resource').filter(e => e.name.endsWith('.wasm'))
    .map(e => ({ enc: e.encodedBodySize, dec: e.decodedBodySize, ms: Math.round(e.duration) })));
  if (measure) r.measure = await p.evaluate(() => window.__kspsMeasure || null);
  if (ride) {
    await p.waitForTimeout(3000);
    await p.screenshot({ path: shot('ride') });
    // Keys, no click: stick right then up, and the engine's inputs follow.
    const before = await state();
    await p.keyboard.down('KeyD');
    await p.waitForTimeout(800);
    const held = await state();
    await p.keyboard.up('KeyD');
    await p.keyboard.down('KeyW');
    await p.waitForTimeout(1500);
    const paddled = await state();
    await p.keyboard.up('KeyW');
    r.keys = { stickWithD: held.stick, stickWithW: paddled.stick, ticks: [before.tick, held.tick, paddled.tick],
      pos: [before.pos, held.pos, paddled.pos] };
    await p.screenshot({ path: shot('keyed') });
    // Pause menu, one row down, switch.
    await p.keyboard.press('Escape');
    const menu = await until(s => s && s.menuOpen && s.paused, 5000);
    r.menu = menu && { open: menu.menuOpen, cursor: menu.menuCursor, current: menu.menuCurrent, rows: menu.menu.length };
    if (menu) {
      await p.screenshot({ path: shot('menu') });
      await p.keyboard.press('ArrowDown');
      await p.waitForTimeout(300);
      const s1 = await state();
      const target = s1.menu[s1.menuCursor];
      r.switchTo = target;
      const ts = Date.now();
      await p.keyboard.press('Enter');
      const sw = await until(s => s && !s.menuOpen && s.beach && s.beach !== r.beach && s.tick > 0, 300000);
      r.switchMs = sw ? Date.now() - ts : null;
      r.afterSwitch = sw && { beach: sw.beach, paused: sw.paused, tick: sw.tick };
      if (sw) {
        await p.waitForTimeout(3000);
        const later = await state();
        r.afterSwitch.ticksOn = later.tick - sw.tick;
        await p.screenshot({ path: shot('switched') });
      }
    }
  }
} catch (e) {
  r.error = String(e);
}
r.final = await text();
r.wgslErrors = logs.filter(l => /WGSLMSG error/.test(l)).slice(0, 10);
r.errors = logs.filter(l => /^error|PAGEERROR|ERROR/.test(l)).slice(0, 20);
r.switchLog = logs.filter(l => /beach switch|measure /.test(l)).slice(0, 20);
await p.screenshot({ path: shot('final') });
console.log(JSON.stringify(r, null, 1));
await b.close();
