// Що вибрано. Живе в адресі сторінки, тож вибір можна зберегти, переслати і скасувати кнопкою «Назад».
const { parts, fonts: shipped, replies: defaultReplies = [], accents = [] } = await (await fetch("catalog.json")).json();
const own = []; // свої шрифти, лише до закриття сторінки
const names = parts.map((part) => part.name);

export { accents, defaultReplies, parts };
export const SETS = [
  { title: "Повна", about: "Усі частини", on: names },
  {
    title: "Лише українська",
    about: "Мова, дати, дні тижня й емодзі, екрани звичайні",
    on: ["ukrainian", "dates", "monday", "weekdays", "emoji"],
  },
  { title: "Звичайна FMC", about: "Стокові екрани й мови, підписи FMC українські", on: [] },
];

export const config = {
  view: "",
  on: new Set(names),
  text: "",
  figures: "",
  accent: "1",
  sound: "3,2,2",
  replies: [...defaultReplies],
};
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
export const customReplies = () => config.replies.some((text, i) => text !== defaultReplies[i]);
export const accentInfo = (spec = config.accent) =>
  accents.find((a) => a.id === spec) ?? { id: spec, name: spec.toUpperCase(), hex: spec };

export const DEFAULT_SOUND = "3,2,2";
export function parseSound(raw = config.sound) {
  const parts = String(raw || DEFAULT_SOUND).split(",").map(Number);
  if (parts.length !== 3 || parts.some((n) => !Number.isInteger(n))) return { triggers: 3, when: 2, vol: 2 };
  const [triggers, when, vol] = parts;
  if (triggers < 0 || triggers > 15 || when < 0 || when > 4 || vol < 1 || vol > 3) {
    return { triggers: 3, when: 2, vol: 2 };
  }
  return { triggers, when, vol };
}
export const formatSound = ({ triggers, when, vol }) => `${triggers},${when},${vol}`;

function validAccent(raw) {
  if (!raw) return "1";
  if (accents.some((a) => a.id === raw)) return raw;
  return /^#[0-9a-fA-F]{6}$/.test(raw) ? raw.toLowerCase() : "1";
}

function read() {
  const saved = new URLSearchParams(location.hash.slice(1));
  const without = new Set((saved.get("without") ?? "").split(","));
  config.view = ["parts", "fonts", "accent", "sound", "replies"].includes(saved.get("view")) ? saved.get("view") : "";
  config.on = new Set(names.filter((name) => !without.has(name)));
  for (const id of ["text", "figures"]) config[id] = font(saved.get(id)) ? saved.get(id) : "";
  config.accent = validAccent(saved.get("accent"));
  config.sound = saved.get("asnd") ? formatSound(parseSound(saved.get("asnd"))) : DEFAULT_SOUND;
  config.replies = [...defaultReplies];
  const rawReplies = saved.get("r");
  if (rawReplies) {
    try {
      const parsed = JSON.parse(rawReplies);
      if (Array.isArray(parsed) && parsed.length === defaultReplies.length && parsed.every((s) => typeof s === "string")) {
        config.replies = parsed;
      }
    } catch {
      // пошкоджений рядок в адресі просто ігнорується
    }
  }
}

function address() {
  const state = new URLSearchParams();
  if (config.view) state.set("view", config.view);
  const on = chosen();
  const without = names.filter((name) => !on.includes(name));
  if (without.length) state.set("without", without.join(","));
  for (const id of ["text", "figures"]) if (config[id]) state.set(id, config[id]);
  if (config.accent && config.accent !== "1") state.set("accent", config.accent);
  if (config.sound && config.sound !== DEFAULT_SOUND) state.set("asnd", config.sound);
  if (customReplies()) state.set("r", JSON.stringify(config.replies));
  return state.size ? `#${state}`.replaceAll("%2C", ",") : location.pathname;
}

export function change(values) {
  const moved = "view" in values && values.view !== config.view;
  Object.assign(config, values);
  history[moved ? "pushState" : "replaceState"](null, "", address());
  for (const watcher of watchers) watcher(moved);
}

// Оновлює відповіді та URL без перемальовування DOM (щоб не втрачати фокус і не зсувати кнопку під кліком).
export function syncReplies(next) {
  config.replies = next;
  history.replaceState(null, "", address());
}

addEventListener("popstate", () => {
  const view = config.view;
  read();
  for (const watcher of watchers) watcher(view !== config.view);
});
read();
