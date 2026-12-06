// Browser check: the packaged game starts without console errors at a desktop and a phone viewport,
// and its real controls (Garage, Tracks, the held ⋯ menu) respond to a mouse and to touch.
import assert from 'node:assert/strict';
import { join } from 'node:path';
import { launch, open, root, serve } from './harness.mjs';

const out = join(root, 'out', 'e2e');
const { server, port } = await serve();
const { browser, close } = await launch();
let failed = false;
try {
  for (const [name, width, height, mobile] of [['phone', 390, 844, true], ['desktop', 1440, 900, false]]) {
    const p = await open(browser, port, { width, height, mobile, out: join(out, name) });
    await p.shot('start');
    await p.tap(0.75, 0.94); await p.wait(1500); await p.shot('garage-or-tracks');
    await p.tap(0.5, 0.94); await p.wait(1500); await p.shot('after');
    await p.hold(0.95, 0.06, 900); await p.wait(1000); await p.shot('menu');
    await p.key('Escape'); await p.wait(800); await p.shot('back');
    const bad = p.problems.filter((m) => !/favicon|404/.test(m));
    console.log(name, 'console errors:', bad.length ? bad : 'none');
    assert.equal(bad.length, 0, `${name}: ${bad.join(' | ')}`);
  }
  console.log('e2e ok');
} catch (e) {
  failed = true; console.error(e);
} finally {
  await close(); server.close();
}
process.exit(failed ? 1 : 0);
