// Екран «Написи»: пошук, правка, свої тексти зберігаються в браузері.
import { change, config, setText } from "./config.js";
import { $, make } from "./dom.js";
import { fit, paintScreen } from "./pixels.js";
import { stock } from "./stock.js";
import { work } from "./work.js";

const PAGE = 40;
const FORMAT = /%[-+0#]*\d*(?:\.\d+)?(?:hh|h|ll|l)?[a-zA-Z%]/g;
let all, filter = "all", words = "", limit = PAGE, timer;

const now = (number, ours) => config.changes[number] ?? ours;
const formats = (text) => (text.match(FORMAT) ?? []).join(" ");
export function problem(english, text) {
  if (!text.trim()) return "Напис не може бути порожнім";
  if (formats(english) !== formats(text)) return `Мають лишитися, у тому ж порядку: ${formats(english) || "жодних %"}`;
  return "";
}

function line([number, english, ours]) {
  const note = make("small", { className: "note" });
  const reset = make("button", { type: "button", className: "reset", onclick: () => {
    input.value = ours;
    setText(number);
    look();
    input.focus();
  } }, "Повернути");
  const input = make("textarea", { rows: 1, value: now(number, ours), lang: "uk", spellcheck: true });
  input.setAttribute("aria-label", english);
  const look = () => {
    const wrong = problem(english, input.value);
    note.textContent = wrong || (fit.wide.includes(number) ? "Може не вміститися" : "");
    note.classList.toggle("wrong", Boolean(wrong));
    input.setAttribute("aria-invalid", Boolean(wrong));
    reset.hidden = input.value === ours;
  };
  const show = () => {
    clearTimeout(timer);
    timer = setTimeout(() => paintScreen(number, look), 250);
  };
  input.addEventListener("focus", show);
  input.addEventListener("input", () => {
    if (!problem(english, input.value)) {
      setText(number, input.value === ours ? undefined : input.value);
      show();
    }
    look();
  });
  look();
  return make("div", { className: "text" }, make("span", {}, english), input, note, reset);
}

function list(box) {
  const find = words.toLowerCase();
  const found = all.filter(([number, english, ours]) =>
    (filter === "all" || (filter === "mine" ? number in config.changes : fit.wide.includes(number))) &&
    (!find || english.toLowerCase().includes(find) || now(number, ours).toLowerCase().includes(find)));
  box.replaceChildren(...found.slice(0, limit).map(line));
  if (found.length > limit) {
    box.append(make("button", { type: "button", className: "more", onclick: () => {
      limit += PAGE;
      list(box);
    } }, `Показати ще ${Math.min(PAGE, found.length - limit)}`));
  }
  if (!found.length) {
    box.append(make("p", { className: "empty" }, filter === "mine" && !find ? "Ви ще нічого не змінили"
      : filter === "wide" && !find ? "Усі написи вміщаються" : "Нічого не знайдено"));
  }
}

export const showWide = () => {
  filter = "wide";
  words = "";
  change({ view: "texts" });
};

export function textList() {
  if (!stock.data) return [make("p", { className: "empty" }, "Виберіть стоковий образ: англійські тексти беруться з нього")];
  const box = make("div", { className: "texts" }, all ? "" : make("p", { className: "empty", role: "status" }, "Читаю тексти"));
  const again = () => {
    limit = PAGE;
    if (all) list(box);
  };
  const search = make("input", { type: "search", value: words, placeholder: "Battery або Батарея", oninput: () => {
    words = search.value;
    again();
  } });
  search.setAttribute("aria-label", "Знайти напис");
  const tabs = [["all", "Усі"], ["mine", "Мої"], ["wide", "Задовгі"]].map(([id, title]) =>
    make("label", { className: "option" }, make("input", { type: "radio", name: "filter", checked: id === filter, onchange: () => {
      filter = id;
      again();
    } }), make("span", {}, title)));
  const ready = all ? Promise.resolve() : work("texts").then((found) => { all = found; });
  ready.then(() => paintScreen("text")).then(() => box.isConnected && list(box))
    .catch((error) => box.replaceChildren(make("p", { className: "empty" }, error.message)));
  if (all) list(box);
  return [make("fieldset", { className: "tabs" }, make("legend", { className: "hidden" }, "Які написи"), ...tabs), search, box];
}

export const mine = () => Object.keys(config.changes).length;
