// Екран «Встановлення»: ключ, з'єднання, передача.
import { build } from "./builder.js";
import { $, make } from "./dom.js";
import { stock } from "./stock.js";
import { connect, fromHex, KeyRefused, toHex } from "./ble.js";

export const possible = Boolean(navigator.bluetooth);
export const flash = { state: "", percent: 0, left: "", error: "" }; // "", "connect", "send", "done"
let source = "built", way = "", typed = "";
const KEY = "watch-key";
const saved = () => {
  try {
    return localStorage.getItem(KEY) ?? "";
  } catch {
    return "";
  }
};
const keep = (key) => {
  try {
    key ? localStorage.setItem(KEY, key) : localStorage.removeItem(KEY);
  } catch { /* доведеться вводити щоразу */ }
};

const clean = (text) => text.trim().replace(/^0x/i, "").replace(/[\s:-]/g, "").toLowerCase();
const isKey = (text) => /^[0-9a-f]{32}$/.test(text) && /[1-9a-f]/.test(text);
const image = () => (source === "built" ? build.result?.image : stock.data);
export const busy = () => ["connect", "send"].includes(flash.state);
export const button = () => (flash.state === "connect" ? "З'єдную" : flash.state === "send" ? "Передаю"
  : flash.state === "done" ? "Готово" : "Вибрати годинник і встановити");
export const ready = () => !busy() && possible && (flash.state === "done" || (image() && (way !== "key" || isKey(clean(typed)))));

function pick(name, value, current, title, about, set, disabled = false) {
  return make("label", { className: "option" },
    make("input", { type: "radio", name, checked: value === current, disabled, onchange: () => set(value) }),
    make("span", {}, title), make("small", {}, about));
}

export function installView(redraw) {
  if (!possible) {
    return [make("p", { className: "empty" }, "Цей браузер не вміє Bluetooth. Відкрийте сторінку в Chrome на Android чи комп'ютері. Зібраний файл можна зберегти й перенести туди.")];
  }
  if (flash.state === "done") {
    return [make("section", { className: "result" }, make("h2", {}, "Прошивку передано"),
      make("p", {}, "Годинник сам її встановить і перезавантажиться. Це кілька хвилин, не знімайте його із зарядки."),
      make("p", {}, "Якщо він напише «Please connect to the app to upgrade again», встановіть ще раз."))];
  }
  if (busy()) {
    return [make("section", { className: "result" }, make("h2", {}, flash.state === "connect" ? "Тримайте годинник поруч" : "Не закривайте сторінку"),
      make("p", {}, flash.state === "connect" ? "Якщо на годиннику з'явиться вікно з'єднання, не підтверджуйте його." : "Телефон має лежати поруч із годинником, екран не гасне сам."))];
  }
  const key = saved();
  way ||= key ? "saved" : "key";
  if (way === "saved" && !key) way = "key";
  if (!build.result) source = "stock";
  const set = (value) => {
    way = value;
    flash.error = "";
    redraw();
  };
  const field = make("input", { type: "password", value: typed, autocomplete: "off", spellcheck: false, placeholder: "32 символи",
    oninput: () => {
      typed = field.value;
      note.textContent = typed && !isKey(clean(typed)) ? "У ключі 32 символи: цифри й літери a–f" : "";
      $("act").disabled = !ready();
    } });
  field.setAttribute("aria-label", "Ключ годинника");
  const note = make("small", {}, "");
  return [
    flash.error && make("section", { className: "result bad" }, make("h2", {}, "Не встановилося"), make("p", {}, flash.error)),
    make("fieldset", {}, make("legend", {}, "Що встановити"),
      pick("source", "built", source, build.result ? "Зібрана прошивка" : "Зібраної ще немає",
        build.result ? build.result.name : "Спершу зберіть її", (value) => { source = value; redraw(); }, !build.result),
      pick("source", "stock", source, "Заводська 1.0.0.73", "Повернути все, як було", (value) => { source = value; redraw(); }, !stock.data)),
    make("fieldset", {}, make("legend", {}, "Ключ годинника"),
      key && pick("way", "saved", way, "Збережений", "З минулого встановлення в цьому браузері", set),
      pick("way", "key", way, "Ввести свій", "Його показує Gadgetbridge. Усе підключене лишиться підключеним", set),
      way === "key" && make("div", { className: "field" }, field, note),
      pick("way", "new", way, "Створити новий", "Nothing X чи Gadgetbridge доведеться підключати до годинника заново", set)),
    make("ul", {}, make("li", {}, "Закрийте Nothing X, Gadgetbridge і FMC Companion"), make("li", {}, "Поставте годинник на зарядку"),
      make("li", {}, "Передача триває від 10 до 30 хвилин")),
  ].filter(Boolean);
}

const hold = (event) => event.preventDefault();
export async function install(show) {
  const data = new Uint8Array(image());
  const key = way === "saved" ? saved() : clean(typed);
  const set = (values) => {
    Object.assign(flash, values);
    show();
  };
  let link, lock, quiet;
  try {
    Object.assign(flash, { state: "connect", percent: 0, left: "", error: "" });
    const wanted = connect(); // вікно вибору відкривається лише одразу після натискання
    show();
    link = await wanted;
    addEventListener("beforeunload", hold);
    lock = await navigator.wakeLock?.request("screen").catch(() => undefined);
    if (way === "new") {
      keep(toHex(await link.watch.pair()));
    } else {
      await link.watch.enter(fromHex(key));
      keep(key);
    }
    way = "saved";
    typed = "";
    set({ state: "send" });
    let first;
    const slow = () => set({ left: ", годинник пише в пам'ять, це може тривати кілька хвилин" });
    await link.watch.update(data, (percent) => {
      if (percent !== flash.percent) {
        clearTimeout(quiet);
        quiet = setTimeout(slow, 20000);
      }
      const now = performance.now();
      first ??= { percent, now };
      const done = percent - first.percent;
      const minutes = done > 1 ? Math.ceil((((now - first.now) / done) * (100 - percent)) / 60000) : 0;
      if (percent !== flash.percent) set({ percent, left: minutes ? `, лишилося близько ${minutes} хв` : "" });
    });
    set({ state: "done" });
  } catch (error) {
    if (error.name === "NotFoundError") return set({ state: "" }); // вікно вибору закрили
    if (error instanceof KeyRefused && way === "saved") {
      keep("");
      way = "key";
    }
    const text = error instanceof KeyRefused ? "Годинник не прийняв ключ. Перевірте його або створіть новий"
      : error.name === "NetworkError" ? "Не вдалося з'єднатися. Закрийте інші застосунки годинника й спробуйте ще раз" : error.message;
    set({ state: "", error: flash.state === "send" ? `${text}. Стара прошивка працює далі, можна почати знову` : text });
  } finally {
    clearTimeout(quiet);
    removeEventListener("beforeunload", hold);
    lock?.release();
    if (flash.state !== "done") link?.close();
  }
}
export const again = () => Object.assign(flash, { state: "", error: "" });
