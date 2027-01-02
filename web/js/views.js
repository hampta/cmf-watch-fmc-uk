// Пʼять екранів: збірка (огляд), частини, шрифти, колір за замовчуванням, швидкі відповіді.
import {
  accentInfo,
  accents,
  addFont,
  blocked,
  change,
  chosen,
  config,
  customReplies,
  font,
  fonts,
  formatSound,
  parseSound,
  parts,
  sameSet,
  SETS,
  syncReplies,
} from "./config.js";
import { build, invalidateIfChanged } from "./builder.js";
import { $, make } from "./dom.js";
import { stock } from "./stock.js";
import { load, show } from "./watch.js";

const REPOSITORY = "https://github.com/hampta/cmf-watch-fmc-uk";
export const TITLES = {
  "": "Своя прошивка",
  parts: "Частини",
  fonts: "Шрифти",
  accent: "Колір за замовчуванням",
  sound: "Звук тривоги",
  replies: "Швидкі відповіді",
};
const SOUND_WHEN = [
  "Вимкнено",
  "Завжди (і в DND)",
  "Лише вночі (23:00–07:00)",
  "Крім «Не турбувати»",
  "Вночі або коли знято з руки",
];
const SOUND_WHEN_SHORT = ["Вимкнено", "Завжди", "Вночі 23–07", "Крім DND", "Вночі / знято"];
const SOUND_TRIGGERS = [
  [0, "Балістика / швидкісна ціль"],
  [1, "Ракети / БПЛА / КАБ / арт."],
  [2, "Повітряна тривога"],
  [3, "Відбій тривоги"],
];
const SOUND_TRIGGERS_SHORT = ["Балістика", "Ракети", "Тривога", "Відбій"];
const SOUND_VOL = [
  [1, "Тихо"],
  [2, "Середня"],
  [3, "Гучно"],
];

function soundSummary() {
  const { triggers, when } = parseSound();
  if (when === 0 || triggers === 0) return "Вимкнено";
  const names = SOUND_TRIGGERS_SHORT.filter((_, i) => triggers & (1 << i));
  return `${SOUND_WHEN_SHORT[when]} · ${names.join(", ")}`;
}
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
  const soundPart = parts.find((p) => p.name === "alert_sound");
  const showSound = soundPart && config.on.has("alert_sound") && !blocked(soundPart);
  const details = make("div", { className: "details" },
    open("Частини", `${chosen().length} з ${parts.length}`, () => change({ view: "parts" })),
    open("Шрифти", faces, () => change({ view: "fonts" })),
    open("Колір за замовчуванням", accentInfo().name, () => change({ view: "accent" })),
    showSound && open("Звук тривоги", soundSummary(), () => change({ view: "sound" })),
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

function accentView() {
  const isCustom = config.accent.startsWith("#");
  const presetRows = accents.map((item) => {
    const input = make("input", {
      type: "radio",
      name: "accent",
      checked: config.accent === item.id,
      onchange: () => change({ accent: item.id }),
    });
    const dot = make("i", { className: "swatch-dot" });
    dot.style.background = item.hex;
    return make("label", { className: "option accent-option" }, input, dot, make("span", {}, item.name));
  });
  const picker = make("input", {
    type: "color",
    className: "color-picker",
    value: isCustom ? config.accent : "#ff4419",
    oninput: (event) => change({ accent: event.target.value.toLowerCase() }),
  });
  const customRow = make(
    "label",
    { className: `open accent-custom${isCustom ? " active" : ""}` },
    make("span", {}, "Свій колір"),
    make("small", {}, isCustom ? config.accent.toUpperCase() : "Натисніть, щоб обрати будь-який"),
    picker,
  );
  return [make("fieldset", {}, make("legend", { className: "hidden" }, "Колір за замовчуванням"), ...presetRows), customRow];
}

function soundView() {
  const cur = parseSound();
  const update = (patch) => change({ sound: formatSound({ ...cur, ...patch }) });
  const whenBox = make(
    "fieldset",
    {},
    make("legend", {}, "Коли вмикати"),
    ...SOUND_WHEN.map((label, idx) => option("sound-when", label, "", cur.when === idx, () => update({ when: idx }))),
  );
  const trigBox = make(
    "fieldset",
    {},
    make("legend", {}, "На що саме"),
    ...SOUND_TRIGGERS.map(([bit, label]) => {
      const input = make("input", {
        type: "checkbox",
        checked: Boolean(cur.triggers & (1 << bit)),
        onchange: () => update({ triggers: cur.triggers ^ (1 << bit) }),
      });
      input.setAttribute("role", "switch");
      return make("label", { className: "part" }, make("span", {}, label), input);
    }),
  );
  const volBox = make(
    "fieldset",
    {},
    make("legend", {}, "Гучність"),
    ...SOUND_VOL.map(([val, label]) => option("sound-vol", label, "", cur.vol === val, () => update({ vol: val }))),
  );
  return [whenBox, trigBox, volBox];
}

export const VIEWS = { "": overview, parts: partList, fonts: fontList, accent: accentView, sound: soundView, replies: repliesList };
export const firstScene = () =>
  config.view === "replies"
    ? "replies"
    : config.view === "sound"
      ? "sound"
      : config.view === "accent"
        ? "accent"
        : config.view === "fonts" && !figures
          ? "messages"
          : config.view === "parts"
            ? parts[0].name
            : "face";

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
