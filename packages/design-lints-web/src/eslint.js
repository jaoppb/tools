// The ESLint plugin. `designLints(rulesPath)` returns flat-config entries; the rule names are
// the catalogue ids (`design/no-raw-color`) and the catalogue configures them.

import jsxA11y from "eslint-plugin-jsx-a11y";
import { inLayer, loadCatalogue, severityOf } from "./catalogue.js";
import { checkBlock, checkTapTarget, colorLiterals, normaliseHex, pixels } from "./css.js";

const RAW_WIDGETS = new Set(["button", "input", "select", "textarea"]);
const INTERACTIVE_TAGS = new Set(["button", "a", "input", "select", "textarea", "summary"]);

const tagName = (opening) => (opening.name.type === "JSXIdentifier" ? opening.name.name : null);

const attr = (opening, name) =>
  opening.attributes.find((a) => a.type === "JSXAttribute" && a.name.name === name);

const staticText = (node) => {
  if (!node) return null;
  if (node.type === "Literal") return String(node.value);
  if (node.type === "TemplateLiteral" && node.expressions.length === 0) return node.quasis[0].value.cooked;
  return null;
};

/** The `{ prop, value }` pairs of an object expression whose values are literals. */
function objectDecls(object) {
  return object.properties
    .filter((p) => p.type === "Property" && !p.computed)
    .map((p) => {
      const key = p.key.type === "Identifier" ? p.key.name : staticText(p.key);
      const value = staticText(p.value);
      return key !== null && value !== null ? { prop: key, value, node: p } : null;
    })
    .filter(Boolean);
}

/** Declarations in a CSS-in-JS template (`css\`…\``, `styled.div\`…\``, `styled(X)\`…\``). */
function templateDecls(quasi, node) {
  return quasi.quasis
    .map((q) => q.value.cooked ?? "")
    .join("var(--interpolated)")
    .split(";")
    .map((part) => /^\s*([a-z-]+)\s*:\s*([^{}]+?)\s*$/i.exec(part))
    .filter(Boolean)
    .map((m) => ({ prop: m[1], value: m[2], node }));
}

const isStyledTag = (tag) => {
  const root = tag.type === "MemberExpression" ? tag.object : tag.type === "CallExpression" ? tag.callee : tag;
  const name = root.type === "Identifier" ? root.name : root.type === "MemberExpression" ? root.object.name : "";
  return ["css", "styled", "keyframes", "createGlobalStyle"].includes(name);
};

// Tailwind arbitrary values: `bg-[#fff]`, `text-[14px]`, `h-[20px]`.
const ARBITRARY = /(?<![\w-])((?:[a-z-]+:)*)(-?[a-z]+(?:-[a-z]+)*)-\[([^\]]+)\]/g;
const TAILWIND_SIZES = /^(min-)?[wh]$/;
const TAILWIND_COLORS = /^(bg|text|border|ring|fill|stroke|from|via|to|outline|accent|caret|shadow|decoration|divide)(-[a-z]+)?$/;

function classFindings(text, params) {
  const out = [];
  for (const m of text.matchAll(ARBITRARY)) {
    const [, , utility, raw] = m;
    const value = raw.replaceAll("_", " ");
    if (params["design/no-raw-color"] && TAILWIND_COLORS.test(utility)) {
      const allowed = new Set(params["design/no-raw-color"].allowed_colors ?? []);
      const literal = colorLiterals(value).find((c) => !(c.startsWith("#") && allowed.has(normaliseHex(c))));
      if (literal) {
        out.push({ rule: "design/no-raw-color", message: `\`${m[0]}\` is a color literal; use a theme color` });
      }
    }
    if (
      params["design/no-inline-text-style"] &&
      (utility === "font" || (utility === "text" && /^\d*\.?\d+(px|rem|em)$/.test(value)))
    ) {
      out.push({ rule: "design/no-inline-text-style", message: `\`${m[0]}\` styles text outside the typography layer` });
    }
    if (params["design/tap-target-min"] && TAILWIND_SIZES.test(utility)) {
      out.push({ rule: "design/tap-target-min", size: pixels(value), message: `\`${m[0]}\`` });
    }
  }
  return out;
}

function makeRule(id, summary) {
  return {
    meta: { type: "suggestion", docs: { description: summary }, schema: [{ type: "object" }] },
    create(context) {
      const params = context.options[0] ?? {};
      const all = { [id]: params };
      const file = context.filename;
      const exempt = { "design/no-raw-color": "theme_layer", "design/no-inline-text-style": "typography_layer" }[id];
      if (exempt && inLayer(file, params[exempt], context.cwd)) return {};

      const report = (node, message) => context.report({ node, message: `${message} (${id})` });
      const blockFindings = (decls, selector) =>
        checkBlock(decls, selector, all).filter((f) => f.rule === id);

      const visitors = {};
      if (id === "design/atoms-location") {
        visitors.JSXOpeningElement = (node) => {
          const name = tagName(node);
          if (name && RAW_WIDGETS.has(name) && !inLayer(file, [params.atoms_dir], context.cwd)) {
            report(node, `a raw <${name}> outside ${params.atoms_dir}; use the atom`);
          }
        };
        return visitors;
      }

      if (id === "design/tap-target-min") {
        visitors.JSXOpeningElement = (node) => {
          const name = tagName(node);
          const role = staticText(attr(node, "role")?.value?.expression ?? attr(node, "role")?.value);
          if (!(name && INTERACTIVE_TAGS.has(name)) && !["button", "link", "checkbox", "tab"].includes(role)) return;
          const style = attr(node, "style")?.value?.expression;
          if (style?.type === "ObjectExpression") {
            for (const f of checkTapTarget(objectDecls(style), params.min)) report(f.decl.node, f.message);
          }
          const klass = staticText(attr(node, "className")?.value?.expression ?? attr(node, "className")?.value);
          if (klass) {
            for (const f of classFindings(klass, all)) {
              if (f.size !== null && f.size !== undefined && f.size < params.min) {
                report(node, `${f.message} is below the ${params.min}px minimum tap target`);
              }
            }
          }
        };
        return visitors;
      }

      // The remaining rules read declarations: style objects, CSS-in-JS templates, classes.
      visitors.JSXAttribute = (node) => {
        const name = node.name.name;
        if (name === "style" && node.value?.expression?.type === "ObjectExpression") {
          for (const f of blockFindings(objectDecls(node.value.expression), null)) report(f.decl.node, f.message);
        }
        if (name === "className" || name === "class") {
          const text = staticText(node.value?.expression ?? node.value);
          if (text) {
            for (const f of classFindings(text, all).filter((x) => x.rule === id && x.size === undefined)) {
              report(node, f.message);
            }
          }
        }
      };
      visitors.TaggedTemplateExpression = (node) => {
        if (!isStyledTag(node.tag)) return;
        for (const f of blockFindings(templateDecls(node.quasi, node.quasi), null)) report(f.decl.node, f.message);
      };
      return visitors;
    },
  };
}

const SUMMARIES = {
  "design/no-raw-color": "a color literal that is not a design token value",
  "design/no-inline-text-style": "a font literal outside the typography layer",
  "design/tap-target-min": "an interactive target smaller than the minimum",
  "design/atoms-location": "a raw widget outside the atoms directory",
  "design/no-gradient-text": "gradient-filled text",
  "design/no-side-stripe-border": "a decorative side-stripe border",
  "design/no-bounce-easing": "bounce or elastic easing",
  "design/no-pure-surface": "a pure #000 or #fff surface",
  "design/min-body-font-size": "body text below the minimum size",
};

/** The ESLint plugin object: rule names are the catalogue ids without the `design/` prefix. */
export const plugin = {
  meta: { name: "@tools/design-lints-web" },
  rules: Object.fromEntries(
    Object.entries(SUMMARIES).map(([id, summary]) => [id.slice("design/".length), makeRule(id, summary)]),
  ),
};

// `design/missing-semantics` reuses eslint-plugin-jsx-a11y instead of reimplementing it.
const A11Y_RULES = [
  "click-events-have-key-events",
  "no-static-element-interactions",
  "interactive-supports-focus",
  "control-has-associated-label",
];

/**
 * Flat-config entries for the catalogue at `rulesPath`. `files` limits them (default: the
 * JS/TS/JSX/TSX sources).
 */
export function designLints(rulesPath, { files = ["**/*.{js,jsx,ts,tsx,mjs,cjs}"] } = {}) {
  const catalogue = loadCatalogue(rulesPath);
  const rules = {};
  for (const id of Object.keys(SUMMARIES)) {
    const rule = catalogue.get(id);
    if (rule) rules[id] = [severityOf(rule), rule.params];
  }
  const semantics = catalogue.get("design/missing-semantics");
  if (semantics) {
    for (const name of A11Y_RULES) rules[`jsx-a11y/${name}`] = severityOf(semantics);
  }
  return [
    {
      files,
      plugins: { design: plugin, ...(semantics ? { "jsx-a11y": jsxA11y } : {}) },
      languageOptions: { parserOptions: { ecmaFeatures: { jsx: true } } },
      rules,
    },
  ];
}

export default designLints;
