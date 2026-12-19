<script lang="ts">
  import { onMount, tick } from "svelte";
  import {
    Archive,
    ArrowDown,
    ArrowLeftRight,
    ArrowRight,
    ArrowUp,
    Building2,
    Boxes,
    Box,
    Camera,
    Check,
    ChevronDown,
    ChevronRight,
    ChevronsUpDown,
    ChevronLeft,
    ClipboardCheck,
    Columns3,
    Copy,
    Download,
    FileClock,
    FileSpreadsheet,
    FileText,
    Folder,
    FolderOpen,
    History,
    House,
    LayoutDashboard,
    ListFilter,
    LogOut,
    Monitor,
    MoreHorizontal,
    Moon,
    Network,
    PanelRight,
    PenLine,
    Plus,
    Printer,
    QrCode,
    RefreshCw,
    ScanLine,
    Search,
    Settings2,
    Sun,
    Upload,
    Users,
    X,
    Armchair,
    Projector,
    Package,
    Warehouse,
    WifiOff,
    MapPin,
    Layers3,
    CircleAlert,
    FolderPlus,
    CheckCheck,
  } from "@lucide/svelte";
  import Start from "./Start.svelte";
  import Import from "./Import.svelte";
  import Sections from "./Sections.svelte";
  import logo from "./logo.svg";
  import QRCode from "qrcode";
  import {
    api,
    auth,
    token,
    profiles,
    roles,
    fields,
    states,
    statuses,
    money,
    date,
    leaf,
    saveAs,
    dropped,
    uuidFile,
    id,
    type Row,
  } from "./lib";
  let config = $state<any>(),
    problem = $state(""),
    me = $state<Row>(),
    view = $state("Имущество"),
    dark = $state(localStorage.theme == "dark");
  let panel = $state(""),
    form = $state<Row>({}),
    pack = $state<any>(),
    busy = $state(""),
    message = $state(""),
    error = $state(""),
    toast: any;
  let rows = $state<Row[]>([]),
    summary = $state<Row>({}),
    query = $state(""),
    path = $state(""),
    unplaced = $state(false),
    filter = $state<Row>({}),
    page = $state(0),
    sort = $state("name"),
    desc = $state(false),
    popover = $state("");
  let selected = $state<Row[]>([]),
    focus = $state<Row>(),
    history = $state<Row[]>([]),
    files = $state<Row[]>([]),
    qr = $state(""),
    detailTab = $state("Данные"),
    collapsed = $state<string[]>([]),
    moving = $state<Row[]>([]),
    context = $state<Row>(),
    dragging = $state(false),
    change = $state(0);
  let attribute = $state("");
  let online = $state(false),
    queue = $state<any[]>([]),
    conflicting = $state<any>(),
    fresh = $state<any>(),
    disconnected = $state(false);
  let search = $state<HTMLInputElement>(),
    fileinput = $state<HTMLInputElement>(),
    folder = $state<HTMLInputElement>(),
    attached = $state<HTMLInputElement>();
  let columns = $state<string[]>(
      JSON.parse(
        localStorage.columns ||
          '["name","number","category","state","owner","qty","cost"]',
      ),
    ),
    widths = $state<Row>(JSON.parse(localStorage.widths || "{}")),
    pinned = $state(localStorage.pin != "no"),
    saved = $state<Row>({});
  let cache = new Map<string, Row>();
  let limit = 60,
    request = 0,
    ws: WebSocket,
    delay: any,
    seq = 0,
    abort: AbortController,
    heartbeat: any;
  const can = (k: string) => me?.rights.includes(k);
  let parents = $derived(
    new Set<string>(
      (me?.places || []).map((p: Row) =>
        p.path.split(" / ").slice(0, -1).join(" / "),
      ),
    ),
  );
  let tree = $derived(
    me?.places.filter(
      (p: any) => !collapsed.some((c) => p.path.startsWith(c + " / ")),
    ) || [],
  );
  let profile = $derived(
    profiles[me?.profile] || profiles["Универсальная организация"],
  );
  let categories = $derived([
    ...new Set([...(me?.categories || []), ...profile[1].split(", ")]),
  ]);
  let args = $derived({ ...filter, q: query, path, unplaced, sort, desc });
  let nav = $derived([
    ["Обзор", LayoutDashboard],
    ["Имущество", Boxes],
    ["Структура", Network],
    ...(me?.rights.includes("audit")
      ? [["Инвентаризация", ClipboardCheck]]
      : []),
    ["Перемещения", ArrowLeftRight],
    ["Сотрудники", Users],
    ...(me?.rights.includes("report") ? [["Отчёты", FileText]] : []),
    ["История", History],
  ]);
  function icon(a: Row) {
    const n = (a.name + " " + a.category).toLowerCase();
    return /видео|камера|фото/.test(n)
      ? Camera
      : /монитор|компьют|ноутбук|техник/.test(n)
        ? Monitor
        : /стол|шкаф|стул|мебель/.test(n)
          ? Armchair
          : /принтер|мфу/.test(n)
            ? Printer
            : /проектор/.test(n)
              ? Projector
              : a.kind == "Запас"
                ? Package
                : Box;
  }
  const display = (a: Row, k: string) =>
    k == "cost" && a[k] != null && a[k] !== "" ? money(a[k]) : a[k] || "—";
  function notify(s: string) {
    clearTimeout(toast);
    message = s;
    toast = setTimeout(() => (message = ""), 3600);
  }
  function report(e: any) {
    if (e?.name == "AbortError") return;
    if (e.status == 401) {
      signout();
      problem = "";
    }
    error =
      e instanceof TypeError
        ? "Нет связи с сервером. Проверьте подключение."
        : e.message || String(e);
  }
  function close() {
    panel = "";
    error = "";
    context = undefined;
    popover = "";
    conflicting = null;
  }
  async function init() {
    try {
      config = await api("config");
      problem = "";
      if (token) await enter();
    } catch (e) {
      problem = "Сервер недоступен";
      report(e);
    }
  }
  async function enter() {
    await refresh();
    saved = JSON.parse(localStorage.getItem("views:" + me.user.id) || "{}");
    queue = JSON.parse(sessionStorage.getItem("queue:" + me.user.id) || "[]");
    connect();
  }
  function signout() {
    const p = api("logout", {}).catch(() => {});
    auth("");
    ws?.close();
    cache.clear();
    clearInterval(heartbeat);
    me = undefined;
    rows = [];
    queue = [];
    focus = undefined;
    selected = [];
    close();
    view = "Имущество";
    query = path = "";
    filter = {};
    init();
  }
  function connect() {
    if (!token || !me) return;
    ws = new WebSocket(
      (location.protocol == "https:" ? "wss://" : "ws://") +
        location.host +
        "/api/ws",
    );
    let socket = ws;
    ws.onopen = () => socket.send(token);
    let last = Date.now();
    clearInterval(heartbeat);
    heartbeat = setInterval(() => {
      if (Date.now() - last > 45000) socket.close();
    }, 5000);
    ws.onmessage = async (e) => {
      last = Date.now();
      online = true;
      disconnected = false;
      if (e.data == "ping") return;
      try {
        if (e.data == "ready") await sync();
        await refresh();
      } catch (e) {
        report(e);
      }
    };
    ws.onclose = () => {
      if (socket !== ws) return;
      online = false;
      disconnected = true;
      if (token)
        setTimeout(() => {
          if (socket === ws) connect();
        }, 2500);
    };
  }
  function saveQueue() {
    sessionStorage.setItem("queue:" + me.user.id, JSON.stringify(queue));
  }
  async function sync() {
    while (queue.length) {
      const q = queue[0];
      try {
        await api("do/" + q.op, q.data);
        queue.shift();
        saveQueue();
      } catch (e) {
        if (e.status == 401) {
          report(e);
          return;
        }
        if (e.status) {
          await conflict(q, e);
        }
        return;
      }
    }
  }
  async function conflict(q: any, e: any) {
    const key = q.data.id || q.data.items?.[0]?.id;
    fresh = key ? await api("q/get", { id: key }).catch(() => null) : null;
    conflicting = q;
    panel = "conflict";
    error = e.message;
  }
  async function refresh() {
    const revision = ++seq;
    const m = await api("q/meta", {});
    if (revision != seq) return;
    me = m;
    change++;
    await load();
  }
  async function load() {
    if (!me) return;
    const rev = ++request;
    const cacheKey = JSON.stringify({ ...args, page });
    try {
      let data = await api("q/list", { ...args, offset: page * limit, limit });
      if (rev != request) return;
      if (!data.rows.length && page > 0) {
        page = 0;
        return load();
      }
      cache.set(cacheKey, data);
      if (cache.size > 25) cache.delete(cache.keys().next().value);
      summary = data;
      rows = data.rows;
      if (focus) {
        const f = rows.find((x) => x.id == focus.id);
        if (f) await inspect(f, true);
        else focus = undefined;
      }
      selected = selected.filter((x) => rows.some((r) => x.id == r.id));
    } catch (e) {
      if (e.status) report(e);
      else {
        online = false;
        disconnected = true;
        const prior = cache.get(cacheKey);
        summary = prior || {};
        rows = prior?.rows || [];
        if (!prior) notify("Эта выборка не загружена. Дождитесь подключения.");
      }
    }
  }
  function navigate(name: string, p = "", none = false) {
    close();
    view = name;
    focus = undefined;
    selected = [];
    query = "";
    path = p;
    unplaced = none;
    page = 0;
    filter = {};
    load();
  }
  function find() {
    clearTimeout(delay);
    view = "Имущество";
    page = 0;
    path = "";
    unplaced = false;
    selected = [];
    focus = undefined;
    delay = setTimeout(load, 210);
  }
  function sortBy(k: string) {
    if (k == sort) desc = !desc;
    else {
      sort = k;
      desc = false;
    }
    page = 0;
    load();
  }
  async function inspect(a: Row, preserve = false) {
    focus = a;
    context = undefined;
    popover = "";
    if (!preserve) {
      detailTab = "Данные";
      history = [];
      files = [];
    }
    const [h, f, code] = await Promise.all([
      api("q/history", { id: a.id }).catch(() => history),
      api("q/files", { id: a.id }).catch(() => files),
      QRCode.toDataURL(a.id, { width: 146, margin: 1 }),
    ]);
    if (focus?.id == a.id) {
      history = h;
      files = f;
      qr = code;
    }
  }
  function open(name: string, a: Row = {}) {
    close();
    panel = name;
    form = JSON.parse(JSON.stringify(a));
    if (name == "Карточка имущества") {
      form.reason = "";
      form.attributes ||= {};
      attribute = "";
    }
  }
  function edit(a?: Row) {
    open(
      "Карточка имущества",
      a || {
        qty: 1,
        path: path || me.user.scope,
        kind: "Объект",
        unit: "шт.",
        status: "На учёте",
      },
    );
  }
  function addAttribute() {
    const key = attribute.trim();
    if (
      key &&
      !["__proto__", "constructor", "prototype"].includes(key) &&
      !Object.hasOwn(form.attributes, key)
    )
      form.attributes[key] = "";
    attribute = "";
  }
  function move(list: Row[], target = "") {
    moving = list;
    open("Перемещение имущества", {
      items: list.map(({ id, version, qty, name, path }) => ({
        id,
        version,
        qty,
        name,
        path,
      })),
      path: target,
      assign: false,
      owner: list[0]?.owner || "",
      reason: "",
    });
  }
  async function write(op: string, payload: any, success = "Сохранено") {
    const data = JSON.parse(
      JSON.stringify({ ...payload, requestId: payload.requestId || id() }),
    );
    busy = "Сохранение…";
    error = "";
    try {
      const result = await api("do/" + op, data);
      close();
      selected = [];
      notify(result.pending || success);
      await refresh();
      return result;
    } catch (e) {
      if (!e.status && ["save", "move", "check"].includes(op)) {
        queue.push({ op, data });
        saveQueue();
        close();
        disconnected = true;
        online = false;
        notify("Запрос в очереди. Сервер ещё не подтвердил операцию.");
        ws?.close();
      } else if (e.status == 409 && ["save", "move", "check"].includes(op)) {
        await conflict({ op, data }, e);
      } else report(e);
    } finally {
      busy = "";
    }
  }
  async function upload(fs: File[]) {
    if (!can("admin")) return;
    const list = fs.filter(
      (f) =>
        /\.(xlsx?|xlsm|xlsb|ods|csv|tsv)$/i.test(f.name) &&
        !f.name.startsWith("~$"),
    );
    if (!list.length)
      return report(Error("Выберите книгу Excel, ODS, CSV или TSV"));
    let body = new FormData();
    for (let f of list) body.append("file", f);
    busy = "Распознавание таблиц…";
    abort = new AbortController();
    try {
      pack = await api("upload", body, abort.signal);
      open("import");
    } catch (e) {
      report(e);
    } finally {
      busy = "";
      fileinput.value = "";
      folder.value = "";
    }
  }
  async function commit(p: any) {
    if (await write("commit", p, "Ведомость записана")) {
      pack = null;
      navigate("Имущество");
    }
  }
  async function download(format = "xlsx", opts: any = args) {
    busy = "Формирование отчёта…";
    try {
      let b = await api("q/export", { ...opts, format });
      saveAs(b, "Inventra." + format);
      close();
    } catch (e) {
      report(e);
    } finally {
      busy = "";
    }
  }
  async function attach(f: File) {
    if (!f) return;
    if (f.size >= 6291456) return report(Error("Максимум 6 МБ"));
    await write("attach", {
      id: focus.id,
      version: focus.version,
      name: f.name,
      data: await uuidFile(f),
    });
    attached.value = "";
  }
  function toggle(a: Row) {
    selected = selected.some((x) => x.id == a.id)
      ? selected.filter((x) => x.id != a.id)
      : [...selected, a];
  }
  function hot(e: KeyboardEvent) {
    if (e.key == "Escape") {
      if (panel || popover || context || error) close();
      else focus = undefined;
    }
    if (
      e.ctrlKey &&
      ["k", "л", "f", "а"].includes(e.key.toLowerCase()) &&
      me &&
      !panel
    ) {
      e.preventDefault();
      search.focus();
      search.select();
    }
    if (
      e.target instanceof HTMLInputElement ||
      e.target instanceof HTMLTextAreaElement ||
      panel ||
      !me
    )
      return;
    if (e.ctrlKey && e.code == "KeyI" && can("admin")) {
      e.preventDefault();
      fileinput.click();
    }
    if (e.key == "Insert" && can("edit")) edit();
    if (e.ctrlKey && e.code == "KeyC" && !window.getSelection()?.toString())
      copy();
  }
  function copy() {
    const list = selected.length ? selected : focus ? [focus] : [];
    if (list.length)
      navigator.clipboard
        .writeText(
          list.map((x) => columns.map((k) => x[k] ?? "").join("\t")).join("\n"),
        )
        .then(() => notify("Скопировано"))
        .catch(report);
  }
  function paste(e: ClipboardEvent) {
    if (
      panel ||
      !me ||
      !can("admin") ||
      e.target instanceof HTMLInputElement ||
      e.target instanceof HTMLTextAreaElement
    )
      return;
    const t = e.clipboardData.getData("text/plain");
    if (t.includes("\t")) upload([new File([t], "Вставка.tsv")]);
  }
  function resize(e: PointerEvent, k: string) {
    e.preventDefault();
    e.stopPropagation();
    const start = e.clientX,
      w = (e.currentTarget as HTMLElement).parentElement.offsetWidth;
    function drag(ev: PointerEvent) {
      widths[k] = Math.max(82, w + ev.clientX - start);
    }
    window.addEventListener("pointermove", drag);
    window.addEventListener(
      "pointerup",
      () => {
        window.removeEventListener("pointermove", drag);
        localStorage.widths = JSON.stringify(widths);
      },
      { once: true },
    );
  }
  function drop(e: DragEvent) {
    e.preventDefault();
    dragging = false;
    if (e.dataTransfer.files.length && me && !panel)
      dropped(e.dataTransfer).then(upload).catch(report);
  }
  function saveView() {
    if (!form.name) return;
    saved[form.name] = { ...args, columns };
    localStorage.setItem("views:" + me.user.id, JSON.stringify(saved));
    close();
  }
  function apply(v: Row) {
    const {
      q,
      columns: c,
      path: p,
      sort: s,
      desc: d,
      unplaced: n,
      ...other
    } = v;
    columns = c;
    query = q;
    path = p;
    sort = s;
    desc = d;
    unplaced = n;
    filter = other;
    page = 0;
    load();
    close();
  }
  onMount(init);
</script>

<svelte:window
  onkeydown={hot}
  onpaste={paste}
  ondragover={(e) => {
    e.preventDefault();
    if (e.dataTransfer.types.includes("Files") && me && can("admin") && !panel)
      dragging = true;
  }}
  ondragleave={(e) => {
    if (!e.relatedTarget) dragging = false;
  }}
  ondrop={drop}
/>
<div class={["shell", { dark: dark }]}>
  {#if !me}
    <Start {config} {problem} retry={init} {enter} />
  {:else}
    <input
      type="file"
      hidden
      multiple
      accept=".xlsx,.xls,.xlsb,.xlsm,.ods,.csv,.tsv"
      bind:this={fileinput}
      onchange={() => upload(Array.from(fileinput.files))}
    />
    <input
      type="file"
      hidden
      multiple
      webkitdirectory
      bind:this={folder}
      onchange={() => upload(Array.from(folder.files))}
    />
    <input
      type="file"
      hidden
      accept=".pdf,.jpg,.jpeg,.png"
      bind:this={attached}
      onchange={() => attach(attached.files[0])}
    />
    <datalist id="people"
      >{#each me.people as s}<option value={s}></option>{/each}</datalist
    >
    <datalist id="places"
      >{#each me.places as p}<option value={p.path}></option>{/each}</datalist
    >
    <datalist id="categories"
      >{#each categories as s}<option value={s}></option>{/each}</datalist
    >
    <header>
      <div class="brand"><img src={logo} alt="" />Inventra</div>
      <div class="search">
        <Search size={17} /><input
          placeholder="Поиск по всему имуществу"
          bind:this={search}
          bind:value={query}
          oninput={find}
        />{#if query}<button
            class="ghost icon"
            onclick={() => {
              query = "";
              find();
            }}><X size={15} /></button
          >{:else}<kbd>Ctrl K</kbd>{/if}
      </div>
      <div class="grow"></div>
      {#if queue.length}<button class="warn" onclick={() => open("Очередь")}
          >Ожидают {queue.length}</button
        >{/if}
      <span class={["connection", { lost: !online }]}
        ><i></i>{online ? "Подключено" : "Нет связи"}</span
      >
      {#if can("admin")}<div class="split">
          <button onclick={() => fileinput.click()}
            ><Upload size={16} />Импорт Excel</button
          ><button
            title="Импорт папки и история"
            onclick={() => (popover = popover == "upload" ? "" : "upload")}
            ><ChevronDown size={14} /></button
          >
        </div>{/if}
      {#if can("edit")}<button class="primary" onclick={() => edit()}
          ><Plus size={17} />Добавить</button
        >{/if}
    </header>
    <div class="workspace">
      <aside class="sidebar">
        <div class="org">
          <span class="avatar orgicon"><Building2 size={18} /></span>
          <div><b title={me.name}>{me.name}</b><small>{me.profile}</small></div>
        </div>
        <nav>
          {#each nav as pair}
            {const Icon = $derived(pair[1] as any)}
            <button
              class={{ active: view == pair[0] }}
              onclick={() => navigate(String(pair[0]))}
              ><Icon size={17} />{pair[0]}</button
            >
          {/each}
        </nav>
        <div class="treehead">
          Местоположения
          <div class="grow"></div>
          {#if can("admin")}<button
              class="icon ghost"
              title="Добавить место"
              onclick={() => open("Новое место", { parent: path })}
              ><Plus size={15} /></button
            >{/if}
        </div>
        <div class="tree">
          {#each tree as p}
            {const parent = $derived(parents.has(p.path))}
            {const fold = $derived(collapsed.includes(p.path))}
            <div
              class={["treerow", { active: path == p.path && view == "Имущество" }]}
              style:padding-left={Math.min(
                75,
                (p.path.split(" / ").length - 1) * 15,
              ) + "px"}
            >
              {#if parent}<button
                  class="twisty"
                  title="Свернуть или развернуть"
                  onclick={() =>
                    (collapsed = fold
                      ? collapsed.filter((x) => x != p.path)
                      : [...collapsed, p.path])}
                  >{#if fold}<ChevronRight size={14} />{:else}<ChevronDown
                      size={14}
                    />{/if}</button
                >{:else}<span class="indent"></span>{/if}
              <button
                class="branch"
                title={p.path}
                onclick={() => navigate("Имущество", p.path)}
                ondragover={(e) => e.preventDefault()}
                ondrop={(e) => {
                  if (e.dataTransfer.types.includes("application/inventra")) {
                    e.stopPropagation();
                    move(moving, p.path);
                  }
                }}
              >
                {#if parent}<Building2
                    size={16}
                  />{:else if /склад/i.test(p.name)}<Warehouse
                    size={16}
                  />{:else}<Folder size={16} />{/if}<span>{p.name}</span
                ></button
              >
            </div>
          {/each}
          {#if !me.user.scope}<button
              class={["branch single", { active: unplaced }]}
              onclick={() => navigate("Имущество", "", true)}
              ><MapPin size={15} />Без места</button
            >{/if}
        </div>
        <div class="account">
          <button
            class="ghost icon"
            title="Настройки"
            onclick={() => navigate("Настройки")}
            ><Settings2 size={18} /></button
          >
          <div class="grow"></div>
          <button
            class="icon ghost"
            title="Сменить тему"
            onclick={() => {
              dark = !dark;
              localStorage.theme = dark ? "dark" : "light";
            }}
            >{#if dark}<Sun size={17} />{:else}<Moon size={17} />{/if}</button
          ><button
            class="icon ghost"
            title="Выйти"
            onclick={() => (queue.length ? open("Очередь") : signout())}
            ><LogOut size={17} /></button
          >
        </div>
        <div class="org person">
          <span class="avatar">{me.user.login.slice(0, 2).toUpperCase()}</span>
          <div><b>{me.user.login}</b><small>{roles[me.user.role]}</small></div>
        </div>
      </aside>
      <main>
        {#if disconnected}<div class="banner">
            <WifiOff size={16} />Нет связи. Показаны последние загруженные
            данные. Изменения ждут подтверждения сервера.
          </div>{/if}
        {#if view == "Имущество"}
          <div class="heading">
            <div class="crumb">
              {me.name}
              {#if path}<ChevronRight size={13} />{path
                  .split(" / ")
                  .slice(0, -1)
                  .join(" / ") || "Имущество"}{/if}
            </div>
            <div class="row titleline">
              <h1>
                {query
                  ? "Результаты поиска"
                  : unplaced
                    ? "Без места"
                    : path
                      ? leaf(path)
                      : "Всё имущество"}
              </h1>
              <span class="count">{summary.total || 0}</span>
              <div class="grow"></div>
              {#if selected.length}{#if selected.length == 2 && can("admin") && selected.every((a) => a.kind != "Запас")}<button
                    onclick={() =>
                      open("Объединение дубликатов", { id: selected[0].id })}
                    >Объединить</button
                  >{/if}<button onclick={copy}
                  ><Copy size={15} />Копировать</button
                >{#if can("request") || can("move")}<button
                    class="primary"
                    onclick={() => move(selected)}
                    ><ArrowLeftRight size={15} />Переместить {selected.length}</button
                  >{/if}
              {:else}<button
                  onclick={() => (popover = "filter")}
                  class={{ chosen: Object.values(filter).some(Boolean) }}
                  ><ListFilter size={16} />Фильтры</button
                ><button title="Столбцы" onclick={() => (popover = "columns")}
                  ><Columns3 size={16} /></button
                >{#if can("report")}<button onclick={() => (popover = "export")}
                    ><Download size={16} />Экспорт<ChevronDown
                      size={13}
                    /></button
                  >{/if}{/if}
            </div>
            <div class="summary">
              <span>Количество <b>{summary.qty || 0}</b></span><i></i><span
                >Стоимость <b>{money((summary.cost || 0) / 100)}</b></span
              >{#if filter.category || filter.owner || filter.state || filter.status}<button
                  class="ghost"
                  onclick={() => {
                    filter = {};
                    load();
                  }}>Сбросить фильтры <X size={13} /></button
                >{/if}
            </div>
          </div>
          <div class="bodygrid">
            <section class="register">
              {#if rows.length}
                <div class="scroll data">
                  <table class={{ pin: pinned }}>
                    <thead
                      ><tr
                        ><th class="checkbox"
                          ><input
                            type="checkbox"
                            checked={selected.length == rows.length}
                            onchange={() =>
                              (selected =
                                selected.length == rows.length
                                  ? []
                                  : [...rows])}
                          /></th
                        >
                        {#each columns as k}
                          <th
                            style:width={(widths[k] ||
                              (k == "name"
                                ? 215
                                : k == "qty"
                                  ? 77
                                  : k == "number"
                                    ? 91
                                    : k == "cost"
                                      ? 100
                                      : k == "state"
                                        ? 124
                                        : 137)) + "px"}
                          >
                            {#if ["name", "number", "serial", "category", "state", "status", "qty", "owner", "cost", "path"].includes(k)}<button
                                class="sort"
                                onclick={() => sortBy(k)}
                                >{k == "qty"
                                  ? "Кол-во"
                                  : fields[
                                      k
                                    ]}{#if sort == k}{#if desc}<ArrowDown
                                      size={13}
                                    />{:else}<ArrowUp
                                      size={13}
                                    />{/if}{/if}</button
                              >{:else}{fields[k]}{/if}
                            <span
                              role="separator"
                              class="resize"
                              onpointerdown={(e) => resize(e, k)}
                            ></span></th
                          >
                        {/each}</tr
                      ></thead
                    >
                    <tbody
                      >{#each rows as a (a.id)}
                        {const Icon = $derived(icon(a))}
                        <tr
                          class={{ highlight: focus?.id == a.id ||
                            selected.some((x) => x.id == a.id) }}
                          draggable={can("move") || can("request")}
                          ondragstart={(e) => {
                            moving = selected.some((s) => s.id == a.id)
                              ? selected
                              : [a];
                            e.dataTransfer.setData(
                              "application/inventra",
                              a.id,
                            );
                          }}
                          onclick={() => inspect(a)}
                          ondblclick={() => {
                            if (can("edit")) edit(a);
                          }}
                          oncontextmenu={(e) => {
                            e.preventDefault();
                            context = {
                              x: Math.min(e.clientX, innerWidth - 216),
                              y: Math.min(e.clientY, innerHeight - 180),
                              a,
                            };
                          }}
                        >
                          <td class="checkbox"
                            ><input
                              aria-label={"Выбрать " + a.name}
                              type="checkbox"
                              checked={selected.some((x) => x.id == a.id)}
                              onclick={(e) => e.stopPropagation()}
                              onchange={() => toggle(a)}
                            /></td
                          >
                          {#each columns as k}<td
                              title={String(display(a, k))}
                              class={{ numeric: ["cost", "qty"].includes(k) }}
                            >
                              {#if k == "name"}<div class="row item">
                                  <span
                                    class={["tile", { blue: Icon == Monitor ||
                                      Icon == Printer, sand: Icon == Armchair, violet: Icon == Camera ||
                                      Icon == Projector }]}
                                    ><Icon size={16} /></span
                                  ><span>{a.name}</span>
                                </div>
                              {:else if k == "state" && a.state}<span
                                  class={["badge", { bad: /ремонт|повреж|неисправ/i.test(
                                    a.state,
                                  ) }]}><i></i>{a.state}</span
                                >
                              {:else}{display(a, k)}{/if}</td
                            >{/each}
                        </tr>{/each}</tbody
                    >
                  </table>
                </div>
              {:else}
                <div class="empty">
                  <div class="bigicon"><Boxes size={30} /></div>
                  <h2>
                    {query || Object.values(filter).some(Boolean)
                      ? "Ничего не найдено"
                      : "Здесь пока нет имущества"}
                  </h2>
                  {#if query || Object.values(filter).some(Boolean)}<button
                      onclick={() => navigate("Имущество")}
                      >Сбросить поиск и фильтры</button
                    >
                  {:else if can("admin")}<p>
                      Перетащите сюда ведомость или папку с файлами.<br />Перед
                      записью вы сможете проверить каждую строку.
                    </p>
                    <div class="row">
                      <button class="primary" onclick={() => fileinput.click()}
                        ><FileSpreadsheet size={16} />Выбрать файлы</button
                      ><button onclick={() => folder.click()}
                        ><FolderOpen size={16} />Папка</button
                      >
                    </div>
                  {:else if can("edit")}<button onclick={() => edit()}
                      >Добавить имущество</button
                    >{/if}
                </div>
              {/if}
              <footer>
                <span
                  >{selected.length
                    ? "Выбрано " + selected.length
                    : summary.total
                      ? "Позиции " +
                        (page * limit + 1) +
                        "–" +
                        (page * limit + rows.length) +
                        " из " +
                        summary.total
                      : "Нет позиций"}</span
                >
                <div class="grow"></div>
                <button
                  class="icon ghost"
                  disabled={page == 0}
                  onclick={() => {
                    page--;
                    load();
                  }}><ChevronLeft size={16} /></button
                >{page + 1} / {Math.max(
                  1,
                  Math.ceil(summary.total / limit) || 1,
                )}<button
                  class="icon ghost"
                  disabled={(page + 1) * limit >= summary.total}
                  onclick={() => {
                    page++;
                    load();
                  }}><ChevronRight size={16} /></button
                >
              </footer>
            </section>
            {#if focus}
              {const Icon = $derived(icon(focus))}
              <aside class="detail">
                <div class="row">
                  <span class="tile hero"><Icon size={25} /></span>
                  <div class="grow"></div>
                  {#if can("edit")}<button
                      class="ghost icon"
                      title="Изменить"
                      onclick={() => edit(focus)}><PenLine size={17} /></button
                    >{/if}<button
                    title="Закрыть"
                    class="ghost icon"
                    onclick={() => (focus = undefined)}><X size={19} /></button
                  >
                </div>
                <h2>{focus.name}</h2>
                <p class="subtle">Инв. № {focus.number || "не указан"}</p>
                {#if can("move") || can("request")}<button
                    class="primary full"
                    onclick={() => move([focus])}
                    ><ArrowLeftRight size={16} />Переместить</button
                  >{/if}
                {#if can("edit") && !["Списано", "Архив"].includes(focus.status)}<button
                    class="ghost full"
                    onclick={() =>
                      edit({
                        ...focus,
                        status:
                          focus.status == "Выдано" ? "На учёте" : "Выдано",
                        holder: "",
                      })}
                    >{focus.status == "Выдано"
                      ? "Оформить возврат"
                      : "Выдать сотруднику"}</button
                  >{/if}
                <div class="tabs">
                  {#each ["Данные", "История", "Файлы"] as t}<button
                      class={{ active: detailTab == t }}
                      onclick={() => (detailTab = t)}>{t}</button
                    >{/each}
                </div>
                {#if detailTab == "Данные"}
                  <dl>
                    {#each ["path", "owner", "state", "cost", "qty", "category", "serial", "unit", "status", "maker", "model", "holder", "checked", "registered", "purchased", "custom", "note"] as k}{#if focus[k] || ["owner", "path", "cost", "state"].includes(k)}<dt
                        >
                          {fields[k]}
                        </dt>
                        <dd>
                          {display(focus, k)}
                        </dd>{/if}{/each}{#each Object.entries(focus.attributes || {}) as [key, value]}<dt
                      >
                        {key}
                      </dt>
                      <dd>{value}</dd>{/each}
                  </dl>
                  {#if focus.source}<div class="source">
                      {focus.source.file}<br />{focus.source.sheet} · строка {focus
                        .source.line}
                    </div>{/if}
                  <div class="row">
                    <img class="qr" src={qr} alt="QR" />
                    <div>
                      <small class="wrap">{focus.id}</small><button
                        class="ghost"
                        onclick={() => open("Этикетка", focus)}
                        ><Printer size={14} />Печать</button
                      >
                    </div>
                  </div>
                {:else if detailTab == "История"}{#each history as h}<article>
                      <b>{h.action}</b><small>{date(h.at)} · {h.login}</small>
                      <p>
                        {h.old_data?.path || ""}
                        {h.old_data ? "→" : ""}
                        {h.new_data?.path || ""}
                      </p>
                      {#if h.old_data?.owner != h.new_data?.owner}<p>
                          МОЛ · {h.new_data?.owner || "—"}
                        </p>{/if}<small>{h.reason}</small>
                    </article>{/each}
                {:else}{#if can("edit")}<button
                      class="full"
                      onclick={() => attached.click()}
                      ><Plus size={16} />Фото или PDF</button
                    >{/if}{#each files as f}<button
                      class="ghost wrap"
                      onclick={async () => {
                        try {
                          saveAs(
                            await api("q/file", { id: f.id, asset: focus.id }),
                            f.filename,
                          );
                        } catch (e) {
                          report(e);
                        }
                      }}><Download size={14} />{f.filename}</button
                    >{/each}{/if}
              </aside>
            {/if}
          </div>
        {:else}
          <Sections
            shared={config.shared}
            {me}
            {view}
            {summary}
            {profile}
            {can}
            {navigate}
            {write}
            {open}
            {report}
            {notify}
            {download}
            {change}
          />
        {/if}
      </main>
    </div>
    {#if popover || context}<button
        class="dismiss"
        aria-label="Закрыть меню"
        onclick={() => {
          popover = "";
          context = undefined;
        }}
      ></button>
      <div
        class={["popup", { toolbar: popover == "upload" }]}
        style:left={context ? context.x + "px" : undefined}
        style:top={context ? context.y + "px" : undefined}
      >
        {#if context}
          <button onclick={() => inspect(context.a)}>Сведения</button>
          {#if can("edit")}<button onclick={() => edit(context.a)}
              >Изменить</button
            >{/if}
          {#if can("move") || can("request")}<button
              onclick={() => move([context.a])}>Переместить</button
            >{/if}
          <button
            onclick={() => {
              focus = context.a;
              copy();
              close();
            }}>Копировать</button
          >
        {:else if popover == "upload"}<button
            onclick={() => {
              close();
              folder.click();
            }}>Импорт папки</button
          ><button onclick={() => navigate("История")}>История импорта</button>
        {:else if popover == "export"}<button onclick={() => download()}
            >Книга Excel</button
          ><button onclick={() => download("csv")}>CSV</button><button
            onclick={() => window.print()}>Печать / PDF страницы</button
          >
        {:else if popover == "columns"}
          <strong>Столбцы</strong>
          {#each Object.keys(fields) as k}<label class="row"
              ><input
                disabled={k == "name"}
                type="checkbox"
                value={k}
                bind:group={columns}
                onchange={() =>
                  tick().then(
                    () => (localStorage.columns = JSON.stringify(columns)),
                  )}
              />{fields[k]}</label
            >{/each}
          <label class="row"
            ><input
              type="checkbox"
              bind:checked={pinned}
              onchange={(e) =>
                (localStorage.pin = e.currentTarget.checked ? "yes" : "no")}
            />Закрепить название</label
          >
        {:else}
          <strong>Фильтры</strong
          >{#each ["category", "owner", "state", "status"] as k}<label
              >{fields[k]}<select bind:value={filter[k]}
                ><option value="">Все</option
                >{#each k == "category" ? categories : k == "owner" ? me.people : k == "state" ? states : statuses as s}<option
                    >{s}</option
                  >{/each}</select
              ></label
            >{/each}
          {#if config.shared}<label class="row"
              ><input type="checkbox" bind:checked={filter.fuzzy} />Поиск с
              опечатками</label
            >{/if}
          <button
            class="primary"
            onclick={() => {
              page = 0;
              load();
              close();
            }}>Применить</button
          >
          <button onclick={() => open("Сохранить вид")}>Сохранить вид</button
          >{#each Object.keys(saved) as key}<button
              onclick={() => apply(saved[key])}>{key}</button
            >{/each}
        {/if}
      </div>{/if}
  {/if}

  {#if panel && me}
    <div class="overlay">
      <section
        class={["modal", { wide: panel == "import", medium: ["Карточка имущества", "Новая учётная запись"].includes(
          panel,
        ) }]}
      >
        {#if panel == "import"}<Import
            bind:pack
            meta={me}
            confirm={commit}
            {report}
            {close}
          />
        {:else}
          <div class="modalhead">
            <h2>{panel == "conflict" ? "Данные изменились" : panel}</h2>
            <div class="grow"></div>
            <button class="icon ghost" title="Закрыть" onclick={close}
              ><X size={18} /></button
            >
          </div>
          <form
            onsubmit={(e) => {
              e.preventDefault();
              if (panel == "Карточка имущества") write("save", form);
              if (panel == "Объединение дубликатов") {
                const x = selected.find((a) => a.id == form.id),
                  y = selected.find((a) => a.id != form.id);
                if (x && y)
                  write("merge", {
                    id: x.id,
                    version: x.version,
                    other: y.id,
                    otherVersion: y.version,
                    reason: form.reason,
                  });
              }
              if (panel == "Перемещение имущества")
                write("move", form, "Перемещение выполнено");
              if (panel == "Новое место")
                write("location", {
                  path: [form.parent, form.name].filter(Boolean).join(" / "),
                  kind: form.kind,
                });
              if (panel == "Новый сотрудник") write("employee", form);
              if (panel == "Новая категория") write("category", form);
              if (panel == "Новая учётная запись") write("user", form);
              if (panel == "Сохранить вид") saveView();
              if (panel == "Этикетка") window.print();
              if (panel == "Откат импорта")
                write("undo", { id: form.id }, "Импорт отменён");
              if (panel == "Завершить проверку")
                write("close", { id: form.id });
            }}
          >
            <div class="modalbody stack">
              {#if panel == "Объединение дубликатов"}
                <p>
                  Выберите основную карточку. Пустые реквизиты и вложения будут
                  дополнены из второй карточки. Она уйдёт в архив. Количество не
                  суммируется.
                </p>
                {#each selected as a}<label class="row"
                    ><input
                      type="radio"
                      bind:group={form.id}
                      value={a.id}
                    />{a.name} · {a.number || a.id} · {a.path}</label
                  >{/each}
                <label
                  >Основание<input required bind:value={form.reason} /></label
                >
              {:else if panel == "Карточка имущества"}
                <label
                  >Наименование<input required bind:value={form.name} /></label
                >
                <div class="grid3">
                  <label
                    >Вид учёта<select bind:value={form.kind}
                      ><option>Объект</option><option>Запас</option></select
                    ></label
                  >
                  <label
                    >Инвентарный номер<input bind:value={form.number} /></label
                  >
                  <label>Серийный номер<input bind:value={form.serial} /></label
                  >
                  <label
                    >Категория<input
                      list="categories"
                      bind:value={form.category}
                    /></label
                  >
                  <label
                    >Количество<input
                      type="number"
                      min="1"
                      required
                      max={form.kind == "Запас" ? 1000000000 : 1}
                      bind:value={form.qty}
                    /></label
                  >
                  <label
                    >Единица измерения<input bind:value={form.unit} /></label
                  >
                  <label
                    >Цена за единицу, ₽<input
                      inputmode="decimal"
                      disabled={!can("cost")}
                      bind:value={form.cost}
                    /></label
                  >
                  <label
                    >Состояние<input
                      list="states"
                      bind:value={form.state}
                    /></label
                  ><datalist id="states"
                    >{#each states as s}<option value={s}
                      ></option>{/each}</datalist
                  >
                  <label
                    >Статус<select bind:value={form.status}
                      ><option value="">Не задан</option
                      >{#each statuses as s}<option
                          disabled={!can("retire") &&
                            ["Списано", "Архив"].includes(s)}>{s}</option
                        >{/each}</select
                    ></label
                  >
                </div>
                <div class="grid2">
                  <label
                    >Местоположение<select
                      disabled={!!form.id}
                      bind:value={form.path}
                      ><option value="">Без места</option
                      >{#each me.places as p}<option>{p.path}</option
                        >{/each}</select
                    ></label
                  >
                  <label
                    >Ответственный<input
                      list="people"
                      disabled={!can("assign")}
                      bind:value={form.owner}
                    /></label
                  >
                </div>
                {#if form.status == "Выдано"}<label
                    >Фактический пользователь<input
                      required
                      list="people"
                      bind:value={form.holder}
                    /></label
                  >{/if}
                <details>
                  <summary>Характеристики и даты</summary>
                  <div class="grid3">
                    {#each ["maker", "model", "holder", "purchased", "registered", "checked"].filter((k) => k != "holder" || form.status != "Выдано") as k}<label
                        >{fields[k]}<input
                          type={["maker", "model", "holder"].includes(k)
                            ? "text"
                            : "date"}
                          bind:value={form[k]}
                        /></label
                      >{/each}
                  </div>
                  <div class="grid2 custom">
                    {#each Object.keys(form.attributes) as key}<label
                        >{key}
                        <div class="row">
                          <input bind:value={form.attributes[key]} /><button
                            type="button"
                            title="Убрать поле"
                            onclick={() => delete form.attributes[key]}
                            ><X size={14} /></button
                          >
                        </div></label
                      >{/each}
                  </div>
                  <div class="row custom">
                    <input
                      placeholder="Название свойства"
                      list="attributeNames"
                      bind:value={attribute}
                    /><datalist id="attributeNames"
                      >{#each profile[2].split(", ") as value}<option
                          >{value}</option
                        >{/each}</datalist
                    ><button
                      type="button"
                      disabled={!attribute.trim()}
                      onclick={addAttribute}>Добавить поле</button
                    >
                  </div>
                  <label
                    >Другие характеристики<textarea
                      placeholder={profile[2]}
                      bind:value={form.custom}
                    ></textarea></label
                  >
                </details>
                <label>Комментарий<input bind:value={form.note} /></label>
                {#if form.id}<label
                    >Основание изменения<input
                      required={["Списано", "Архив"].includes(form.status)}
                      bind:value={form.reason}
                    /></label
                  >{/if}
              {:else if panel == "Перемещение имущества"}
                {#each moving.slice(0, 4) as a}
                  <div class="row brief">
                    <span class="tile"><Box size={17} /></span>
                    <div>
                      <b>{a.name}</b><small
                        >{a.number ? "№ " + a.number + " · " : ""}{a.path ||
                          "Без места"}</small
                      >
                    </div>
                  </div>
                {/each}
                {#if moving.length > 4}<small
                    >И ещё {moving.length - 4} поз.</small
                  >{/if}
                <label
                  >Новое местоположение<select required bind:value={form.path}
                    ><option value="">Выберите помещение</option
                    >{#each me.places as p}<option>{p.path}</option
                      >{/each}</select
                  ></label
                >
                {#if moving.length == 1 && moving[0].kind == "Запас"}<label
                    >Количество из {moving[0].qty}<input
                      type="number"
                      min="1"
                      max={moving[0].qty}
                      bind:value={form.items[0].qty}
                      required
                    /></label
                  >{/if}
                <label class="row"
                  ><input type="checkbox" bind:checked={form.assign} />Сменить
                  ответственного</label
                >
                {#if form.assign}<label
                    >Новый ответственный<input
                      list="people"
                      placeholder="Оставьте пустым для снятия"
                      bind:value={form.owner}
                    /></label
                  >{/if}
                <label
                  >Основание<input
                    bind:value={form.reason}
                    placeholder="Необязательно"
                  /></label
                >
                {#if me.approval || !can("move") || (form.assign && !can("assign"))}<div
                    class="banner"
                  >
                    До согласования имущество останется на прежнем месте.
                  </div>
                  <label class="row"
                    ><input
                      type="checkbox"
                      bind:checked={form.draft}
                    />Сохранить как черновик</label
                  >{/if}
              {:else if panel == "Новое место"}
                <label
                  >Родительское подразделение<select bind:value={form.parent}
                    ><option value="">Организация</option
                    >{#each me.places as p}<option>{p.path}</option
                      >{/each}</select
                  ></label
                >
                <label
                  >Тип<input
                    bind:value={form.kind}
                    placeholder={profile[0]}
                  /></label
                ><label
                  >Название или путь<input
                    bind:value={form.name}
                    placeholder="Корпус №1 / Кабинет 33"
                    required
                  /></label
                >
              {:else if panel == "Новая учётная запись"}
                <div class="grid2">
                  <label
                    >Логин<input
                      bind:value={form.login}
                      required
                      autocomplete="off"
                    /></label
                  ><label
                    >Пароль<input
                      bind:value={form.password}
                      type="password"
                      minlength="10"
                      required
                      autocomplete="new-password"
                    /></label
                  >
                  <label
                    >Роль<select bind:value={form.role}
                      >{#each Object.keys(roles) as k}<option value={k}
                          >{roles[k]}</option
                        >{/each}</select
                    ></label
                  >
                  <label
                    >Область доступа<select
                      disabled={form.role == "admin"}
                      bind:value={form.scope}
                      ><option value="">Вся организация</option
                      >{#each me.places as p}<option>{p.path}</option
                        >{/each}</select
                    ></label
                  >
                </div>
                <p>Дополнительные разрешения</p>
                <div class="grid3">
                  {#each Object.entries( { move: "Перемещение", request: "Заявки", edit: "Редактирование", assign: "Назначение МОЛ", cost: "Изменение цены", audit: "Инвентаризация", approve: "Согласование", retire: "Списание", report: "Отчёты" } ) as [k, title]}<label
                      class="row"
                      ><input
                        type="checkbox"
                        value={k}
                        bind:group={form.extra}
                      />{title}</label
                    >{/each}
                </div>
              {:else if panel == "Откат импорта"}<p>{form.label}</p>
                <p>
                  Все {form.n} изменений будут отменены одной операцией. Если карточки
                  уже меняли, пакет сохранится целиком.
                </p>
              {:else if panel == "Завершить проверку"}<p>
                  Не отмечено позиций — {form.remaining}. После закрытия
                  изменить результаты будет нельзя. Остатки сохранятся.
                </p>
              {:else if panel == "Очередь"}{#each queue as q}<article>
                    {q.op} · {q.data.name || q.data.path || q.data.result}
                  </article>{/each}
                <p>
                  Оставьте окно открытым до подтверждения. При закрытии
                  приложения очередь может быть потеряна.
                </p>
                <button type="button" onclick={sync} disabled={!online}
                  >Повторить отправку</button
                >
              {:else if panel == "conflict"}
                {#if fresh}<b>{fresh.name}</b>
                  <table>
                    <thead
                      ><tr
                        ><th>Поле</th><th>На сервере</th><th>Ваша версия</th
                        ></tr
                      ></thead
                    ><tbody
                      >{#each Object.keys(fields) as k}{#if conflicting.data[k] != null && fresh[k] != conflicting.data[k]}<tr
                            ><td>{fields[k]}</td><td>{fresh[k] || "—"}</td><td
                              >{conflicting.data[k] || "—"}</td
                            ></tr
                          >{/if}{/each}</tbody
                    >
                  </table>{/if}
                <button
                  type="button"
                  onclick={() => {
                    queue = queue.filter(
                      (x) => x.data.requestId != conflicting.data.requestId,
                    );
                    saveQueue();
                    close();
                    refresh();
                    sync();
                  }}>Принять серверную версию</button
                >
                {#if fresh && ["move", "save"].includes(conflicting.op)}<button
                    type="button"
                    class="primary"
                    onclick={() => {
                      queue = queue.filter(
                        (x) => x.data.requestId != conflicting.data.requestId,
                      );
                      saveQueue();
                      const op = conflicting.op;
                      op == "move" ? move([fresh]) : edit(fresh);
                    }}>Открыть актуальную карточку заново</button
                  >{/if}
              {:else if panel == "Этикетка"}<div class="labelprint">
                  <img src={qr} alt="QR" />
                  <div>
                    <b>{form.name}</b>
                    <p>{form.number || form.id}</p>
                    <small>{me.name}</small>
                  </div>
                </div>
              {:else}<label
                  >{panel == "Новый сотрудник" ? "ФИО" : "Название"}<input
                    bind:value={form.name}
                    required
                  /></label
                >{/if}
            </div>
            {#if !["conflict", "Очередь"].includes(panel)}
              <div class="modalfoot">
                <button type="button" onclick={close}>Отмена</button><button
                  class="primary"
                  disabled={!!busy}
                  >{panel == "Перемещение имущества"
                    ? form.draft
                      ? "В черновики"
                      : me.approval ||
                          !can("move") ||
                          (form.assign && !can("assign"))
                        ? "Отправить заявку"
                        : "Переместить"
                    : panel == "Этикетка"
                      ? "Печать"
                      : panel == "Откат импорта"
                        ? "Отменить импорт"
                        : panel == "Завершить проверку"
                          ? "Завершить"
                          : "Сохранить"}</button
                >
              </div>
            {/if}
          </form>{/if}
      </section>
    </div>
  {/if}
  {#if dragging}<div class="drop">
      <Upload size={32} />Отпустите файлы для проверки
    </div>{/if}
  {#if busy}<div class="overlay busy">
      <div class="progress">
        <RefreshCw size={19} />{busy}{#if busy.startsWith("Расп")}<button
            onclick={() => abort.abort()}>Отмена</button
          >{/if}
      </div>
    </div>{/if}
  {#if error}<div class="toast danger">
      <CircleAlert size={18} />{error}<button
        class="ghost icon"
        onclick={() => (error = "")}><X size={16} /></button
      >
    </div>{:else if message}<div class="toast">
      <Check size={17} />{message}
    </div>{/if}
</div>
