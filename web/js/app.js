import { build, run, save } from "./builder.js";
import { change, config, defaultReplies, onChange, parts } from "./config.js";
import { $, make } from "./dom.js";
import { again, busy as flashing, button, flash, install, possible, ready } from "./install.js";
import { recall, stock, take } from "./stock.js";
import { firstScene, paintFonts, takeFont, TITLES, VIEWS } from "./views.js";
import { redraw, show } from "./watch.js";

let busy = false; // образ читається

// Перемальовує екран і повертає фокус туди, де він був.
function render() {
  const panel = $("panel");
  const { name, type, value } = document.activeElement ?? {};
  const at = panel.contains(document.activeElement) &&
    [...panel.querySelectorAll("input, button, textarea")].indexOf(document.activeElement);
  panel.replaceChildren(...VIEWS[config.view](render).filter(Boolean));
  if (at !== false) {
    const controls = [...panel.querySelectorAll("input, button, textarea")];
    const same = type === "checkbox" ? controls.find((control) => control.name === name) : controls[at];
    same?.focus({ preventScroll: true });
  }
  $("title").textContent = TITLES[config.view];
  $("back").hidden = !config.view || flashing();
  const tools = {
    parts: [["Усі", () => change({ on: new Set(parts.map((part) => part.name)) })], ["Жодної", () => change({ on: new Set() })]],
    replies: [["Скинути", () => change({ replies: [...defaultReplies] })]],
  };
  $("tools").replaceChildren(...(tools[config.view] ?? []).map(([title, onclick]) => make("button", { type: "button", onclick }, title)));
  bar();
}

// Одна кнопка на весь шлях: вибрати образ, зібрати, встановити (або зберегти, якщо браузер без Bluetooth).
function bar(says = build.says) {
  const here = config.view === "install" && (flashing() || possible) && stock.data;
  $("act").disabled = here ? !ready() : build.running || busy;
  $("act").textContent = here ? button() : busy ? "Перевіряю образ" : build.running ? "Збираю" : !stock.data ? "Вибрати стоковий образ"
    : !build.result ? "Зібрати прошивку" : possible ? "Встановити на годинник" : `Зберегти ${build.result.name}`;
  $("panel").inert = $("tools").inert = build.running;
  $("progress").hidden = !build.running && !flashing();
  $("progress").max = here ? 100 : 6;
  $("progress").value = here ? flash.percent : build.step;
  $("status").textContent = here ? (flash.state === "send" ? `${flash.percent} %${flash.left}` : "") : says;
}

function installing() {
  if (config.view !== "install") change({ view: "install" });
  const state = `${flash.state}${flash.error}`;
  if (installing.state !== state) render();
  installing.state = state;
  bar();
}

$("act").addEventListener("click", () => {
  if (!stock.data) return $("stock").click();
  if (config.view === "install" && possible) {
    if (flash.state !== "done") return install(installing);
    again();
    return change({ view: "" });
  }
  if (build.result) {
    if (possible) return change({ view: "install" });
    save();
    return bar("Збережено в завантаження");
  }
  return run(() => {
    if (build.running) return bar();
    change({ view: "" });
    $("panel").scrollTop = 0;
  });
});

$("stock").addEventListener("change", async ({ target }) => {
  const [file] = target.files;
  target.value = "";
  if (!file) return;
  busy = true;
  bar();
  await take(file);
  busy = false;
  if (stock.bad) change({ view: "" });
  render();
});

$("own").addEventListener("change", async ({ target }) => {
  const files = [...target.files];
  target.value = "";
  if (files.length) await takeFont(files);
});

$("back").addEventListener("click", () => change({ view: "" }));
addEventListener("keydown", ({ key }) => key === "Escape" && config.view && !flashing() && change({ view: "" }));

onChange((moved, quiet) => {
  if (quiet) return bar();
  if (flashing() && config.view !== "install") return change({ view: "install" });
  if (moved || config.view !== "fonts") show(moved ? firstScene() : undefined);
  render();
  redraw();
  if (config.view === "fonts") paintFonts();
  if (moved) {
    $("panel").scrollTop = 0;
    if (config.view === "fonts") document.querySelector("[name=font]:checked").closest("label").scrollIntoView({ block: "nearest" });
    $("title").focus({ preventScroll: true });
  }
});

show(firstScene());
render();
redraw();
await recall();
render();
if (config.view === "fonts") paintFonts();
