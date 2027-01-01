// Що вибрано. Живе в адресі сторінки, тож вибір можна зберегти, переслати і скасувати кнопкою «Назад».
const { parts, fonts: shipped } = await (await fetch("catalog.json")).json();
const own = []; // свої шрифти, лише до закриття сторінки
const names = parts.map((part) => part.name);

export { parts };
export const SETS = [
  { title: "Повна", about: "Усі частини", on: names },
  { title: "Лише українська", about: "Мова, дати й емодзі, екрани звичайні", on: ["ukrainian", "dates", "monday", "emoji"] },
  { title: "Звичайна FMC", about: "Стокові екрани й мови, підписи FMC українські", on: [] },
];

export const config = { view: "", on: new Set(names), text: "", figures: "", changes: {} };
const VIEWS = ["parts", "fonts", "texts", "install"];
const watchers = [];
export const onChange = (watcher) => watchers.push(watcher);

export const fonts = () => [...shipped, ...own];
export const font = (id) => fonts().find((found) => found.id === id);
export function addFont(name, files) {
  const added = { id: `own-${own.length}`, name, about: "свій", files };
  own.push(added);
  return added;
}

export const blocked = (part) => Boolean(part.needs) && !config.on.has(part.needs);
export const chosen = () => parts.filter((part) => config.on.has(part.name) && !blocked(part)).map((part) => part.name);
export const sameSet = (set) => set.on.length === chosen().length && set.on.every((name) => config.on.has(name));

function read() {
  const saved = new URLSearchParams(location.hash.slice(1));
  const without = new Set((saved.get("without") ?? "").split(","));
  config.view = VIEWS.includes(saved.get("view")) ? saved.get("view") : "";
  config.on = new Set(names.filter((name) => !without.has(name)));
  for (const id of ["text", "figures"]) config[id] = font(saved.get(id)) ? saved.get(id) : "";
}

function address() {
  const state = new URLSearchParams();
  if (config.view) state.set("view", config.view);
  const on = chosen();
  const without = names.filter((name) => !on.includes(name));
  if (without.length) state.set("without", without.join(","));
  for (const id of ["text", "figures"]) if (config[id]) state.set(id, config[id]);
  return state.size ? `#${state}`.replaceAll("%2C", ",") : location.pathname;
}

/** `quiet`: екран сам уже показує зміну. */
export function change(values, quiet = false) {
  const moved = "view" in values && values.view !== config.view;
  Object.assign(config, values);
  history[moved ? "pushState" : "replaceState"](null, "", address());
  for (const watcher of watchers) watcher(moved, quiet);
}

// Свої тексти задовгі для адреси, тож лежать у пам'яті браузера.
const TEXTS = "texts";
try {
  config.changes = JSON.parse(localStorage.getItem(TEXTS)) ?? {};
} catch { /* пам'ять закрита або зіпсована: без своїх текстів */ }

export function setText(number, text) {
  const changes = { ...config.changes };
  if (text === undefined) delete changes[number];
  else changes[number] = text;
  try {
    localStorage.setItem(TEXTS, JSON.stringify(changes));
  } catch { /* лишаться до закриття сторінки */ }
  change({ changes }, true);
}

addEventListener("popstate", () => {
  const view = config.view;
  read();
  for (const watcher of watchers) watcher(view !== config.view);
});
read();
