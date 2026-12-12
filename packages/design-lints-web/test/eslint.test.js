import assert from "node:assert/strict";
import { test } from "node:test";
import { resolve } from "node:path";
import tsParser from "@typescript-eslint/parser";
import { ESLint } from "eslint";
import { inLayer } from "../src/catalogue.js";
import { designLints } from "../src/eslint.js";

const RULES = resolve(import.meta.dirname, "../../../crates/core/tests/fixtures/design/web/rules.json");

async function lint(code, filePath = "src/App.jsx", { ts = false } = {}) {
  const eslint = new ESLint({
    overrideConfigFile: true,
    cwd: process.cwd(),
    overrideConfig: [
      ...designLints(RULES),
      ts ? { files: ["**/*.tsx"], languageOptions: { parser: tsParser } } : {},
    ],
  });
  const [result] = await eslint.lintText(code, { filePath });
  return result.messages.map((m) => `${m.ruleId}: ${m.message}`);
}

const ids = (messages) => messages.map((m) => m.split(":")[0]);

test("a raw color in a style object, CSS-in-JS and a Tailwind class is flagged; tokens pass", async () => {
  assert.deepEqual(ids(await lint(`const a = <div style={{ color: "#123456" }} />;`)), ["design/no-raw-color"]);
  assert.deepEqual(ids(await lint(`const a = <div style={{ color: "rgb(1, 2, 3)" }} />;`)), ["design/no-raw-color"]);
  assert.deepEqual(ids(await lint(`const a = <div style={{ color: "tomato" }} />;`)), ["design/no-raw-color"]);
  assert.deepEqual(ids(await lint("const B = styled.div`color: #123456;`;")), ["design/no-raw-color"]);
  assert.deepEqual(ids(await lint(`const a = <div className="bg-[#123456] p-2" />;`)), ["design/no-raw-color"]);
  assert.deepEqual(await lint(`const a = <div style={{ color: "var(--primary)" }} className="bg-primary" />;`), []);
});

test("a hex literal equal to a token value passes", async () => {
  assert.deepEqual(await lint(`const a = <div style={{ color: "#F18522" }} />;`), []);
});

test("the theme layer may define raw colors", () => {
  assert.ok(inLayer("src/tokens.css", ["src/tokens.css"]));
  assert.ok(inLayer("src/theme/dark.ts", ["src/theme"]));
  assert.ok(!inLayer("src/themes/dark.ts", ["src/theme"]));
});

test("an inline font literal is flagged", async () => {
  assert.deepEqual(ids(await lint(`const a = <p style={{ fontSize: 14 }} />;`)), ["design/no-inline-text-style"]);
  assert.deepEqual(ids(await lint(`const a = <p style={{ fontFamily: "Inter" }} />;`)), ["design/no-inline-text-style"]);
  assert.deepEqual(ids(await lint(`const a = <p className="text-[14px]" />;`)), ["design/no-inline-text-style"]);
  assert.deepEqual(await lint(`const a = <p style={{ fontSize: "var(--text-body)" }} />;`), []);
});

test("an interactive element with a literal size below the catalogue minimum is flagged", async () => {
  // The fixture's minimum is 48.
  assert.deepEqual(ids(await lint(`const a = <a href="/" style={{ width: 40, height: 48 }}>go</a>;`)), ["design/tap-target-min"]);
  assert.deepEqual(ids(await lint(`const a = <a href="/" className="h-[20px]">go</a>;`)), ["design/tap-target-min"]);
  assert.deepEqual(await lint(`const a = <a href="/" style={{ width: 48, height: 60 }}>go</a>;`), []);
  assert.deepEqual(await lint(`const a = <div style={{ width: 4 }} />;`), []);
});

test("a raw widget outside the atoms directory is flagged, inside it passes", async () => {
  assert.deepEqual(ids(await lint(`const a = <button type="button">x</button>;`)), ["design/atoms-location"]);
  assert.deepEqual(await lint(`const a = <button type="button">x</button>;`, "src/atoms/Button.jsx"), []);
});

test("a click handler on a non-interactive element is flagged through jsx-a11y", async () => {
  const messages = await lint(`const a = <div onClick={go}>x</div>;`);
  assert.ok(ids(messages).some((id) => id.startsWith("jsx-a11y/")), messages.join("\n"));
  assert.deepEqual(await lint(`const a = <div role="button" tabIndex={0} onClick={go} onKeyDown={go}>x</div>;`), []);
});

test("the anti-pattern preset flags each pattern at the catalogue's severity", async () => {
  const cases = {
    "design/no-gradient-text": `const a = <h1 style={{ backgroundImage: "linear-gradient(var(--a), var(--b))", backgroundClip: "text" }} />;`,
    "design/no-side-stripe-border": `const a = <div style={{ borderLeft: "4px solid var(--primary)" }} />;`,
    "design/no-bounce-easing": `const a = <div style={{ transition: "transform 1s cubic-bezier(0.68, -0.55, 0.27, 1.55)" }} />;`,
    "design/no-pure-surface": `const a = <div style={{ background: "#ffffff" }} />;`,
  };
  for (const [id, code] of Object.entries(cases)) {
    const found = ids(await lint(code));
    assert.ok(found.includes(id), `${id} in ${found}`);
  }
  const eslint = new ESLint({ overrideConfigFile: true, overrideConfig: designLints(RULES) });
  const [result] = await eslint.lintText(cases["design/no-bounce-easing"], { filePath: "src/A.jsx" });
  assert.equal(result.messages[0].severity, 1); // warning, from the catalogue
});

test("TypeScript and TSX sources are linted", async () => {
  assert.deepEqual(
    ids(await lint(`const a: JSX.Element = <div style={{ color: "#123456" as string }} />;`, "src/App.tsx", { ts: true })),
    [],
  ); // a cast is not a literal: the rule reads literals only
  assert.deepEqual(
    ids(await lint(`const a: number = 1; const b = <div style={{ color: "#123456" }} />;`, "src/App.tsx", { ts: true })),
    ["design/no-raw-color"],
  );
});
