# Dockmo styles

Four original styles, picked in the PC portal under Look and feel > Style (see style-picker.png). Haze is the default; Classic stays available.
Each has dark, AMOLED black and light schemes (the Theme setting) and keeps
the old teal look as "Classic".

| Style | Idea | Fonts | Blur |
|---|---|---|---|
| Haze | Frosted glass, done quietly: smoked panes over colourless room light, one apricot accent | Inter | Yes, solid fallback |
| Instrument | A lab instrument on the desk: matte panels, hairlines, mono read-outs, signal orange | IBM Plex Sans + Mono | None |
| Sunday | An evening lamp on a wooden desk: espresso and oat, soft shapes, clay accent, serif numerals | DM Sans + Fraunces | Light, solid fallback |
| Christmas | A quiet winter evening: pine, candlelight gold and berry red, snow on the cards and falling behind them | DM Sans + Fraunces | None |

- Themes people make: `web/shared/theme.ts` (colours, contrast), `web/admin/themes.tsx`
  (editor), checked on save in `crates/dockmo-core/src/layout.rs`.
- Falling effects: `web/shared/effects.ts`.
- CSS: `web/shared/looks.css`; switching: `web/shared/look.ts`.
- Fonts are bundled in `web/shared/fonts` (SIL OFL 1.1), never fetched.
- Blur is only used where the browser supports it and the phone isn't in lite,
  high-contrast or reduced-transparency mode; otherwise cards are solid.
- Body text is 4.5:1 or better on cards and background in every scheme.

Regenerate the screenshots (needs Playwright with Chromium):

```
cd web && npm run build && node preview/build.mjs
node --experimental-strip-types preview/shoot.mjs preview/shots
```
