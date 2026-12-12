# Surface: Auth

Anchors a single app surface for `/impeccable critique` and related commands. Facts come from the Gatuno Figma file (page "04 · Telas Mobile (App)", file key `QlUrvomONqwfefHCwTg0Hh`) and the repo; frames were drawn in issue #52 from the existing mobile frames, using only existing components and tokens (Dark theme only). Token keys refer to `.impeccable/design.json`.

## Route
- Figma: /auth/login, /auth/register (mobile section `859:37`, "Autenticação — login, cadastro")
- Code: `/auth/signin`, `/auth/signup` (module `authentication`, rows `AUTH-*`); `/welcome` (API URL setup) has its own surface file, `welcome.md`

## Figma frames
- `954:2559` /auth/signin — mobile
- `954:2602` /auth/signin — mobile · erro (validation messages)
- `954:2641` /auth/signin — mobile · carregando (disabled action with loader)
- `954:2688` /auth/signup — mobile

## Figma components used
- `Core/Atom/Marca/Logo`
- `App/Atom/Campo/Texto` (new local component, `951:869`; State=Default / Focus / Error) → `AppTextField`
- `Core/Atom/Botão` (Primary, Text) → `AppButton`
- `Core/Atom/Ícone/loader` → loading action

## Code
Kotlin module `android-native/features/authentication` (its Rust crate, when it has one, is `crates/features/authentication`). The behaviour to match is `docs/parity/authentication.md` (rows `AUTH-*`); the frames above are the visual source of truth. Shared atoms and molecules come from `android-native/design-system` (once #586 lands).


## Tokens used
- `color/app-background`
- `color/text`
- `color/text-secondary`
- `color/text-muted`
- `color/primary`
- `color/on-primary`
- `color/border`
- `color/danger`
- `color/app-background-3`
- `Título/1`
- `Corpo/Pequeno`
- `Corpo/Padrão`
- `Interface/Rótulo`
- `Interface/Legenda`
- `Interface/Botão`
- `radius/md`

## States in Figma
- Hints: sign-in password shows "Informe a senha da sua conta."; sign-up shows the full rule. The loading frame dims the action but leaves fields looking active.
- Default, error and loading for sign-in; default for sign-up. The `Focus` field state exists in the component but no frame shows it.
- Titles, labels, button text and error messages follow the Portuguese string resources of the module (the v0.4.1 keys were `authSignInTitle`, `authEmailLabel`, `authPasswordError`, and so on). Helper hints ("Use o email da sua conta.", "Informe a senha da sua conta.", the sign-up rule hint) and the subtitle are placeholder copy with no l10n key.

## Accessibility
- The v0.4.1 app supports password-manager autofill and a 'go back' action that pops the route, falling back to `/home`; preserve both when implementing. `/home` is also the post-login destination unless a redirect URL is set.
- Sign-up password rules: 8+ characters, uppercase, digit, symbol. Sign-in only checks that the password is not empty (`authPasswordError`).
- Error text uses `color/danger` (about 4.9:1 on `color/app-background`) and also a red field border and message copy, so color is not the only cue.
- `color/on-primary` on `color/primary` is about 2.5:1 (see `on-primary-dark` in DESIGN.md); it affects the ENTRAR and CRIAR CONTA buttons.
- Placeholder and helper text (`color/text-muted`, 12 dp) is about 4.4:1, just below the AA 4.5:1 minimum for normal text. In sign-up the helper line is the only place the password rule is stated.
- Field outline (`color/border`, translucent) is about 1.3:1 against the background, below the 3:1 guideline for input boundaries; it is a shared token and `App/Atom/Campo/Texto` inherits it.

## Tablet frames (issue #171)

Page "05 · Telas Tablet (App)" (`1100:8297`), window size classes in DESIGN.md (Layout).

- Sign in: `1109:10267` medium, `1109:10308` expanded. Sign up: `1109:10345` medium, `1109:10387` expanded.
- Layout: no rail (auth hides the shell); a centered form 480 dp wide at most with left-aligned title and subtitle; fields and buttons fill the form width.
- Components: `Core/Atom/Marca/Logo`, `App/Atom/Campo/Texto`, `Core/Atom/Botão` (Primary and Text).
- Not drawn: the error and loading states (they follow the phone frames inside the same 480 dp form).

## Gaps (Figma vs code)
- The Figma section title names the routes /auth/login and /auth/register; v0.4.1 used `/auth/signin` and `/auth/signup`. The new frames are named after the code routes.
- `/welcome` (API URL setup) has no frame; tracked in a follow-up issue.
- Sign-up validation errors (the password rules above) and server errors are not drawn; no web frame exists (web section `859:27` is empty).
- Neither Figma nor v0.4.1 has a show/hide control on the password field .
- Autofill hints and the go-back action (pop, falling back to `/home`, for guest use) are not visible in Figma; the frames have no guest back affordance.

## System bars (issue #232)

Rules in DESIGN.md (Layout, "System bars, edge to edge and immersive reading"). Sign in, sign up and MFA frames carry the status bar and gesture bar overlays; their content starts 24 dp lower, below the status bar, and no hero draws under it.
