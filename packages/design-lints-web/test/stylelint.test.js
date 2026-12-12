import assert from "node:assert/strict";
import { test } from "node:test";
import { resolve } from "node:path";
import stylelint from "stylelint";
import { designStylelint } from "../src/stylelint.js";

const RULES = resolve(import.meta.dirname, "../../../crates/core/tests/fixtures/design/web/rules.json");

async function lint(code, codeFilename = "src/app.css", syntax) {
  const { results } = await stylelint.lint({
    code,
    codeFilename: resolve(codeFilename),
    config: designStylelint(RULES),
    customSyntax: syntax,
  });
  return results[0].warnings.map((w) => `${w.rule}|${w.severity}`);
}

test("a raw color is flagged; token references and token values pass", async () => {
  assert.deepEqual(await lint("a { color: #123456; }"), ["design/no-raw-color|error"]);
  assert.deepEqual(await lint("a { color: hsl(10 20% 30%); }"), ["design/no-raw-color|error"]);
  assert.deepEqual(await lint("a { border: 1px solid tomato; }"), ["design/no-raw-color|error"]);
  assert.deepEqual(await lint("a { color: var(--primary); }"), []);
  assert.deepEqual(await lint("a { color: #F18522; }"), []);
});

test("the theme layer defines raw colors", async () => {
  assert.deepEqual(await lint(":root { --x: #123456; }", "src/tokens.css"), []);
});

test("a font literal is flagged outside the typography layer", async () => {
  assert.deepEqual(await lint("p { font-size: 14px; }", "src/app.css").then((w) => w.filter((x) => x.startsWith("design/no-inline"))), ["design/no-inline-text-style|error"]);
  assert.deepEqual(await lint("p { font-size: 14px; }", "src/tokens.css").then((w) => w.filter((x) => x.startsWith("design/no-inline"))), []);
  assert.deepEqual(await lint("p { font-size: var(--text-body); }"), []);
});

test("a small interactive target is flagged against the catalogue minimum", async () => {
  assert.deepEqual(await lint("button { height: 40px; }"), ["design/tap-target-min|error"]);
  assert.deepEqual(await lint("button { min-width: 48px; }"), []);
  assert.deepEqual(await lint(".icon { height: 12px; }"), []);
});

test("anti-patterns are warnings", async () => {
  assert.deepEqual(
    await lint("h1 { background: linear-gradient(var(--a), var(--b)); -webkit-background-clip: text; }"),
    ["design/no-gradient-text|warning"],
  );
  assert.deepEqual(await lint(".card { border-left: 4px solid var(--primary); }"), ["design/no-side-stripe-border|warning"]);
  assert.deepEqual(await lint("a { transition: all 1s cubic-bezier(0.5, -1, 0.5, 2); }"), ["design/no-bounce-easing|warning"]);
  assert.deepEqual(await lint(".card { background: #fff; }"), ["design/no-pure-surface|warning"]);
  assert.deepEqual(await lint("body { font-size: 12px; }", "src/app.css").then((w) => w.filter((x) => x.includes("min-body"))), ["design/min-body-font-size|warning"]);
  assert.deepEqual(await lint(".card { border-left: 1px solid var(--line); }"), []);
});
