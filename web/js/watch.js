// Годинник показує частину, якої торкнулися, вибраними шрифтами та кольором акценту.
import { accentInfo, config, font, parseSound, parts } from "./config.js";
import { $ } from "./dom.js";

// Ті самі картинки Twemoji, що й у прошивці: системні емодзі на кожному телефоні свої.
const EMOJI = ["1f1fa-1f1e6", "1f4e6", "1f35e", "1f384", "2764-fe0f-200d-1f525", "1f6b2"];
const COLORS = ["#ff4a1c", "#ff5068", "#ffb000", "#3bd98a", "#1fd0e6", "#689dff", "#bd90ff", "#ff7ad2"];
const icon = (path, kind = "") => `<i class="${kind}"><svg viewBox="0 0 24 24"><path d="${path}"/></svg></i>`;
const SUN = "M12 8a4 4 0 100 8 4 4 0 000-8zM12 2v2M12 20v2M2 12h2M20 12h2M5 5l1 1M18 18l1 1M5 19l1-1M18 6l1-1";
const LAMP = "M8 13a5 5 0 118 0l-1 3H9zM10 20h4";
const PHONE = "M8 3h8v18H8zM11 18h2";
const CLOCK = "M12 6a6 6 0 100 12 6 6 0 000-12zM12 9v3l2 1M9 3h6M9 21h6";
const GEAR = "M12 9a3 3 0 100 6 3 3 0 000-6zM12 3v3M12 18v3M3 12h3M18 12h3M6 6l2 2M16 16l2 2M6 18l2-2M16 8l2-2";
const RUN = "M14 4h1M8 9l4-2 3 3 3 1M12 7l-2 6 4 2v5M10 13l-2 3H5";
const HEART = "M12 20l-7-7a4 4 0 017-5 4 4 0 017 5z";
const GRID = "M5 5h5v5H5zM14 5h5v5h-5zM5 14h5v5H5zM14 14h5v5h-5z";

const row = (kind, letter, name, text, count = "") =>
  `<div class="card ${kind}"><i>${letter}</i><div><p>${name}</p><p>${text}</p></div>${count && `<b>${count}</b>`}</div>`;
const list = (...items) => `<div class="list">${items.map(([path, name]) => `<p>${icon(path)}${name}</p>`).join("")}</div>`;

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

const SCENES = {
  messages: () => row("far top", "Д", "Дніпро", "Відбій тривоги") + row("near", "О", "Олена", "І хліб", "3") +
    row("far bottom", "С", "Сусід", "Дякую!"),
  alert: () => `<p>Повітряні Сили</p><p class="large">Загроза балістики</p><span class="pill" style="background:#d03238">Прочитано</span>`,
  otp: () => `<p class="soft">Google</p><span class="pill">Код: 482910</span><p class="soft">Ваш код підтвердження</p>`,
  history: () => row("far top", "М", "Monobank", "Кавʼярня 85₴") + row("near", "О", "Олена", "Уже вдома", "12") +
    row("far bottom", "П", "Пошта", "Посилка прибула"),
  workout: () => `<p class="soft">Біг · Таймер</p><p class="time small">00:24:10</p><p class="soft">↑ сповіщення · ↓ шторка</p>`,
  disconnect: () => `<p>Bluetooth</p><p class="large">Телефон відʼєднано</p><p class="soft">Подвійна вібрація</p>`,
  shade: () => `<p>10:39</p><div class="tiles">${icon(SUN)}${icon(LAMP)}${icon("M6 12h12", "on")}${icon(PHONE)}${icon(CLOCK, "on")}${icon(GEAR)}</div><p class="soft">Не гасити: 5 хв</p>`,
  flashlight: () => `<div class="torch"><span class="pill" style="background:#1b1b1d;color:#fff">Червоний · 3/5</span></div>`,
  player: () => `<p>Без бою</p><p class="soft">Океан Ельзи</p><div class="player">${icon("M17 6l-8 6 8 6zM7 6v12")}${icon("M9 6v12M15 6v12", "on")}${icon("M7 6l8 6-8 6zM17 6v12")}</div>`,
  charge: () => `<div class="ring"><p class="time small">10:39</p><p class="soft">72%</p></div>`,
  apps: () => list([GRID, "Зміна"], [RUN, "Тренування"], [HEART, "Пульс"]),
  color: () => `<p>Колір</p><div class="dots">${COLORS.map((color) => `<i style="background:${color}"></i>`).join("")}</div><p class="soft">Свій відтінок</p>`,
  lock: () => `<p class="large">Блокування</p><p class="soft">Подвійне натискання</p><p class="soft">Також: сповіщення, таймер</p>`,
  ukrainian: () => `<p class="soft">Română</p><p class="language">Українська</p><p class="soft">Polski</p>`,
  dates: () => `<p class="soft">П'ятниця</p><p class="time small">${config.on.has("dates") ? "30.12" : "12/30"}</p>`,
  monday: () => {
    const first = config.on.has("monday");
    const days = first ? "ПВСЧПСН" : "НПВСЧПС";
    const empty = first ? 4 : 5; // 1 січня 2027 — п'ятниця
    return `<div class="month">${[...days].map((day) => `<span class="soft">${day}</span>`).join("")}${"<span></span>".repeat(empty)}${
      Array.from({ length: 24 }, (_, i) => `<span${i ? "" : ' class="today"'}>${i + 1}</span>`).join("")}</div>`;
  },
  emoji: () => `<div class="emoji">${EMOJI.map((code) => `<img src="emoji/${code}.png" alt="">`).join("")}</div>`,
  loader: () => list([GRID, "App Loader"], [GRID, "Бейдж"], [GRID, "Зміна"]),
  bg_timer: () => `<div class="ring"><p class="soft">Таймер у фоні</p><p class="time small">04:12</p><p class="soft">Статус у шторці</p></div>`,
  power: () => `<div class="ring"><p class="time small">72%</p><p class="soft">~18 хв до 100%</p><p class="soft">Автозатемнення 23–07</p></div>`,
  weekdays: () => `<p class="accent">${config.on.has("weekdays") ? "ПН" : "MON"}</p><p class="time">10:39</p>`,
  alert_sound: () => {
    const s = parseSound();
    const when = ["Вимкнено", "Завжди", "Вночі 23–07", "Крім DND", "Вночі / знято"][s.when];
    return `<p>Звук тривоги</p><p class="large">${when}</p><span class="pill" style="background:#d03238">Тест</span>`;
  },
  sound: () => {
    const s = parseSound();
    const when = ["Вимкнено", "Завжди", "Вночі 23–07", "Крім DND", "Вночі / знято"][s.when];
    const listNames = ["Балістика", "Ракети", "Тривога", "Відбій"].filter((_, i) => s.triggers & (1 << i)).join(" · ") || "Нічого";
    return `<p class="soft">Звук тривоги</p><p class="large">${when}</p><p class="soft">${listNames}</p>`;
  },
  accent: () => `<p class="soft">Акцент системи</p><p class="large accent">${esc(accentInfo().name)}</p><span class="pill">Кнопка</span>`,
  replies: () => `<p class="soft">Швидка відповідь</p><span class="pill">${esc((config.replies[0] || "Добре").slice(0, 24))}</span>`,
  face: () => `<p class="accent">${config.on.has("ukrainian") ? "Пт" : "Fri"} ${config.on.has("dates") ? "01.01" : "01/01"}</p><p class="time">10:39</p>`,
};
let scene = "face";

export function show(name = scene) {
  scene = name;
  const part = parts.find((found) => found.name === name);
  const off = Boolean(part) && !config.on.has(name);
  $("watch").className = `watch ${scene}`;
  $("watch").innerHTML = SCENES[scene]();
  $("watch").classList.toggle("off", off && !["dates", "monday"].includes(name));
  $("says").textContent = !part || config.view !== "parts" ? "" : off ? "Вимкнено" : part.about;
}

export async function load(id) {
  const found = font(id);
  if (!found) return "Inter";
  if (!found.face) {
    const source = found.files[500] ?? found.files[400] ?? Object.values(found.files)[0];
    const face = new FontFace(`font-${id}`, typeof source === "string" ? `url(${source})` : source, { weight: "100 900" });
    document.fonts.add(face);
    found.face = face.load();
  }
  await found.face;
  return `"font-${id}"`;
}

function inkFor(hex) {
  const clean = hex.replace("#", "");
  if (clean.length !== 6) return "#160500";
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  return r * 299 + g * 587 + b * 114 > 128000 ? "#000" : "#fff";
}

export async function redraw() {
  const hex = accentInfo().hex;
  document.documentElement.style.setProperty("--accent", hex);
  document.documentElement.style.setProperty("--ink", inkFor(hex));
  for (const id of ["text", "figures"]) {
    document.documentElement.style.setProperty(`--${id}-font`, await load(config[id]));
  }
}
