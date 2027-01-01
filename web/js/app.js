import { build, run, save } from "./builder.js";
import { change, config, defaultReplies, onChange, parts } from "./config.js";
import { $, make } from "./dom.js";
import { recall, stock, take } from "./stock.js";
import { firstScene, takeFont, TITLES, VIEWS } from "./views.js";
import { redraw, show } from "./watch.js";

let busy = false; // образ читається

// Перемальовує екран і повертає фокус туди, де він був.
function render() {
  const panel = $("panel");
  const { name, type, value } = document.activeElement ?? {};
  const at = panel.contains(document.activeElement) &&
    [...panel.querySelectorAll("input, button")].indexOf(document.activeElement);
  panel.replaceChildren(...VIEWS[config.view]().filter(Boolean));
  if (at !== false) {
    const controls = [...panel.querySelectorAll("input, button")];
    const same = type === "checkbox" ? controls.find((control) => control.name === name) : controls[at];
    same?.focus({ preventScroll: true });
  }
  $("title").textContent = TITLES[config.view];
  $("back").hidden = !config.view;
  $("tools").replaceChildren(...(
    config.view === "parts"
      ? [["Усі", parts.map((part) => part.name)], ["Жодної", []]].map(([title, on]) =>
          make("button", { type: "button", onclick: () => change({ on: new Set(on) }) }, title))
      : config.view === "replies"
        ? [make("button", { type: "button", onclick: () => change({ replies: [...defaultReplies] }) }, "Скинути")]
        : []
  ));
  bar();
}

// Одна кнопка на весь шлях: вибрати образ, зібрати, зберегти.
function bar(says = build.says) {
  $("act").disabled = build.running || busy;
  $("act").textContent = busy ? "Перевіряю образ" : build.running ? "Збираю" : !stock.data ? "Вибрати стоковий образ"
    : build.result ? `Зберегти ${build.result.name}` : "Зібрати прошивку";
  $("panel").inert = $("tools").inert = build.running;
  $("progress").hidden = !build.running;
  $("progress").value = build.step;
  $("status").textContent = says;
}

$("act").addEventListener("click", () => {
  if (!stock.data) return $("stock").click();
  if (build.result) {
    save();
    return bar("Збережено в завантаження");
  }
  run(stock.data, () => {
    if (build.running) return bar();
    change({ view: "" });
    render();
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
addEventListener("keydown", ({ key }) => key === "Escape" && config.view && change({ view: "" }));

onChange((moved) => {
  if (moved) show(firstScene());
  render();
  redraw();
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
