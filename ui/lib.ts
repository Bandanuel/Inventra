export type Row = Record<string, any>;
export const profiles: Record<string, string[]> = {
  "Универсальная организация": [
    "Подразделение / Помещение",
    "Оборудование, Мебель, Материалы",
    "Размеры, Комплектность",
  ],
  Школа: [
    "Корпус / Этаж / Кабинет",
    "Учебное оборудование, Мебель, Техника",
    "Класс, Комплектность",
  ],
  Колледж: [
    "Корпус / Этаж / Кабинет",
    "Компьютеры, Мебель, Оргтехника, Оборудование",
    "Процессор, ОЗУ, Накопитель",
  ],
  Университет: [
    "Корпус / Этаж / Аудитория",
    "Лабораторное оборудование, Компьютеры, Мебель",
    "Дата поверки, Мощность",
  ],
  "Строительная компания": [
    "Строительный объект / Участок / Бригада",
    "Инструменты, Техника, Материалы",
    "Моточасы, Дата обслуживания",
  ],
  "Производственное предприятие": [
    "Предприятие / Цех / Участок",
    "Станки, Инструменты, Запасы",
    "Моточасы, Мощность",
  ],
  Офис: [
    "Филиал / Отдел / Помещение",
    "Компьютеры, Оргтехника, Мебель",
    "Процессор, ОЗУ, Материал",
  ],
  Склад: [
    "Склад / Зона / Стеллаж",
    "Товары, Тара, Материалы",
    "Партия, Срок хранения",
  ],
  "Медицинское учреждение": [
    "Корпус / Отделение / Кабинет",
    "Медоборудование, Мебель, Расходные материалы",
    "Дата поверки, Класс",
  ],
  "Торговое предприятие": [
    "Магазин / Зал / Секция",
    "Кассы, Торговое оборудование, Товары",
    "Артикул, Гарантия",
  ],
};
export const roles: Row = {
  admin: "Администратор",
  manager: "Руководитель",
  inspector: "Инвентаризатор",
  owner: "Материально ответственное лицо",
  staff: "Сотрудник",
  viewer: "Наблюдатель",
};
export const permissions: Row = {
  move: "Перемещение",
  request: "Заявки",
  assign: "Назначение МОЛ",
  approve: "Согласование",
  edit: "Редактирование",
  cost: "Изменение цены",
  report: "Отчёты",
  audit: "Проверки",
  retire: "Списание",
};
export const fields: Row = {
  name: "Наименование",
  number: "Инв. №",
  serial: "Серийный номер",
  category: "Категория",
  path: "Местоположение",
  owner: "Ответственный",
  qty: "Количество",
  unit: "Ед. изм.",
  cost: "Цена, ₽",
  state: "Состояние",
  status: "Статус",
  maker: "Производитель",
  model: "Модель",
  holder: "Пользователь",
  purchased: "Приобретено",
  registered: "Принято на учёт",
  checked: "Дата проверки",
  note: "Комментарий",
  custom: "Характеристики",
};
export const states = [
  "Исправно",
  "Требует ремонта",
  "Ремонт",
  "Повреждено",
  "Удовлетворительно",
  "Неисправно",
];
export const statuses = [
  "На учёте",
  "Выдано",
  "В ремонте",
  "Обслуживание",
  "Зарезервировано",
  "Списано",
  "Архив",
];
export const outcomes = [
  "Найдено",
  "Не найдено",
  "В другом помещении",
  "Повреждено",
  "Требует ремонта",
  "Требует уточнения",
];
export const money = (x: any) =>
  Number(String(x).replace(",", ".").replace(/\s|₽/g, "")).toLocaleString(
    "ru-RU",
    { maximumFractionDigits: 2 },
  ) + " ₽";
export const date = (x: string) =>
  new Date(x).toLocaleString("ru-RU", {
    dateStyle: "short",
    timeStyle: "short",
  });
export const leaf = (p: string) => p?.split(" / ").at(-1) || "Без места";
export const id = () => crypto.randomUUID();
export let token = sessionStorage.getItem("inventra") || "";
export function auth(t: string) {
  token = t;
  sessionStorage.setItem("inventra", t);
}
export async function api(op: string, body?: any, signal?: AbortSignal) {
  const form = body instanceof FormData;
  const r = await fetch("/api/" + op, {
    method: body ? "POST" : "GET",
    headers: {
      Authorization: "Bearer " + token,
      ...(form ? {} : { "Content-Type": "application/json" }),
    },
    body: form ? body : JSON.stringify(body),
    signal,
  });
  if (!r.ok) {
    let s = await r.text();
    try {
      s = JSON.parse(s).error;
    } catch {}
    throw Object.assign(new Error(s || "Запрос не выполнен"), {
      status: r.status,
    });
  }
  return r.headers.get("content-type")?.includes("application/json")
    ? r.json()
    : r.blob();
}
export function saveAs(b: Blob, name: string) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(b);
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 5000);
}
export function csv(rows: any[][], title: string) {
  saveAs(
    new Blob(
      [
        "\uFEFF",
        rows
          .map((r) =>
            r
              .map(
                (c) =>
                  '"' +
                  String(c ?? "")
                    .replace(/^(?=\s*[-+=@])|^(?=[\r\t\n])/, "'")
                    .replaceAll('"', '""') +
                  '"',
              )
              .join(";"),
          )
          .join("\r\n"),
      ],
      { type: "text/csv" },
    ),
    title + ".csv",
  );
}
export function uuidFile(f: File) {
  return new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(",")[1]);
    reader.onerror = reject;
    reader.readAsDataURL(f);
  });
}
export async function dropped(dt: DataTransfer) {
  const roots = Array.from(dt.items)
    .map((x) => x.webkitGetAsEntry?.())
    .filter(Boolean);
  const files: File[] = [];
  async function walk(entry: any) {
    if (entry.isFile)
      files.push(await new Promise<File>((ok, fail) => entry.file(ok, fail)));
    else {
      const reader = entry.createReader();
      while (true) {
        const list: any[] = await new Promise((ok, fail) =>
          reader.readEntries(ok, fail),
        );
        if (!list.length) break;
        for (const child of list) await walk(child);
      }
    }
  }
  if (!roots.length) return Array.from(dt.files);
  for (const root of roots) await walk(root);
  return files;
}
