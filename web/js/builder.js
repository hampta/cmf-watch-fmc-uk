// Збірка: що зараз робиться і готовий образ, поки вибір не змінився.
import { chosen, config, customReplies, DEFAULT_SOUND, onChange, parts } from "./config.js";
import { hex } from "./dom.js";
import { choice, work } from "./work.js";

export const build = { running: false, step: 0, says: "", result: undefined, error: undefined };

const key = () => JSON.stringify([chosen(), config.text, config.figures, config.changes, config.replies, config.accent, config.sound,
  config.channels, config.city]);
let last = key();

export async function run(show) {
  const plain = chosen().length === parts.length && !config.text && !config.figures && !Object.keys(config.changes).length &&
    !customReplies() && config.accent === "1" && config.sound === DEFAULT_SOUND && !config.channels.trim() && !config.city.trim();
  const started = performance.now();
  Object.assign(build, { running: true, step: 0, says: "", result: undefined, error: undefined });
  show();
  try {
    const image = await work("build", { parts: chosen(), ...choice() }, (step) => {
      if (step.includes(":")) return; // розміри розділів потрібні лише в терміналі
      build.step += 1;
      build.says = step;
      show();
    });
    build.result = { image, name: plain ? "fmc-ukr.bin" : "fmc-my.bin", sha256: await hex(image),
      seconds: Math.round((performance.now() - started) / 1000) };
  } catch (error) {
    build.error = error;
  }
  Object.assign(build, { running: false, says: "" });
  show();
}

export function save() {
  const { image, name } = build.result;
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([image], { type: "application/octet-stream" }));
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60000);
}

onChange(() => {
  if (key() !== last) build.result = build.error = undefined; // зібране вже не відповідає вибору
  last = key();
});
