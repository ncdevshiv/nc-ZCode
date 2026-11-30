# Theme System (JSON-configurable, import/export)

## Goal

Make every visual theme a data definition (JSON), not scattered CSS. Users can
switch themes from Settings → Appearance, import a theme JSON file, export any
installed theme, and every theme must provide both a light and a dark mode.

## Product rules

- A **theme definition** is a JSON object:
  `{ id, name, description?, version, palette: { light: ThemePalette, dark: ThemePalette } }`.
- `ThemePalette` is a compact set of core colors (background, foreground,
  brand, border, surface, card, popover, input, accent, success, warning,
  destructive, chart accents…). The engine expands the palette into the full
  `--color-*` CSS custom-property set using the same formulas as
  `styles.css` (via `color-mix(in oklab, …)` values), so one palette drives all
  derived tokens.
- The active custom theme is applied by injecting a `<style>` layer
  (`:root[data-zcode-theme]` / `.dark[data-zcode-theme]`) that overrides the
  static fallback tokens in `styles.css`. The static CSS stays as the
  first-paint / no-JS fallback only.
- Selecting a theme sets `customThemeId` in the UI store; light/dark still
  follows the existing `theme` preference (`zai-light` / `zai-dark` / `system`).
  `customThemeId` is broadcast to other windows together with `theme`.
- Import: a JSON file is validated (`validateThemeDefinition`). Invalid or
  incomplete definitions are rejected with a user-visible error; ids are
  de-duplicated by suffixing `-imported`.
- Export: any installed theme serializes to pretty JSON and downloads as
  `zcode-theme-<id>.json`.
- Custom themes persist in `localStorage` under `zcode-custom-themes`; the
  active id persists under `zcode-active-custom-theme`.
- Removing the active theme falls back to the built-in default (no custom
  overlay).

## Status owners

- Palette → token expansion + injection: `packages/ui/src/theme/themeEngine.ts`.
- Built-in definitions: `packages/ui/src/theme/builtInThemes.ts`.
- Store state (`customThemes`, `customThemeId`): `packages/ui/src/store/index.ts`.
- Settings UI: `packages/ui/src/settings/themeStudio/`.

## Acceptance scenarios

1. Pick "Ocean" in the gallery → background/brand/foreground tokens change in
   both light and dark mode; toggling light/dark keeps the Ocean hue family.
2. Export "Ocean" → JSON downloads; delete it → UI falls back to default.
3. Import the exported JSON on a fresh profile → theme appears in the gallery
   and can be activated.
4. Importing malformed JSON shows an error and changes nothing.
5. With a custom theme active, system light/dark switch re-expands the correct
   mode's tokens.
