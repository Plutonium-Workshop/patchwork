# Patchwork brand kit

Patchwork is a native Windows workspace for GitHub, local Git and Cloudflare. Four rounded patches divided by seams show the idea: separate tools stitched into one app. The top-right patch and the wordmark dot are always **Patchwork Mint**.

![Patchwork brand sheet](brand-sheet.png)

**Brand kit 1.0 · January 2027**

The vector marks in `logos/` are derived from the master artwork in [`../assets/brandmark/`](../assets/brandmark). Color tokens mirror [`../src/theme.rs`](../src/theme.rs). This folder is a brand kit only; it does not change the app build.

## Contents

| Path | Contents |
| --- | --- |
| [`brand-sheet.png`](brand-sheet.png) · [`brand-sheet.svg`](brand-sheet.svg) | One-page summary of logo, color, type and usage rules. |
| [`logos/`](logos) | SVG masters and transparent PNGs: lockup, mark and wordmark in color and one-color versions, for dark and light surfaces. |
| [`app-icons/`](app-icons) | Transparent PNG app icons 16–1024 px and a multi-size Windows `.ico`, dark tile icons 16–1024 px and a tile `.ico`, 512 and 1024 px avatars, and the avatar and tile SVG sources. |
| [`colors/`](colors) | Color sheet, `palette.json` tokens and `tokens.css` custom properties. |
| [`typography/`](typography) | Type specimen and scale sheet. |
| [`social/`](social) | GitHub social preview, X header, LinkedIn banner and README banners in SVG and PNG. |
| [`guidelines/`](guidelines) | Logo usage sheet with clear space, minimum sizes, backgrounds and do/don't examples. |

## Brand at a glance

- **Name:** Patchwork, one word, capital P. In artwork the wordmark is lowercase `patchwork.` with a mint dot. Write "Patchwork" in text; do not write "PatchWork" or "Patch Work".
- **What it is:** a native Windows GitHub client, local Git platform and Cloudflare manager built in Rust with Iced. There is no embedded browser.
- **Tagline:** "GitHub, local Git and Cloudflare. Stitched into one native app." Shorter form: "Stitched into one native app."
- **Audience:** developers and teams on Windows who switch between GitHub, local Git and Cloudflare.
- **Personality:** clear, calm, practical and precise. Native, quick and friendly without being loud.
- **Voice:** short sentences. Active voice. Sentence case. Say what the control does and what happens next. Use real data and honest status; never invent numbers, activity or results.
- **Naming:** GitHub, Git, Cloudflare and Windows keep their normal capitals. The URL scheme is `patchwork://` in lowercase. Versions use `v1.1.0` in prose and `1.1.0` in filenames.

### Voice examples

| Use | Avoid |
| --- | --- |
| "Open any repository to view branches, commits and changes." | "Supercharge your workflow with magic." |
| "The tour has six steps. Skip it at any time." | "Welcome to the ultimate onboarding experience!" |
| "Could not connect to GitHub. Check your connection and try again." | "Oops! Something went wrong!!!" |
| "Published in release v1.1.0." | "Now with 10x faster everything." |

## Logo

The logo has two parts: the **patch mark** (four rounded patches separated by seams, with the top-right patch in mint) and the **wordmark** (custom geometric lowercase `patchwork.` with a mint dot). The wordmark is artwork, not a font. Do not typeset it again.

### Files

Use the SVG master when possible. PNG files are transparent and exported at 2× size.

| Use | SVG | PNG |
| --- | --- | --- |
| Primary lockup on dark surfaces | [`patchwork-logo-on-dark.svg`](logos/patchwork-logo-on-dark.svg) | [`patchwork-logo-on-dark.png`](logos/patchwork-logo-on-dark.png) |
| Primary lockup on light surfaces | [`patchwork-logo-on-light.svg`](logos/patchwork-logo-on-light.svg) | [`patchwork-logo-on-light.png`](logos/patchwork-logo-on-light.png) |
| One-color lockup on dark surfaces | [`patchwork-logo-mono-on-dark.svg`](logos/patchwork-logo-mono-on-dark.svg) | [`patchwork-logo-mono-on-dark.png`](logos/patchwork-logo-mono-on-dark.png) |
| One-color lockup on light surfaces | [`patchwork-logo-mono-on-light.svg`](logos/patchwork-logo-mono-on-light.svg) | [`patchwork-logo-mono-on-light.png`](logos/patchwork-logo-mono-on-light.png) |
| Mark only, dark surfaces | [`patchwork-mark-on-dark.svg`](logos/patchwork-mark-on-dark.svg) | [`patchwork-mark-on-dark.png`](logos/patchwork-mark-on-dark.png) |
| Mark only, light surfaces | [`patchwork-mark-on-light.svg`](logos/patchwork-mark-on-light.svg) | [`patchwork-mark-on-light.png`](logos/patchwork-mark-on-light.png) |
| One-color mark, dark surfaces | [`patchwork-mark-mono-on-dark.svg`](logos/patchwork-mark-mono-on-dark.svg) | [`patchwork-mark-mono-on-dark.png`](logos/patchwork-mark-mono-on-dark.png) |
| One-color mark, light surfaces | [`patchwork-mark-mono-on-light.svg`](logos/patchwork-mark-mono-on-light.svg) | [`patchwork-mark-mono-on-light.png`](logos/patchwork-mark-mono-on-light.png) |
| Wordmark only, dark surfaces | [`patchwork-wordmark-on-dark.svg`](logos/patchwork-wordmark-on-dark.svg) | [`patchwork-wordmark-on-dark.png`](logos/patchwork-wordmark-on-dark.png) |
| Wordmark only, light surfaces | [`patchwork-wordmark-on-light.svg`](logos/patchwork-wordmark-on-light.svg) | [`patchwork-wordmark-on-light.png`](logos/patchwork-wordmark-on-light.png) |
| One-color wordmark, dark surfaces | [`patchwork-wordmark-mono-on-dark.svg`](logos/patchwork-wordmark-mono-on-dark.svg) | [`patchwork-wordmark-mono-on-dark.png`](logos/patchwork-wordmark-mono-on-dark.png) |
| One-color wordmark, light surfaces | [`patchwork-wordmark-mono-on-light.svg`](logos/patchwork-wordmark-mono-on-light.svg) | [`patchwork-wordmark-mono-on-light.png`](logos/patchwork-wordmark-mono-on-light.png) |

### Artwork colors

| Variant | Shapes | Mint patch and dot |
| --- | --- | --- |
| On dark | Warm White `#F2F1F1` | Mint `#9CD3C0` |
| On light | Ink `#101615` | Mint Deep `#6C9285` |
| Mono on dark | Warm White `#F2F1F1` | Warm White `#F2F1F1` |
| Mono on light | Ink `#101615` | Ink `#101615` |

### Clear space and minimum sizes

- Keep clear space of at least **0.5 × H** on every side, where **H** is the full height of the lockup, mark or wordmark. No text, icons, borders or other graphics go inside that space.
- Minimum width for the **lockup**: 140 px on screen, 35 mm in print.
- Minimum width for the **mark alone**: 24 px on screen, 8 mm in print.
- Minimum width for the **wordmark alone**: 120 px on screen, 30 mm in print.
- Below these sizes, use the mark alone.

### Logo rules

**Do**

- Use the supplied on-dark or on-light files unchanged.
- Keep the mark and wordmark in their original order and proportions.
- Put the logo on calm, solid surfaces with good contrast.
- Use the mono files for single-color print, embroidery or stamps.

**Do not**

- Do not recolor the mark, swap the mint patch, or change the dot color.
- Do not stretch, squash, rotate, skew or add perspective.
- Do not outline, add shadows, glows or gradients, or place the logo on busy photos.
- Do not put off-white artwork on light surfaces or ink artwork on dark surfaces.
- Do not redraw the wordmark with a font or rebuild the patch mark from rectangles.
- Do not crop the mark or place text inside the clear-space zone.

See [`guidelines/logo-usage.png`](guidelines/logo-usage.png) for visual examples.

## Color

Patchwork uses **Material 3-style color roles**: layered tonal surfaces, clear outlines and one accent per screen. **Patchwork Mint** is the default accent. Dark surfaces stay near-black with a slight mint tint; light surfaces use a soft mint-tinted canvas with white cards.

### Brand colors

| Name | Hex | RGB | Role |
| --- | --- | --- | --- |
| Mint | `#9CD3C0` | 156 211 192 | Primary brand accent; logo mint on dark; default dark-theme accent. |
| Warm White | `#F2F1F1` | 242 241 241 | Logo and light artwork on dark surfaces. |
| Ink | `#101615` | 16 22 21 | Logo and dark artwork on light surfaces. |
| Mint Deep | `#6C9285` | 108 146 133 | Mint artwork on light surfaces. |
| Deep Pine | `#517066` | 81 112 102 | Light-theme Mint accent for accent text and filled controls; meets 4.5:1 contrast. |
| Night | `#0C1211` | 12 18 17 | Default dark canvas (`Patchwork Dark`). |
| Canvas | `#F3F8F5` | 243 248 245 | Default light canvas (`Patchwork Light`). |

### Accent choices

Mint is the default. Sky, Violet, Amber and Rose are optional accents, selectable in Settings. Light-theme values are mixed 52% toward `#0B1512` so filled buttons with white text and accent text on tonal surfaces reach **4.5:1 contrast**.

| Accent | Dark theme | Light theme | Dark hover | Light hover |
| --- | --- | --- | --- | --- |
| Mint | `#9CD3C0` | `#517066` | `#AEDBCB` | `#47635A` |
| Sky | `#7AB8FF` | `#406384` | `#92C5FF` | `#385774` |
| Violet | `#B69CF5` | `#5D567F` | `#C3AEF7` | `#524C70` |
| Amber | `#E8B45A` | `#756135` | `#ECC278` | `#67552F` |
| Rose | `#F28CA0` | `#7A4E56` | `#F4A1B1` | `#6B454C` |

### Interface roles

| Role | Dark theme (`Patchwork Dark`) | Light theme (`Patchwork Light`) |
| --- | --- | --- |
| Canvas / background | `#0C1211` | `#F3F8F5` |
| Surface | `#161D1B` | `#FFFFFF` |
| Elevated surface | `#1F2725` | `#FFFFFF` |
| Hover | `#25302D` | `#EAF2EE` |
| Active | `#2E3A36` | `#DDE9E3` |
| Border | `#2D3432` | `#D4E0DA` |
| Border strong | `#454A49` | `#B5C7BF` |
| Input background | `#222826` | `#EEF5F1` |
| Text | `#E7EFEB` | `#131C19` |
| Text secondary | `#B4C0BC` | `#45534E` |
| Text muted | `#84938E` | `#5E6E68` |
| Text on accent | `#071410` | `#FFFFFF` |
| Accent (Mint) | `#9CD3C0` | `#517066` |
| Success | `#86D9A4` | `#1E7A50` |
| Danger | `#FFB4AB` | `#B3261E` |
| Warning | `#F2C46B` | `#946200` |
| Info | `#A6C8FF` | `#2D5BB8` |
| Purple | `#D3BCFF` | `#6750A4` |
| Selection | `#31443F` | `#D2DAD7` |

**Alternate dark canvases:** `Midnight` starts at `#000000` (surface `#0D1312`, elevated `#161D1B`) and `Graphite` starts at `#101213` (surface `#191C1D`, elevated `#222627`). Full tokens, soft accent values, editor add/delete/hunk colors and overlays live in [`colors/palette.json`](colors/palette.json). [`colors/tokens.css`](colors/tokens.css) includes the core UI roles, editor diff colors, the five accent choices and the Midnight and Graphite surface blocks.

### Color rules

- Use the accent for one clear action or state per view. Do not fill large areas with Mint; use tonal surfaces and small accents.
- On light surfaces, use Deep Pine `#517066` for accent text and filled controls, not Mint `#9CD3C0`.
- On a Mint fill, use `#071410` text in dark themes and white text only with the darkened light-theme accent.
- Use success, danger, warning and info colors for state only, not decoration.
- Use `colors/tokens.css` variables instead of hard-coded hex values in new pages or tools. Add `data-theme="light"` and `data-accent="sky"` (or `violet`, `amber`, `rose`) to switch themes and accents; `data-theme="midnight"` and `data-theme="graphite"` select the alternate dark canvases.
- The palette tokens mirror [`../src/theme.rs`](../src/theme.rs). Treat [`colors/palette.json`](colors/palette.json) as the kit copy: when `src/theme.rs` changes, update `palette.json`, then `tokens.css`, the color sheet, the brand sheet and the README tables together.

## Typography

| Role | Font | Weight | Size / line height |
| --- | --- | --- | --- |
| Display | Segoe UI | Bold 700 | 36 px / 1.2 |
| Title | Segoe UI | Semibold 600 | 28 px / 1.25 |
| Heading | Segoe UI | Semibold 600 | 20 px / 1.3 |
| Body | Segoe UI | Regular 400 | 15 px / 1.5 |
| Small | Segoe UI | Regular 400 | 13 px / 1.4 |
| Caption / badge | Segoe UI | Semibold 600 | 11 px / 1.4, uppercase only for short badges |
| Code | Cascadia Mono | Regular 400 | 13 px / 1.5 |

- **UI stack:** `"Segoe UI", "Inter", system-ui, -apple-system, "Helvetica Neue", Arial, sans-serif`
- **Mono stack:** `"Cascadia Mono", "Cascadia Code", Consolas, "SF Mono", monospace`
- Use sentence case for labels, buttons and headings. Keep body lines to 72 characters or fewer.
- Use mono for code, Git output, hashes, tokens and keyboard shortcuts. Use tabular numbers for counts where the font supports them.
- Do not use the wordmark lettering as a heading font. Do not add wide letter-spacing to UI text; reserve it for short uppercase section labels.
- Fonts are not bundled in this kit. Segoe UI is a Windows system font. Cascadia Mono is open source under the SIL Open Font License and ships with Windows Terminal; use Consolas as the fallback when it is not installed.

See [`typography/typography.png`](typography/typography.png) for the specimen.

## App icons, avatars and social assets

| Asset | Size | Use |
| --- | --- | --- |
| [`app-icons/patchwork.ico`](app-icons/patchwork.ico) | 16, 24, 32, 48, 64, 128, 256 px | Windows app icon and shortcuts. Matches the installed app icon. |
| [`app-icons/patchwork-icon-*.png`](app-icons) | 16 to 1024 px | Transparent app icons matching the installed app icon. Use on dark surfaces. |
| [`app-icons/patchwork-tile.ico`](app-icons/patchwork-tile.ico) | 16, 24, 32, 48, 64, 128, 256 px | Tile-backed Windows icon for light or neutral surfaces. |
| [`app-icons/patchwork-tile-*.png`](app-icons) | 16 to 1024 px | Dark rounded-square tile icons for light or neutral surfaces, favicons and stores. |
| [`app-icons/patchwork-avatar-512.png`](app-icons/patchwork-avatar-512.png) · [`1024`](app-icons/patchwork-avatar-1024.png) | 512 / 1024 px square | GitHub organization or user avatar and other round or square profiles. Dark canvas with the mark centered and safe for round crops. |
| [`social/github-social-preview.png`](social/github-social-preview.png) | 1280 × 640 | GitHub repository **Settings → Social preview**. SVG source beside it. |
| [`social/x-header.png`](social/x-header.png) | 1500 × 500 | X profile header. SVG source beside it. |
| [`social/linkedin-banner.png`](social/linkedin-banner.png) | 1584 × 396 | LinkedIn page banner. SVG source beside it. |
| [`social/readme-banner-dark.png`](social/readme-banner-dark.png) | 1600 × 400 | README or docs banner on dark backgrounds. SVG source beside it. |
| [`social/readme-banner-light.png`](social/readme-banner-light.png) | 1600 × 400 | README or docs banner on light backgrounds. SVG source beside it. |

Use the README banners with a theme-aware `<picture>` block:

```html
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="brandkit/social/readme-banner-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="brandkit/social/readme-banner-light.svg">
  <img src="brandkit/social/readme-banner-dark.svg" alt="Patchwork — GitHub, local Git and Cloudflare, stitched into one native app.">
</picture>
```

Use the transparent app icons on dark surfaces. On light or neutral surfaces, use the tile icons or the avatar so the off-white patches stay visible.

For screenshots and social posts, use real app screens with real repository data only. Do not show invented lists, counts or badges. Keep the dark interface as the default look; the light interface is an equal alternative.

## File naming

- Lowercase with hyphens: `patchwork-<asset>-<variant>.<ext>`.
- Surface variants: `-on-dark` means light artwork for dark backgrounds; `-on-light` means dark artwork for light backgrounds.
- One-color variants add `mono`: `patchwork-logo-mono-on-dark`.
- Keep export sizes in the filename only when a file comes in several sizes, as with `patchwork-icon-256.png`.

## Exports and maintenance

- **Masters:** the mark and wordmark come from [`../assets/brandmark/pwblack.png`](../assets/brandmark/pwblack.png), [`../assets/brandmark/pwblacklogo.png`](../assets/brandmark/pwblacklogo.png) and [`../assets/logo-mark.png`](../assets/logo-mark.png). The SVGs in `logos/` are vector copies of that artwork.
- **PNG logos and icons:** exported from the SVG masters at 2× size (the app icons are exported at each named size). The `.ico` files contain 16, 24, 32, 48, 64, 128 and 256 px PNG entries.
- **Sheets and social cards:** authored as SVG and shared as SVG and PNG at the sizes listed in the tables above. Edit the SVG master, then export the PNG again at the same size.
- **Color:** `colors/palette.json` is the kit source for color values. `tokens.css` and the color sheet mirror it. Do not update only one of them when `src/theme.rs` changes.
- **Review:** view the changed PNG files at full size before committing a brand kit refresh.

## License

The Patchwork source code is licensed under the GNU Affero General Public License v3.0; see [`../LICENSE`](../LICENSE). The name, wordmark and patch mark identify this project. You may use these files to link to Patchwork, write about it, or contribute to it. Do not use them as the name or logo of a different product, or in a way that suggests the project endorses or is affiliated with another product.

Font Awesome icons used inside the app are separate from this kit and keep the Font Awesome Free license; see [`../assets/icons/fontawesome/LICENSE.txt`](../assets/icons/fontawesome/LICENSE.txt).
