// Чотири екрани: збірка (огляд), частини, шрифти, швидкі відповіді.
import { addFont, blocked, change, chosen, config, customReplies, font, fonts, parts, sameSet, SETS, syncReplies } from "./config.js";
import { build, invalidateIfChanged } from "./builder.js";
import { $, make } from "./dom.js";
import { stock } from "./stock.js";
import { load, show } from "./watch.js";

const REPOSITORY = "https://github.com/hampta/cmf-watch-fmc-uk";
export const TITLES = { "": "Своя прошивка", parts: "Частини", fonts: "Шрифти", replies: "Швидкі відповіді" };
let problem = ""; // чому не підійшов свій шрифт
let figures = false; // на екрані шрифтів вибираємо цифри, а не текст
const encoder = new TextEncoder();
const REPLY_BUDGET = 430; // приблизний запас у TextRoom для 7 відповідей (разом із завершальними нулями)

const fontName = (id) => font(id)?.name ?? "Inter";
const replyBytes = (list) => list.reduce((sum, text) => sum + encoder.encode(text).length + 1, 0);

function open(title, value, action, bad = false) {
  return make("button", { type: "button", className: `open${bad ? " bad" : ""}`, onclick: action },
    make("span", {}, title), make("small", {}, value));
}

function option(name, title, about, checked, pick) {
  const input = make("input", { type: "radio", name, checked, onchange: pick });
  return make("label", { className: "option" }, input, make("span", {}, title), make("small", {}, about));
}

function overview() {
  const sets = make("fieldset", { className: "sets" }, make("legend", {}, "Набір"),
    ...SETS.map((set) => option("set", set.title, set.about, sameSet(set), () => {
      show("face");
      change({ on: new Set(set.on) });
    })));
  const same = config.text === config.figures;
  const faces = same ? fontName(config.text) : `${fontName(config.text)}, цифри ${fontName(config.figures)}`;
  const repliesLabel = customReplies() ? "змінені" : "типові";
  const details = make("div", { className: "details" },
    open("Частини", `${chosen().length} з ${parts.length}`, () => change({ view: "parts" })),
    open("Шрифти", faces, () => change({ view: "fonts" })),
    open("Швидкі відповіді", repliesLabel, () => change({ view: "replies" })),
    open("Стоковий образ", stock.note, () => $("stock").click(), stock.bad));
  return [result(), sets, details, make("footer", {},
    make("p", {}, "Лише для CMF Watch Pro 2. Збирається в цьому браузері, образ нікуди не надсилається."),
    make("p", {}, "На справжньому годиннику перевірено лише попередні збірки з Inter. Стоковим образом можна повернутися назад."),
    make("p", {}, make("a", { href: `${REPOSITORY}#встановити` }, "Як встановити"), make("a", { href: REPOSITORY }, "Код і ліцензії")))];
}

function result() {
  if (build.error) {
    return make("section", { className: "result bad" }, make("h2", {}, "Не зібралося"), make("p", {}, build.error),
      build.details && make("details", {}, make("summary", {}, "Подробиці"), make("pre", {}, build.details)));
  }
  if (!build.result) return null;
  const { image, seconds, sha256 } = build.result;
  const size = (image.byteLength / (1 << 20)).toFixed(1).replace(".", ",");
  return make("section", { className: "result" }, make("h2", {}, "Прошивка готова"),
    make("p", {}, `${size} МБ, зібрано за ${seconds} с`), make("code", {}, `sha256 ${sha256}`));
}

function partList() {
  return [...new Set(parts.map((part) => part.group))].map((group) => make("fieldset", {}, make("legend", {}, group),
    ...parts.filter((part) => part.group === group).map((part) => {
      const input = make("input", { type: "checkbox", name: part.name, checked: config.on.has(part.name), disabled: blocked(part),
        onfocus: () => show(part.name),
        onchange: () => {
          const on = new Set(config.on);
          if (!on.delete(part.name)) on.add(part.name);
          show(part.name);
          change({ on });
        } });
      input.setAttribute("role", "switch");
      input.setAttribute("aria-description", part.about);
      const needs = blocked(part) && parts.find((found) => found.name === part.needs);
      return make("label", { className: "part", onpointerenter: ({ pointerType }) => pointerType === "mouse" && show(part.name) },
        make("span", {}, part.title), needs && make("small", {}, `Разом із «${needs.title}»`), input);
    })));
}

function fontList() {
  const target = figures ? "figures" : "text";
  const tab = (title, mine) => option("target", title, "", mine === figures, () => {
    figures = mine;
    show(mine ? "face" : "messages");
    change({});
  });
  const faces = [{ id: "", name: "Inter", about: "як у стоковій" }, ...fonts()].map(({ id, name, about }) => {
    const line = option("font", name, about, config[target] === id, () => change({ [target]: id }));
    load(id).then((family) => { line.children[1].style.fontFamily = family; });
    return line;
  });
  return [make("fieldset", { className: "tabs" }, make("legend", { className: "hidden" }, "Що міняти"), tab("Текст", false), tab("Великі цифри", true)),
    make("fieldset", {}, make("legend", { className: "hidden" }, "Шрифт"), ...faces),
    open("Додати свій TTF або OTF", problem || "З українськими літерами, можна кілька накреслень одразу", () => $("own").click(), Boolean(problem))];
}

function repliesList() {
  const used = replyBytes(config.replies);
  const meter = make("p", { className: `reply-meter${used > REPLY_BUDGET ? " bad" : ""}` },
    `Використано ${used} з ~${REPLY_BUDGET} байтів (точна перевірка під час збірки)`);
  const rows = config.replies.map((text, index) => {
    const input = make("input", {
      type: "text",
      className: "reply-input",
      value: text,
      maxLength: 100,
      oninput: (event) => {
        const next = [...config.replies];
        next[index] = event.target.value;
        syncReplies(next);
        invalidateIfChanged();
        const n = replyBytes(next);
        meter.textContent = `Використано ${n} з ~${REPLY_BUDGET} байтів (точна перевірка під час збірки)`;
        meter.classList.toggle("bad", n > REPLY_BUDGET);
        show("replies");
      },
    });
    return make("label", { className: "reply-row" }, make("small", {}, `Відповідь ${index + 1}`), input);
  });
  return [meter, make("fieldset", { className: "replies" }, make("legend", { className: "hidden" }, "7 відповідей"), ...rows)];
}

export const VIEWS = { "": overview, parts: partList, fonts: fontList, replies: repliesList };
export const firstScene = () => (config.view === "replies" ? "replies" : config.view === "fonts" && !figures ? "messages" : config.view === "parts" ? parts[0].name : "face");

const WEIGHTS = [[/thin|hairline/i, 100], [/(extra|ultra)[-_ ]?light/i, 200], [/light/i, 300], [/semi[-_ ]?bold|demi/i, 600],
  [/(extra|ultra)[-_ ]?bold|black|heavy/i, 800], [/medium/i, 500], [/bold/i, 700]];
export async function takeFont(picked) {
  const files = {};
  for (const file of picked) files[WEIGHTS.find(([name]) => name.test(file.name))?.[1] ?? 400] = await file.arrayBuffer();
  const name = picked[0].name.replace(/\.\w+$/, "").split(/[-[]/)[0];
  try {
    await new FontFace("check", Object.values(files)[0].slice(0)).load();
  } catch {
    problem = `${name}: це не файл шрифту TTF чи OTF`;
    change({});
    return;
  }
  problem = "";
  change({ [figures ? "figures" : "text"]: addFont(name, files).id });
}
