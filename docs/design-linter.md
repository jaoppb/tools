# Design linter: token template and `tools design`

`tools design` checks that a project's design tokens, the documents that describe them and the
per-screen "surface" files agree with each other, and prints the rule catalogue that the lint
adapters (the web ESLint/Stylelint plugins, the viewer) build on. It is generic: nothing about one
product lives in the Rust code, everything comes from `[design]` in `tools.toml` and from the token
file.

- [The token file](#the-token-file)
- [`[design]` in `tools.toml`](#design-in-toolstoml)
- [`tools design check`](#tools-design-check)
- [`tools design rules`](#tools-design-rules)
- [`tools design migrate`](#tools-design-migrate)
- [Fixtures](#fixtures)

The command is the `design` cargo feature (on by default; `cargo build -p tools --no-default-features
--features design` builds it alone).

## The token file

The token file follows the [W3C Design Tokens (DTCG)](https://www.designtokens.org/) format, so
Figma plugins, Style Dictionary and other tools can read it. Every top-level key that does not start
with `$` is a **group**; every key in a group that does not start with `$` is a **token** named by
its key (the key may hold `/`, such as `color/primary`).

Built-in groups: `color`, `typography`, `radius`, `spacing`, `effects`. Further groups (the
reader themes of an app, layout sizes) are declared in `[design.groups.<name>]`.

| Group | `$value` the checks look at |
|-------|-----------------------------|
| `color` and any `kind = "color"` group | an object with one lowercase `#rrggbb` or `#rrggbbaa` per theme (per mode for an extra group) |
| `typography` | an object with `fontFamily`, `fontWeight`, `fontSize` and `lineHeight` |
| `kind = "number"` group | a positive number, or a text that starts with one (`"80px"`) |
| `radius`, `spacing`, `effects` | not looked at; only the name and the mapping |

Per token, `$extensions."tools.design"` carries:

- `name` and `collection`: the design source name (the Figma variable or style name) and its
  collection;
- `platforms.<platform>`: the mapping onto one platform, with `target` (for example
  `--app-background-color`), `status` (`match`, `differs` or `missing`) and, when the shipped value
  differs from the design, `code`: the shipped value for each theme.

The file's own `$extensions."tools.design".gaps` lists the known gaps between design and code, each
`{ "id": "...", "summary": "..." }`.

A minimal file (the web fixture, `crates/core/tests/fixtures/design/web/`):

```json
{
  "$extensions": { "tools.design": { "gaps": [ { "id": "light-primary", "summary": "Shipped Light primary differs." } ] } },
  "color": {
    "$type": "color",
    "color/primary": {
      "$value": { "Dark": "#f18522", "Light": "#b65400" },
      "$extensions": {
        "tools.design": {
          "name": "color/primary",
          "platforms": {
            "web": { "status": "differs", "target": "--primary", "code": { "Light": "#c25400" } }
          }
        }
      }
    }
  }
}
```

A real file with 109 tokens in 7 groups is `crates/core/tests/fixtures/design/gatuno/tokens.json`.

## `[design]` in `tools.toml`

```toml
[design]
tokens = "design/tokens.json"          # required
themes = ["Dark", "Light"]             # required: every color token has a value for each
docs = ["DESIGN.md"]                   # each must mention every token and every gap
product = "PRODUCT.md"                 # must exist
name_matches_key = true                # the design name must equal the token key (default true)
require_gaps = true                    # the file must list at least one gap (default true)

[design.surfaces]                      # one Markdown file per screen
dir = ".impeccable/surfaces"
required = ["home", "reader", "settings"]       # file stems; any other *.md is unexpected
sections = ["Route", "Figma frames", "Tokens used", "Gaps"]
tokens_section = "Tokens used"         # default; its "- `token`" lines must name known tokens
not_designed = "Not designed"          # default; allowed in place of tokens

[design.groups.sizes]                  # an extra group
kind = "number"                        # or "color"
collection = "Gatuno / Tamanhos"       # every token must be in this collection
required = ["size/rail"]               # tokens the group must have
# modes = ["Default", "Sepia"]         # for kind = "color": the modes (default: themes)

[design.platforms.web]
css_files = ["src/styles/tokens.css"]  # the quoted `code` values must appear here

[design.lint]                          # parameters of the lint rules (see `rules`)
tap_target_min = 44
atoms_dir = "src/atoms"
theme_layer = ["src/styles/tokens.css"]
[design.lint.severity]
"design/atoms-location" = "error"

[design.adapters]
rules_copies = ["packages/design-lints-web/rules.json"]   # kept current by `check`

[design.severity]                      # override the severity of a `check` finding
"design/docs-color-missing" = "warning"
```

Tailwind theme files as a platform source are a follow-up; only CSS custom property files are read
today. Flutter is not supported.

## `tools design check`

`tools design check [--format text|json|sarif]` exits 0 when no finding is an error, 1 when one is,
and 2 when it cannot run. Text goes to standard error; `json` and `sarif` go to standard output.
Every finding has a stable `id`, a `severity` (`error` or `warning`), a `file` and `line` (the line
of the token key in the token file; 1 when the position is not known), a `message` and a `hint`
saying how to fix it.

A missing configured file (`design/file-missing`) or an unreadable token file stops the run, since
the other checks have nothing to read.

| Id | What it flags |
|----|---------------|
| `design/file-missing` | a configured token, doc, product or CSS file that does not exist |
| `design/tokens-unreadable` | a token file that is not a DTCG object |
| `design/unknown-group` (warning) | a group that is neither built in nor declared |
| `design/token-name-mismatch` | a design `name` that differs from the key (`name_matches_key`) |
| `design/token-collection-mismatch` | a token outside its group's `collection` |
| `design/token-color-value` | a theme (mode) value that is not lowercase hex |
| `design/token-number-value` | a `kind = "number"` value that is not a positive number |
| `design/token-typography-field` | a text style without `fontFamily`, `fontWeight`, `fontSize` or `lineHeight` |
| `design/token-required-missing` | a `required` token that the group lacks |
| `design/gaps-empty` | no gap listed while `require_gaps` is on |
| `design/platform-status` | a missing or unknown `status` on a configured platform |
| `design/platform-target-missing` | a `status` other than `missing` without a `target` |
| `design/platform-code-hex` | a `code` value that is not lowercase hex |
| `design/platform-code-unknown` | a `code` value that appears in none of the platform's `css_files` |
| `design/platform-code-equal` | a `code` value equal to the design value (drop it) |
| `design/docs-token-missing` | a docs file that does not mention `` `key` `` of a token |
| `design/docs-gap-missing` | a docs file that does not mention `**gap-id**` |
| `design/docs-color-missing` | a color value absent from a docs file (ramp tokens, whose key ends in `-<digits>`, are documented as a group and skipped) |
| `design/surface-missing` | a `required` surface file that does not exist |
| `design/surface-section-missing` | a surface without one of the `sections` |
| `design/surface-unknown-token` | a token in `tokens_section` that the token file lacks |
| `design/surface-no-tokens` | a `tokens_section` with no token and without the `not_designed` text |
| `design/surface-unexpected` | a `*.md` in the surfaces directory that is not `required` |
| `design/rules-copy-stale` | an adapter's checked-in copy of `tools design rules --format json` that is missing or differs |

## `tools design rules`

`tools design rules --format json` prints the resolved catalogue of lint rules to standard output.
The adapters read it instead of re-declaring the rules, so the Rust configuration is the one source
of truth:

```json
{
  "version": 1,
  "rules": [
    { "id": "design/no-raw-color", "severity": "error", "summary": "...",
      "params": { "allowed_colors": ["#0a0a0a", "#f18522"], "theme_layer": ["src/styles/tokens.css"] } },
    { "id": "design/tap-target-min", "severity": "error", "summary": "...", "params": { "min": 44 } },
    { "id": "design/atoms-location", "severity": "warning", "summary": "...", "params": { "atoms_dir": "src/atoms" } }
  ]
}
```

`allowed_colors` is every hex value of every color token; `design/atoms-location` is listed only
when `atoms_dir` is set. An adapter checks in a copy (`tools design rules --format json > path`) and
lists it in `[design.adapters].rules_copies`; `tools design check` then fails when the copy is
stale. `version` changes when the shape of the catalogue does.

## `tools design migrate`

`tools design migrate <design.json> [--out <file>] [--force]` converts a legacy Impeccable
`design.json` (the shape the gatuno-manga/app script `check_design_tokens.py` read) into the DTCG
token file, once, at `--out` or `[design].tokens`. It refuses to overwrite a file without `--force`.
It keeps names, collections, values and gaps, turns a color's `figma.cssVar` into its `web`
mapping (`status = "match"`; tokens without one get `status = "missing"`), writes text styles in DTCG
names (`lineHeightPercent` becomes a `lineHeight` ratio) and sizes as `"<n>px"`. It reports what it
dropped (the Flutter mappings, `components`, `fixedColors`, `windowSizeClasses` and the other
sections with no DTCG equivalent) and prints the `[design]` settings the converted file needs.

The `windowSizeClasses` cross-check of the original script (breakpoints and the rail against the
size tokens) is specific to that product and has no generic equivalent; `sizes` is an ordinary
`kind = "number"` group.

## Fixtures

- `crates/core/tests/fixtures/design/gatuno/` is a snapshot of gatuno-manga/app's
  `.impeccable/design.json` (`design.legacy.json`), `DESIGN.md`, `PRODUCT.md` and surfaces, with
  `tokens.json` produced by `migrate` and the `tools.toml` that configures it. It is the parity
  oracle: the pristine snapshot has no finding, and each mutation test reproduces a check of the
  Python script.
- `crates/core/tests/fixtures/design/web/` is a minimal web project with CSS custom properties, a
  quoted `code` value and a checked-in `rules.json`. The lint adapters build on both.
