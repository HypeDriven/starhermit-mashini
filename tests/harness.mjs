// Shared browser harness: serves the packaged game on loopback and drives it in Chrome like a player.
import { createServer } from 'node:http';
import { existsSync, readFileSync, statSync, mkdirSync } from 'node:fs';
import { extname, join, normalize, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

export const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
// MASHINI_ROOT serves another packaged copy of the game (e.g. a baseline) instead.
const served = process.env.MASHINI_ROOT ? resolve(root, process.env.MASHINI_ROOT) : root;
const types = { '.html': 'text/html', '.js': 'text/javascript', '.json': 'application/json', '.png': 'image/png',
  '.jpg': 'image/jpeg', '.wasm': 'application/wasm', '.opus': 'audio/ogg', '.wav': 'audio/wav', '.mesh': 'application/octet-stream',
  '.wabc': 'application/octet-stream', '.txt': 'text/plain' };

export function serve() {
  const files = JSON.parse(readFileSync(join(served, 'starhermit-files.json'), 'utf8')).files;
  const server = createServer((req, res) => {
    const name = normalize(decodeURIComponent(new URL(req.url, 'http://x').pathname)).replace(/^\/+/, '') || 'index.html';
    if (name !== 'index.html' && name !== 'starhermit-files.json' && !(name in files)) { res.writeHead(404).end(); return; }
    const file = join(served, name);
    if (!existsSync(file) || !statSync(file).isFile()) { res.writeHead(404).end(); return; }
    res.writeHead(200, { 'content-type': types[extname(file)] ?? 'application/octet-stream' }).end(readFileSync(file));
  });
  return new Promise((ok) => server.listen(0, '127.0.0.1', () => ok({ server, port: server.address().port })));
}

function playwright() {
  for (const base of [root, '/', resolve(root, '..')]) {
    for (const dir of [join(base, 'node_modules'), ...(existsSync(resolve(base, '..')) ? [] : [])]) {
      if (existsSync(join(dir, 'playwright-core'))) return createRequire(join(dir, 'x.js'))('playwright-core');
    }
  }
  return createRequire(import.meta.url)('playwright-core');
}

export async function launch() {
  const { chromium } = playwright();
  let close = async () => {};
  let browser;
  const tool = [join(process.env.HOME ?? '', 'games/tools/gpu-chrome.mjs'), '/home/albert/games/tools/gpu-chrome.mjs'].find(existsSync);
  if (process.env.MASHINI_LAUNCH === 'swiftshader') {
    // WebGL 2 on SwiftShader (headless software rendering that screenshots reliably).
    browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, args: ['--no-sandbox', '--disable-dev-shm-usage', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', ...(process.env.CHROME_EXTRA_ARGS ? JSON.parse(process.env.CHROME_EXTRA_ARGS) : [])] });
    close = () => browser.close();
  } else if (tool) {
    const { launchChrome } = await import(tool);
    const r = await launchChrome(chromium);
    browser = r.browser; close = r.close;
  } else {
    browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, args: ['--no-sandbox', '--disable-dev-shm-usage', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
    close = () => browser.close();
  }
  return { browser, close };
}

/** Opens the game at a viewport and waits until it draws. Returns a player with tap/hold/key/shot helpers. */
export async function open(browser, port, { width, height, mobile, out, query = process.env.MASHINI_QUERY ?? '' }) {
  mkdirSync(out, { recursive: true });
  const ctx = await browser.newContext({ viewport: { width, height }, hasTouch: mobile, isMobile: mobile, deviceScaleFactor: 1, locale: 'en-US' });
  const page = await ctx.newPage();
  const problems = [];
  const log = [];
  page.on('console', (m) => { log.push(`${m.type()}: ${m.text()}`.slice(0, 300)); if (m.type() === 'error') problems.push(m.text()); });
  page.on('requestfailed', (r) => log.push(`requestfailed: ${r.url()} ${r.failure()?.errorText}`.slice(0, 300)));
  page.on('response', (r) => { if (r.status() >= 400) log.push(`http ${r.status()}: ${r.url()}`.slice(0, 300)); });
  page.on('pageerror', (e) => problems.push(String(e)));
  await page.goto(`http://127.0.0.1:${port}/${query}`);
  let n = 0;
  const player = {
    page, problems, log,
    wait: (ms) => page.waitForTimeout(ms),
    async shot(label = '') { n++; await page.screenshot({ path: join(out, `${String(n).padStart(2, '0')}${label ? '-' + label : ''}.png`), timeout: 120000 }); },
    // Fractions of the viewport, as a finger or cursor would aim at the drawn buttons.
    async tap(fx, fy) {
      const x = fx * width, y = fy * height;
      if (mobile) await page.touchscreen.tap(x, y); else await page.mouse.click(x, y);
    },
    async hold(fx, fy, ms) {
      const x = fx * width, y = fy * height;
      await page.mouse.move(x, y); await page.mouse.down(); await page.waitForTimeout(ms); await page.mouse.up();
    },
    async drag(fx, fy, tx, ty, steps = 12) {
      await page.mouse.move(fx * width, fy * height); await page.mouse.down();
      await page.mouse.move(tx * width, ty * height, { steps }); await page.mouse.up();
    },
    key: (k) => page.keyboard.press(k),
  };
  // The loader marks the engine ready when its status line hides and the canvas is the application;
  // software rendering is slow, so give it long, then wait for a drawn (busy) frame.
  const ready = await page.waitForFunction(() => {
    const status = document.getElementById('starhermit-status');
    const canvas = document.querySelector('canvas');
    return document.documentElement.dataset.starhermit === 'error' || (status && status.hidden && canvas?.getAttribute('role') === 'application');
  }, null, { timeout: 150000 }).then(() => true, () => false);
  const state = await page.evaluate(() => document.documentElement.dataset.starhermit ?? '');
  let size = 0;
  const started = Date.now();
  while (ready && state !== 'error' && Date.now() - started < 120000) {
    await page.waitForTimeout(3000);
    size = (await page.screenshot({ timeout: 120000 })).length;
    if (size > 60000) break;
  }
  // Software-GL canvas capture can stay blank while the engine runs; the real UI is still driven.
  player.blankCapture = ready && state === 'running' && size <= 60000;
  player.started = ready && state !== 'error' && (size > 60000 || player.blankCapture);
  if (!player.started) {
    await player.shot('never-started').catch(() => {});
    console.log(`ready=${ready} state=${state} lastShot=${size}\n` + log.slice(0, 40).join('\n'));
    throw new Error('the game never drew');
  }
  await page.waitForTimeout(1500);
  return player;
}
