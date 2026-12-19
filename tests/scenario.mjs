import { start, fixture, sleep } from "./server.mjs";
import { readFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";
const server = await start(),
  { base, code } = server;
const password = crypto.randomUUID();
const call = async (path, data, t, expected = 200) => {
  const form = data instanceof FormData;
  const r = await fetch(base + "/api/" + path, {
    method: "POST",
    body: form
      ? data
      : JSON.stringify({
          ...data,
          requestId: data?.requestId || crypto.randomUUID(),
        }),
    headers: {
      Authorization: "Bearer " + t,
      ...(form ? {} : { "Content-Type": "application/json" }),
    },
  });
  const body = r.headers.get("content-type")?.includes("application/json")
    ? await r.json()
    : Buffer.from(await r.arrayBuffer());
  assert.equal(
    r.status,
    expected,
    path + " " + JSON.stringify(body).slice(0, 500),
  );
  return body;
};
try {
  const config = await (await fetch(base + "/api/config")).json();
  const login = async (login, extra = {}) =>
    (await call("login", { login, password, ...extra })).token;
  assert(!config.organization, "Tests require a clean database");
  const admin = await login("admin", {
    organization: "Колледж связи",
    profile: "Колледж",
    code,
  });
  const api = (op, data = {}, expected = 200) =>
    call(op, data, admin, expected);
  console.log("organization", (await api("q/meta")).name);
  const upload = async (...ids) => {
    let data = new FormData();
    for (let i of ids) {
      let p = fixture(i);
      data.append("file", new Blob([readFileSync(p)]), basename(p));
    }
    return api("upload", data);
  };
  const data = await upload(1, 2, 3, 5);
  const a = "Корпус №1 / Кабинет 33",
    b = "Корпус №1 / Кабинет 35";
  console.log("preview", data.items.length, data.items[2], data.items[12]);
  assert.equal(data.items.length, 18);
  assert.equal(data.items[2].data.number, "000233");
  assert.equal(data.items[2].data.path, a);
  assert.equal(data.items[12].data.path, b);
  assert.equal(data.items[14].data.path, "Корпус №2 / Кабинет 33");
  const remap = await api("q/analyze", {
    preview: data.preview,
    tables: data.tables,
  });
  assert.equal(remap.items.length, data.items.length);
  const batch = await api("do/commit", data);
  assert.equal(batch.count, 18);
  const find = async (q) => (await api("q/list", { q })).rows[0];
  const cam = await find("000233");
  assert.equal(cam.path, a);
  const repeated = await upload(1);
  assert(repeated.tables[0].learned);
  assert(repeated.items.every((x) => x.mode == "skip"));
  console.log("repeat and separate buildings OK");
  const update = await upload(1);
  update.items[1].mode = "update";
  update.items[1].data.note = "Проверка";
  const updated = await api("do/commit", update);
  assert.equal((await find("000232")).note, "Проверка");
  await api("do/undo", { id: updated.id });
  assert(!(await find("000232")).note);
  const tests = await upload(4, 6, 7, 8, 9, 10, 11);
  console.log(
    tests.tables.map((t) => [
      t.filename.split(" ")[0],
      t.fields.join(","),
      t.path,
    ]),
  );
  assert.equal(tests.tables.length, 8);
  assert(tests.items.some((s) => s.issues.includes("Повтор в пакете")));
  assert(
    tests.items.some((s) => s.data.serial == "S-51" && s.data.cost == "4800"),
  );
  assert(tests.items.some((s) => s.issues.includes("Количество")));
  assert(tests.items.some((s) => s.issues.includes("Название")));
  assert(tests.items.some((s) => s.issues.includes("Стоимость")));
  const rollback = await upload(4);
  const temp = await api("do/commit", rollback);
  await api("do/undo", { id: temp.id });
  assert.equal((await api("q/list")).total, 18);
  await api("do/user", {
    login: "staff",
    role: "staff",
    password,
    extra: ["move", "assign", "report"],
  });
  await api("do/user", { login: "viewer", role: "viewer", scope: a, password });
  const user = await login("staff"),
    viewer = await login("viewer");
  await call("do/move", { items: [cam], path: b }, viewer, 400);
  await call("q/list", { path: b }, viewer, 400);
  assert.equal((await call("q/list", {}, viewer)).total, 12);
  const channel = new WebSocket(base.replace("http", "ws") + "/api/ws");
  const next = () =>
    new Promise((ok, fail) => {
      const tm = setTimeout(() => fail(Error("WS timeout")), 5000);
      channel.onmessage = (e) => {
        if (e.data != "ping") {
          clearTimeout(tm);
          ok(e.data);
        }
      };
    });
  channel.onopen = () => channel.send(admin);
  assert.equal(await next(), "ready");
  const seen = next();
  const move = {
    items: [cam],
    path: b,
    assign: true,
    owner: "Иванов А. В.",
    requestId: crypto.randomUUID(),
  };
  await call("do/move", move, user);
  assert.equal(await seen, "changed");
  channel.close();
  await call("do/move", move, user);
  assert.equal((await find("000233")).version, 2);
  await api("do/save", { ...cam, note: "устарело" }, 409);
  await api("do/undo", { id: batch.id }, 409);
  const moved = await find("000233");
  assert.equal(moved.id, cam.id);
  assert.equal(moved.path, b);
  assert.equal(moved.owner, move.owner);
  assert.equal((await api("q/history", { id: cam.id })).length, 2);
  console.log(
    "permissions, move, WS, idempotency, conflict, protected undo OK",
  );
  const stock = await find("Бумага");
  await api("do/move", { items: [{ ...stock, qty: 49 }], path: b }, 400);
  await api("do/move", { items: [{ ...stock, qty: 8 }], path: b });
  assert.equal((await api("q/list", { q: "Бумага" })).qty, 48);
  assert.equal((await api("q/list", { path: b, q: "Бумага" })).qty, 8);
  const session = await api("do/start", { path: b });
  const entry = (await api("q/checks", session))[0];
  await api("do/check", { ...entry, id: session.id, result: "Не найдено" });
  await api("do/close", session);
  assert.equal((await api("q/list", { path: b })).total, session.count);
  await api("do/settings", {
    name: "Колледж связи",
    profile: "Колледж",
    approval: true,
    details: {},
  });
  const pending = await call("do/move", { items: [moved], path: a }, user);
  assert.equal((await find("000233")).path, b);
  await api("do/decision", { id: pending.id, status: "Подтверждена" });
  assert.equal((await find("000233")).path, a);
  console.log("inventory, partial movement and approval OK");
  const result = await api("q/export", { format: "xlsx" });
  assert.equal(result[0], 80);
  const file = new FormData();
  file.append("file", new Blob([result]), "export.xlsx");
  const back = await api("upload", file);
  assert.equal(back.items.find((x) => x.data.number == "000233").data.path, a);
  const csv = await api("q/export", { format: "csv" });
  assert(csv.toString().includes("000233"));
  console.log("XLSX roundtrip and CSV OK");
  const pasted = new FormData();
  pasted.append("file",new Blob(["Название\tИнв. №\nКабинет 51\t\nСтул\t1111\nКабинет 52\t\nСтол\t2222"]),"data.tsv");
  const parts=await api("upload",pasted);
  assert.equal(parts.items[1].data.path,"Кабинет 52");
  const d1=await api("do/save",{name:"Шкаф",qty:1,path:b});
  const d2=await api("do/save",{name:"Шкаф-дубль",qty:1,path:b,number:"Z-90"});
  const merged=await api("do/merge",{id:d1.id,version:1,other:d2.id,otherVersion:1,reason:"Повтор ввода"});
  assert.equal(merged.number,"Z-90");
  const issued=await api("do/save",{...merged,status:"Выдано",holder:"Котов",attributes:{"Материал":"Дуб"}});
  const returned=await api("do/save",{...issued,status:"На учёте",holder:""});
  assert.equal(returned.attributes["Материал"],"Дуб");
  assert((await api("q/history",{id:d1.id})).some(row=>row.action=="Возврат"));
  console.log("TSV, merge, attributes and issue/return OK");
  const startTime = Date.now(),
    large = await upload(12);
  assert.equal(large.items.length, 10000);
  console.log("10k preview ms", Date.now() - startTime);
  await server.stop();
  await server.boot();
  assert.equal((await api("q/list")).total, 20);
  console.log("restart OK");
  if (!config.shared) {
    const backup = await api("q/backup");
    const file = join(server.tmp, "test-copy.db");
    writeFileSync(file, backup);
    await server.stop();
    const restored = join(server.tmp, "restored.db");
    execFileSync(server.exe, ["--restore", file, restored], {
      windowsHide: true,
    });
    const { renameSync } = await import("node:fs");
    renameSync(join(server.tmp, "test.db"), join(server.tmp, "original.db"));
    renameSync(restored, join(server.tmp, "test.db"));
    await server.boot();
    await api("q/meta", {}, 401);
    const t = await login("admin");
    assert.equal((await call("q/list", {}, t)).total, 20);
    console.log("SQLite backup/restore OK");
  }
} finally {
  await server.close();
}
