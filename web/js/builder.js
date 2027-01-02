// Запускає ../worker.js і тримає зібраний образ, поки вибір не змінився.
import { chosen, config, customReplies, DEFAULT_SOUND, font, onChange, parts } from "./config.js";
import { hex } from "./dom.js";

export const build = { running: false, step: 0, says: "", result: undefined, error: undefined };
let worker;

const fontFiles = (id) => {
  const found = font(id);
  return found && { files: Object.entries(found.files).map(([weight, source]) =>
    [Number(weight), typeof source === "string" ? `./${source}` : source.slice(0)]) };
};

export function run(stock, show) {
  const replies = customReplies() ? config.replies : null;
  const accent = config.accent && config.accent !== "1" ? config.accent : "";
  const sound = config.sound && config.sound !== DEFAULT_SOUND ? config.sound : "";
  const message = {
    parts: chosen(),
    text: fontFiles(config.text),
    figures: fontFiles(config.figures),
    replies,
    accent,
    sound,
    stock: stock.slice(0),
  };
  const full = message.parts.length === parts.length && !config.text && !config.figures && !replies && !accent && !sound;
  const started = performance.now();
  Object.assign(build, { running: true, step: 0, says: "", result: undefined, error: undefined });
  show();
  const end = (values) => {
    Object.assign(build, { running: false, says: "" }, values);
    if (build.error) {
      worker?.terminate();
      worker = undefined;
    }
    show();
  };
  worker ??= new Worker("worker.js", { type: "module" });
  worker.onerror = (problem) => end({ error: problem.message || "Цей браузер не може запустити збірку" });
  worker.onmessage = async ({ data }) => {
    if (data.error) return end({ error: data.error, details: data.details });
    if (data.image) {
      return end({ result: { image: data.image, name: full ? "fmc-ukr.bin" : "fmc-my.bin", sha256: await hex(data.image),
        seconds: Math.round((performance.now() - started) / 1000) } });
    }
    if (data.step.includes(":")) return; // розміри розділів потрібні лише в терміналі
    build.step += 1;
    build.says = data.step;
    show();
  };
  worker.postMessage(message, [message.stock]);
}

export function save() {
  const { image, name } = build.result;
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([image], { type: "application/octet-stream" }));
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60000);
}

export function invalidateIfChanged() {
  if (choice() !== last) build.result = build.error = undefined;
  last = choice();
}

const choice = () => JSON.stringify([chosen(), config.text, config.figures, config.accent, config.sound, config.replies]);
let last = choice();
onChange(invalidateIfChanged);
