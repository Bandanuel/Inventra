import { chromium } from "playwright-core";
import { start, fixture, sleep } from "./server.mjs";
import assert from "node:assert/strict";
import { resolve } from "node:path";
const browser = await chromium.launch({
  executablePath: process.env.BROWSER,
  headless: true,
});
const server = await start(19384);
const { base } = server,
  errors = [];
const page = await browser.newPage({
  viewport: { width: 1440, height: 980 },
  acceptDownloads: true,
});
const password = crypto.randomUUID();
function listen(p) {
  p.setDefaultTimeout(4500);
  p.on("pageerror", (e) => {
    console.error("JS", e);
    errors.push(e);
  });
  p.on("console", (m) => {
    if (m.type() == "error") console.log("console", m.text().slice(0, 180));
  });
}
listen(page);
const snap = async (name, p = page) => {
  if (process.env.SHOTS)
    await p.screenshot({ path: resolve(process.env.SHOTS, name + ".png") });
};
const button = (p, name) =>
  p.getByRole("button", { name, exact: true }).first();
const click = async (name) => button(page, name).click();
const label = (s, p = page) => p.getByLabel(new RegExp("^\\s*" + s.replaceAll(" ","\\s+"))).first();
try {
  await page.goto(base);
  await page.locator(".entry form").waitFor();
  await snap("start");
  await label("Название организации").fill("Колледж связи");
  await label("Профиль").selectOption("Колледж");
  await label("Логин администратора").fill("admin");
  await label("Пароль").fill(password);
  if (await label("Код первого запуска").count())
    await label("Код первого запуска").fill(server.code);
  await click("Создать организацию");
  await page.locator(".empty").waitFor();
  await snap("empty");
  await page
    .locator("input[type=file]")
    .first()
    .setInputFiles([fixture(1), fixture(2)]);
  await page.locator(".review table").waitFor();
  await snap("import");
  await click("Записать 14");
  await page.locator(".data tbody tr").first().waitFor();
  console.log("import UI OK");
  await click("Кабинет 33");
  await page.getByText("Видеокамера", { exact: true }).first().click();
  await page.locator(".detail .qr").waitFor();
  await page.locator('.toast').waitFor({state:'hidden',timeout:7000});
  await snap("table");
  await page.getByTitle("Сменить тему").click();
  await snap("dark");
  await page.getByTitle("Сменить тему").click();
  await page.locator(".tabs").getByText("История").click();
  await page.locator(".detail article").first().waitFor();
  await page.getByTitle("Настройки", { exact: true }).click();
  await click("Создать учётную запись");
  await label("Логин").fill("manager");
  await label("Пароль").fill(password);
  await label("Роль").selectOption("manager");
  await click("Сохранить");
  await page.getByRole("cell", { name: "manager", exact: true }).waitFor();
  await click("Кабинет 33");
  await page.getByText("Видеокамера", { exact: true }).first().waitFor();
  const p = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  listen(p);
  await p.goto(base);
  await label("Логин", p).fill("manager");
  await label("Пароль", p).fill(password);
  await button(p, "Войти").click();
  await button(p, "Кабинет 33").click();
  await p.getByText("Видеокамера", { exact: true }).first().click();
  await button(p, "Переместить").click();
  await label("Новое местоположение", p).selectOption("Корпус №1 / Кабинет 35");
  await p.locator('.modal input[type=checkbox]').first().check();
  await label("Новый ответственный", p).fill("Иванов А. В.");
  await snap("move", p);
  await p.locator(".modalfoot .primary").click();
  await p.locator(".modal").waitFor({ state: "hidden" });
  await page
    .locator(".data")
    .getByText("Видеокамера", { exact: true })
    .waitFor({ state: "detached" });
  await click("Кабинет 35");
  await page.getByText("Видеокамера", { exact: true }).first().click();
  await page.locator(".detail").getByText("Иванов А. В.").waitFor();
  await page.locator(".tabs").getByText("История").click();
  await page
    .locator(".detail")
    .getByText("Перемещение", { exact: true })
    .waitFor();
  const downloaded = page.waitForEvent("download");
  await click("Экспорт");
  await click("Книга Excel");
  const file = await downloaded;
  assert(!(await file.failure()));
  console.log("two clients, movement and export UI OK");
  await snap("history");
  for (const s of [
    "Обзор",
    "Структура",
    "Инвентаризация",
    "Перемещения",
    "Сотрудники",
    "Отчёты",
    "История",
  ]) {
    await click(s);
    await sleep(150);
    await page.getByRole("heading", { name: s, exact: true }).waitFor();
  }
  await click("Инвентаризация");
  await click("Начать проверку");
  await page.getByPlaceholder("Сканируйте QR или введите номер").fill("000233");
  await click("Найдено");
  await page.getByText("Проверено 1 из 14").waitFor();
  await click("Завершить");
  await page.locator(".modalfoot .primary").click();
  await sleep(500);
  await snap("audit");
  console.log("audit UI OK");
  await click("Кабинет 35");
  await page.getByText("Видеокамера", { exact: true }).first().click();
  await page.context().setOffline(true);
  await click("Переместить");
  await label("Новое местоположение").selectOption("Корпус №1 / Кабинет 33");
  await page.locator(".modalfoot .primary").click();
  await page.getByText("Ожидают 1").waitFor();
  await page.context().setOffline(false);
  await page
    .getByText("Ожидают 1")
    .waitFor({ state: "detached", timeout: 11000 });
  await click("Кабинет 33");
  await page
    .locator(".data")
    .getByText("Видеокамера", { exact: true })
    .waitFor();
  console.log("offline queue replay OK");
  for(const client of [page,p]){
    await button(client,"Кабинет 33").click();
    await client.locator(".data").getByText("Видеокамера",{exact:true}).click();
    await client.locator(".detail").getByTitle("Изменить",{exact:true}).click();
  }
  await label("Комментарий",p).fill("Проверил руководитель");
  await label("Комментарий",page).fill("Параллельное изменение");
  await page.context().setOffline(true);
  await page.locator(".modalfoot .primary").click();
  await page.getByText("Ожидают 1").waitFor();
  await p.locator(".modalfoot .primary").click();
  await p.locator(".modal").waitFor({state:"hidden"});
  await page.context().setOffline(false);
  await page.getByText("Данные изменились").waitFor({timeout:12000});
  await page.locator(".modal").getByText("Проверил руководитель").waitFor();
  await snap("conflict");
  await click("Принять серверную версию");
  await page.locator(".modal").waitFor({state:"hidden"});
  console.log("offline conflict and explicit resolution OK");
  assert.equal(errors.length, 0);
} catch (e) {
  await snap("failure");
  for (const c of browser.contexts()) {
    const p = c.pages()[0];
    console.log((await p.locator("body").innerText()).slice(-500));
    await snap("fail" + browser.contexts().indexOf(c), p);
  }
  throw e;
} finally {
  await browser.close();
  await server.close();
}
