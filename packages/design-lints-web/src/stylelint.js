// The Stylelint plugin. `designStylelint(rulesPath)` returns a Stylelint config object; the
// rules are named like the catalogue ids (`design/no-raw-color`) and configured by it.

import stylelint from "stylelint";
import { inLayer, loadCatalogue, severityOf } from "./catalogue.js";
import { checkBlock, checkTapTarget, isInteractiveSelector } from "./css.js";

const { createPlugin, utils } = stylelint;

// Where a rule is silent: the files that define the theme or the typography.
const EXEMPT_LAYER = {
  "design/no-raw-color": "theme_layer",
  "design/no-inline-text-style": "typography_layer",
};

const STYLE_RULES = [
  "design/no-raw-color",
  "design/no-inline-text-style",
  "design/tap-target-min",
  "design/no-gradient-text",
  "design/no-side-stripe-border",
  "design/no-bounce-easing",
  "design/no-pure-surface",
  "design/min-body-font-size",
];

function ruleFor(id) {
  const rule = (params) => (root, result) => {
    const ok = utils.validateOptions(result, id, {
      actual: params,
      possible: (value) => typeof value === "object" && value !== null,
    });
    if (!ok) return;
    const file = root.source?.input.file ?? "";
    const exempt = EXEMPT_LAYER[id];
    if (exempt && inLayer(file, params[exempt])) return;

    root.walkRules((node) => {
      const decls = [];
      node.each((child) => {
        if (child.type === "decl") decls.push({ prop: child.prop, value: child.value, node: child });
      });
      let found;
      if (id === "design/tap-target-min") {
        found = isInteractiveSelector(node.selector) ? checkTapTarget(decls, params.min) : [];
      } else {
        found = checkBlock(decls, node.selector, { [id]: params }).filter((f) => f.rule === id);
      }
      for (const finding of found) {
        utils.report({ result, ruleName: id, node: finding.decl.node, message: `${finding.message} (${id})` });
      }
    });
  };
  rule.ruleName = id;
  rule.messages = utils.ruleMessages(id, {});
  rule.meta = { fixable: false };
  return createPlugin(id, rule);
}

/** The plugins, for a `plugins` list. */
export const plugins = STYLE_RULES.map(ruleFor);

/**
 * A Stylelint config for the catalogue at `rulesPath`: every catalogue rule this plugin
 * implements, at the catalogue's severity.
 */
export function designStylelint(rulesPath) {
  const catalogue = loadCatalogue(rulesPath);
  const rules = {};
  for (const id of STYLE_RULES) {
    const rule = catalogue.get(id);
    if (!rule) continue;
    rules[id] = [rule.params, { severity: severityOf(rule) === "warn" ? "warning" : "error" }];
  }
  return { plugins, rules };
}

export default plugins;
