<script lang="ts">
  import {
    ArrowRight,
    Check,
    FileSpreadsheet,
    TriangleAlert,
    RefreshCw,
    MapPin,
  } from "@lucide/svelte";
  import { api, fields, profiles, type Row } from "./lib";
  let { pack = $bindable(), meta, confirm, close, report } = $props();
  let labels: Row = {
    ...fields,
    room: "Кабинет / склад",
    floor: "Этаж / участок",
    building: "Корпус / объект",
  };
  let active = $state(0),
    page = $state(0),
    issues = $state(false),
    dirty = $state(false),
    processing = $state(false),
    owner = $state(""),
    path = $state(""),
    mode = $state(""),
    selected = $state<any>(null);
  let t = $derived(pack.tables[active]);
  let filtered = $derived(
    pack.items.filter((x: any) => !issues || x.issues.length),
  );
  let keep = $derived(pack.items.filter((x: any) => x.mode != "skip"));
  let rooms = $derived([
    ...new Set(keep.map((x: any) => x.data.path).filter(Boolean)),
  ]);
  let people = $derived([
    ...new Set(
      keep
        .map((x: any) => x.data.owner)
        .filter((s: string) => s && !meta.people.includes(s)),
    ),
  ]);
  let cats = $derived([
    ...new Set(
      keep
        .map((x: any) => x.data.category)
        .filter((s: string) => s && !meta.categories.includes(s)),
    ),
  ]);
  let warning = $derived(pack.items.filter((x: any) => x.issues.length).length);
  let suggestion = $derived(
    rooms.some((r: any) => /кабинет/i.test(r))
      ? "Колледж"
      : rooms.some((r: any) => /склад/i.test(r))
        ? "Склад"
        : "",
  );
  async function update() {
    processing = true;
    try {
      let result = await api("q/analyze", {
        preview: pack.preview,
        tables: pack.tables,
      });
      pack = { ...result, preview: pack.preview };
      dirty = false;
      selected = null;
      page = 0;
    } catch (e) {
      report(e);
    } finally {
      processing = false;
    }
  }
  function mass() {
    for (const item of filtered) {
      if (owner) item.data.owner = owner;
      if (path) item.data.path = path;
      if (mode == "skip") item.mode = mode;
      if (mode == "update" && item.old) item.mode = mode;
    }
    owner = path = mode = "";
  }
</script>

<div class="modalhead">
  <h2>Проверка импорта</h2>
  <span class="subtle"
    >{pack.tables.length} табл. · {pack.items.length} поз.</span
  >
  <div class="grow"></div>
  <button class="ghost" onclick={close}>Закрыть</button>
</div>
<div class="modalbody">
  <div class="row facts">
    <b>К записи {keep.length}</b><span title={rooms.join(", ")}
      >Мест {rooms.length}</span
    ><span title={people.join(", ")}>Новых сотрудников {people.length}</span
    ><span title={cats.join(", ")}>Новых категорий {cats.length}</span><span
      >Совпадений {pack.items.filter((x: any) => x.old).length}</span
    >
    {#if suggestion && meta.profile == "Универсальная организация"}<span
        >Рекомендуемый профиль «{suggestion}»</span
      >{/if}
  </div>
  <div class="row gap">
    <select class="grow" bind:value={active}
      >{#each pack.tables as tab, i}<option value={i}
          >{i + 1}. {tab.filename} · {tab.sheet}</option
        >{/each}</select
    >
    <input
      list="places"
      placeholder="Место для таблицы"
      bind:value={t.path}
      oninput={() => (dirty = true)}
    /><input
      list="people"
      placeholder="Ответственный"
      bind:value={t.owner}
      oninput={() => (dirty = true)}
    />
    <button class={{ primary: dirty }} onclick={update} disabled={processing}
      ><RefreshCw size={14} />Пересчитать</button
    >
  </div>
  <div class="mapping">
    {#each t.headers as h, j}<div>
        <small title={h}
          >{h || "Без заголовка"} · {t.learned
            ? "правило"
            : t.scores[j] + "%"}</small
        >
        <select
          class={{ warn: t.scores[j] < 90 && !t.learned }}
          bind:value={t.fields[j]}
          onchange={() => (dirty = true)}
          ><option value="">Пропустить</option
          >{#each Object.keys(labels) as k}<option value={k}>{labels[k]}</option
            >{/each}</select
        ><small title={t.sample[j]}>{t.sample[j] || "—"}</small>
      </div>{/each}
  </div>
  <div class="row gap">
    <label class="row"
      ><input
        type="checkbox"
        bind:checked={issues}
        onchange={() => (page = 0)}
      />Требуют внимания ({warning})</label
    >
    <div class="grow"></div>
    <input
      list="places"
      placeholder="Назначить место"
      bind:value={path}
    /><input list="people" placeholder="Назначить МОЛ" bind:value={owner} />
    <select bind:value={mode}
      ><option value="">Действие</option><option value="update"
        >Обновить совпадения</option
      ><option value="skip">Пропустить</option></select
    >
    <button onclick={mass} disabled={!owner && !path && !mode}
      >Для {filtered.length} строк</button
    >
  </div>
  <div class="scroll review">
    <table>
      <thead
        ><tr
          ><th>Табл. · стр.</th><th>Действие</th><th>Наименование</th><th
            >Инв. №</th
          ><th>Место</th><th>МОЛ</th><th>Кол.</th><th>Цена</th><th>Проверка</th
          ></tr
        ></thead
      ><tbody>
        {#each filtered.slice(page * 60, page * 60 + 60) as x}
          <tr class={{ muted: x.mode == "skip" }}
            ><td
              ><button onclick={() => (selected = x)}
                >{x.table + 1} · {x.line}</button
              ></td
            ><td
              ><select bind:value={x.mode}
                ><option value="skip">Пропуск</option>{#if x.old}<option
                    value="update">Обновить</option
                  >{:else if !x.issues.includes("Разные совпадения")}<option
                    value="add">Создать</option
                  >{/if}</select
              ></td
            >
            {#each ["name", "number", "path", "owner", "qty", "cost"] as k}<td
                ><input
                  style:width={k == "qty"
                    ? "54px"
                    : k == "name" || k == "path"
                      ? "160px"
                      : "104px"}
                  bind:value={x.data[k]}
                  list={k == "path"
                    ? "places"
                    : k == "owner"
                      ? "people"
                      : undefined}
                  title={x.old ? "Было " + (x.old[k] || "—") : x.data[k]}
                /></td
              >{/each}
            <td
              ><button
                class={["ghost", { warn: x.issues.length }]}
                onclick={() => (selected = x)}
                >{x.issues.join(", ") || "Подробнее"}</button
              ></td
            ></tr
          >
        {/each}</tbody
      >
    </table>
  </div>
  {#if selected}<div class="inset">
      <div class="row">
        <b>Строка {selected.line}</b><span
          >Пустые поля при обновлении сохраняют прежнее значение</span
        >
        <div class="grow"></div>
        <button onclick={() => (selected = null)}>Свернуть</button>
      </div>
      <div class="grid3">
        {#each Object.keys(fields) as k}<label
            >{fields[k]}
            {selected.old ? "· было " + (selected.old[k] || "—") : ""}<input
              bind:value={selected.data[k]}
            /></label
          >{/each}
      </div>
    </div>{/if}
</div>
<div class="modalfoot">
  <span class="subtle"
    >Без столбца количества строка считается одной единицей. Пустое место
    попадёт в «Без места».</span
  >
  <div class="grow"></div>
  <button disabled={!page} onclick={() => page--}>Назад</button><span
    >{page + 1} / {Math.max(1, Math.ceil(filtered.length / 60))}</span
  ><button disabled={(page + 1) * 60 >= filtered.length} onclick={() => page++}
    >Далее</button
  ><button
    class="primary"
    disabled={dirty || !keep.length || processing}
    onclick={() => confirm(pack)}
    ><Check size={16} />Записать {keep.length}</button
  >
</div>
