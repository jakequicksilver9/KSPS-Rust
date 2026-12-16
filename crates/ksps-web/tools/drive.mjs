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

// tools/drift/web_check.py's runs (it starts the servers and passes the URL):
//   --mode=replay   --url=<page?replay=..&capture=1>  telemetry, camera trace and frames into <outdir>
//   --mode=budget   --url=<page>  first ride frame on a clean cache under --mbit throttling, then frame times
//   --mode=nowebgpu --url=<page>  WebGPU off: the page's message, and no wasm fetched
//   --mode=message  --url=<page>  a start that cannot be had: the page's message
//   --mode=prime    --url=<page> --profile=<dir>  load the page to the first tick, unthrottled,
//                   unmeasured (fills a kept profile's HTTP cache for a returning visit)
// Few categories: a long trace fills Chrome's buffer and stops early.
// v8.wasm: whether the wasm came from Chrome's compiled-code cache
// (wasm.GetNativeModuleFromCache and wasm.Deserialize on a hit;
// wasm.SerializeModule when the compiled code is written to it).
const TRACE_CATS = ['devtools.timeline', 'toplevel', 'gpu', 'gpu.dawn', 'disabled-by-default-gpu.dawn', 'webgpu', 'v8.wasm'];
const arg = (k, d) => { const a = process.argv.find(x => x.startsWith('--' + k + '=')); return a ? a.slice(k.length + 3) : d; };
const mode = arg('mode', '');
if (mode) {
  const fs = await import('fs');
  const url = arg('url');
  const res = { mode, url };
  const gpuArgs = mode === 'nowebgpu'
    ? ['--disable-gpu', '--disable-blink-features=WebGPU']
    : ['--enable-unsafe-webgpu', '--enable-features=Vulkan,WebGPU', '--use-angle=d3d11', '--ignore-gpu-blocklist'];
  const wh = arg('size', mode === 'budget' ? '1920x1080' : '1280x720').split('x').map(Number);
  const size = { width: wh[0], height: wh[1] };
  // --profile=<dir> (a budget run): a browser profile kept on disk, its HTTP
  // cache on, so a second run with the same dir is a returning visit (HTTP
  // cache, compiled wasm and Chrome's GPU shader cache all warm). Without
  // it, a fresh context is a clean profile: nothing cached.
  const profile = mode === 'budget' || mode === 'prime' ? arg('profile', '') : '';
  const br = profile ? null : await chromium.launch({ headless: false, executablePath: exe, args: gpuArgs });
  // A kept profile has no Browser to trace from: --trace then asks Chrome
  // for a start-up trace (the same categories, --trace-secs plus 40 s from launch).
  const startupTrace = profile && arg('trace', '') ? ['--trace-startup=' + TRACE_CATS.join(','),
    '--trace-startup-format=json', '--trace-startup-file=' + arg('trace', ''), '--trace-startup-duration=' + (40 + +arg('trace-secs', '15'))] : [];
  const ctx = profile
    ? await chromium.launchPersistentContext(profile, { headless: false, executablePath: exe, args: [...gpuArgs, ...startupTrace], viewport: size, deviceScaleFactor: 1 })
    : await br.newContext({ viewport: size, deviceScaleFactor: 1 });
  const pg = await ctx.newPage();
  const logs = [];
  // Each console line with when it came (ms since the run began), for
  // placing the game's own log lines on the start-up timeline.
  const tLog = Date.now();
  pg.on('console', m => logs.push(m.type() + ': ' + m.text() + (mode === 'budget' ? ' @' + (Date.now() - tLog) + 'ms' : '')));
  pg.on('pageerror', e => logs.push('PAGEERROR ' + e));
  // Failed loads by URL (the console only says "Failed to load resource");
  // the page has no favicon, which is not a failure.
  const bad = [];
  pg.on('response', r => { if (r.status() >= 400 && !r.url().endsWith('/favicon.ico')) bad.push(r.status() + ' ' + r.url()); });
  pg.on('requestfailed', r => bad.push('failed ' + r.url() + ' ' + (r.failure() || {}).errorText));
  const st = () => pg.evaluate(() => window.__ksps || null);
  const bootText = () => pg.evaluate(() => document.getElementById('boot').hidden ? null : document.getElementById('boot-text').textContent);
  async function wait(pred, ms) {
    const end = Date.now() + ms;
    while (Date.now() < end) {
      const v = await pred();
      if (v) return v;
      const t = await bootText();
      if (t && /stopped|reach|damaged|not in|could not|cannot|does not match/.test(t)) { res.stopped = t; return null; }
      await pg.waitForTimeout(100);
    }
    return null;
  }
  try {
    if (mode === 'replay') {
      await pg.addInitScript(() => {
        const r = window.__rep = { tel: [], cam: [], shots: {}, done: null };
        window.kspsTelemetry = (t) => r.tel.push(t);
        window.kspsCamtrace = (l) => r.cam.push(l);
        window.kspsReplayDone = (rows) => { r.done = rows; };
        window.kspsCapture = (k, tick, w, h, px) => {
          if (w === null) { r.shots[k] = { tick, error: String(px) }; return; }
          const c = document.createElement('canvas');
          c.width = w; c.height = h;
          c.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(px.buffer, px.byteOffset, px.byteLength), w, h), 0, 0);
          r.shots[k] = { tick, w, h, png: c.toDataURL('image/png') };
        };
      });
      const t0 = Date.now();
      await pg.goto(url);
      const done = await wait(() => pg.evaluate(() => window.__rep.done), 1800000);
      res.ms = Date.now() - t0;
      res.rows = done;
      const out1 = (n, s) => fs.writeFileSync(out + '/' + n, s);
      out1('telemetry.csv', await pg.evaluate(() => window.__rep.tel.join('')));
      out1('camtrace.csv', await pg.evaluate(() => window.__rep.cam.map(l => l + '\n').join('')));
      fs.mkdirSync(out + '/frames', { recursive: true });
      const keys = await pg.evaluate(() => Object.keys(window.__rep.shots));
      res.frames = [];
      for (const k of keys) {
        const s = await pg.evaluate((k) => window.__rep.shots[k], k);
        res.frames.push({ k: +k, tick: s.tick, w: s.w, h: s.h, error: s.error });
        if (s.png) fs.writeFileSync(out + '/frames/frame_' + String(k).padStart(3, '0') + '.png',
          Buffer.from(s.png.split(',')[1], 'base64'));
      }
      res.canvas = await pg.evaluate(() => { const c = document.getElementById('bevy'); return [c.width, c.height]; });
    } else if (mode === 'budget') {
      const mbit = +arg('mbit', '50');
      const latency = +arg('latency', '20');
      // --mbit=0: no throttling (and no CDP session at all).
      // --nocache=1: the cache off in a kept profile too (a first visit, as
      // a fresh profile has it).
      const nocache = !profile || !!arg('nocache', '');
      const cdp = mbit > 0 ? await ctx.newCDPSession(pg) : null;
      if (cdp) {
        await cdp.send('Network.enable');
        if (nocache) await cdp.send('Network.setCacheDisabled', { cacheDisabled: true });
        await cdp.send('Network.emulateNetworkConditions', { offline: false, latency,
          downloadThroughput: mbit * 1e6 / 8, uploadThroughput: mbit * 1e6 / 8 });
      }
      res.throttle = { mbit, latencyMs: cdp ? latency : 0, cacheDisabled: !!cdp && nocache, freshProfile: !profile, profile: profile || null };
      // --pipelines=1: every shader module and pipeline the page asks
      // WebGPU for (label, when, the WGSL's hash and the descriptor's
      // states), as <outdir>/pipelines.json, and each distinct WGSL as
      // <outdir>/wgsl/<hash>.wgsl (diagnosis: which variants a frame
      // needs, and why they differ).
      const pipes = arg('pipelines', '') ? out + '/pipelines.json' : '';
      if (pipes) await pg.addInitScript(() => {
        const log = window.__pipes = { modules: [], pipelines: [], src: {} };
        const h = (s) => { let x = 0x811c9dc5; for (let i = 0; i < s.length; i++) { x ^= s.charCodeAt(i); x = Math.imul(x, 0x01000193) >>> 0; } return x.toString(16).padStart(8, '0'); };
        const ids = new WeakMap();
        const D = GPUDevice.prototype;
        const sm = D.createShaderModule;
        D.createShaderModule = function (d) {
          const m = sm.call(this, d); const k = h(d.code);
          ids.set(m, k); log.src[k] = d.code;
          log.modules.push({ t: Math.round(performance.now()), label: d.label || null, hash: k, len: d.code.length });
          return m;
        };
        const desc = (d, kind) => {
          const st = (x) => x && { module: ids.get(x.module) || null, entryPoint: x.entryPoint || null,
            constants: x.constants || null, buffers: x.buffers, targets: x.targets };
          return { t: Math.round(performance.now()), kind, label: d.label || null, vertex: st(d.vertex), fragment: st(d.fragment),
            compute: st(d.compute), primitive: d.primitive || null, depthStencil: d.depthStencil || null, multisample: d.multisample || null };
        };
        for (const [n, kind] of [['createRenderPipeline', 'render'], ['createComputePipeline', 'compute'],
          ['createRenderPipelineAsync', 'render-async'], ['createComputePipelineAsync', 'compute-async']]) {
          const f = D[n];
          if (f) D[n] = function (d) { try { log.pipelines.push(desc(d, kind)); } catch (e) { log.pipelines.push({ kind, error: String(e) }); } return f.call(this, d); };
        }
      });
      // Where the time goes (ms from navigation start): the page's first
      // progress text from the wasm, the boot screen hidden (the app built).
      await pg.addInitScript(() => {
        // Every animation frame from the start: [ms from navigation, the
        // engine tick the page last heard of], for the first responsive
        // ride frame and the stalls counted from the first tick.
        const fr = window.__frames = [];
        const rec = () => { fr.push([performance.now(), (window.__ksps && window.__ksps.tick) || 0]); requestAnimationFrame(rec); };
        requestAnimationFrame(rec);
        const m = window.__marks = {};
        document.addEventListener('DOMContentLoaded', () => {
          const boot = document.getElementById('boot'), text = document.getElementById('boot-text');
          new MutationObserver(() => {
            if (!m.progress && /Loading the beach/.test(text.textContent)) m.progress = performance.now();
            if (!m.started && boot.hidden) m.started = performance.now();
          }).observe(boot, { attributes: true, childList: true, subtree: true, characterData: true });
        });
      });
      await pg.bringToFront();
      // --trace=<file>: a Chrome trace (the page's main thread, V8, the GPU
      // process and Dawn) from navigation to --trace-secs after the first
      // tick, for finding where start-up and in-ride stalls go.
      const trace = arg('trace', '');
      // (With --profile, the start-up trace above instead.)
      if (trace && br) await br.startTracing(pg, { path: trace, screenshots: false, categories: TRACE_CATS });
      const t0 = Date.now();
      await pg.goto(url);
      const ride = await wait(async () => { const s = await st(); return s && s.tick > 0 ? s : null; }, 600000);
      if (trace && br) {
        await pg.waitForTimeout(+arg('trace-secs', '15') * 1000);
        await br.stopTracing();
      }
      res.firstRideMs = ride ? Date.now() - t0 : null;
      // The first responsive ride frame: the first frame with an engine
      // tick after which no frame takes over 100 ms for 2 s.
      const responsive = () => pg.evaluate(() => {
        const f = window.__frames;
        for (let i = 0; i < f.length; i++) {
          if (f[i][1] <= 0) continue;
          const t = f[i][0];
          let slow = -1, j = i + 1;
          for (; j < f.length && f[j][0] <= t + 2000; j++) if (f[j][0] - f[j - 1][0] > 100) { slow = j; break; }
          if (slow >= 0) { i = slow - 1; continue; }
          return j < f.length ? Math.round(t) : null;
        }
        return null;
      });
      if (ride) {
        const end = Date.now() + 120000;
        while (Date.now() < end && (res.firstResponsiveMs = await responsive()) === null) await pg.waitForTimeout(250);
      }
      res.marks = await pg.evaluate(() => {
        const r = (v) => v === undefined ? null : Math.round(v);
        const w = performance.getEntriesByType('resource').find(e => e.name.endsWith('.wasm'));
        const f = performance.getEntriesByType('resource').filter(e => e.name.includes('/f/'));
        return { wasmFetched: r(w && w.responseEnd), packFirst: r(f.length ? Math.min(...f.map(e => e.startTime)) : undefined),
          packLast: r(f.length ? Math.max(...f.map(e => e.responseEnd)) : undefined),
          firstProgress: r(window.__marks.progress), appBuilt: r(window.__marks.started), firstTick: r(performance.now()) };
      });
      // The loader trace: every resource with its timing (ms from
      // navigation: start, request sent, first byte, last byte; bytes on
      // the wire and decoded), and the game's own marks (`window.__kspsLoad`:
      // each pack file's fetch, body, check and install, from the wasm).
      res.resources = await pg.evaluate(() => performance.getEntriesByType('resource').map(e => ({
        n: e.name.split('/').pop().split('?')[0].slice(0, 32), start: Math.round(e.startTime),
        req: Math.round(e.requestStart), first: Math.round(e.responseStart), end: Math.round(e.responseEnd),
        wire: e.transferSize, dec: e.decodedBodySize })));
      res.load = await pg.evaluate(() => window.__kspsLoad || null);
      // The page's and the game's start-up marks (performance.mark 'ksps:*').
      res.pageMarks = await pg.evaluate(() => Object.fromEntries(performance.getEntriesByType('mark')
        .filter(m => m.name.startsWith('ksps:')).map(m => [m.name.slice(5), Math.round(m.startTime)])));
      res.beach = ride && ride.beach;
      res.bytes =await pg.evaluate(() => performance.getEntriesByType('resource')
        .reduce((a, e) => ({ wire: a.wire + e.transferSize, decoded: a.decoded + e.decodedBodySize }), { wire: 0, decoded: 0 }));
      res.wasm = await pg.evaluate(() => performance.getEntriesByType('resource').filter(e => e.name.endsWith('.wasm'))
        .map(e => ({ wire: e.transferSize, decoded: e.decodedBodySize, ms: Math.round(e.duration) })));
      // The frame times are measured with the network as it is, and no CDP
      // session attached (Network.enable records every response).
      if (cdp) await cdp.detach();
      if (ride) {
        await pg.waitForTimeout(+arg('settle', '3000'));
        const secs = +arg('secs', '10');
        const s1 = await st();
        res.frameTime = await pg.evaluate((secs) => new Promise((done) => {
          const d = []; const start = performance.now(); let last = start; const end = start + secs * 1000;
          // performance.now(), not the callback's frame time (which can lag
          // the clock and under-count a long frame).
          const f = () => {
            const t = performance.now();
            if (last !== null) d.push(t - last);
            last = t;
            if (t < end) requestAnimationFrame(f);
            else {
              const stats = (d) => {
                const s = [...d].sort((a, b) => a - b);
                const q = (p) => s[Math.min(s.length - 1, Math.floor(p * s.length))];
                return { frames: d.length, meanMs: d.reduce((a, b) => a + b, 0) / d.length, p50Ms: q(0.5), p95Ms: q(0.95), p99Ms: q(0.99), maxMs: s[s.length - 1] };
              };
              // Frames over 250 ms (stalls), by when they ended (ms after the
              // window opened); the stats again without them.
              const hitches = []; let at = 0;
              for (const x of d) { at += x; if (x > 250) hitches.push({ atMs: Math.round(at), ms: Math.round(x) }); }
              done({ wallMs: performance.now() - start, ...stats(d), hitches, steady: stats(d.filter(x => x <= 250)) });
            }
          };
          requestAnimationFrame(f);
        }), secs);
        const s2 = await st();
        // From the first tick on (the whole record, not the window): each
        // stall over 250 ms with when it began and its full length, and the
        // longest frame from the first responsive frame on.
        res.fromFirstTick = await pg.evaluate((resp) => {
          const f = window.__frames, i0 = f.findIndex(x => x[1] > 0);
          const stalls = []; let maxAfter = 0, after = 0;
          for (let j = Math.max(i0, 0) + 1; j < f.length; j++) {
            const d = f[j][0] - f[j - 1][0];
            if (d > 250) stalls.push({ fromTickMs: Math.round(f[j - 1][0] - f[i0][0]), ms: Math.round(d) });
            if (resp !== null && f[j - 1][0] >= resp) { maxAfter = Math.max(maxAfter, d); after++; }
          }
          return { firstTickMs: i0 >= 0 ? Math.round(f[i0][0]) : null, stalls, framesAfterResponsive: after,
            maxFrameAfterResponsiveMs: Math.round(maxAfter * 10) / 10 };
        }, res.firstResponsiveMs ?? null);
        res.gameFrames = s2 && s1 && { frames: s2.frame - s1.frame, ticks: s2.tick - s1.tick };
        // What was fetched after the first ride frame (prefetch), and long tasks.
        res.after = await pg.evaluate((t) => performance.getEntriesByType('resource').filter(e => e.startTime > t)
          .map(e => ({ n: e.name.split('/').pop().slice(0, 24), start: Math.round(e.startTime), end: Math.round(e.responseEnd), dec: e.decodedBodySize })), res.marks.firstTick);
        res.page = await pg.evaluate(() => ({ visibility: document.visibilityState, focus: document.hasFocus() }));
        if (pipes) {
          const p = await pg.evaluate(() => window.__pipes);
          fs.mkdirSync(out + '/wgsl', { recursive: true });
          for (const [k, code] of Object.entries(p.src)) fs.writeFileSync(out + '/wgsl/' + k + '.wgsl', code);
          delete p.src;
          p.firstTick = res.fromFirstTick && res.fromFirstTick.firstTickMs;
          p.firstResponsive = res.firstResponsiveMs ?? null;
          fs.writeFileSync(pipes, JSON.stringify(p, null, 1));
        }
        res.ticksOn = s2 && s2.tick - ride.tick;
        res.canvas = await pg.evaluate(() => { const c = document.getElementById('bevy'); return [c.width, c.height]; });
        await pg.screenshot({ path: out + '/budget-1080p.png' });
      }
    } else if (mode === 'message') {
      // A start that cannot be had: the page's text once it stops (60 s at most).
      await pg.goto(url);
      const end = Date.now() + 60000;
      while (Date.now() < end && !(await pg.evaluate(() => document.getElementById('boot').classList.contains('stopped'))))
        await pg.waitForTimeout(200);
      res.message = await bootText();
      await pg.screenshot({ path: out + '/message.png' });
    } else if (mode === 'prime') {
      const t0 = Date.now();
      await pg.goto(url);
      const ride = await wait(async () => { const s = await st(); return s && s.tick > 0 ? s : null; }, 600000);
      res.firstRideMs = ride ? Date.now() - t0 : null;
      await pg.waitForTimeout(2000);
      await pg.screenshot({ path: out + '/prime.png' });
    } else if (mode === 'guide') {
      // The controls guide, one screenshot each: the hint (first ride
      // frames), the collapsed pill, the card with keys only, the card once
      // a pad has been seen (a faked one: navigator.getGamepads answers with
      // a standard pad after window.__pad is set).
      await pg.addInitScript(() => {
        const pad = { id: 'Fake pad (STANDARD GAMEPAD)', index: 0, connected: true, mapping: 'standard', timestamp: 1,
          axes: [0, 0, 0, 0], buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })) };
        const orig = navigator.getGamepads ? navigator.getGamepads.bind(navigator) : () => [];
        navigator.getGamepads = () => (window.__pad ? [pad, null, null, null] : orig());
      });
      const tag = arg('tag', size.width + 'x' + size.height);
      await pg.goto(url);
      const ride = await wait(async () => { const s = await st(); return s && s.tick > 0 ? s : null; }, 600000);
      res.firstRideMs = ride ? 1 : null;
      await pg.waitForTimeout(1500);
      await pg.screenshot({ path: out + '/hint-' + tag + '.png' });
      await pg.waitForTimeout(6000);
      await pg.screenshot({ path: out + '/collapsed-' + tag + '.png' });
      await pg.keyboard.press('KeyH');
      await pg.waitForTimeout(800);
      await pg.screenshot({ path: out + '/keys-' + tag + '.png' });
      await pg.evaluate(() => { window.__pad = true; window.dispatchEvent(new Event('gamepadconnected')); });
      await pg.waitForTimeout(1500);
      await pg.screenshot({ path: out + '/pad-' + tag + '.png' });
    } else if (mode === 'nowebgpu') {
      await pg.goto(url);
      await pg.waitForTimeout(3000);
      res.navigatorGpu = await pg.evaluate(() => !!navigator.gpu);
      res.message = await bootText();
      res.wasmFetched = await pg.evaluate(() => performance.getEntriesByType('resource').some(e => e.name.endsWith('.wasm')));
      await pg.screenshot({ path: out + '/nowebgpu.png' });
    }
  } catch (e) {
    res.error = String(e);
  }
  res.final = await bootText().catch(() => null);
  res.errors = [...bad, ...logs.filter(l => /^error|PAGEERROR|ERROR|WGSLMSG error/.test(l) && !/Failed to load resource/.test(l))].slice(0, 20);
  res.log = logs.filter(l => /replay:/.test(l)).slice(0, 20);
  // The whole console, for a run that went wrong.
  fs.writeFileSync(out + '/console-' + mode + '.txt', logs.join('\n') + '\n');
  console.log(JSON.stringify(res, null, 1));
  await (br || ctx).close();
  process.exit(0);
}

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
