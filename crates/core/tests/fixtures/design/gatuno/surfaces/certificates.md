# Surface: Certificates

Anchors a single app surface for `/impeccable critique` and related commands. Facts come from the Gatuno Figma file (page "04 · Telas Mobile (App)", file key `QlUrvomONqwfefHCwTg0Hh`) and the repo; frames were drawn in issue #62 from the code as it is today, using the existing components, three components added for this screen, and tokens (Dark theme only). Token keys refer to `.impeccable/design.json`.

## Route
- Figma: none in the original file; the code-only route is drawn in section "Certificados — /settings/certificates" (`1060:8393`)
- Code: `/settings/certificates` (module `certificates`, rows `CERT-*`), a child route of `/settings`. The Settings frame `997:5052` already has the "Certificados" `App/Molecule/Lista/Item` row that opens it.

## Figma frames
- `1060:8394` /settings/certificates — mobile (Confiáveis tab, three certificates: two with a fingerprint, one without)
- `1060:8453` /settings/certificates — mobile · ignorados vazio (Ignorados tab, `certEmptyIgnored`)
- `1060:8478` /settings/certificates — mobile · adicionar certificado (add dialog over a `color/overlay` scrim, name field empty so Selecionar Arquivo PEM is disabled)
- `1060:8553` /settings/certificates — mobile · remover certificado (`App/Organism/Diálogo/Confirmação` Destructive over the scrim)
- `1060:8623` /settings/certificates — mobile · erro ao adicionar (`App/Molecule/Aviso/Snackbar` in `color/danger`, `certErrorInvalidFormat`; the FAB sits above it)

## Figma components used
- `App/Organism/Shell/Barra superior` Type=Stacked (back, left-aligned "Certificados") and `App/Organism/Shell/Barra inferior` with Início selected, drawn in #170 (code in #251 and #172); the other pushed Settings frames (`/settings/download`, `/settings/app-lock`, `/settings/mfa`) got the same bars in #260.
- `App/Molecule/Abas` (new in #62, `1052:39159`; Selected=First/Second) → a Material 3 `TabRow`
- `App/Molecule/Certificado/Item` (new in #62, `1052:39702`; Fingerprint=Yes/No) → `CertificateItemTile`; its delete action is `Core/Atom/Leitor/Botão ícone` Ghost with `Core/Atom/Ícone/trash` in `color/danger`
- `App/Atom/Botão de ação flutuante` (new in #62, `1052:39160`) → a Material 3 `FloatingActionButton`
- `App/Organism/Diálogo/Confiar em certificado` (#126) → reused for the add dialog: message hidden, title "Adicionar Certificado", `App/Atom/Campo/Texto` Nome with the hint `api.exemplo.com`, actions Cancelar and Selecionar Arquivo PEM (disabled at 38%)
- `App/Organism/Diálogo/Confirmação` Destructive (#165) → delete confirmation
- `App/Molecule/Aviso/Snackbar` (#165) with its fill overridden to `color/danger` → error feedback
- `App/Atom/Campo/Texto` → add dialog name field

## Code
Kotlin module `android-native/features/certificates` (its Rust crate, when it has one, is `crates/features/certificates`). The behaviour to match is `docs/parity/certificates.md` (rows `CERT-*`); the frames above are the visual source of truth. Shared atoms and molecules come from `android-native/design-system` (once #586 lands).


## Tokens used
- `color/app-background`
- `color/text`
- `color/text-secondary`
- `color/primary`
- `color/on-primary`
- `color/border`
- `color/divider`
- `color/danger`
- `color/on-lilac`
- `color/overlay`
- `color/context-menu-bg`
- `color/text-10`
- `color/app-background-3`
- `color/text-muted`
- `radius/sm`
- `radius/md`
- `radius/xl`
- `space/lg`
- `Título/3`
- `Corpo/Padrão`
- `Corpo/Pequeno`
- `Interface/Botão`
- `Interface/Rótulo`
- `Interface/Legenda`

## States in Figma
- Confiáveis with items; Ignorados empty; add dialog (empty name, so the file button is disabled); delete confirmation; error snackbar. The row has two variants because the fingerprint line only shows when the fingerprint is not empty.
- Not drawn: Ignorados with items (same rows as Confiáveis), the add dialog while it loads (the file button label becomes a skeleton and both actions are disabled), the add dialog with a valid name (button enabled), and the Confiáveis empty tab (same layout as `1060:8453` with `certEmptyTrusted`). `CertificatesState.isLoading` exists but the page shows no loading view.
- Other `certError*` messages use the same snackbar with different text (`certErrorFileMissing`, `certErrorDecoding`, `certErrorEmptyFingerprint`, `certErrorUnknown`).
- Copy follows the Portuguese string resources (v0.4.1 keys `settingsCertificatesSection`, `certTrustedTab`, `certIgnoredTab`, `certAdd*`, `certDeleteConfirm`, `commonDelete`, `commonCancel`, `certFingerprintLabel`).

## Accessibility
- Measured by computing the pairs from the variable values. Fingerprint line and empty message in `color/border` (the v0.4.1 outline role) on `color/app-background`: 1.2-1.6:1 (1.33:1 in Dark), far below AA; the name and subject pass (`color/text`, `color/text-secondary` at 5.0:1 in Dark).
- Snackbar text `color/on-lilac` on `color/danger`: 4.9:1 in Dark and True-dark, 5.2:1 in Light, 5.5:1 in Slate and 6.6:1 in Dracula (the theme's `onLilac` text style on the error fill).
- FAB glyph `color/on-primary` on `color/primary`: 2.5:1 in Dark, True-dark and Slate, 2.4:1 in Dracula, 4.0:1 in Light (non-text guideline 3:1). Tabs: the selected label in `color/primary` is 8.0:1 in Dark and 3.5:1 in Light; the unselected `color/text-secondary` label repeats the 3.0-4.3:1 cases in `figma-contrast`.
- Disabled Selecionar Arquivo PEM (`color/primary` at 38% on the dialog panel) is about 1.9:1 in Dark (1.7-2.1:1 across themes); that is the disabled treatment the other components use.
- Tap targets: tabs are 48 dp high, the FAB 56 dp, the dialog actions 48 dp; the row's delete button is 40 dp in Figma (Material's `IconButton` is 48 dp).

## Tablet frames (issue #171)

Page "05 · Telas Tablet (App)" (`1100:8297`), window size classes in DESIGN.md (Layout).

- Not drawn. On expanded, `/settings/certificates` opens in the settings detail pane (see surface `settings`, 720 dp content at most); on medium it is pushed with `App/Organism/Shell/Barra superior` Stacked.

## Gaps (Figma vs code)
- The v0.4.1 empty message is italic; Figma has no italic text style, so it is drawn upright in `color/border`.
- No web frame exists.
