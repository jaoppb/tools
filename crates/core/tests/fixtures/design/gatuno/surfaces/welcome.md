# Surface: Welcome

Anchors a single app surface for `/impeccable critique` and related commands. Facts come from the Gatuno Figma file (page "04 · Telas Mobile (App)", file key `QlUrvomONqwfefHCwTg0Hh`) and the repo; frames were drawn in issue #62 from the code as it is today, using the existing components and tokens (Dark theme only). Token keys refer to `.impeccable/design.json`.

## Route
- Figma: none in the original file; the code-only route is drawn in section "Boas-vindas — /welcome" (`1059:7742`)
- Code: `/welcome` (module `welcome`, rows `WELC-*`); the first screen of a fresh install, where the person types the server API URL. The app opens it as the initial location while no server URL is saved.

## Figma frames
- `1059:7743` /welcome — mobile (logo, title, instructions, URL field with the default `http://localhost:3000/api`, Conectar)
- `1059:7772` /welcome — mobile · erro (`App/Atom/Campo/Texto` State=Error with the connection message under the field)
- `1059:7801` /welcome — mobile · carregando (`Core/Atom/Botão` in the disabled look with `App/Atom/Indicador de carregamento`)

## Figma components used
- `Core/Atom/Marca/Logo` (80 dp instance)
- `App/Atom/Campo/Texto` (`951:869`; State=Default / Error, help line hidden in the default state) → `AppTextField`
- `Core/Atom/Botão` (Primary) → `AppButton`
- `App/Atom/Indicador de carregamento` (Size=Default, `1048:1829`) → `AppLoadingIndicator`

## Code
Kotlin module `android-native/features/welcome` (its Rust crate, when it has one, is `crates/features/welcome`). The behaviour to match is `docs/parity/welcome.md` (rows `WELC-*`); the frames above are the visual source of truth. Shared atoms and molecules come from `android-native/design-system` (once #586 lands).


## Tokens used
- `color/app-background`
- `color/text`
- `color/text-muted`
- `color/primary`
- `color/on-primary`
- `color/danger`
- `color/text-10`
- `color/app-background-3`
- `Título/1`
- `Corpo/Padrão`
- `Interface/Rótulo`
- `Interface/Legenda`
- `Interface/Botão`
- `radius/md`

## States in Figma
- Default, erro (message under the field, red outline from `App/Atom/Campo/Texto` State=Error) and carregando (field kept in the Default look, button without label and with the spinner). There is no empty state: the field is prefilled.
- Copy follows the Portuguese string resources (v0.4.1 keys `welcomeTitle`, `welcomeInstructions`, `settingsApiUrlLabel`, `welcomeConnect`). The error text is the Portuguese rendering of the connection message.
- The content is centred vertically (32 dp padding), so the error frame moves up by the height of the message.

## Accessibility
- Measured by computing the pairs from the variable values (Dark): `color/text` on `color/app-background` passes; the field value is `color/text` (the component's `color/text-muted` is for placeholders only); the error line in `color/danger` is 4.9:1 on `color/app-background` in Dark, 5.0:1 in True-dark, 4.8:1 in Slate, 4.5:1 in Dracula and 3.5:1 in Light.
- `Conectar` repeats the `color/on-primary` on `color/primary` gap (2.4-4.0:1, see `figma-contrast`). The Material button and the Figma `Core/Atom/Botão` are both 48 dp.
- The spinner in `color/primary` on the disabled button fill (`color/text-10` over `color/app-background`) is 6.8:1 in Dark, 4.4:1 in Dracula and 2.9:1 in Light; it carries no text, so the 3:1 non-text guideline applies.

## Tablet frames (issue #171)

Page "05 · Telas Tablet (App)" (`1100:8297`), window size classes in DESIGN.md (Layout).

- Medium: `1109:10429`. Expanded: `1109:10456`.
- Layout: no rail; a centered form 480 dp wide at most with the logo (80 dp) and a centered title and instructions.
- Components: `Core/Atom/Marca/Logo`, `App/Atom/Campo/Texto`, `Core/Atom/Botão` Primary.
- Not drawn: the error and loading states.

## Gaps (Figma vs code)
- The disabled field and the disabled button have no Figma state: while loading, the build disables both. Figma keeps the field in Default and fills the button with `color/text-10`, close to Material's 12% disabled fill.
- The empty-URL message appears in the same slot as the connection message; only the connection one is drawn.
- No web frame exists.

## System bars (issue #232)

Rules in DESIGN.md (Layout, "System bars, edge to edge and immersive reading"). The welcome frames carry the status bar and gesture bar overlays; the column keeps its centering inside the area between the two insets.
