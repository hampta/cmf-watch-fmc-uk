// Збирає прошивку у фоновому потоці: той самий код Python, що й build.sh, у Pyodide.
import { loadPyodide } from "./pyodide/pyodide.mjs";
import loadFreetype from "./freetype/freetype.mjs";

let ready;

async function bytes(path) {
  const response = await fetch(path);
  if (!response.ok) throw new Error(`Не завантажилося: ${path} (${response.status})`);
  return new Uint8Array(await response.arrayBuffer());
}

function wrap(ft) {
  const out = ft._malloc(32);
  return {
    open(data) {
      const source = data.toJs();
      const at = ft._malloc(source.length);
      ft.HEAPU8.set(source, at); // FreeType читає файл звідси, поки живе шрифт
      return ft._open_face(at, source.length);
    },
    charIndex: ft._char_index,
    pixelSizes: ft._pixel_sizes,
    charSize: ft._char_size,
    setWeight: ft._set_weight,
    weightAxis: (face) => (ft._weight_axis(face, out) ? [...ft.HEAP32.subarray(out >> 2, (out >> 2) + 3)] : []),
    loadChar(face, code, flags) {
      const error = ft._load_char(face, code, flags, out);
      const [width, rows, pitch, left, top, advance, bearing, at] = ft.HEAP32.subarray(out >> 2, (out >> 2) + 8);
      const size = error || pitch < 0 ? 0 : pitch * rows;
      return { error, width, rows, pitch, left, top, advance, bearing, pixels: ft.HEAPU8.slice(at, at + size) };
    },
  };
}

async function start() {
  const [python, ft, code] = await Promise.all([
    loadPyodide({ indexURL: new URL("./pyodide/", import.meta.url).href }),
    loadFreetype(),
    bytes("python.zip"),
  ]);
  python.registerJsModule("_freetype", wrap(ft));
  python.unpackArchive(code, "zip", { extractDir: "/fw" });
  python.FS.mkdirTree("/fw/kit");
  python.FS.mkdirTree("/fw/inter");
  await Promise.all([
    ...["stub.bin", "kit.json", "emoji.rom", "loader.wp2app"].map(async (name) =>
      python.FS.writeFile(`/fw/kit/${name}`, await bytes(`kit/${name}`))),
    ...["Light", "Regular", "Medium"].map(async (style) =>
      python.FS.writeFile(`/fw/inter/Inter-${style}.otf`, await bytes(`fonts/Inter-${style}.otf`))),
  ]);
  python.runPython(`
import os, sys
os.environ["INTER"] = "/fw/inter"
sys.path[:0] = ["/fw/src", "/fw/web"]
import web
`);
  return python;
}

const fontFiles = async (python, font) => {
  const files = font && (await Promise.all(font.files.map(async ([weight, source]) =>
    [weight, typeof source === "string" ? await bytes(source) : new Uint8Array(source)])));
  return python.toPy(files || null);
};

const WORK = {
  stock(python, { stock }) {
    python.FS.writeFile("/fw/stock.bin", new Uint8Array(stock));
  },
  texts: (python, _, web) => JSON.parse(web.texts()),
  async preview(python, { text, figures, changes, lines }, web) {
    const result = web.preview(await fontFiles(python, text), await fontFiles(python, figures), JSON.stringify(changes),
      JSON.stringify(lines));
    const plain = result.toJs({ dict_converter: Object.fromEntries });
    result.destroy();
    return plain;
  },
  async build(python, { parts, text, figures, changes, replies, accent, sound, channels, city }, web, tell) {
    const result = web.build(JSON.stringify(parts), await fontFiles(python, text), await fontFiles(python, figures),
      JSON.stringify(changes), JSON.stringify(replies), accent, sound, channels, city, tell);
    const image = result.toJs();
    result.destroy();
    return image.buffer;
  },
};

let queue = Promise.resolve(); // по одній справі за раз: Python один
onmessage = ({ data }) => {
  queue = queue.then(async () => {
    const tell = (step) => postMessage({ id: data.id, step });
    try {
      if (!ready) tell("Готую інструменти");
      ready ??= start();
      const python = await ready;
      const result = await WORK[data.work](python, data, python.pyimport("web"), tell);
      postMessage({ id: data.id, result }, result instanceof ArrayBuffer ? [result] : []);
    } catch (error) {
      const last = String(error.message).trim().split("\n").pop();
      postMessage({ id: data.id, error: last.replace(/^\w*(Error|Exit): /, ""), details: String(error.stack ?? error) });
    }
  });
};
