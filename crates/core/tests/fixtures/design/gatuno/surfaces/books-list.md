# Surface: Books list

Anchors a single app surface for `/impeccable critique` and related commands. Facts come from the Gatuno Figma file (page "04 · Telas Mobile (App)", file key `QlUrvomONqwfefHCwTg0Hh`) and the repo; nothing here is new design. Token keys refer to `.impeccable/design.json`.

## Route
- Figma: /books — mobile (grade, filtros avançados, lista)
- Code: `/books` (module `books`, rows `BOOK-*`)

## Figma frames
- `922:1714` /books — mobile · grade (control row, loading footer; no pagination)
- `922:1888` /books — mobile · filtros avançados (folha · com seleções)
- `922:2215` /books — mobile · lista (control row, load-more error footer with retry)
- `1150:13198` /books — mobile · filtros avançados (folha · vazio)
- `1150:13441` /books — mobile · filtros avançados (folha · rolada): the tag list scrolled, header and "Aplicar" stay
- `1150:13048` /books — mobile · filtros ativos: filter button with the count badge, removable chips under the row
- `1150:13697` /books — mobile · ordenação (folha)
- `1150:13921` /books — mobile · opções de visualização (folha)
- `1112:8121` /books — mobile · barra recolhida (the Root bar with the search row scrolled away; since #266 the bar is the same 64 dp row as every Root)

## Figma components used
- `App/Organism/Shell/Barra superior` Type=Root with search (one 64 dp row with the title, the shuffle and random-book actions and the avatar, then the search field on its own row; 120 dp) and `App/Organism/Shell/Barra inferior` with Livros selected (#169, #170; code in #251 and #172)
- `App/Molecule/Ordenação/Seletor` (#265, `1124:9594`): no longer on the phone frames since #228 (the sort opens a sheet); the component stays for other frames
- Control row (#228): `Core/Molecule/Seletor cíclico/Fonte` on the left; sort, view options and filters as three `Core/Atom/Leitor/Botão ícone` (icons `arrow-up-down`, `sliders-horizontal`, `filter`) on the right; the filter button is Style=Primary with an 18 dp count badge when filters apply
- Sheets (#228): glass panel cloned from the book options sheet; `App/Molecule/Rádio/Item` rows (sort); `Core/Molecule/Seletor cíclico/Visualização` and a local four-segment columns selector (view options); `Core/Organism/Livros/Filtros avançados` Platform=Mobile in a scrolling region with its footer hidden, "Limpar" `Core/Atom/Botão` Text and a sticky "Aplicar" `Core/Atom/Botão` Primary (filters)
- Load-more footer (#228): `App/Atom/Indicador de carregamento` Small, or a message with `Core/Atom/Botão` Outline "Tentar novamente"
- `Core/Atom/Botão` → search/filter actions
- `Core/Molecule/Seletor cíclico/Fonte` → source selector
- `Core/Molecule/Seletor cíclico/Visualização` → `BooksViewModeSelector` (grid / list / covers; built on `shared/components/molecules/app_icon_segmented_control.dart`). inside the view options sheet in Figma and in code since #229
- `Core/Organism/Livros/Filtros avançados` → `features/books/presentation/components/`
- `Core/Atom/Filtro/Ativo` → `BooksFilterChip`, laid out by `molecules/books_active_filters.dart` (tag and author names come from `BooksViewModel.filterLabels`)
- Control row → `BooksControlsRow` (sort, view options and filter atoms; filter has the count badge); sort sheet → `BooksSortSheet`; load-more error → `BooksLoadMoreError`
- `Core/Molecule/Livro/Card` → `BookCard` (grid, title below the cover), `molecules/book_cover_card.dart` (cover mode, title over the art), `molecules/book_list_item.dart` (list)
- `Core/Atom/Paginação/Página` → no code since #229 (`pagination.dart` was removed; infinite scroll on every window size); the tablet frames still draw it until #324

## Code
Kotlin module `android-native/features/books` (its Rust crate, when it has one, is `crates/features/books`). The behaviour to match is `docs/parity/books.md` (rows `BOOK-*`); the frames above are the visual source of truth. Shared atoms and molecules come from `android-native/design-system` (once #586 lands).


## Tokens used
- `color/app-background`
- `color/text`
- `color/primary`
- `color/primary-15`
- `color/border`
- `Título/3`
- `Interface/Botão`
- `Interface/Legenda`
- `radius/md`
- `radius/xl`
- `color/overlay`
- `color/context-menu-bg`
- `color/primary-40`
- `color/text-secondary`
- `Corpo/Pequeno`

## States in Figma
- Grid (loading footer), list (load-more error with retry), filter sheet (empty, with selections, scrolled), sort sheet, view options sheet, filters applied (badge and chips). Dark first; Light, True-dark, Dracula and Slate checked on the sheets and the list.
- Web only: no results, filter combinations (`919:3451` section). Cover mode is drawn on web only (`920:5249`) but the mobile selector carries the segment, so the Compose build implements it on mobile too.

## Accessibility
- #228 surfaces (not measured here): the selected columns segment is `color/text` and a check on `color/primary-40`, the sort rows reuse the `App/Molecule/Rádio/Item` pairs, and the filter button in Style=Primary repeats the `color/primary` fill pairs, all listed under `figma-contrast` in DESIGN.md; the count badge is `color/app-background` on `color/text`. Icon buttons are 44 dp, the control row 46 dp.
- Selected view-selector glyph is `color/on-primary` on `color/primary` (2.5:1 in Dark, True-dark, Slate; 2.4:1 Dracula; 4.0:1 Light), the documented `figma-contrast` gap; selection also reads from the tile fill. Needs a Figma decision.
- Selector tiles are 36 dp (Figma size), like the tablet pagination buttons.

## Tablet frames (issue #171)

Page "05 · Telas Tablet (App)" (`1100:8297`), window size classes in DESIGN.md (Layout).

- Grid: `1103:680` medium, `1103:873` expanded. List: `1103:1035` medium, `1103:1210` expanded. Filters: `1103:1424` medium (bottom sheet, 640 dp at most, centered), `1103:1607` expanded (modal side sheet, 360 dp, from the right).
- Components: `App/Organism/Shell/Trilho de navegação` (`1112:9248`, 80 dp, three destinations, replaces the bottom bar from 600 dp up) with Livros selected; `App/Organism/Shell/Barra superior` Root with search with the profile avatar in the third action slot; `Core/Molecule/Seletor cíclico/Visualização`, `Core/Atom/Paginação/Página`, `Core/Atom/Botão` Outline "Filtros"; `Core/Molecule/Livro/Card` Grade (4 columns medium, 6 expanded, minimum 160 dp) or Lista (2 and 3 columns, minimum 320 dp); `Core/Organism/Livros/Filtros avançados` Platform=Mobile inside the sheets.
- Side sheet layout (#278): the sheet's inner frame is the sheet's 832 dp height (it was 990 dp and clipped the footer). Title fixed at the top, the filters card `Core/Organism/Livros/Filtros avançados` in a scrolling region (`filtros (rolagem)`, vertical overflow, 684 dp) and a `Core/Atom/Botão` "Aplicar Filtros" pinned below, as the code pins its `AppButton`. The organism's own footer button is hidden in this instance so the button is not drawn twice. The medium bottom sheet frame `1103:1424` was not touched (its content fits).
- Not drawn: loading and empty states.

## Gaps (Figma vs code)
- Mobile has no empty/no-results frame (web has `920:5605`).
- Cover view mode is drawn on web only; the mobile implementation (issue #6) reuses the web card.
- The phone frames no longer draw the random-book actions as a body row: shuffle and dice stay in the Root top bar.

- #437 state frames (section "Livros — card, capa e linha (#437)", phone `1165:15868`, tablets `1165:18030`): see "Book card, cover and list row (#437)" in DESIGN.md. Phone grade `1165:15869` default, `1165:15944` carregando, `1165:16080` capa com erro, `1165:16216` erro, `1165:16299` atualizando, `1165:16378` folha de ações; lista `1165:16485` default and `1165:16561` carregando. Tablet médio grade `1165:18031`, `1165:18106`, `1165:18271`, `1165:18354`, `1165:18433`, lista `1165:18540`, `1165:18615`; expandido grade `1165:18789`, `1165:18863`, `1165:19027`, lista `1165:19109`, `1165:19181`.
