# Design linter: token template and `tools design`

`tools design` checks that a project's design tokens, the documents that describe them and the
per-screen "surface" files agree with each other, and prints the rule catalogue that the lint
adapters (the web ESLint/Stylelint plugins, the iced lints) build on. It is generic: nothing about one
product lives in the Rust code, everything comes from `[design]` in `tools.toml` and from the token
file.

- [The token file](#the-token-file)
- [`[design]` in `tools.toml`](#design-in-toolstoml)
- [`tools design check`](#tools-design-check)
- [`tools design rules`](#tools-design-rules)
- [`tools design migrate`](#tools-design-migrate)
- [The web adapter](#the-web-adapter)
- [The iced adapter](#the-iced-adapter)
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
css_files = ["src/styles/tokens.css"]  # legacy quoted `code` hex check (without extract)

[design.platforms.web.extract]           # opt-in constant extraction for target & value checks
extractor = "css-custom-properties"
files = ["src/styles/tokens.css"]
themes = { Dark = ":root", Light = "[data-theme=\"light\"]" }

[design.platforms.iced]                # lint_files only (or legacy rust_files) is lint-only (see "The iced adapter")
lint_files = ["src"]                   # must exist; without extract/css_files, tokens need no status
# [design.platforms.iced.extract]      # optional: verify Rust theme constants too
# extractor = "pattern"
# pattern = '(?m)^pub const (?P<name>[A-Z0-9_]+): Color = Color::from_rgb8\((?P<value>[^)]+)\);'
# themes = { Dark = ["src/theme/dark.rs"], Light = ["src/theme/light.rs"] }

# [design.platforms.compose.extract]   # example: Kotlin/Compose constants file with theme capture
# extractor = "pattern"
# files = ["app/src/main/java/theme/Colors.kt"]
# pattern = '(?m)// (?P<theme>Dark|Light)\n\s*val (?P<name>[A-Za-z0-9_]+) = Color\((?P<value>0x[0-9A-Fa-f]{6,8})\)'

# [[design.platforms.compose.outputs]]  # generate theme files from tokens.json + a template
# path = "app/src/main/java/theme/Tokens.kt"
# template = "design/templates/Tokens.kt.j2"

[design.lint]                          # parameters of the lint rules (see `rules`)
tap_target_min = 44
atoms_dir = "src/atoms"
theme_layer = ["src/styles/tokens.css"]       # files that may hold raw colors
typography_layer = ["src/styles/type.css"]    # files that may hold font literals
body_font_min = 16                            # anti-pattern preset: smallest body text, in px
[design.lint.severity]
"design/atoms-location" = "error"

[design.rules]                         # opt-in rule groups
presets = ["anti-patterns"]            # the only preset; see "The web adapter"

[design.adapters]
rules_copies = ["packages/design-lints-web/rules.json"]   # kept current by `check`

# [[design.constraints]]               # CEL assertions over numeric token values
# assert = 'tokens["size/rail"] < tokens["size/breakpoint-medium"]'
# message = "the navigation rail must be narrower than the medium breakpoint"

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
| `design/file-missing` | a configured token, doc, product, CSS, lint or extract file that does not exist |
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
| `design/platform-code-unknown` | a `code` value that appears in none of the platform's `css_files` (skipped when `extract` or `outputs` is set) |
| `design/platform-code-equal` | a `code` value equal to the design value (drop it) |
| `design/platform-extract-empty` | a platform with `extract` configured that yields zero constants across all themes |
| `design/platform-theme-uncompared` (warning) | a theme in `design.themes` with no extraction source (or zero extracted constants in `theme`-capture mode) |
| `design/platform-constant-duplicate` | the same constant name captured twice in one theme |
| `design/platform-target-unknown` | a mapped `target` not found in the platform's extracted constants (colour tokens require every compared theme; non-colour tokens require at least one) |
| `design/platform-value-mismatch` | a colour token's extracted constant does not match the design value |
| `design/platform-code-mismatch` | a `differs` colour token's extracted constant does not match the quoted `code` value |
| `design/docs-token-missing` | a docs file that does not mention `` `key` `` of a token |
| `design/docs-gap-missing` | a docs file that does not mention `**gap-id**` |
| `design/docs-color-missing` | a color value absent from a docs file (ramp tokens, whose key ends in `-<digits>`, are documented as a group and skipped) |
| `design/surface-missing` | a `required` surface file that does not exist |
| `design/surface-section-missing` | a surface without one of the `sections` |
| `design/surface-unknown-token` | a token in `tokens_section` that the token file lacks |
| `design/surface-no-tokens` | a `tokens_section` with no token and without the `not_designed` text |
| `design/surface-unexpected` | a `*.md` in the surfaces directory that is not `required` |
| `design/rules-copy-stale` | an adapter's checked-in copy of `tools design rules --format json` that is missing or differs |
| `design/generated-stale` | a declared `outputs` file that is missing or differs byte-for-byte from `tools design generate` |
| `design/emitter-target-unknown` | a `material.*` target not in the Compose emitter's role/slot list, or a `radius`/`spacing` target that is not a valid Kotlin identifier outside `material.` |
| `design/emitter-target-unhandled` | a non-`missing` target on a platform with the Compose emitter that the emitter does not write, extraction does not resolve, and no template output covers |
| `design/constraint-violated` | a `[[design.constraints]]` CEL expression that evaluated to `false` |
| `design/constraint-unknown-token` | a `[[design.constraints]]` CEL expression that references an unknown or non-numeric token |

## `tools design generate`

`tools design generate [--platform <name>]` renders each declared `[[design.platforms.<name>.outputs]]` entry from `[design].tokens` and writes the files deterministically. It reads only `tools.toml`, the DTCG token file, and the declared templates. Every output is rendered in memory and confined to the repository root (rejecting `..` escapes, symlinks leaving the root, and `.git/` paths) before any file or parent directory is written; any failure exits 2 without writing.

`tools design check` re-renders every declared output in memory and reports `design/generated-stale` (default severity `error`, fix hint `tools design generate`) when a committed file is missing or differs byte-for-byte. If rendering fails during `check`, it prints gathered findings first and exits 2 naming the failed output.

### `outputs` configuration

Each `[[design.platforms.<name>.outputs]]` entry declares:

- `path`: relative destination path inside the repository root (unique across all platforms).
- `template`: relative MiniJinja template path inside the repository root (mutually exclusive with `emitter`).
- `emitter`: built-in emitter name (currently `"compose"`; mutually exclusive with `template`).
- `package`: required Kotlin package name when `emitter = "compose"`.
- `typography_name`: optional top-level `Typography` variable name for `emitter = "compose"` (default `"AppTypography"`).
- `color_schemes`: optional map of theme name to `ColorScheme` variable name for `emitter = "compose"` (default `"<Theme>ColorScheme"`).

### `status` semantics on a generated platform

A platform that declares `outputs` is not `lint_only`, so every token needs a `status` (`match`, `differs`, or `missing`):

- `match`: `resolved` equals `value`.
- `differs`: `resolved` merges any `platforms.<name>.code.<theme>` overrides into `value`.
- `missing`: the token is omitted from `groups` in the template context so templates never emit it.

When a platform declares both `extract` and a template output, `design/platform-target-unknown` is suppressed for targets extraction does not find, while found targets are still value-compared.

### Built-in Compose emitter (`emitter = "compose"`)

When an output sets `emitter = "compose"`, `tools design generate` writes a single deterministic Kotlin file declaring:

- one `val <Theme>ColorScheme: ColorScheme = darkColorScheme(...)` (when the theme name contains `dark`, case-insensitive) or `lightColorScheme(...)` per theme in `[design].themes`;
- `val <typography_name>: Typography = Typography(...)`;
- top-level `val <target>: Dp = <value>.dp` constants for `radius` and `spacing` tokens.

**Target rules:**

- `color` tokens map into the `material.` namespace (`material.<role>`). Supported Material 3 `ColorScheme` roles (36): `primary`, `onPrimary`, `primaryContainer`, `onPrimaryContainer`, `inversePrimary`, `secondary`, `onSecondary`, `secondaryContainer`, `onSecondaryContainer`, `tertiary`, `onTertiary`, `tertiaryContainer`, `onTertiaryContainer`, `background`, `onBackground`, `surface`, `onSurface`, `surfaceVariant`, `onSurfaceVariant`, `surfaceTint`, `inverseSurface`, `inverseOnSurface`, `error`, `onError`, `errorContainer`, `onErrorContainer`, `outline`, `outlineVariant`, `scrim`, `surfaceBright`, `surfaceDim`, `surfaceContainer`, `surfaceContainerLow`, `surfaceContainerLowest`, `surfaceContainerHigh`, `surfaceContainerHighest`.
- `typography` tokens map into the `material.` namespace (`material.<slot>`). Supported Material 3 `Typography` slots (15): `displayLarge`, `displayMedium`, `displaySmall`, `headlineLarge`, `headlineMedium`, `headlineSmall`, `titleLarge`, `titleMedium`, `titleSmall`, `bodyLarge`, `bodyMedium`, `bodySmall`, `labelLarge`, `labelMedium`, `labelSmall`.
- `radius` and `spacing` tokens are selected by group and written as `val <target>: Dp`; `<target>` must be a valid Kotlin identifier outside `material.`.
- Unknown names under `material.` (or invalid `radius`/`spacing` identifiers) report `design/emitter-target-unknown` in `tools design check` and make `tools design generate` exit 2 without writing. Non-`missing` targets outside the emitter's scope are ignored by the emitter and must be covered by `extract` or a `template` output on the same platform, otherwise `tools design check` reports `design/emitter-target-unhandled` (`generate` does not read hand-written sources and does not fail on `design/emitter-target-unhandled`).

### Template data model

Templates use MiniJinja with strict undefined-variable checking (`UndefinedBehavior::Strict`) and no filesystem loader, environment, or time functions. The context object is:

```text
{
  platform:   string,                 // platform name
  themes:     [string],               // [design].themes
  extensions: object,                 // top-level $extensions from tokens.json ({} when absent)
  groups: {                           // sorted map of group_name -> token_map
    <group>: {                        // sorted map of token_key -> token_object
      <key>: {
        key:        string,
        name:       string | null,
        collection: string | null,
        value:      any,              // raw JSON $value (numbers stay numbers)
        resolved:   any,              // $value with differs code.<theme> merged
        status:     "match" | "differs",
        target:     string | null,
        code:       { <theme>: hex }, // {} when none
        extensions: object            // token's raw $extensions ({} when absent)
      }
    }
  }
}
```

Keys containing `/` or `-` (such as `spacing/gutter-md`) are accessed with Jinja bracket indexing (`groups.spacing["spacing/gutter-md"]`), and group iteration uses `{% for key, token in groups.color | items %}` for deterministic sorted order.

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

The rules, in catalogue order: `design/no-raw-color`, `design/tap-target-min`,
`design/no-inline-text-style` (`typography_layer`), `design/missing-semantics`, then
`design/atoms-location`, and, with the `anti-patterns` preset, the `warning`-level
`design/no-gradient-text`, `design/no-side-stripe-border`, `design/no-bounce-easing`,
`design/no-pure-surface` and `design/min-body-font-size` (`min`, from `body_font_min`).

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
size tokens) is replaced by generic `[[design.constraints]]` assertions; `sizes` is an ordinary
`kind = "number"` group, and `tools design migrate` drops `windowSizeClasses` with a warning.

### Declared constraints (`[[design.constraints]]`)

`[[design.constraints]]` declares cross-token assertions in CEL over numeric token values, checked
by `tools design check`:

```toml
[[design.constraints]]
assert = 'tokens["size/rail"] < tokens["size/breakpoint-medium"]'
message = "the navigation rail must be narrower than the medium breakpoint"
```

- `tokens["<key>"]` resolves a token's numeric `$value` as a floating-point number (text values
  such as `"600px"` use their leading number). Write floating-point literals with a decimal point
  (for example `tokens["size/rail"] + 8.0`).
- Every reference to `tokens` must use a string literal index (`tokens["key"]`); computed keys,
  `tokens.size()`, `"a" in tokens`, `tokens.name`, syntax errors, non-boolean results, and
  evaluation errors (including workflow helpers) exit 2.
- An unknown or non-numeric token emits `design/constraint-unknown-token` (one per referenced
  token) and skips evaluating that constraint; a `false` result emits `design/constraint-violated`
  carrying `message`. Both default to `error` and respect `[design.severity]`.
- When a referenced token has `status = "differs"` with a numeric `code.<theme>` override on a
  platform (and no referenced token has `status = "missing"` on that platform), the constraint is
  also evaluated for each such `(platform, theme)` pair.

## The web adapter

`packages/design-lints-web/` holds an ESLint plugin (JS, TS, JSX and TSX; Vue and Svelte are a
follow-up) and a Stylelint plugin (CSS and SCSS). Both read the checked-in copy of the catalogue,
never the `tools` binary, so an editor or a CI job needs Node and nothing else. The rule names are
the catalogue ids, and the severities and parameters come from the catalogue, so `tools.toml`
stays the one place that configures them.

Setup in a consumer project:

1. Install the package from the repository (a git or local dependency; npm publishing is a
   follow-up): `npm install --save-dev github:jaoppb/tools#<tag> ` or a path to the checkout, with
   `eslint@9`, `stylelint@16` (and, for TypeScript, `@typescript-eslint/parser`).
2. Write the catalogue and let `tools design check` keep it current:

   ```toml
   [design.adapters]
   rules_copies = ["design/rules.json"]
   ```

   ```sh
   tools design rules --format json > design/rules.json
   ```

3. ESLint (flat config):

   ```js
   import { designLints } from "@tools/design-lints-web/eslint";
   export default [...designLints("design/rules.json")];
   ```

4. Stylelint:

   ```js
   import { designStylelint } from "@tools/design-lints-web/stylelint";
   export default designStylelint("design/rules.json");
   ```

| Rule | ESLint | Stylelint |
|------|--------|-----------|
| `design/no-raw-color` | hex, `rgb()`, `hsl()` and named colors in `style` objects, CSS-in-JS templates and Tailwind arbitrary values (`bg-[#fff]`) | any declaration |
| `design/no-inline-text-style` | `fontSize`, `fontFamily`, `fontWeight` literals and `text-[14px]` | `font-*` declarations |
| `design/tap-target-min` | `button`, `a`, form controls and `role="button"` with a literal `width`/`height` (or `h-[20px]`) below `min` | `button`, `a`, `input`... selectors |
| `design/atoms-location` | a raw `<button>`, `<input>`, `<select>` or `<textarea>` outside `atoms_dir` | |
| `design/missing-semantics` | enables `eslint-plugin-jsx-a11y`'s `click-events-have-key-events`, `no-static-element-interactions`, `interactive-supports-focus` and `control-has-associated-label` | |
| anti-patterns (preset) | style objects and CSS-in-JS | any stylesheet |

A color literal equal to a token value passes, as does any `var(--…)` or `theme(…)` reference, and
files under `theme_layer` (colors) or `typography_layer` (fonts) are skipped.

The anti-pattern preset is reimplemented from the categories of the Impeccable detector
(Apache-2.0); see `NOTICE`. `just design-web-test` runs the plugin tests (`npm ci`, so it needs the
network; `just check` runs it).

`tools design check` validates CSS custom properties against the token file; the adapter covers how
code uses them.

## The iced adapter

`packages/design-lints-iced/` is a [Dylint](https://github.com/trailofbits/dylint) library, `design_iced`,
that checks Rust code using [iced](https://iced.rs) against the same catalogue and with the same rule
ids as the web adapter, so a project gets the same findings whichever toolkit it uses. Like the web
plugins it reads the checked-in `rules.json`, never the `tools` binary, and the severities and
parameters come from the catalogue, so `tools.toml` stays the one place that configures them. It runs
inside the compiler, so rust-analyzer and `cargo dylint` show the findings with `file:line` and a fix
hint, and types are resolved: a local `fn button` is not iced's `button`.

Dylint links lints against the compiler's own crates, so the library needs a nightly toolchain,
pinned with its Dylint version. It is outside the `tools` cargo workspace; the project that is linted
keeps its own toolchain.

Setup in a consumer project:

1. Declare the platform and keep the catalogue current:

   ```toml
   [design.platforms.iced]
   lint_files = ["src"]                # legacy `rust_files` is also accepted

   [design.adapters]
   rules_copies = ["design/rules.json"]
   ```

   ```sh
   tools design rules --format json > design/rules.json
   ```

   A platform that declares only `lint_files` (or `rust_files`) is lint-only: `tools design check`
   verifies that the paths exist and does not ask its tokens for a mapping `status`. To also
   verify Rust theme constants against `tokens.json`, add `[design.platforms.iced.extract]`.

2. Install Dylint (`cargo install cargo-dylint dylint-link`) and point the project at the library in
   `Cargo.toml`:

   ```toml
   [workspace.metadata.dylint]
   libraries = [{ git = "https://github.com/jaoppb/tools", tag = "<tag>", pattern = "packages/design-lints-iced" }]
   ```

3. Name the catalogue in `dylint.toml` (this is the default):

   ```toml
   [design_iced]
   rules = "design/rules.json"   # relative to the project root
   # root = "."                  # the root the catalogue's paths are relative to; by default the
   #                             # nearest directory above the crate that holds the catalogue
   ```

4. Run `cargo dylint --all` (or see the findings in the editor).

A catalogue that is missing, or whose `version` the library does not know, stops the build with a
message naming `tools design rules`; it is never a silent pass.

| Rule | What it flags |
|------|---------------|
| `design/no-raw-color` | `Color::from_rgb`, `from_rgba`, `from_rgb8`, `from_rgba8`, `from_linear_rgba`, `Color { .. }` literals, `color!` and `Color::BLACK`/`WHITE`, unless the value is a token value or the file is under `theme_layer`; a computed color is flagged because it cannot be proven a token |
| `design/no-inline-text-style` | `.size(literal)` on an iced widget, `Font { .. }` and `Font::with_name`, outside `typography_layer` |
| `design/tap-target-min` | a `button` or `mouse_area` with a literal `width` or `height` (also `Length::Fixed(..)`) below `min` |
| `design/atoms-location` | a raw `button`, `text_input`, `pick_list`, `checkbox`, `toggler`, `slider`, `vertical_slider`, `radio` or `text_editor` (or `Type::new`) outside `atoms_dir` |
| `design/no-pure-surface` (preset) | a pure `#000`/`#fff` given as a `Background`, `.background(..)` or `background:` field, outside `theme_layer` |
| `design/min-body-font-size` (preset) | a literal text size below `min` |

`design/missing-semantics` (iced has no accessibility tree to check yet) and the anti-patterns
`no-gradient-text`, `no-side-stripe-border` and `no-bounce-easing` (CSS concepts) have no iced
counterpart and are not checked. Findings are emitted by two lints, `design_iced_error` and
`design_iced_warning`, according to the severity the catalogue gives each rule; the rule id starts the
message.

`just design-iced-test` runs the library's tests (UI tests over `crates/core/tests/fixtures/design/iced/ui`
against a stub of the iced API, so iced itself is not compiled); `just check` runs it. It builds
Dylint's driver for the pinned nightly on the first run, which needs the network.

## The Compose adapter

`packages/design-lints-compose/` is a [detekt 2.x](https://detekt.dev/) rule set (`dev.detekt`,
rule set id `design`, Maven coordinates `io.github.jaoppb:design-lints-compose`) that checks Kotlin
Jetpack Compose code against the same catalogue and rule ids as the web and iced adapters. It reads
the checked-in `rules.json`, never the `tools` binary, and `rules.json` drives rule activation and
severity (`error` / `warning`) so `tools.toml` stays the single source of truth. The rules use
detekt's K2 type resolution (`AnalysisMode.Full`), so local homonyms outside Compose packages are
not reported.

Setup in a consumer project:

1. Declare the platform and keep the catalogue current:

   ```toml
   [design.platforms.compose]
   lint_files = ["app/src/main/java"]

   [design.adapters]
   rules_copies = ["design/rules.json"]
   ```

   ```sh
   tools design rules --format json > design/rules.json
   ```

   A platform that declares only `lint_files` is lint-only: `tools design check` verifies that the
   paths exist and does not ask its tokens for a mapping `status`. To also verify Compose theme
   constants against `tokens.json`, add `[design.platforms.compose.extract]`.

2. Add the Gradle git source dependency in `settings.gradle.kts` (Gradle 9+):

   ```kotlin
   sourceControl {
       gitRepository(java.net.URI("https://github.com/jaoppb/tools.git")) {
           producesModule("io.github.jaoppb:design-lints-compose")
           rootDir = "packages/design-lints-compose"
       }
   }
   ```

3. Enable the `dev.detekt` plugin with `buildUponDefaultConfig = true` and add the rule set in
   `build.gradle.kts`:

   ```kotlin
   detekt {
       buildUponDefaultConfig = true
       config.setFrom(files("detekt.yml"))
   }

   dependencies {
       detektPlugins("io.github.jaoppb:design-lints-compose:<tag>")
   }
   ```

4. Enable the `design` rule set in `detekt.yml`:

   ```yaml
   design:
     active: true
     rules: design/rules.json   # relative to the project root
     # root: "."                # optional; inferred from rules.json's parent (above design/)
   ```

5. Run `detekt` with type resolution (e.g. `./gradlew detektMain` or `./gradlew detektDebug`).

A catalogue that is missing, or whose `version` the rule set does not know, fails the detekt run
with an error naming `tools design rules`; it is never a silent pass.

| Rule | What it flags |
|------|---------------|
| `design/no-raw-color` | `Color(...)` constructors and named `Color.*` constants in `androidx.compose.ui.graphics` outside `theme_layer`, unless in `allowed_colors` or `Color.Transparent` / `Color.Unspecified`; computed `Color(...)` calls are flagged because they cannot be proven a token |
| `design/no-inline-text-style` | `TextStyle(...)` (`androidx.compose.ui.text.TextStyle`) and inline `fontSize =`, `fontFamily =`, or `fontWeight =` arguments on Compose calls outside `typography_layer` |
| `design/tap-target-min` | Literal `.size`, `.width`, `.height`, `.requiredSize`, `.requiredWidth`, `.requiredHeight`, or `.sizeIn(minWidth =, minHeight =)` below `min` dp on clickable modifier chains (`clickable`, `combinedClickable`, `toggleable`, `selectable`) or the closed list of clickable Material 3 controls |
| `design/atoms-location` | Raw Material 3 controls from the closed list below used outside `atoms_dir` |
| `design/missing-semantics` | `Modifier.clickable` / `Modifier.combinedClickable` missing all of `role =`, `onClickLabel =`, and `.semantics { contentDescription = ... / role = ... }`, plus `Icon` / `Image` inside a clickable with `contentDescription = null` |
| `design/no-pure-surface` (preset) | Pure `#000000` / `#ffffff` (`Color.Black`, `Color.White`, `Color(0xFF000000)`, `Color(0xFFFFFFFF)`, `Color(0,0,0)`, `Color(255,255,255)`, `Color(0f,0f,0f)`, `Color(1f,1f,1f)`) in `Modifier.background(...)`, `Surface(color = ...)`, `Scaffold(containerColor = ...)`, or `CardDefaults.*Colors(containerColor = ...)` outside `theme_layer` (even when in `allowed_colors`) |
| `design/min-body-font-size` (preset) | Literal `fontSize = N.sp` below `min` sp on `Text` or `TextStyle` outside `typography_layer` |

Closed lists (nothing outside these lists is reported):

- **`design/atoms-location`** (`androidx.compose.material3`): `Button`, `OutlinedButton`, `TextButton`, `ElevatedButton`, `FilledTonalButton`, `IconButton`, `FilledIconButton`, `FilledTonalIconButton`, `OutlinedIconButton`, `IconToggleButton`, `FilledIconToggleButton`, `FilledTonalIconToggleButton`, `OutlinedIconToggleButton`, `FloatingActionButton`, `SmallFloatingActionButton`, `LargeFloatingActionButton`, `ExtendedFloatingActionButton`, `TextField`, `OutlinedTextField`, `Checkbox`, `TriStateCheckbox`, `Switch`, `RadioButton`, `Slider`, `RangeSlider`, `AssistChip`, `ElevatedAssistChip`, `FilterChip`, `ElevatedFilterChip`, `InputChip`, `SuggestionChip`, `ElevatedSuggestionChip`, `Card`, `ElevatedCard`, `OutlinedCard`, `Surface`.
- **`design/tap-target-min`**: modifier chains containing `clickable`, `combinedClickable` (`androidx.compose.foundation`), `toggleable`, or `selectable` (`androidx.compose.foundation.selection`); clickable Material 3 controls (`Button`, `OutlinedButton`, `TextButton`, `ElevatedButton`, `FilledTonalButton`, `IconButton`, `FilledIconButton`, `FilledTonalIconButton`, `OutlinedIconButton`, `IconToggleButton`, `FilledIconToggleButton`, `FilledTonalIconToggleButton`, `OutlinedIconToggleButton`, `FloatingActionButton`, `SmallFloatingActionButton`, `LargeFloatingActionButton`, `ExtendedFloatingActionButton`, `Checkbox`, `TriStateCheckbox`, `Switch`, `RadioButton`, `AssistChip`, `ElevatedAssistChip`, `FilterChip`, `ElevatedFilterChip`, `InputChip`, `SuggestionChip`, `ElevatedSuggestionChip`); and clickable overloads (taking `onClick`) of `Card`, `ElevatedCard`, `OutlinedCard`, and `Surface`.

The anti-patterns `no-gradient-text`, `no-side-stripe-border`, and `no-bounce-easing` (CSS concepts)
do not apply to Compose and are not checked.

`just design-compose-test` runs the rule set's JUnit 5 tests against
`crates/core/tests/fixtures/design/compose/` (with a hand-written stub of the Compose API under
`stub/`); `just check` runs it.

## Fixtures

- `crates/core/tests/fixtures/design/gatuno/` is a snapshot of gatuno-manga/app's
  `.impeccable/design.json` (`design.legacy.json`), `DESIGN.md`, `PRODUCT.md` and surfaces, with
  `tokens.json` produced by `migrate` and the `tools.toml` that configures it. It is the parity
  oracle: the pristine snapshot has no finding, and each mutation test reproduces a check of the
  Python script.
- `crates/core/tests/fixtures/design/web/` is a minimal web project with CSS custom properties, a
  quoted `code` value and a checked-in `rules.json`. The lint adapters build on both.
- `crates/core/tests/fixtures/design/iced/` is a minimal iced project: its catalogue, a stub of the
  iced API (`stub/`) and one file per rule under `ui/` with the findings it must produce (`.stderr`).
- `crates/core/tests/fixtures/design/compose/` is a minimal Jetpack Compose project: its catalogue,
  a stub of the Compose API (`stub/`) and passing/failing cases per rule under `ui/`.
- `crates/core/tests/fixtures/design/compose-emitter/` is a minimal Compose emitter project with two themes, a `differs` token, typography, radius, spacing, and its golden `out/ThemeTokens.kt`.
