<script lang="ts">
  import { untrack, onDestroy } from "svelte";
  import {
    ArrowRight,
    ArrowLeftRight,
    Check,
    ChevronLeft,
    Download,
    FileText,
    FileSpreadsheet,
    FolderPlus,
    History,
    MapPin,
    Plus,
    Printer,
    ScanLine,
    UserPlus,
    Users,
    X,
  } from "@lucide/svelte";
  import {
    api,
    date,
    profiles,
    roles,
    fields,
    states,
    statuses,
    saveAs,
    csv,
    outcomes,
    money,
    type Row,
  } from "./lib";
  let {
    me,
    view,
    summary,
    profile,
    can,
    navigate,
    write,
    open,
    report,
    notify,
    download,
    change,
    shared,
  } = $props();
  let log = $state<Row[]>([]),
    imports = $state<Row>({ batches: [], files: [] }),
    users = $state<Row[]>([]),
    transfers = $state<Row[]>([]),
    audits = $state<Row[]>([]),
    checks = $state<Row[]>([]);
  let path = $state(""),
    audit = $state(""),
    diff = $state(false),
    scan = $state(""),
    extra = $state(""),
    note = $state(""),
    cam = $state(false),
    video = $state<HTMLVideoElement>(),
    scanner: any;
  let settings = $state<Row>({ details: {} }),
    filters = $state<Row>({}),
    columns = $state<string[]>([]),
    template = $state(""),
    tmpls = $state<Row>({}),
    loading = $state(false),
    amount = $state(100),
    tab = $state("");
  let current = $derived(audits.find((a) => a.id == audit));
  const changed = (x: Row) =>
    x.current_version && x.snapshot.version != x.current_version;
  const problem = (x: Row) => x.result != "Найдено" || changed(x);
  let shown = $derived(checks.filter((c) => !diff || problem(c)));
  let done = $derived(checks.filter((c) => !!c.result).length);
  let reportType = $state("Ведомость имущества");
  function stop() {
    scanner?.stop();
    cam = false;
  }
  onDestroy(stop);
  async function camera() {
    if (cam) {
      stop();
      return;
    }
    try {
      cam = true;
      const { BrowserMultiFormatReader } = await import("@zxing/browser");
      if (!cam) return;
      scanner = await new BrowserMultiFormatReader().decodeFromVideoDevice(
        undefined,
        video,
        (r) => {
          if (r && cam) {
            scan = r.getText();
            stop();
            found();
          }
        },
      );
    } catch {
      stop();
      report(
        Error(
          "Камера недоступна. Проверьте разрешение или подключите USB-сканер.",
        ),
      );
    }
  }
  function found() {
    const x = checks.find(
      (c) =>
        [c.asset, c.snapshot.number, c.snapshot.serial].includes(scan.trim()) &&
        scan.trim(),
    );
    if (!x) {
      report(Error("Код не найден в снимке"));
      return;
    }
    mark(x, "Найдено");
    scan = "";
  }
  async function load() {
    try {
      if (view == "История" || view == "Перемещения" || view == "Обзор")
        log = await api("q/history", {});
      if (view == "История" && can("admin"))
        imports = await api("q/imports", {});
      if (view == "Перемещения") transfers = await api("q/transfers", {});
      if (view == "Настройки" && can("admin")) users = await api("q/users", {});
      if (view == "Инвентаризация") {
        audits = await api("q/audits", {});
        if (audit) checks = await api("q/checks", { id: audit });
      }
    } catch (e) {
      report(e);
    }
  }
  $effect(() => {
    const v = view;
    untrack(() => {
      stop();
      openAct = undefined;
      printing = null;
      audit = path = tab = "";
      amount = 100;
      diff = false;
      settings = JSON.parse(
        JSON.stringify({
          name: me.name,
          profile: me.profile,
          approval: me.approval,
          details: me.details || {},
        }),
      );
      columns = Object.keys(fields);
      tmpls = JSON.parse(
        localStorage.getItem("templates:" + me.user.id) || "{}",
      );
    });
  });
  $effect(() => {
    change;
    view;
    audit;
    untrack(load);
  });
  function mark(x: Row, result: string) {
    write(
      "check",
      { id: audit, asset: x.asset, revision: x.revision, result, note: x.note },
      "Результат сохранён",
    );
  }
  function checkCsv() {
    csv(
      [
        [
          "Название",
          "Номер",
          "Место по учёту",
          "Количество",
          "Результат",
          "Изменено во время проверки",
          "Примечание",
        ],
        ...shown.map((x) => [
          x.snapshot.name,
          x.snapshot.number,
          x.snapshot.path,
          x.snapshot.qty,
          x.result || "Без отметки",
          changed(x) ? "Да" : "",
          x.note,
        ]),
      ],
      "Инвентаризация",
    );
  }
  const movement = (a: Row) =>
    /Перемещение|Получение|Смена ответственного/.test(a.action);
  function act(h: any) {
    openAct = h;
    setTimeout(() => window.print(), 150);
  }
  let printing = $state<any>(),
    openAct = $state<Row>();
  async function printList() {
    try {
      const data = [];
      const opts = {
        ...filters,
        status: reportType == "Списанное имущество" ? "Списано" : "",
      };
      if (!columns.length) throw Error("Выберите столбцы");
      loading = true;
      for (let offset = 0; offset < 3000; offset += 100) {
        const page = await api("q/list", { ...opts, offset, limit: 100 });
        if (page.total > 3000)
          throw Error("Для печати сузьте выборку до 3 000 позиций");
        data.push(...page.rows);
        if (data.length >= page.total) break;
      }
      printing = data;
      setTimeout(() => {
        window.print();
        printing = null;
      }, 150);
    } catch (e) {
      report(e);
    } finally {
      loading = false;
    }
  }
  function templateSave() {
    if (!template.trim()) return;
    tmpls[template] = { columns, filters };
    localStorage.setItem("templates:" + me.user.id, JSON.stringify(tmpls));
    notify("Шаблон сохранён");
  }
  async function openSource(f: any) {
    try {
      saveAs(await api("q/file", { id: f.id }), f.filename);
    } catch (e) {
      report(e);
    }
  }
</script>

<div class="page">
  <div class="row titleline">
    <h1>{view}</h1>
    <div class="grow"></div>
    {#if can("admin")}
      {#if view == "Сотрудники"}<button
          class="primary"
          onclick={() => open("Новый сотрудник")}
          ><UserPlus size={16} />Добавить сотрудника</button
        >
      {:else if view == "Структура"}<button
          onclick={() => open("Новая категория")}>Добавить категорию</button
        ><button
          class="primary"
          onclick={() => open("Новое место", { parent: "" })}
          ><FolderPlus size={16} />Добавить место</button
        >
      {:else if view == "Настройки"}<button
          class="primary"
          onclick={() =>
            open("Новая учётная запись", {
              role: "viewer",
              scope: "",
              extra: [],
            })}><UserPlus size={16} />Создать учётную запись</button
        >{/if}
    {/if}
  </div>
  {#if view == "Обзор"}
    <div class="facts row">
      <div>Позиций <b>{summary.total}</b></div>
      <div>Мест <b>{me.places.length}</b></div>
      <div>Сотрудников <b>{me.people.length}</b></div>
      <div>Стоимость <b>{money((summary.cost || 0) / 100)}</b></div>
    </div>
    <h2>Последние операции</h2>
  {/if}
  {#if view == "Структура"}
    <p class="subtle">Рекомендуемые уровни · {profile[0]}</p>
    <table>
      <thead
        ><tr><th>Место</th><th>Тип</th><th>Полный путь</th><th></th></tr></thead
      ><tbody>
        {#each me.places as p}<tr
            ><td><b>{p.name}</b></td><td>{p.kind}</td><td>{p.path}</td><td
              ><button onclick={() => navigate("Имущество", p.path)}
                >Открыть<ArrowRight size={15} /></button
              ></td
            ></tr
          >{:else}<tr
            ><td colspan="4"
              >Добавьте первое помещение или импортируйте ведомость.</td
            ></tr
          >{/each}
      </tbody>
    </table>
    <h2>Категории</h2>
    <p>{me.categories.join(" · ") || "Категорий пока нет"}</p>
  {:else if view == "Сотрудники"}
    <p class="subtle">
      Ответственного можно назначить без учётной записи. Доступ к базе
      настраивается в разделе «Настройки».
    </p>
    {#each me.people as name}<div class="listrow">
        <Users size={17} /><b>{name}</b>
        <div class="grow"></div>
        {#if can("report")}<button
            onclick={() => download("xlsx", { owner: name })}
            ><Download size={14} />Ведомость</button
          >{/if}
      </div>{:else}<p>Справочник пока пуст.</p>{/each}
  {:else if view == "Настройки"}
    {#if can("admin")}
      <div class="grid2 settings">
        <label>Организация<input bind:value={settings.name} /></label><label
          >Профиль<select bind:value={settings.profile}
            >{#each Object.keys(profiles) as s}<option>{s}</option
              >{/each}</select
          ></label
        >
        <label>Реквизиты<input bind:value={settings.details.info} /></label
        ><label
          >Должность и ФИО подписанта<input
            bind:value={settings.details.sign}
          /></label
        >
        <label class="row"
          ><input
            type="checkbox"
            bind:checked={settings.approval}
          />Согласовывать перемещения</label
        ><button onclick={() => write("settings", settings)}
          >Сохранить настройки</button
        >
      </div>
      <h2>Доступ к базе</h2>
      <table>
        <thead
          ><tr><th>Логин</th><th>Роль</th><th>Область доступа</th><th></th></tr
          ></thead
        ><tbody>
          {#each users as u}<tr
              ><td>{u.login}</td><td>{roles[u.role]}</td><td
                >{u.path || "Вся организация"}</td
              ><td
                >{#if u.id != me.user.id}<button
                    onclick={() => write("disable", { id: u.id })}
                    >{u.enabled == "1"
                      ? "Заблокировать"
                      : "Разблокировать"}</button
                  >{:else}Вы{/if}</td
              ></tr
            >{/each}</tbody
        >
      </table>
    {:else}<h2>{me.name}</h2>
      <p>{roles[me.user.role]} · {me.user.scope || "Вся организация"}</p>{/if}
    {#if can("admin") && !shared}<h2>Резервная копия</h2>
      <p>
        Содержит имущество, документы и учётные записи. Храните файл в
        защищённом месте.
      </p>
      <button
        onclick={async () => {
          try {
            saveAs(
              await api("q/backup", {}),
              "Inventra-" + new Date().toISOString().slice(0, 10) + ".db",
            );
          } catch (e) {
            report(e);
          }
        }}><Download size={16} />Сохранить копию SQLite</button
      >{/if}
    <h2>Подключение</h2>
    <p>{location.origin}</p>
    <h2>Клавиши</h2>
    <p>
      Ctrl K — поиск · Ctrl I — импорт · Ctrl V — вставка таблицы · Insert —
      новая карточка · Esc — закрыть
    </p>
  {:else if view == "Отчёты"}
    <div class="stack report">
      <label
        >Вид отчёта<select
          bind:value={reportType}
          onchange={() => (filters = {})}
          ><option>Ведомость имущества</option><option
            >Техническое состояние</option
          ><option>Списанное имущество</option></select
        ></label
      >
      <div class="grid2">
        <label
          >Подразделение<select bind:value={filters.path}
            ><option value="">Все доступные места</option
            >{#each me.places as p}<option>{p.path}</option>{/each}</select
          ></label
        >
        <label
          >Ответственный<select bind:value={filters.owner}
            ><option value="">Все сотрудники</option
            >{#each me.people as p}<option>{p}</option>{/each}</select
          ></label
        >
      </div>
      {#if reportType == "Техническое состояние"}<label
          >Состояние<select bind:value={filters.state}
            ><option value="">Все</option>{#each states as p}<option>{p}</option
              >{/each}</select
          ></label
        >{/if}
      <h3>Столбцы</h3>
      <div class="grid3">
        {#each Object.keys(fields) as k}<label class="row"
            ><input type="checkbox" value={k} bind:group={columns} />{fields[
              k
            ]}</label
          >{/each}
      </div>
      <div class="row">
        <input placeholder="Название шаблона" bind:value={template} /><button
          disabled={!template.trim()}
          onclick={templateSave}>Сохранить шаблон</button
        >
      </div>
      {#each Object.keys(tmpls) as t}<button
          onclick={() => {
            columns = tmpls[t].columns;
            filters = tmpls[t].filters;
            template = t;
          }}>{t}</button
        >{/each}
      <div class="row">
        {#each ["xlsx", "csv"] as type}<button
            class={{ primary: type == "xlsx" }}
            onclick={() =>
              download(type, {
                ...filters,
                columns,
                status: reportType == "Списанное имущество" ? "Списано" : "",
              })}
            ><Download size={16} />{type == "xlsx"
              ? "Скачать Excel"
              : "CSV"}</button
          >{/each}<button disabled={loading} onclick={printList}
          ><Printer size={16} />{loading
            ? "Подготовка…"
            : "Печать / PDF"}</button
        >
      </div>
    </div>
    {#if printing}<section class="act">
        <h1>{reportType}</h1>
        <p>
          {me.name} · {me.details?.info || ""} · {new Date().toLocaleDateString(
            "ru-RU",
          )}
        </p>
        <table>
          <thead
            ><tr
              >{#each columns as k}<th>{fields[k]}</th>{/each}</tr
            ></thead
          ><tbody
            >{#each printing as x}<tr
                >{#each columns as k}<td>{x[k] ?? ""}</td>{/each}</tr
              >{/each}</tbody
          >
        </table>
        <p>{me.details?.sign || ""} __________________</p>
      </section>{/if}
  {:else if view == "Инвентаризация"}
    {#if !current}
      <div class="row controls">
        <select bind:value={path}
          ><option value="">Вся доступная организация</option
          >{#each me.places as p}<option>{p.path}</option>{/each}</select
        >
        <button
          class="primary"
          onclick={async () => {
            const a = await write("start", { path }, "Снимок создан");
            if (a) audit = a.id;
          }}><Plus size={16} />Начать проверку</button
        >
      </div>
      {#each audits as a}<div class="listrow">
          <div>
            <b>{a.path || me.name}</b><small
              >{date(a.started)} · {a.login}</small
            >
          </div>
          <div class="grow"></div>
          <span class="badge">{a.closed ? "Завершена" : "В работе"}</span
          ><button
            onclick={() => {
              audit = a.id;
              diff = !!a.closed;
            }}>Открыть</button
          >
        </div>{:else}<p>
          Запустите проверку, чтобы зафиксировать состав имущества. Итоги не
          меняют остатки.
        </p>{/each}
    {:else}
      <div class="row controls">
        <button
          onclick={() => {
            audit = "";
            stop();
          }}><ChevronLeft size={16} /></button
        ><b>{current.path || me.name}</b><span
          >Проверено {done} из {checks.length}</span
        >
        <div class="grow"></div>
        <label class="row"
          ><input type="checkbox" bind:checked={diff} />Расхождения</label
        >
        <button onclick={checkCsv}>CSV</button>
        {#if !current.closed}<button
            onclick={() =>
              open("Завершить проверку", {
                id: audit,
                remaining: checks.length - done,
              })}>Завершить</button
          >{/if}
      </div>
      {#if !current.closed}
        <div class="row controls">
          <input
            placeholder="Сканируйте QR или введите номер"
            bind:value={scan}
            onkeydown={(e) => {
              if (e.key == "Enter") found();
            }}
          /><button onclick={found}>Найдено</button><button onclick={camera}
            ><ScanLine size={16} />{cam ? "Остановить" : "Камера"}</button
          >
        </div>
        {#if cam}<video muted autoplay playsinline bind:this={video}
          ></video>{/if}
        <details>
          <summary>Добавить неучтённое имущество</summary>
          <div class="row">
            <input placeholder="Наименование" bind:value={extra} /><input
              placeholder="Примечание"
              bind:value={note}
            /><button
              onclick={async () => {
                if (await write("extra", { id: audit, name: extra, note })) {
                  extra = note = "";
                }
              }}>Добавить</button
            >
          </div>
        </details>{/if}
      <table>
        <thead
          ><tr
            ><th>Позиция</th><th>Количество</th><th>Результат</th><th
              >Примечание</th
            ></tr
          ></thead
        ><tbody>
          {#each shown.slice(0, amount) as x}<tr
              ><td
                >{x.snapshot.name}<small
                  >{x.snapshot.number} · {x.snapshot.path}</small
                >{#if changed(x)}<span class="warn">Карточка изменилась</span
                  >{/if}</td
              ><td>{x.snapshot.qty || "—"}</td>
              {#if current.closed || x.result == "Не учтено"}<td
                  >{x.result || "Не проверено"}</td
                ><td>{x.note}</td>
              {:else}<td
                  ><select
                    value={x.result}
                    onchange={(e) => mark(x, e.currentTarget.value)}
                    ><option value="">Без отметки</option
                    >{#each outcomes as o}<option>{o}</option>{/each}</select
                  ></td
                ><td
                  ><input
                    placeholder="При необходимости"
                    bind:value={x.note}
                    onchange={() => mark(x, x.result)}
                  /></td
                >{/if}</tr
            >
          {/each}</tbody
        >
      </table>
      {#if shown.length > amount}<button onclick={() => (amount += 100)}
          >Ещё</button
        >{/if}
    {/if}
  {/if}
  {#if view == "История" && can("admin")}
    <h2>Пакеты импорта</h2>
    {#each imports.batches as b}<div class="listrow">
        <div><b>{b.n} поз. · {b.login}</b><small>{date(b.created)}</small></div>
        <div class="grow">
          {#each imports.files.filter((f: Row) => f.batch == b.id) as f}<button
              class="ghost"
              onclick={() => openSource(f)}
              ><Download size={14} />{f.filename}</button
            >{/each}
        </div>
        {#if b.undone == "0"}<button onclick={() => open("Откат импорта", b)}
            >Откатить</button
          >{:else}Отменён{/if}
      </div>{:else}<p>Импортов пока нет</p>{/each}
    <h2>Журнал действий</h2>
  {/if}
  {#if view == "Перемещения"}
    <h2>Заявки</h2>
    {#each transfers as r}
      <div class="listrow">
        <div>
          <b
            >{r.payload.items.map((a: Row) => a.name).join(", ")} → {r.payload
              .path}</b
          ><small
            >{date(r.created)} · {r.login} · {r.payload.reason || ""}
            {r.payload.assign ? " · МОЛ " + r.payload.owner : ""}</small
          >
        </div>
        <div class="grow"></div>
        <span>{r.status}</span>
        {#if r.author == me.user.id && ["Черновик", "Ожидает"].includes(r.status)}
          {#if r.status == "Черновик"}<button
              onclick={() => write("decision", { id: r.id, status: "Ожидает" })}
              >Отправить</button
            >{/if}<button
            onclick={() => write("decision", { id: r.id, status: "Отменена" })}
            >Отменить</button
          >
        {:else if can("approve") && r.status == "Ожидает"}<button
            onclick={() => write("decision", { id: r.id, status: "Отклонена" })}
            >Отклонить</button
          ><button
            onclick={() =>
              write("decision", { id: r.id, status: "Подтверждена" })}
            >Подтвердить</button
          >{/if}
      </div>
    {:else}<p class="subtle">Нет доступных заявок</p>{/each}
    <div class="row">
      <h2>История перемещений</h2>
      <div class="grow"></div>
      {#if can("report")}<button
          onclick={() =>
            csv(
              [
                ["Дата", "Автор", "Позиция", "Откуда", "Куда", "МОЛ"],
                ...log
                  .filter(movement)
                  .map((h) => [
                    date(h.at),
                    h.login,
                    h.new_data?.name,
                    h.old_data?.path,
                    h.new_data?.path,
                    h.new_data?.owner,
                  ]),
              ],
              "Перемещения",
            )}>Скачать CSV</button
        >{/if}
    </div>
  {/if}
  {#if ["Обзор", "История", "Перемещения"].includes(view)}
    {#each log
      .filter((h) => view != "Перемещения" || movement(h))
      .slice(0, view == "Обзор" ? 10 : 500) as h}
      <div class="listrow">
        <History size={16} />
        <div><b>{h.action}</b><small>{date(h.at)} · {h.login}</small></div>
        <div class="grow">
          {h.new_data?.name || h.old_data?.name || h.new_data?.login || ""}
          <small
            >{h.old_data?.path || ""}
            {h.old_data && h.new_data ? " → " : ""}{h.new_data?.path || ""}
            {h.reason}</small
          >
        </div>
        {#if h.asset}<details>
            <summary>Изменения</summary
            >{#each Object.keys(fields) as k}{#if h.old_data?.[k] != h.new_data?.[k]}<p
                >
                  {fields[k]} · {h.old_data?.[k] || "—"} → {h.new_data?.[k] ||
                    "—"}
                </p>{/if}{/each}
          </details>{/if}
        {#if movement(h) && can("report")}<button onclick={() => act(h)}
            ><Printer size={16} />Акт</button
          >{/if}
      </div>{:else}<p>Нет операций для отображения</p>{/each}
  {/if}
  {#if openAct}<section class="act">
      <h1>Акт приёма-передачи</h1>
      <p>{me.name} · {me.details?.info || ""}</p>
      <p>{date(openAct.at)} · {openAct.login}</p>
      <h2>{openAct.new_data?.name} № {openAct.new_data?.number}</h2>
      <p>Отправитель · {openAct.old_data?.path} · {openAct.old_data?.owner}</p>
      <p>Получатель · {openAct.new_data?.path} · {openAct.new_data?.owner}</p>
      <p>Основание · {openAct.reason}</p>
      <p>Сдал _____________________ Принял _____________________</p>
      <p>{me.details?.sign || ""}</p>
    </section>{/if}
</div>
