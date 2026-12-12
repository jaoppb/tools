# Surface: Latest reads

Anchors a single app surface for `/impeccable critique` and related commands. Facts come from the Gatuno Figma file (page "04 · Telas Mobile (App)", file key `QlUrvomONqwfefHCwTg0Hh`) and the repo; nothing here is new design. Token keys refer to `.impeccable/design.json`.

## Route
- Figma: /latest-reads — mobile
- Code: no route (`/latest-reads` is not a route of the v0.4.1 release; see `docs/parity/home.md`)

## Figma frames
- `926:7037` /latest-reads — mobile
- `926:7198` /latest-reads — mobile · vazio

## Figma components used
- `App/Organism/Shell/Barra superior` Type=Stacked (back, "Últimas leituras", search, more) and `App/Organism/Shell/Barra inferior` with Início selected, since the screen is pushed from "Ver tudo" on Home (#169, #170; code in #251 and #172)
- `App/Molecule/Página/Cabeçalho` (#265, `1125:8991`): the "Capítulos que você leu recentemente" header with the visibility button; `App/Molecule/Vista vazia` (#265, `1124:9491`): the empty history
- `Core/Molecule/Histórico/Data` → date group header
- `Core/Molecule/Histórico/Item` → history entry
- `Core/Molecule/Histórico/Capítulo`
- `Core/Atom/Leitor/Botão ícone`
- `Core/Atom/Botão` → empty-state action
- `Core/Atom/Ícone/clock` → empty-state icon

## Code
Kotlin module `android-native/features/home` (its Rust crate, when it has one, is `crates/features/home`). The behaviour to match is `docs/parity/home.md` (rows `HOME-*`); the frames above are the visual source of truth. Shared atoms and molecules come from `android-native/design-system` (once #586 lands).


## Tokens used
- `color/app-background`
- `color/text`
- `color/text-secondary`
- `color/primary`
- `Título/2`
- `Corpo/Padrão`
- `Interface/Rótulo`
- `Interface/Legenda`

## States in Figma
- History list grouped by date (3 groups, 4 items).
- Empty state, frame `926:7198`.
- Web only: sensitive content visible, loading.

## Accessibility
- Not audited.

## Tablet frames (issue #171)

Page "05 · Telas Tablet (App)" (`1100:8297`), window size classes in DESIGN.md (Layout).

- Medium: `1107:10039` and `1107:10399` (vazio). Expanded: `1107:10198` and `1107:10452` (vazio).
- Components: `App/Organism/Shell/Trilho de navegação` (`1112:9248`, 80 dp, three destinations, replaces the bottom bar from 600 dp up) with Início selected (the screen opens from "Ver tudo" on Home); `App/Organism/Shell/Barra superior` Stacked; `Core/Molecule/Histórico/Item` Layout Mobile in 2 (medium) or 3 (expanded) columns under date headings; `Core/Atom/Botão` and `Core/Atom/Ícone/clock` in the empty state.
- Reference for #132; no code task in #168 builds it.

## Gaps (Figma vs code)
- Surface is designed in Figma but has no route.
- Mobile has no loading or sensitive-visible frame (web does).
