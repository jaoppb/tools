# Surface: Book detail

Anchors a single app surface for `/impeccable critique` and related commands. Facts come from the Gatuno Figma file (page "04 · Telas Mobile (App)", file key `QlUrvomONqwfefHCwTg0Hh`) and the repo; the download controls of issue #165 are new design in the section "Livro — ficha do livro (/books/:id)" (`1037:7224`). Token keys refer to `.impeccable/design.json`.

## Route
- Figma: /books/:id — Capítulos (mobile), Capítulos agrupados, Downloads (#165)
- Code: `/books/:bookId` (module `books`, rows `BOOK-*`)

## Figma frames
- `903:637` /books/:id — Capítulos (mobile)
- `903:928` /books/:id — Mais opções aberto (mobile): archived in #230 (page "Arquivo · Exploração redesign")
- `906:1075` /books/:id — Capítulos agrupados (mobile)
- The two live frames above (`903:637`, `906:1075`) carry `App/Organism/Shell/Barra superior` Type=Stacked (back, title "Livro", more) with a transparent fill over the cover, and `App/Organism/Shell/Barra inferior` with Início selected, as opened from Home (#170). Opened from Books the same screen selects Livros.
- `App/Organism/Livro/Cabeçalho` (#265, `1125:9063`): the cover, title, authors, continue button and small actions panel on every book detail frame
- `1023:5698` /books/:id — Downloads · estados dos capítulos (#165): download summary and one tile per indicator state
- `1023:6647` /books/:id — Downloads · resumo (#165): the five summary states
- `1023:6696` /books/:id — Downloads · seleção (#165): selection top and bottom bars
- `1025:5929` /books/:id — Opções do livro (⋮) (#165): book sheet with the Downloads group
- `1025:6019` /books/:id — Opções do livro (⋮) · offline (#165): Baixar todos disabled
- `1025:6109` /books/:id — Downloads · capítulo com erro (folha) (#165)
- `1025:6181` /books/:id — Downloads · capítulo baixado (folha) (#165)
- `1025:6243` /books/:id — Downloads · offline (#165): tiles waiting for connection
- `1025:6544` /books/:id — Downloads · visitante (#165): sign-in SnackBar
- `1011:4909` /books/:id — Downloads · confirmar exclusão (#165): `App/Organism/Diálogo/Confirmação` Destructive with the chapter count and the space freed

## Figma components used
- `App/Organism/Diálogo/Confirmação` (issue #165, `1010:1327`) → multi-chapter delete confirmation
- `Core/Atom/Capítulo/Download` (extended in issue #165, `895:304`) → tile download indicator
- `App/Organism/Livro/Resumo de downloads` (issue #165, `1023:1377`) → download summary
- `App/Organism/Capítulos/Barra de seleção` (`1023:1378`) and `App/Organism/Capítulos/Ações da seleção` (`1023:1388`) (issue #165) → selection mode
- `App/Molecule/Lista/Item`, `Core/Molecule/Interruptor/Item` → book sheet rows
- `App/Molecule/Aviso/Snackbar` → guest sign-in prompt
- `Core/Atom/Livro/Capa` → cover
- `Core/Atom/Tag` → metadata tags
- `Core/Atom/Livro/Aba` → tabs
- `Core/Molecule/Capítulo/Item` (State=Selected for selected tiles in selection mode)
- `Core/Atom/Ícone/square`, `wifi`, `cloud-off`, `pause`, `play`, `check-check` (issue #165, frame `1019:460`) → indicator and selection glyphs
- `Core/Molecule/Capítulo/Grupo` → grouped chapters (multi-language)
- `Core/Atom/Botão`
- `Core/Atom/Leitor/Botão ícone`
- `Core/Organism/Menu de contexto/Livro · mais opções` → glass menu in `903:928` (archived in #230 with `903:928`, replaced by the Opções do livro sheet)

## Code
Kotlin module `android-native/features/books` (its Rust crate, when it has one, is `crates/features/books`). The behaviour to match is `docs/parity/books.md` (rows `BOOK-*`); the frames above are the visual source of truth. Shared atoms and molecules come from `android-native/design-system` (once #586 lands).


## Tokens used
- `color/app-background`
- `color/text`
- `color/text-secondary`
- `color/text-muted`
- `color/primary`
- `color/context-menu-bg`
- `color/secondary-60`
- `color/border`
- `color/divider`
- `color/warning`
- `color/success`
- `color/lilac`
- `color/on-lilac`
- `color/text-10`
- `color/overlay`
- `color/danger`
- `radius/xl`
- `radius/lg`
- `radius/pill`
- `space/xs`
- `space/sm`
- `space/md`
- `space/lg`
- `space/2xl`
- `Título/2`
- `Título/3`
- `Corpo/Pequeno`
- `Interface/Botão`
- `Corpo/Padrão`
- `Interface/Rótulo`
- `Interface/Legenda`
- `Vidro/Dropdown`
- `Vidro/Painel`
- `Vidro/Overlay`

## States in Figma
- Chapters tab, more-options menu open, chapters grouped by number.
- Downloads (#165): every indicator state, the five summary states, selection mode, the book sheet online and offline, failed and done chapter sheets, offline tiles, guest SnackBar and the multi-delete confirmation. Behaviour details not drawn (empty selection, bar metric, colours via `theme.legible()`) are in issue #165's implementation notes and the component descriptions.
- Web only: art, extra info, saved pages, related, ratings, skeleton loading, admin tools, batch selection (`859:25` section).

## Accessibility
- Not audited.

## Tablet frames (issue #171)

Page "05 · Telas Tablet (App)" (`1100:8297`), window size classes in DESIGN.md (Layout).

- Medium: `1104:9365` /books/:id — tablet médio (one column, wide header). Expanded: `1104:9629` /books/:id — tablet expandido (two panes).
- Components: `App/Organism/Shell/Trilho de navegação` (`1112:9248`, 80 dp, three destinations, replaces the bottom bar from 600 dp up) with Livros selected; `App/Organism/Shell/Barra superior` Stacked; `Core/Atom/Livro/Capa`, `Core/Atom/Tag`, `Core/Atom/Botão`, `Core/Atom/Leitor/Botão ícone`, `Core/Atom/Livro/Aba`, `Core/Molecule/Capítulo/Item` (Layout Mobile at medium, Padrão at expanded).
- Remaining differences from v0.4.1: the action row keeps the ⋮ and sync buttons beside the read button, and the tablet frames' tabs (Capítulos, art, info) are web-only, so code has no tab row.
- Not drawn: the downloads, options and selection states and sheets of the phone frames; sheets follow the 640 dp rule in DESIGN.md.

## Gaps (Figma vs code)
- ⋮ is one pattern, the "Opções do livro" sheet (`1025:5929`); the floating menu frame `903:928` was archived in #230. The sheet has no Adicionar à Coleção (#35) or Compartilhar because the app has neither.
- The tab row (Capítulos, Artes, Informações extras, Páginas) scrolls in `903:637` and `906:1075` (#230). v0.4.1 had no book-detail tab row; the rule is in DESIGN.md ("Book detail options and tabs").
- Mobile frames cover only the chapters tab; other tabs (art, info, related, ratings) are web-only.
- Admin tools and batch selection are web-only in Figma.

## System bars (issue #232)

Rules in DESIGN.md (Layout, "System bars, edge to edge and immersive reading"). `903:637` draws the blurred cover under the status bar with `App/Atom/Barra de status` Scrim=On (always light icons); the top bar sits below the inset and the bottom bar extends under the gesture inset.
