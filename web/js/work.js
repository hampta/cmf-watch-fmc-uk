// Розмова з ../worker.js: work("preview", {…}) повертає обіцянку.
import { config, customReplies, font } from "./config.js";
import { stock } from "./stock.js";

const waiting = new Map();
let worker, sent, last = 0;

function fail(message) {
  worker?.terminate();
  worker = undefined;
  for (const { reject } of waiting.values()) reject(new Error(message));
  waiting.clear();
}

function post(work, values, tell, transfer = []) {
  if (!worker) {
    sent = undefined;
    worker = new Worker("worker.js", { type: "module" });
    worker.onerror = (problem) => fail(problem.message || "Цей браузер не може запустити збірку");
    worker.onmessage = ({ data }) => {
      const { resolve, reject, tell: step } = waiting.get(data.id) ?? {};
      if (data.step) return step?.(data.step);
      waiting.delete(data.id);
      if (data.error) return reject?.(Object.assign(new Error(data.error), { details: data.details }));
      return resolve?.(data.result);
    };
  }
  return new Promise((resolve, reject) => {
    last += 1;
    waiting.set(last, { resolve, reject, tell });
    worker.postMessage({ id: last, work, ...values }, transfer);
  });
}

export async function work(name, values = {}, tell) {
  if (!worker || sent !== stock.data) {
    const copy = stock.data.slice(0);
    const first = post("stock", { stock: copy }, tell, [copy]);
    sent = stock.data;
    await first;
  }
  return post(name, values, tell);
}

const files = (id) => {
  const found = font(id);
  return found && { files: Object.entries(found.files).map(([weight, source]) =>
    [Number(weight), typeof source === "string" ? `./${source}` : source]) };
};
export const choice = () => ({ text: files(config.text), figures: files(config.figures), changes: config.changes,
  replies: customReplies() ? config.replies : null, accent: config.accent, sound: config.sound, channels: config.channels,
  city: config.city });
