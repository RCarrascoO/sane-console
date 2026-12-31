# Design System — Sane Material Console

<!-- impeccable:design-schema 1 -->

## Identity

**Sane Material Console** hereda el ADN cromático y tipográfico de `sane-rec` v0.9.5 (`Fraunces` en display + superficies oscuras cálidas `#151419` con bordes `#2E2A38`, acentos marfil/uva/menta/coral) y lo evoluciona en **Sane Console 2.0** hacia una consola comercial sin jerga de Linux inspirada en **PS5**, **Steam Deck**, **Xbox Series** y **Nintendo Switch 1/2**: cabecera pasiva de 2 pestañas (`Juegos` | `Media`), Home despejado con dock inferior, **Ajustes** en 2 paneles, **Menú rápido (QAM)** unificado como drawer lateral derecho de 4 pestañas, **Modo OLED** negro puro (piso 5% de brillo), escalado `16:10`, Grilla 2D `"Todos los juegos"` y OOBE de 3 pasos.

## Architecture (`dist/` & `overlay/`)

- **CSS modular** (cargado vía `<link rel="stylesheet">` directo en [dist/index.html](file:///home/sane/Proyectos/sane-console/dist/index.html), sin bundler ni hexes fuera de `:root`):
  - `dist/css/tokens.css` — paleta `:root`, `@font-face` local `Fraunces`, modo OLED `html[data-oled="true"]` (negro puro `#000000` en superficies, scrims y glass), variables por perfil (`html[data-profile="pc|tv|mobile"]`), `@media (min-height: 800px)` para `16:10` y `@media (prefers-reduced-motion: reduce)`.
  - `dist/css/base.css` — reset, controles Tier 1 (`min-height: var(--ctrl-h)`), anillo de foco, `scroll-margin`, chips, inputs y badges.
  - `dist/css/shell.css` — crossfade `.hero-bg` exclusivamente por `opacity`, `.topbar` pasiva de 2 pestañas sin desborde en PC/TV/Móvil (oculta `#pill-activity` de voz/música en Home para no duplicar `.home-ambient`), `.topbar-back-pill` y `.bottombar` compacta (5 glifos contextuales).
  - `dist/css/views.css` — Home Juegos (`#games-home-view` con hero limpio, píldoras `.home-ambient`, shelf `2:3` y dock inferior `#home-dock`), Grilla 2D (`#games-all-view`), Álbum (`#view-clips` con barra mínima + filtros condicionales), Chat de voz, Media, Música, Descargas (2 subtabs `En curso`/`Instalar`), y **Ajustes** en 2 paneles (`.settings-shell`, 7 categorías + `.modes-grid` de 2 columnas en `Sesión y Energía`).
  - `dist/css/modals.css` — Overlay HTML `#overlay` (drawer lateral derecho de 4 pestañas en paridad con `overlay/shell.qml`, fix `.ov-item.ov-ctrl-id-btn`), `#game-options-modal` (`⋯ Opciones`), `#clip-settings-modal`, Wizard OOBE de 3 pasos (+ Avanzado opcional, `padding: 4px` en `.wizard-body`), Añadir juego, Mandos, Wi-Fi Pass, Actualizaciones, Clip Player, Proton, Launch Screen, OSK y Toast.
- **JS modular (Native ESM):**
  - `dist/app.js` — orquestador delgado que conecta módulos, dock, topbar pasiva y eventos Tauri (incluyendo `"sfx-changed"`).
  - `dist/js/state.js`, `dist/js/ipc.js`, `dist/js/nav.js` — estado/previews (`overlayTab`, `gameOptionsModalOpen`, `clipSettingsModalOpen`, `dlPane`, `sysTab`, `oledMode`), puente Tauri/`setArtSlot`, y motor de navegación espacial determinista por zonas (`row`, `grid`, `columns`) con `lb`/`rb`/`Tab` en el drawer QAM, atajo `O`/`X`/`□` para `⋯ Opciones`, y retorno en 2 pasos desde `.settings-panel` → `.settings-nav` → dock.
  - `dist/js/views/{games,clips,voice,media,music,downloads,system,overlay}.js` — vistas aisladas con revelación progresiva, lenguaje humano (`Álbum`, `Chat de voz`, `Repetición instantánea`, `Compatibilidad`, `Pantalla optimizada`) y cero `<img>` vacíos.
  - `dist/connectivity.js`, `dist/wizard.js`, `dist/osk.js`, `dist/sfx.js` — resumen `P1`–`P4` en Ajustes, piso de brillo `5%` OLED, OOBE de 3 pasos con detección portátil/laptop (`default_profile` + OLED), `sfx.setMuted(val)` y navegación con flechas en OSK.
- **QAM in-game (`overlay/shell.qml`):** drawer lateral derecho en Quickshell (`pragma ComponentBehavior: Bound`) de 4 pestañas (`Rápido`, `Mandos`, `Media`, `Energía`) con navegación determinista por IDs (`currentTabRows()`/`selectedActionId`), cabecera en 2 filas (título completo + `Flow` de reloj/mandos/batería/voz/REC), pie de atajos anclado al fondo, tarjetas `P1`–`P4` con `Identificar`, brillo `±10%` (piso `5%`), `Sonidos UI`, polling vivo cada `1000ms` y confirmación en 2 toques (`close-session`, `suspend`, `reboot`, `poweroff`).

## Palette

| Role | Token | Value | Usage |
|---|---|---|---|
| Ground | `--surface` | `#151419` | Fondo base, scrim de héroe, panel QAM |
| Low Surface | `--surface-low` | `#191720` | Barras internas y filas secundarias |
| Card Surface | `--surface-card` | `#1E1C24` | Tarjetas, pills, botones fantasma y modales |
| High Surface | `--surface-high` | `#272430` | Estado hover y controles elevados |
| Highest Surface | `--surface-highest` | `#312D3C` | Tracks de progreso y scrollbar thumb |
| Border | `--border` | `#2E2A38` | Bordes de `1px` en todo el sistema |
| Border Strong | `--border-strong` | `#464056` | Separadores de sección y tarjetas destacadas |
| Primary / Text | `--text` / `--primary` | `#F2EDE4` | Texto principal, pills activas, foco primario |
| Ink on Primary | `--on-primary` | `#221730` | Texto dentro de botones/tabs marfil |
| Muted Ink on Primary | `--on-primary-muted` | `#3A2C4E` | Texto secundario sobre `--primary` (sin `gray-on-color`) |
| Muted Text | `--text-muted` | `#B8B1C4` | Subtítulos, metadatos, descripciones |
| Dim Text | `--text-dim` | `#9A93A7` | Etiquetas terciarias (WCAG AA ≥ 5.14:1 sobre `--surface-high`) |
| Grape Accent | `--grape` | `#6E3EA1` | Halo de foco, barras de música, botón compartir |
| Grape Container | `--grape-container` | `#362250` | Tags de fuente, modo activo, badge Discord |
| Grape Ink | `--on-grape-container` | `#EFE4FA` | Texto primario y secundario sobre `--grape-container` |
| Lavender | `--lavender` | `#C9A9F0` | Acento fino, borde hover, glifos y estados |
| Mint (Live/Voice) | `--mint` | `#84D9A6` | Búfer activo, hablantes en voz, instalados |
| Mint Container | `--mint-container` | `#1B3025` | Fondo de hablante activo y estado OK |
| Mint Ink | `--on-mint-container` | `#D5F3E0` | Texto sobre `--mint-container` |
| Coral (Rec/Danger) | `--coral` | `#E56B73` | Grabación activa, mute, acciones destructivas |
| Coral Container | `--coral-container` | `#3C1E24` | Botones peligrosos y pill REC |
| Coral Ink | `--on-coral-container` | `#FDE0E3` | Texto sobre `--coral-container` |
| Warning | `--warning` | `#E9C46A` | Avisos puntuales y estrella de favoritos |
| Warning Container | `--warning-container` | `#362C17` | Pills de aviso y badge `★` de favorito |
| Warning Ink | `--on-warning-container` | `#FCE9B4` | Texto sobre `--warning-container` |

## Typography

- **Display:** `Fraunces` Bold (`dist/fonts/Fraunces-Bold.ttf`), tracking `-0.025em` a `-0.03em`, usado en `.brand`, `.hero-title`, `h1` de vistas y títulos de modales/tarjetas destacadas.
- **UI & Data:** `system-ui, -apple-system, "Segoe UI", Roboto, sans-serif` con `font-variant-numeric: tabular-nums` en reloj, duraciones, porcentajes, tamaños y discos.
- **Escala fija `rem` con piso ≥ 12px (`0.8rem`):** base `15px` (`PC`), `17.5px` (`TV`), `18px` (`Móvil`).
- **Sin eyebrows ni kickers** encima de encabezados: el metadato vive inline en chips debajo o al costado del título.

## Joystick Ergonomics (3-Tier Sizing) & Navigation

1. **Tier 1 — Controles y chips (`--ctrl-h`):** `44px` (`PC`), `50px` (`TV`), `48px` (`Móvil`) en todos los botones navegables (`.cta-*`, `.chip`, `.hw-btn`, `.t-btn`, `.vol-btn`, `.vol-mini`, `.brightness-btn`, `.ov-item`, `.wizard-choice`, `.proton-opt`, `.icon-btn` de modales) y teclas OSK ≥ `48px`.
2. **Tier 2 — Tarjetas y filas compactas:** `.mode-tile` horizontal (`min-height: 68px`), `.sub-tile` (`min-height: 58px`), filas de voz/conectividad/descargas/música consistentes (`58–68px`), y `.integration-chip` compacta en una sola línea.
3. **Tier 3 — Posters de catálogo (`2:3`):** Home (`130×195px` PC, `150×225px` TV, `116×174px` Móvil) y Grilla 2D (`minmax(148px/168px/128px, 1fr)`), animados solo con `transform` (GPU-only) y `padding` amplio para evitar recortar el foco.

- **Motor espacial determinista (`dist/js/nav.js`):** zonas anotadas con `data-nav-zone` y `data-nav-layout="row|grid|columns"` (+ `data-nav-col` en columnas) sin zig-zag ni saltos diagonales.
- **Focus Ring:** `outline: 3px solid var(--primary); outline-offset: 2px; box-shadow: 0 0 0 5px var(--focus-ring);` + `scroll-margin-block/inline: 56px`.
- **Direct Scanout:** `geometry-corner-radius 0`, `clip-to-geometry false` y `opacity 1.0` en `niri` (`active-mode.kdl`) para consola y juegos en Polaris 10.
- **Overlay QAM (paridad dual):** `overlay/shell.qml` (Quickshell) y `#overlay` HTML fallback comparten diseño de drawer lateral derecho de **4 pestañas** (`Rápido`, `Mandos`, `Media`, `Energía`) navegables con `L1`/`R1`/`Tab`, confirmación en **2 toques** para `close-session`, `suspend`, `reboot` y `poweroff`, estado `P1`–`P4` con `Identificar`, brillo `±10%` (piso `5%` OLED), batería, reloj y `Sonidos UI: ON/OFF`.
- **Motion:** transiciones `140ms cubic-bezier(0.2, 0.8, 0.2, 1)` + respeto a `@media (prefers-reduced-motion: reduce)`.

## Library & Favorites

- **Home (`#games-home-view`):** Hero protagonista limpio (título + **`▶ Jugar`** + **`⋯ Opciones`**), crossfade por `opacity`, píldoras ambientales dinámicas de Voz/Música (solo si están activas), fila inferior de hasta 14 juegos (**Favoritos primero + Recientes**) cerrada por la tarjeta **`Todos los juegos (N)`**, y dock estilo Switch 2 (`Álbum`, `Chat de voz`, `Música`, `Descargas`, `Mandos`, `Ajustes`, `Energía`).
- **Grilla 2D (`#games-all-view`):** filtros por fuente (`Todos`, `Steam`, `Dolphin`, `Epic`, `Custom`), orden (`Favoritos`, `Recientes`, `A–Z`), búsqueda OSK y pin de favoritos persistido de forma atómica en `$XDG_DATA_HOME/sane-console/favorites.json` vía `toggle_favorite_game`.

## Profiles & OLED

- `pc` (`15px`, `--ctrl-h: 44px`): `1360×768` escritorio.
- `tv` (`17.5px`, `--ctrl-h: 50px`): lectura 10-foot, topbar compactada.
- `mobile` (`18px`, `--ctrl-h: 48px`): cuadrículas colapsadas, topbar mínima sin `.brand-text`.
- **Modo OLED (`html[data-oled="true"]`):** superficies, glass y scrims en negro puro (`#000000`), persistido en `localStorage` (`sane-oled-mode`) y piso de brillo del `5%` en backend y UI.
- **16:10 (`@media (min-height: 800px)`):** escalado ampliado de posters tras las reglas `data-profile` (`1440×900`, `1280×800`, `1920×1200`).

## Shortcuts

- `F12` / `PS` / `Share+Options`: Menú rápido (QAM de 4 pestañas).
- `F10` / `Share+L1` (`View+LB`): Guardar clip instantáneo (`sane-rec`).
- `F9`: Grabación continua en `sane-rec`.
- `O` / `X` (Xbox) / `□` (PS) / `Y` (Switch): Abrir `⋯ Opciones del juego` en Home (o búsqueda OSK con `X`/`□` en Grilla 2D).
- `F` / `Y` (Xbox) / `△` (PS) / `X` (Switch): Fijar o quitar favorito en `Juegos` (solo con `!state.cursor`).
- `Tab` / `L1` / `R1`: Cambiar pestaña en el Menú rápido (si está abierto), alternar `Juegos / Media`, o subtabs de `Descargas`.
