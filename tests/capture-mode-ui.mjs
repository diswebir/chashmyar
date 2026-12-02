/** Browser/mock UI coverage only. No Print Screen, OBS, GPU or Windows calls. */
import { chromium } from 'playwright';
import assert from 'node:assert/strict';
const base = process.env.CHASHMYAR_TEST_URL ?? 'http://127.0.0.1:1420/';
const browser = await chromium.launch({ headless: true, args: ['--no-sandbox'] });
const contexts = [], errors = [];
let checks = 0;
const ok = (v, message) => { assert.ok(v, message); checks++; };
const eq = (v, expected, message) => { assert.equal(v, expected, message); checks++; };
const read = p => p.evaluate(() => JSON.parse(localStorage.getItem('chashmyar.mock.snapshot')));
async function fresh({ seed, screen, cvd, capture, win } = {}) {
  const context = await browser.newContext({ viewport: { width: 1180, height: 1000 } });
  contexts.push(context);
  if (seed) await context.addInitScript(v => localStorage.setItem('chashmyar.mock.snapshot', JSON.stringify(v)), seed);
  const page = await context.newPage();
  page.on('pageerror', e => errors.push(e.message));
  const url = new URL(base);
  for (const [key, value] of Object.entries({ screen, cvd, capture, win })) if (value) url.searchParams.set(key, value);
  await page.goto(url.href, { waitUntil: 'networkidle' });
  return page;
}
const box = p => p.getByTestId('capture-mode');
const mode = p => box(p).getByRole('switch');
const state = p => p.getByTestId('capture-mode-status');
const menu = p => p.getByRole('switch', { name: /پوشش منوهای ویندوز/ });
async function eyeTab(p) {
  await p.locator('nav').getByRole('button', { name: /محافظ چشم/ }).click();
  await box(p).waitFor({ state: 'visible' });
}
async function waitCapture(p, expected) {
  await p.waitForFunction(v => JSON.parse(localStorage.getItem('chashmyar.mock.snapshot') || '{}')?.eye?.captureMode === v, expected);
}
try {
  const initialPage = await fresh();
  await initialPage.waitForFunction(() => localStorage.getItem('chashmyar.mock.snapshot') !== null);
  const initial = await read(initialPage);
  await eyeTab(initialPage);
  eq(await mode(initialPage).getAttribute('aria-checked'), 'false', 'capture mode is initially off');
  eq(await state(initialPage).getAttribute('data-status'), 'off', 'off progress is explicit');
  ok((await state(initialPage).innerText()).includes('ممکن است در عکس'), 'off warns that full-screen effect can be recorded');
  ok((await box(initialPage).innerText()).includes('خودکار تشخیص نمی‌دهد'), 'manual control is explained');
  ok((await box(initialPage).innerText()).includes('شبیه‌سازی'), 'browser preview is not presented as native');

  const seed = structuredClone(initial);
  seed.settings.eye.coverWindowsMenus = true;
  seed.settings.eye.colorVisionProfile = 'deuteranopia';
  seed.settings.eye.colorVisionStrength = 60;
  seed.settings.eye.enabled = true;
  seed.settings.eye.scheduleEnabled = false;
  seed.settings.eye.kelvin = 3200;
  seed.settings.eye.brightness = 70;
  seed.eye.targetKelvin = 3200;
  seed.eye.effectiveBrightness = 70;
  seed.eye.whitelisted = false;
  const p = await fresh({ seed, screen: 'active', cvd: 'active' }); await eyeTab(p);
  eq(await p.getByTestId('system-menu-filter-status').getAttribute('data-status'), 'active', 'menu effect initially simulated active');
  eq(await p.getByTestId('color-vision-status').getAttribute('data-status'), 'active', 'vision effect initially simulated active');
  const before = (await read(p)).settings.eye;
  await mode(p).click(); await waitCapture(p, true);
  eq(await state(p).getAttribute('data-status'), 'released', 'simulated acknowledgements lead to released state');
  ok((await state(p).innerText()).includes('نتیجه تضمین نمی‌شود'), 'release is not a pixel guarantee');
  ok((await state(p).innerText()).includes('آزمایشی'), 'user is asked to check a test capture');
  eq(await p.getByTestId('system-menu-filter-status').getAttribute('data-status'), 'off', 'menu effect suspended');
  ok((await p.getByTestId('system-menu-filter-status').innerText()).includes('حالت ثبت'), 'menu status explains why');
  eq(await p.getByTestId('color-vision-status').getAttribute('data-status'), 'paused', 'vision effect suspended');
  ok((await p.getByTestId('color-vision-status').innerText()).includes('حالت ثبت'), 'vision status does not wrongly blame Color-Safe');
  assert.deepEqual((await read(p)).settings.eye, before, 'turning on capture must not rewrite preferences'); checks++;
  ok((await p.getByTestId('capture-exclusion-status').innerText()).includes('نتیجه ضبط را بررسی کنید'), 'result is explicitly unverified');

  // Changes made while capturing must become the latest preferences without
  // re-enabling the full-screen effect behind the user's back.
  await menu(p).click();
  await p.waitForFunction(() => JSON.parse(localStorage.getItem('chashmyar.mock.snapshot')).settings.eye.coverWindowsMenus === false);
  eq((await read(p)).eye.screenFilterStatus, 'off', 'changing menu option cannot reactivate capture-time effect');
  await menu(p).click();
  await p.waitForFunction(() => JSON.parse(localStorage.getItem('chashmyar.mock.snapshot')).settings.eye.coverWindowsMenus === true);
  eq((await read(p)).eye.screenFilterStatus, 'off', 'reenabling menu option still respects capture override');
  await mode(p).click(); await waitCapture(p, false);
  eq(await state(p).getAttribute('data-status'), 'off', 'turning off returns to ordinary policy');
  eq(await p.getByTestId('system-menu-filter-status').getAttribute('data-status'), 'active', 'latest menu preference becomes active again in mock');
  eq(await p.getByTestId('color-vision-status').getAttribute('data-status'), 'active', 'vision preference returns in mock');
  eq((await read(p)).settings.eye.kelvin, 3200, 'temperature preserved');
  eq((await read(p)).settings.eye.brightness, 70, 'brightness preserved');

  for (const scenario of ['pending', 'error']) {
    const page = await fresh({ seed, screen: 'active', cvd: 'active', capture: scenario });
    await eyeTab(page); await mode(page).click(); await waitCapture(page, true);
    eq(await state(page).getAttribute('data-status'), scenario, `${scenario} remains visible`);
    const message = await state(page).innerText();
    ok(scenario === 'pending' ? message.includes('منتظر بمانید') : message.includes('شروع نکنید'), `${scenario} warns not to record yet`);
    ok(!message.includes('افکت تمام‌صفحه و لایه تیرگی چشم‌یار متوقف شدند'), `${scenario} does not falsely claim release`);
    ok((await box(page).innerText()).includes('را درخواست می‌کند'), `${scenario} describes requested effects rather than assuming success`);
  }
  const releasing = await fresh({ seed, screen: 'releasing' }); await eyeTab(releasing);
  await mode(releasing).click(); await waitCapture(releasing, true);
  eq(await state(releasing).getAttribute('data-status'), 'pending', 'old owned matrix cannot be reported released');

  const during = structuredClone(seed); during.eye.captureMode = true;
  const layer = await fresh({ seed: during, screen: 'active', win: 'dimmer-overlay' });
  const background = await layer.getByTestId('brightness-overlay-layer').evaluate(el => el.style.background);
  ok(/, 0\)$/.test(background), 'mocked dimmer surface is transparent during capture');

  await p.getByRole('button', { name: 'English', exact: true }).click();
  await p.getByRole('switch', { name: /Temporary capture mode/ }).waitFor({ state: 'visible' });
  ok((await box(p).innerText()).includes('not detected automatically'), 'manual caveat is translated');
  await p.getByRole('switch', { name: /Temporary capture mode/ }).click();
  await waitCapture(p, true);
  ok((await state(p).innerText()).includes('result is not guaranteed'), 'capture caveat is translated');
  eq(errors.length, 0, `no uncaught browser errors: ${errors.join('; ')}`);
  console.log(`PASS: ${checks} capture-mode browser/mock checks (not a Windows/OBS test)`);
} finally {
  await Promise.all(contexts.map(c => c.close()));
  await browser.close();
}
