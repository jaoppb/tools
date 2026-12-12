// The rule catalogue: `tools design rules --format json`, checked in as a copy that
// `tools design check` keeps current (`[design.adapters].rules_copies`). The plugins never run
// the `tools` binary, so editors and CI need nothing but Node.

import { readFileSync } from "node:fs";
import { relative, resolve, sep } from "node:path";

/** Reads the checked-in catalogue and returns its rules by id. */
export function loadCatalogue(path) {
  const catalogue = JSON.parse(readFileSync(path, "utf8"));
  if (catalogue.version !== 1) {
    throw new Error(
      `${path}: catalogue version ${catalogue.version} is not supported; ` +
        "update @tools/design-lints-web",
    );
  }
  return new Map(catalogue.rules.map((rule) => [rule.id, rule]));
}

/** Whether `file` is one of `layers` (a file) or below one (a directory), relative to `cwd`. */
export function inLayer(file, layers = [], cwd = process.cwd()) {
  const rel = relative(resolve(cwd), resolve(cwd, file)).split(sep).join("/");
  return layers.some((layer) => {
    const entry = layer.replace(/^\.\//, "").replace(/\/$/, "");
    return rel === entry || rel.startsWith(`${entry}/`);
  });
}

/** ESLint and Stylelint spell severities differently; the catalogue says `error` or `warning`. */
export function severityOf(rule) {
  return rule.severity === "warning" ? "warn" : "error";
}
