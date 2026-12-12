# Surface: Profile

Anchors a single app surface for `/impeccable critique` and related commands. Facts come from the Gatuno Figma file (page "04 · Telas Mobile (App)", file key `QlUrvomONqwfefHCwTg0Hh`) and the repo; frames were drawn in issue #52 from the existing mobile frames, using only existing components and tokens (Dark theme only). Token keys refer to `.impeccable/design.json`.

## Route
- Figma: `/users/:userId` (mobile section `859:36`, "Biblioteca e Perfil — /library, /users/:userId")
- Code: `/settings/profile` (module `users`, rows `USER-*`)

## Figma frames
- `953:2544` /users/:userId — mobile · Meu Perfil (avatar, name, email, logout)

## Figma components used
- `App/Organism/Shell/Barra superior` Type=Stacked (back, "Perfil", no actions) and `App/Organism/Shell/Barra inferior` with Início selected: the screen is pushed above the merged profile and settings screen, from whichever tab opened it (#169, #170; code in #251 and #172)
- `Core/Atom/Avatar/Perfil` (`1128:12503`, replaced `App/Atom/Avatar/Perfil` in #266; State=Image, Fallback, Guest; sizes 24, 48, 56, 96) → `AppAvatar`
- `Core/Atom/Botão` (Outline) → logout

## Code
Kotlin module `android-native/features/users` (its Rust crate, when it has one, is `crates/features/users`). The behaviour to match is `docs/parity/users.md` (rows `USER-*`); the frames above are the visual source of truth. Shared atoms and molecules come from `android-native/design-system` (once #586 lands).


## Tokens used
- `color/app-background`
- `color/text`
- `color/text-secondary`
- `color/primary`
- `color/primary-15`
- `color/primary-40`
- `radius/pill`
- `Título/1`
- `Título/2`
- `Título/3`
- `Corpo/Padrão`
- `Interface/Botão`

## States in Figma
- Authenticated default only. The signed-out case is a redirect to `/auth/signin` and has no frame.

## Accessibility
- Secondary text about 5.0:1 (little headroom) on `color/app-background` (Dark). Avatar shows initials only; no photo state is drawn.

## Tablet frames (issue #171)

Page "05 · Telas Tablet (App)" (`1100:8297`), window size classes in DESIGN.md (Layout).

- Expanded list-detail with the profile in the detail pane: `1105:9489` (surface `settings`). Medium: the profile page is pushed as on the phone; no separate tablet frame.
- Components in the detail pane: `Core/Atom/Avatar/Perfil`, `App/Atom/Campo/Texto`, `Core/Atom/Botão`. The profile is part of the merged "Perfil e configurações" screen, which the avatar in the tab-root top bars opens (the opener's tab stays selected). On medium `/settings/profile` is pushed above the merged screen; on expanded it opens in the detail pane.

## Gaps (Figma vs code)
- Profile (`/settings/profile`) and settings (`/settings`) are separate screens in v0.4.1; settings holds the profile card, sensitive-content switch and API, certificate and log entries.
- Figma route `/users/:userId` (any user) differs from `/settings/profile` (current user only); the frame shows the current user.
- The sensitive-content switch is not on the profile screen: the app puts it on settings, so the profile frame omits it.
- Avatar has no image, loading or error state drawn (v0.4.1 showed a grey placeholder circle when the name is null; see `on-primary-dark` for the on-primary contrast); there is no logout-confirmation frame.
