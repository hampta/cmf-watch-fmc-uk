// Оновлення годинника по Bluetooth просто з браузера. Перенесено з FMC Companion (MIT, github.com/fmctools/companion:
// wire/Stock.kt і wire/Ota.kt), там же пояснення протоколу. Годинник сам просить шматки образу й сам перевіряє суми.

const long = (short) => `0000${short}-0000-1000-8000-00805f9b34fb`;
const CMF = (short) => `02f00000-0000-0000-0000-00000000${short}`;
const SHELL = { write: "77d4ff01-2fe2-2334-0d35-9ccd078f529c", notify: "77d4ff02-2fe2-2334-0d35-9ccd078f529c" };
const COMMAND = { write: long("fff2"), notify: long("fff1") };
const UPDATE = { write: CMF("ff01"), notify: CMF("ff02") };
export const SERVICES = [long("fff0"), "77d4e67c-2fe2-2334-0d35-9ccd078f529c", CMF("fe00"), CMF("ffe0")];

const PAIR = 0x8047, PAIRED = 0x0048, NAME = 0x8049, NAMED = 0x0049, NONCE = 0x804b, NONCED = 0x004c,
  CONFIRM = 0x804d, CONFIRMED = 0x0004, REFUSED = 0xa061, BEGIN = 0x9052, BEGUN = 0xa052, START = 0x9040, STARTED = 0xa040,
  WANTED = 0xa042, CHUNK = 0x9042, VERDICT = 0xa041, COMMIT = 0x9041, STOPPED = [0xa043, 0xa044], ZERO_KEY = -1;
const PLAIN = new Set([PAIR, PAIRED, CHUNK, REFUSED]); // їх не шифрують
const MARKER = Uint8Array.of(0xa5);
const PHONE = Uint8Array.of(0xa5, 0x66, 0x6d, 0x63); // "fmc"
const IV = Uint8Array.of(0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57, 0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x5a);
const MTU = 180, CHUNK_SIZE = 224;

export class WatchError extends Error {}
export class KeyRefused extends WatchError {}
class PopupConfirmed extends Error {}

const join = (...parts) => {
  const out = new Uint8Array(parts.reduce((size, part) => size + part.length, 0));
  let at = 0;
  for (const part of parts) {
    out.set(part, at);
    at += part.length;
  }
  return out;
};
export const fromHex = (text) => Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
export const toHex = (data) => [...data].map((byte) => byte.toString(16).padStart(2, "0")).join("");
const same = (a, b) => a.length === b.length && a.every((byte, i) => byte === b[i]);
const sha256 = async (...parts) => new Uint8Array(await crypto.subtle.digest("SHA-256", join(...parts)));

const TABLE = Uint32Array.from({ length: 256 }, (_, n) => {
  for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1;
  return n;
});
function crc32(data) {
  let sum = 0xffffffff;
  for (const byte of data) sum = TABLE[(sum ^ byte) & 255] ^ (sum >>> 8);
  return (sum ^ 0xffffffff) >>> 0;
}
const withSum = (data) => {
  const out = join(data, new Uint8Array(4));
  new DataView(out.buffer).setUint32(data.length, crc32(data), true);
  return out;
};

const aes = (key, use) => crypto.subtle.importKey("raw", key, "AES-CBC", false, [use]);
async function seal(key, data) {
  return new Uint8Array(await crypto.subtle.encrypt({ name: "AES-CBC", iv: IV }, await aes(key, "encrypt"), withSum(data)));
}
async function unseal(key, data) {
  try {
    const plain = new Uint8Array(await crypto.subtle.decrypt({ name: "AES-CBC", iv: IV }, await aes(key, "decrypt"), data));
    const body = plain.slice(0, -4);
    return same(withSum(body), plain) ? body : undefined;
  } catch {
    return undefined;
  }
}

/** Команда кадрами: F5, довжина, FFFF, скільки кадрів, котрий, команда. */
export async function frames(command, payload, key, size = PLAIN.has(command) ? MTU - 20 : (((MTU - 11) >> 4) << 4) - 5) {
  const count = Math.max(1, Math.ceil(payload.length / size));
  const out = [];
  for (let i = 0; i < count; i++) {
    const piece = payload.subarray(i * size, (i + 1) * size);
    const body = PLAIN.has(command) ? withSum(piece) : await seal(key, piece);
    const head = new DataView(new ArrayBuffer(11));
    head.setUint8(0, 0xf5);
    [body.length, 0xffff, count, i + 1, command].forEach((value, k) => head.setUint16(1 + 2 * k, value));
    out.push(join(new Uint8Array(head.buffer), body));
  }
  return out;
}

export class Watch {
  constructor(write, pause = (ms) => new Promise((done) => setTimeout(done, ms))) {
    this.write = write; // (характеристика, байти)
    this.pause = pause;
    this.inbox = [];
    this.parts = new Map();
    this.shell = "";
    this.reading = Promise.resolve(); // розшифровує кадри по черзі
  }

  heard(from, data) {
    if (from === SHELL.notify) {
      this.shell += new TextDecoder().decode(data);
      this.wake?.();
    } else {
      this.reading = this.reading.then(() => this.read(data));
    }
  }

  async read(data) {
    const view = new DataView(data.buffer, data.byteOffset, data.length);
    if (data.length < 11 || data[0] !== 0xf5 || view.getUint16(3) !== 0xffff) return;
    const [size, , count, index, command] = [1, 3, 5, 7, 9].map((at) => view.getUint16(at));
    let body = data.slice(11, 11 + (PLAIN.has(command) ? Math.max(size - 4, 0) : size));
    if (size && !PLAIN.has(command)) {
      const sealed = body;
      body = this.key && (await unseal(this.key, sealed));
      if (!body) {
        // підтверджене вікно на годиннику обнуляє щойно створений ключ
        if (command === NAMED && (await unseal(new Uint8Array(16), sealed))) this.put(ZERO_KEY, sealed);
        return;
      }
    }
    if (count > 1) {
      const known = index === 1 ? [] : (this.parts.get(command) ?? []);
      if (known.length !== index - 1) return;
      known.push(body);
      this.parts.set(command, known);
      if (index < count) return;
      this.parts.delete(command);
      body = join(...known);
    }
    this.put(command, body);
  }

  put(command, body) {
    this.inbox.push({ command, body });
    this.wake?.();
  }

  lost() {
    this.gone = true;
    this.wake?.();
  }

  async wait(ready, ms, what) {
    const end = performance.now() + ms;
    for (;;) {
      const found = ready();
      if (found) return found;
      if (this.gone) throw new WatchError("Зв'язок із годинником обірвався");
      const left = end - performance.now();
      if (left <= 0) throw Object.assign(new WatchError(what), { silent: true });
      await new Promise((done) => {
        const timer = setTimeout(done, left);
        this.wake = () => {
          clearTimeout(timer);
          done();
        };
      });
    }
  }

  async next(wanted, ms = 8000, pairing = false) {
    return this.wait(() => {
      while (this.inbox.length) {
        const message = this.inbox.shift();
        if (pairing && message.command === REFUSED) throw new KeyRefused("Годинник не прийняв ключ");
        if (pairing && message.command === ZERO_KEY) throw new PopupConfirmed();
        if (wanted.includes(message.command)) return message;
      }
      return undefined;
    }, ms, "Годинник не відповідає");
  }

  async send(command, payload, where = COMMAND, size) {
    for (const frame of await frames(command, payload, this.key, size)) await this.write(where.write, frame);
  }

  async secret() {
    for (let i = 0; i < 3; i++) {
      this.shell = "";
      await this.write(SHELL.write, new TextEncoder().encode("AT GETSECRET\r\n"));
      try {
        await this.wait(() => /OK|ERROR|FAIL/.test(this.shell), 6000, "");
      } catch (error) {
        if (!error.silent) throw error;
      }
      const found = this.shell.match(/GETSECRET:([0-9a-f]{32}),OK/i);
      if (found) return fromHex(found[1]);
    }
    throw new WatchError("Годинник не віддав код для з'єднання");
  }

  /** Перше 0x8049 лише відкриває вікно на годиннику, відповідь буває на друге. */
  async name(first, second) {
    for (const ms of [first, second]) {
      await this.send(NAME, PHONE);
      try {
        return await this.next([NAMED], ms, true);
      } catch (error) {
        if (!error.silent || ms === second) throw error;
      }
    }
    return undefined;
  }

  async open(key) {
    await this.send(NONCE, MARKER);
    const { body } = await this.next([NONCED], 8000, true);
    this.key = (await sha256(body, key)).slice(0, 16);
    await this.send(CONFIRM, MARKER);
    await this.next([CONFIRMED], 8000, true);
  }

  /** Відомий ключ: інші застосунки нічого не втрачають. */
  async enter(key) {
    for (let i = 0; ; i++) {
      this.key = key;
      this.inbox = [];
      try {
        await this.name(1200, 8000);
        return await this.open(key);
      } catch (error) {
        if (error instanceof PopupConfirmed) throw new KeyRefused("Ключ скинуто на годиннику");
        if (!(error instanceof KeyRefused) || i === 2) throw error;
        await this.pause(400);
      }
    }
  }

  /** Новий ключ: той, що був у Nothing X чи Gadgetbridge, більше не діє. Повертає новий. */
  async pair(random = () => crypto.getRandomValues(new Uint8Array(16))) {
    const secret = await this.secret();
    for (let i = 0; i < 3; i++) {
      this.key = undefined;
      this.inbox = [];
      const mine = random();
      await this.send(PAIR, join(mine, await sha256(mine, secret)));
      const { body } = await this.next([PAIRED], 8000, true);
      const theirs = body.slice(0, 16);
      if (!same(body.slice(16, 48), await sha256(theirs, secret))) throw new WatchError("Це не той годинник");
      const key = (await sha256(mine, theirs, secret)).slice(0, 16);
      this.key = key;
      try {
        await this.name(2000, 8000);
        await this.open(key);
        return key;
      } catch (error) {
        if (!(error instanceof PopupConfirmed)) throw error;
      }
    }
    throw new WatchError("Не підтверджуйте вікно на годиннику, воно скидає ключ");
  }

  /** `say`: відсотки, які рахує сам годинник. */
  async update(image, say) {
    this.inbox = [];
    let sent = 0;
    await this.send(BEGIN, MARKER);
    const begun = (await this.next([BEGUN], 6000)).body[0];
    if (begun === 0x0c) throw new WatchError("Заряд годинника менший за 20 %. Зарядіть і спробуйте ще раз");
    if (begun !== 1) throw new WatchError("Годинник зайнятий і не прийняв оновлення. Спробуйте ще раз за хвилину");
    await this.send(START, Uint8Array.of(1, 0, 0, 0x5a), UPDATE);
    if ((await this.next([STARTED], 5000)).body[0] !== 1) throw new WatchError("Годинник відмовився починати оновлення");
    for (;;) {
      let message;
      try {
        message = await this.next([WANTED, VERDICT, ...STOPPED], 120000);
      } catch (error) {
        throw error.silent ? new WatchError("Годинник перестав просити дані") : error;
      }
      const { command, body } = message;
      if (STOPPED.includes(command)) throw new WatchError("Годинник зупинив оновлення");
      if (command === WANTED && body.length < 8) continue;
      const view = new DataView(body.buffer, body.byteOffset, body.length);
      const [from, size] = command === WANTED ? [view.getUint32(0), view.getUint32(4)] : [0, 0];
      if (command === VERDICT || (!from && !size)) {
        await this.send(COMMIT, MARKER).catch(() => {}); // годинник уже може перезавантажуватися
        if (command === VERDICT && body[0] !== 1) throw new WatchError("Годинник перевірив образ і відхилив його");
        say(100);
        return;
      }
      if (from >= image.length) continue;
      await this.send(CHUNK, image.subarray(from, from + size), UPDATE, CHUNK_SIZE);
      sent += Math.min(size, image.length - from);
      say(Math.min(body[8] ?? Math.floor((100 * sent) / image.length), 99));
    }
  }
}

/** Вікно браузера з вибором годинника, потім усі потрібні характеристики. */
export async function connect() {
  const device = await navigator.bluetooth.requestDevice({ filters: [{ namePrefix: "CMF Watch" }], optionalServices: SERVICES });
  if (!/watch pro 2/i.test(device.name)) throw new WatchError(`${device.name}: ця прошивка лише для Watch Pro 2`);
  const server = await device.gatt.connect();
  const found = new Map();
  for (const service of await server.getPrimaryServices()) {
    for (const one of await service.getCharacteristics()) found.set(one.uuid.toLowerCase(), one);
  }
  for (const { write, notify } of [SHELL, COMMAND, UPDATE]) {
    if (!found.has(write) || !found.has(notify)) throw new WatchError("Годинник не показав потрібних служб Bluetooth");
  }
  const watch = new Watch((where, data) => {
    const target = found.get(where);
    return target.properties.writeWithoutResponse && data.length <= 244
      ? target.writeValueWithoutResponse(data) : target.writeValueWithResponse(data);
  });
  for (const { notify } of [SHELL, COMMAND, UPDATE]) {
    const source = found.get(notify);
    source.addEventListener("characteristicvaluechanged", ({ target }) => {
      const { buffer, byteOffset, byteLength } = target.value;
      watch.heard(notify, new Uint8Array(buffer.slice(byteOffset, byteOffset + byteLength)));
    });
    await source.startNotifications();
  }
  device.addEventListener("gattserverdisconnected", () => watch.lost());
  return { watch, id: device.id, close: () => device.gatt.disconnect() };
}
