<script lang="ts">
  import {
    ArrowRight,
    Building2,
    Cable,
    ChevronLeft,
    Database,
    HardDrive,
    LockKeyhole,
    Server,
    UserRound,
  } from "@lucide/svelte";
  import logo from "./logo.svg";
  import { profiles, api, auth } from "./lib";
  let { config, enter, problem, retry } = $props();
  let remote = $state(false),
    login = $state(""),
    password = $state(""),
    organization = $state(""),
    profile = $state("Универсальная организация"),
    code = $state(""),
    url = $state(""),
    busy = $state(false),
    error = $state("");
  let creating = $derived(!config?.organization);
  async function submit(e: SubmitEvent) {
    e.preventDefault();
    error = "";
    if (remote) {
      try {
        let link = new URL(url);
        if (
          link.protocol != "https:" &&
          !(
            ["localhost", "127.0.0.1"].includes(link.hostname) &&
            link.protocol == "http:"
          )
        )
          throw Error();
        location.assign(link.origin);
      } catch {
        error =
          "Введите HTTPS-адрес сервера или локальный адрес http://127.0.0.1 с портом";
      }
      return;
    }
    busy = true;
    try {
      const r = await api("login", {
        login,
        password,
        organization,
        profile,
        code,
      });
      auth(r.token);
      await enter();
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }
</script>

<div class="welcome">
  <section class="art">
    <div class="brand"><img src={logo} alt="" /> Inventra</div>
    <div class="intro">
      <h1>Учёт имущества</h1>
      <p>От первой ведомости до плановой проверки</p>
    </div>
    <svg class="scene" viewBox="0 0 500 370" fill="none" aria-hidden="true">
      <defs>
        <pattern id="grid" width="64" height="32" patternUnits="userSpaceOnUse"
          ><path
            d="M32 0 64 16 32 32 0 16Z"
            stroke="#b3dcd4"
            stroke-width=".7"
          /></pattern
        >
        <g id="box" stroke="#137c6d" stroke-width="1.5" stroke-linejoin="round">
          <path d="M0 0 54 -27 108 0 54 27Z" fill="#f9fffb" /><path
            d="M0 0 54 27V84L0 57Z"
            fill="#cceee0"
          /><path d="M54 27 108 0V57L54 84Z" fill="#7dccb5" />
          <path d="M20 -10 34 -17 88 10V27L74 34V17Z" fill="#42ae91" />
          <path d="M8 22 34 35V54L8 41Z" fill="#fff" /><path
            d="M13 28v11m3-10v12m4-10v11m2-10v12m5-10v12m3-10v11"
          />
        </g>
        <g id="beam" stroke="#0c6f62" stroke-width="1.6" stroke-linejoin="round"
          ><path d="m0 0 195 97 103-51-195-97Z" fill="#e0f5ed" /><path
            d="M0 0V12L195 109V97Z"
            fill="#51ad9b"
          /><path d="m195 97 103-51v12l-103 51Z" fill="#168271" /></g
        >
      </defs>
      <path
        fill="url(#grid)"
        d="M0 170 270 35 500 150V250L260 370H110L0 320Z"
      />
      <path d="M45 202 245 302 420 214 217 115" fill="#97d7c5" opacity=".39" />
      <g transform="translate(74 78)"
        ><path d="M99 -49V107M292 46V204" stroke="#0d655a" stroke-width="9" />
        <use href="#beam" y="120" /><use
          href="#box"
          x="30"
          y="62"
          transform="translate(17 39) scale(.76)"
        /><use
          href="#box"
          x="30"
          y="62"
          transform="translate(107 83) scale(.76)"
        />
        <use href="#beam" y="19" /><use
          href="#box"
          transform="translate(29 -21) scale(.76)"
        /><use href="#box" transform="translate(125 26) scale(.76)" />
        <path
          d="M3 -8V158M195 85V253M296 26V202"
          stroke="#116d60"
          stroke-width="8"
        /><path
          d="M0 -8V158M192 85V253M293 26V202"
          stroke="#50b09b"
          stroke-width="3"
        /></g
      >
      <use href="#box" transform="translate(313 240) scale(1.14)" />
      <path
        d="m300 229 35-18m-35 18v33m142-22v-13l-31-16m31 62v35l-32 16m-110-33v15l31 17"
        stroke="#0e7d6c"
        stroke-width="3.5"
        stroke-linejoin="round"
      />
      <path
        d="m40 254 56 28m-41-36 56 28m-53-45 12 6m-36 33 12 6"
        stroke="#84bcaf"
        stroke-width="2"
      />
    </svg>
    <span class="row subtle"
      ><Database size={15} />{config?.shared
        ? "Общая база PostgreSQL"
        : "Локальная база SQLite"}</span
    >
  </section>
  <section class="entry">
    {#if !config}<h2>{problem || "Запуск Inventra…"}</h2>
      {#if problem}<button onclick={retry}>Повторить</button>{/if}
    {:else}
      <form onsubmit={submit}>
        <div class="startIcon">
          {#if remote}<Cable />{:else if creating}<Building2
            />{:else}<LockKeyhole />{/if}
        </div>
        <h2>
          {remote
            ? "Подключение к серверу"
            : creating
              ? "Создание организации"
              : config.organization}
        </h2>
        <p class="subtle">
          {remote
            ? "Откройте общую базу по адресу от администратора."
            : creating
              ? config.shared
                ? "Настройте общую базу и доступ администратора."
                : "Данные будут храниться на этом компьютере."
              : "Войдите в свою учётную запись."}
        </p>
        {#if remote}<label
            >Адрес сервера<input
              type="url"
              placeholder="https://inventra.example.org"
              bind:value={url}
              required
            /></label
          >
        {:else}
          {#if creating}
            <label
              >Название организации<input
                bind:value={organization}
                placeholder="Например, Колледж связи"
                maxlength="120"
                required
              /></label
            >
            <label
              >Профиль<select bind:value={profile}
                >{#each Object.keys(profiles) as p}<option>{p}</option
                  >{/each}</select
              ></label
            >
            {#if config.shared}<label
                >Код первого запуска<input bind:value={code} required /></label
              >{/if}
          {/if}
          <label
            >{creating ? "Логин администратора" : "Логин"}<input
              required
              bind:value={login}
              autocomplete="username"
            /></label
          >
          <label
            >Пароль<input
              type="password"
              required
              minlength="10"
              placeholder={creating ? "Не менее 10 символов" : ""}
              autocomplete={creating ? "new-password" : "current-password"}
              bind:value={password}
            /></label
          >
        {/if}
        {#if error}<p class="error">{error}</p>{/if}
        <button class="primary" disabled={busy}
          >{busy
            ? "Подождите…"
            : remote
              ? "Подключиться"
              : creating
                ? "Создать организацию"
                : "Войти"}<ArrowRight size={17} /></button
        >
        <button
          type="button"
          class="ghost"
          onclick={() => {
            remote = !remote;
            error = "";
          }}
          >{#if remote}<ChevronLeft size={17} />Назад{:else}<Server
              size={16}
            />Подключиться к другой базе{/if}</button
        >
      </form>
    {/if}
  </section>
</div>
