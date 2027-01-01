// Стоковий образ: перевірка і пам'ять браузера, щоб не вибирати його щоразу.
import { hex } from "./dom.js";

const SHA256 = "30903fc8ce6db4f8860bb554366635db3d2bcbb2d43827b3b50fbbac22b59353";
const LARGEST = 128 << 20;
const KEY = "stock.bin";

export const stock = { data: undefined, note: "JX402_V1.0.0.73.bin, 55 МБ", bad: false };

async function check(data, known) {
  const good = (await hex(data)) === SHA256;
  stock.data = good ? data : undefined;
  stock.bad = !good;
  stock.note = good ? "1.0.0.73, зберігається в цьому браузері" : "Це не заводська 1.0.0.73. Потрібна саме вона, без змін";
  if (good && !known) {
    await caches.open("stock").then((store) => store.put(KEY, new Response(data))).catch(() => {
      stock.note = "1.0.0.73";
    });
  }
}

export async function take(file) {
  await check(file.size < LARGEST ? await file.arrayBuffer() : new ArrayBuffer(0), false);
}

export async function recall() {
  const kept = await globalThis.caches?.open("stock").then((store) => store.match(KEY)).catch(() => undefined);
  if (kept) await check(await kept.arrayBuffer(), true);
}
