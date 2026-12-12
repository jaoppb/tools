# Surface: Home

Anchors a single app surface for `/impeccable critique` and related commands. Facts come from the Gatuno Figma file (page "04 · Telas Mobile (App)", file key `QlUrvomONqwfefHCwTg0Hh`) and the repo; nothing here is new design. Token keys refer to `.impeccable/design.json`.

## Route
- Figma: /home — mobile
- Code: `/home` (module `home`, rows `HOME-*`)

## Figma frames
- `913:1380` /home — mobile
- `1112:8067` /home — mobile · visitante (the second action is `Core/Atom/Avatar/Perfil` State=Guest: a user icon with no circle)
- `1114:9063` /home — mobile · offline (#260; the call-to-action card `1114:9166` disabled, with its offline note)
- The drawer variant `913:1538` was removed in #169. Frames carry `App/Organism/Shell/Barra superior` Type=Root with Show logo=True and `App/Organism/Shell/Barra inferior` since #170.

## Figma components used
- `App/Organism/Shell/Barra superior` (Type=Root, Show logo=True: logo, search and an avatar action, `Core/Atom/Avatar/Perfil` State=Guest for guests) → `HomeAppBar` (shared top bar from #251). The avatar action opens the merged profile and settings screen (see `settings.md`).
- `App/Organism/Shell/Barra inferior` (Items=3: Início selected, Biblioteca, Livros) → `AppBottomNavBar`
- `Core/Organism/Home/Destaque` → `FeaturedCarousel`
- `Core/Molecule/Seção/Cabeçalho` → `HomeSectionHeader`
- `Core/Molecule/Livro/Card` → `features/books/presentation/components/molecules/`
- `Web/Organism/Shell web/Menu lateral` is web only; the app has no drawer.

## Code
Kotlin module `android-native/features/home` (its Rust crate, when it has one, is `crates/features/home`). The behaviour to match is `docs/parity/home.md` (rows `HOME-*`); the frames above are the visual source of truth. Shared atoms and molecules come from `android-native/design-system` (once #586 lands).


## Tokens used
- `color/app-background`
- `color/text`
- `color/text-secondary`
- `color/primary`
- `color/border`
- `color/context-menu-bg`
- `Título/2`
- `Título/3`
- `Corpo/Padrão`
- `Interface/Rótulo`
- `Interface/Botão`
- `radius/md`
- `Vidro/Médio`
- `Vidro/Painel`

## States in Figma
- Default: featured carousel (`Core/Organism/Home/Destaque`, 620 dp) then three sections, the first being continue-reading with a horizontal list of `Core/Molecule/Livro/Card` (140×295), then the requests `App/Molecule/Cartão de chamada` (#260).
- Signed-in, guest and offline variants (`913:1380`, `1112:8067`, `1114:9063`), each ending in the requests card (#260); no drawer (removed in #169). Book detail opened from here keeps the Início tab selected.
- No loading, empty or error frame.

## Accessibility
- Figma has no annotations; check tap target size of header icons and carousel contrast over cover art manually.

## Tablet frames (issue #171)

Page "05 · Telas Tablet (App)" (`1100:8297`), window size classes in DESIGN.md (Layout).

- Medium 834×1194: `1101:469` /home — tablet médio. Expanded 1194×834: `1101:625` /home — tablet expandido.
- Components: `App/Organism/Shell/Trilho de navegação` (`1112:9248`, 80 dp, three destinations, replaces the bottom bar from 600 dp up) with Início selected; `App/Organism/Shell/Barra superior` Root with Show logo=True across the content width, with the profile avatar (`Core/Atom/Avatar/Perfil`) in the last action slot (opens the merged profile and settings screen); `Core/Organism/Home/Destaque` Platform=Tablet (`1100:8359`) capped at 360 dp; `Core/Molecule/Seção/Cabeçalho`; `Core/Molecule/Livro/Card` Grade in rows of 4 (medium) or 6 (expanded) cards.
- Layout rules: see DESIGN.md Layout, "Window size classes and tablets". Remaining gap: Figma insets the carousel with 24 dp side margins from medium up, v0.4.1 drew it full width (#316).
- Not drawn: the requests call-to-action card and the loading, empty and error states (the phone frame has none either).

## Gaps (Figma vs code)
- Frame `913:1380` draws `App/Organism/Shell/Barra superior` (logo, search, avatar; 64 dp, hides on scroll) and `App/Organism/Shell/Barra inferior` (80 dp, labels, three tabs); v0.4.1 had a 48 dp icons-only bar with Home, Books and Settings (gap `navigation-shell-code-differences`). `Core/Molecule/Seção/Cabeçalho` shows "Ver tudo" on "Continue a sua leitura", opening `/latest-reads`.
- Book requests: the call-to-action card stays on Home and the merged profile and settings screen gets a row for `/requests`. The phone frames draw the card (`App/Molecule/Cartão de chamada`, wrapper `home-cta · pedidos de livros`, 16 dp inset, after the last book row) since #260: signed in with the button "Pedidos de Livros" (`1114:9091`), guest with "Faça Login para Solicitar" (`1114:9101`) and offline (`State=Disabled`, `Note=Yes`; `1114:9166`). Copy follows the Portuguese string resources (v0.4.1 keys `homeCta*` and `bookRequestsTitle`). The icon library has no `library_add` or login icon, so both buttons show `Core/Atom/Ícone/plus`.

## System bars (issue #232)

Rules in DESIGN.md (Layout, "System bars, edge to edge and immersive reading"). `913:1380` and its states carry the status bar and gesture bar overlays; the top bar fill extends under the status bar (24 dp more padding on top, 24 dp at the bottom). The carousel is below the top bar, so it is not a status bar hero. `1158:10002` is the Light sample with dark status bar icons.

- #437: `Core/Molecule/Livro/Card` gained State (Default, Pressed, Focused, Skeleton, Image error) and a type badge; the cards of this surface keep Type=Grid State=Default. Frames of the states: section "Livros — card, capa e linha (#437)" (see `books-list.md` and DESIGN.md).
