// Малює на годиннику справжніми літерами: тими самими пікселями, що підуть у прошивку.
import { config, onChange } from "./config.js";
import { $, make } from "./dom.js";
import { stock } from "./stock.js";
import { choice, work } from "./work.js";

const SIDE = 466;
const WHITE = "#fff", SOFT = "#a5a5a5", ACCENT = "#ff4a1c";
// [шрифт, номер тексту в прошивці або сам текст, колір, x, y середини рядка, ширина місця, вирівнювання]
const LIST = (...rows) => rows.map((number, i) => ["font32m.font", number, WHITE, 100, 105 + 128 * i, 320, "left"]);
const SCREENS = {
  text: { rows: [45, 173, 301], lines: LIST(132, 125, 134) },
  figures: { rows: [], lines: [["font28m.font", "Пт 01.01", ACCENT, 233, 120, 400, "center"], ["num74m.font", "10:39", WHITE, 233, 210, 400, "center"],
    ["num48m.font", "0123456789", SOFT, 233, 310, 420, "center"]] },
};
export const fit = { wide: [] }; // номери текстів, яким може бракувати місця
let turn = 0, shown;

function paint(canvas, line, { width, height, base, pixels }) {
  const [name, , color, x, y, room, align] = line;
  const size = Number(name.match(/\d+/)[0]);
  const text = make("canvas", { width, height });
  const ink = text.getContext("2d");
  const data = ink.createImageData(width, height);
  for (let i = 0; i < pixels.length; i++) data.data[4 * i + 3] = pixels[i];
  ink.putImageData(data, 0, 0);
  ink.globalCompositeOperation = "source-in";
  ink.fillStyle = color;
  ink.fillRect(0, 0, width, height);
  const seen = Math.min(width, room);
  const left = align === "center" ? Math.round(x - seen / 2) : x;
  canvas.drawImage(text, 0, 0, seen, height, left, Math.round(y + 0.36 * size - base), seen, height);
}

/** `what`: "text", "figures" або номер тексту. Без образу нічого не робить: літери треба накласти на його шрифти. */
export async function paintScreen(what, note) {
  shown = what;
  if (!stock.data || !what) return;
  const mine = ++turn;
  const screen = SCREENS[what] ?? { rows: [173], lines: LIST(what).map((line) => line.with(4, 233)) };
  let result;
  try {
    result = await work("preview", { ...choice(), lines: screen.lines.map(([font, text, , , , room]) => [font, text, room]) });
  } catch {
    return; // про непридатний шрифт скаже збірка
  }
  if (mine !== turn || shown !== what) return;
  fit.wide = result.wide;
  const canvas = make("canvas", { width: SIDE, height: SIDE });
  const ink = canvas.getContext("2d");
  ink.fillStyle = "#1b1b1d";
  const long = result.lines[0].length > 1; // повідомлення на весь екран, а не рядок списку
  for (const top of long ? [] : screen.rows) {
    ink.beginPath();
    ink.roundRect(16, top, SIDE - 32, 120, 54);
    ink.fill();
    ink.save();
    ink.fillStyle = "#39393b";
    ink.beginPath();
    ink.arc(60, top + 60, 20, 0, 7);
    ink.fill();
    ink.restore();
  }
  if (long) {
    const rows = result.lines[0];
    rows.forEach((row, i) => paint(ink, ["font32m.font", "", WHITE, SIDE / 2, SIDE / 2 + 42 * (i - (rows.length - 1) / 2), 420, "center"], row));
  } else {
    screen.lines.forEach((line, i) => paint(ink, line, result.lines[i][0]));
  }
  $("watch").className = "watch";
  $("watch").replaceChildren(canvas);
  note?.();
}
export const stopPainting = () => {
  shown = undefined;
  turn += 1;
};
onChange(() => {
  if (!["fonts", "texts"].includes(config.view)) stopPainting();
});
