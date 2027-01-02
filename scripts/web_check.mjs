// Открывает собранную веб-версию в Chromium без окна и проверяет её: пульт рисуется, клавиши, мышь и касания
// работают, партия переживает перезагрузку, вторая вкладка забирает игру у первой.
//
//   scripts/web.sh && node scripts/web_check.mjs [--shots каталог]
//
// Нужен playwright: берётся из node_modules рядом или из каталога в PLAYWRIGHT
// (например, PLAYWRIGHT=~/projects/hebrew-dictionary). С --shots складывает туда снимки экрана.
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { extname, join, resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const site = join(root, 'target/web');
const require = createRequire(join(resolve(process.env.PLAYWRIGHT ?? root), 'package.json'));
const { chromium } = require('playwright');
const shots = process.argv.includes('--shots') ? process.argv[process.argv.indexOf('--shots') + 1] : null;

const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.svg': 'image/svg+xml' };
const server = createServer(async (request, response) => {
  const name = new URL(request.url, 'http://localhost').pathname.replace(/\/$/, '/index.html');
  try {
    const body = await readFile(join(site, name));
    response.writeHead(200, { 'content-type': types[extname(name)] ?? 'text/plain' }).end(body);
  } catch {
    response.writeHead(404).end();
  }
});
await new Promise((done) => server.listen(0, '127.0.0.1', done));
const address = `http://127.0.0.1:${server.address().port}/`;

const browser = await chromium.launch();
const problems = [];
const check = (name, good) => {
  console.log(`${good ? 'да ' : 'НЕТ'} ${name}`);
  if (!good) problems.push(name);
};

async function open(context) {
  const page = await context.newPage();
  page.on('pageerror', (error) => problems.push(`ошибка на странице: ${error}`));
  page.on('console', (message) => {
    if (message.type() === 'error') problems.push(`ошибка в консоли: ${message.text()}`);
  });
  await page.goto(address);
  await page.waitForFunction(() => document.getElementById('message').hidden);
  await page.waitForTimeout(300);
  return page;
}
const shot = async (page, name) => {
  if (shots) await page.screenshot({ path: join(shots, `${name}.png`) });
};
/** Холст без шума: одинаковые картинки – одинаковые строки. */
const picture = (page) => page.evaluate(() => document.getElementById('screen').toDataURL());
/** Партия, какой она записалась. Уход со страницы её сохраняет. */
const saved = async (page) => {
  await page.evaluate(() => window.dispatchEvent(new Event('pagehide')));
  return JSON.parse(await page.evaluate(() => localStorage.getItem('asteroid-harvest:save')));
};

// --- Компьютер: клавиши и мышь ---
const desk = await browser.newContext({ viewport: { width: 1280, height: 720 } });
const page = await open(desk);
const before = await picture(page);
await shot(page, 'desk');
await page.keyboard.press('KeyS');
await page.waitForTimeout(150);
check('меню открывается клавишей', (await picture(page)) !== before);
await shot(page, 'menu');
await page.keyboard.press('Escape');
await page.keyboard.press('Digit5');
await page.waitForTimeout(3000);
const time = (await saved(page)).game.world.time;
check(`время идёт, ×3600 за 3 с – ${time} с мира`, time > 7000 && time < 14_000);
await page.keyboard.press('Digit1');
// Playwright русских клавиш не знает, поэтому событие своё.
await page.evaluate(() => window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ы' })));
await page.waitForTimeout(150);
const menu = await picture(page);
await page.mouse.move(640, 360);
await page.waitForTimeout(150);
await page.mouse.click(3, 300);
await page.waitForTimeout(150);
check('русская раскладка открывает меню, щелчок мимо закрывает', (await picture(page)) !== menu);
await page.reload();
await page.waitForFunction(() => document.getElementById('message').hidden);
const resumed = (await saved(page)).game.world.time;
check('после перезагрузки партия та же', resumed >= time && resumed < time + 60);

const second = await open(desk);
await page.waitForFunction(() => !document.getElementById('message').hidden);
check('вторая вкладка забирает игру у первой', (await page.textContent('#message')).includes('другой вкладке'));
await second.keyboard.press('KeyQ');
await second.waitForTimeout(150);
await shot(second, 'quit');
await desk.close();

// --- Телефон лёжа: касания ---
const size = { width: 844, height: 340 };
const phone = await browser.newContext({ viewport: size, deviceScaleFactor: 3, hasTouch: true, isMobile: true });
const touch = await open(phone);
await shot(touch, 'phone');
const calm = await picture(touch);
// Касание подсказки «S корабли» в нижней строке.
await touch.touchscreen.tap(14, size.height - 6);
await touch.waitForTimeout(200);
check('на телефоне меню открывается касанием', (await picture(touch)) !== calm);
await shot(touch, 'phone-menu');
await phone.close();

const narrow = await browser.newContext({ viewport: { width: 390, height: 760 }, deviceScaleFactor: 3, isMobile: true });
const upright = await open(narrow);
check('стоя телефон просит повернуть', await upright.isVisible('#turn'));
await shot(upright, 'phone-upright');

await browser.close();
server.close();
if (problems.length > 0) {
  console.error(`\nПлохо:\n${problems.join('\n')}`);
  process.exit(1);
}
