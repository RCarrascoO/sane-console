# Design System — Sane Material Console

<!-- impeccable:design-schema 1 -->

## Identity

**Sane Material Console** hereda el ADN cromático y tipográfico de `sane-rec` v0.9.5 (`Fraunces` en display + superficies oscuras cálidas `#151419` con bordes `#2E2A38`, acentos marfil/uva/menta/coral) y lo adapta a una interfaz de consola navegable a distancia (`1360×768` en `PC`, escalada `1.16×` en `TV` y `1.24×` en `Móvil`).

## Palette

| Role | Token | Value | Usage |
|---|---|---|---|
| Ground | `--surface` | `#151419` | Fondo base, scrim de héroe, panel QAM |
| Low Surface | `--surface-low` | `#191720` | Barras internas y filas secundarias |
| Card Surface | `--surface-card` | `#1E1C24` | Tarjetas, pills, botones fantasma y modales |
| High Surface | `--surface-high` | `#272430` | Estado hover y controles elevados |
| Highest Surface | `--surface-highest` | `#312D3C` | Tracks de progreso y scrollbar thumb |
| Border | `--border` | `#2E2A38` | Bordes de `1px` en todo el sistema |
| Primary / Text | `--text` / `--primary` | `#F2EDE4` | Texto principal, pills activas, foco primario |
| Ink on Primary | `--on-primary` | `#221730` | Texto dentro de botones/tabs marfil |
| Muted Text | `--text-muted` | `#B3ACBE` | Subtítulos, metadatos, descripciones |
| Dim Text | `--text-dim` | `#7D7689` | Placeholders y etiquetas terciarias |
| Grape Accent | `--grape` | `#6E3EA1` | Halo de foco, barras de música, botón compartir |
| Grape Container | `--grape-container` | `#362250` | Tags de fuente, modo activo, badge Discord |
| Grape Ink | `--on-grape-container` | `#EFE4FA` | Texto sobre `--grape-container` |
| Lavender | `--lavender` | `#C9A9F0` | Acento fino, borde hover, glifos y estados |
| Mint (Live/Voice) | `--mint` | `#84D9A6` | Búfer activo, hablantes en voz, instalados |
| Mint Container | `--mint-container` | `#1B3025` | Fondo de hablante activo y estado OK |
| Mint Ink | `--on-mint-container` | `#D5F3E0` | Texto sobre `--mint-container` |
| Coral (Rec/Danger) | `--coral` | `#E56B73` | Grabación activa, mute, acciones destructivas |
| Coral Container | `--coral-container` | `#3C1E24` | Botones peligrosos y pill REC |
| Coral Ink | `--on-coral-container` | `#FDE0E3` | Texto sobre `--coral-container` |
| Warning | `--warning` | `#E9C46A` | Avisos puntuales |

## Typography

- **Display:** `Fraunces` Bold (`dist/fonts/Fraunces-Bold.ttf`), tracking `-0.025em` a `-0.03em`, usado en `.brand`, `.hero-title`, `h1` de vistas y títulos de modales/tarjetas destacadas.
- **UI & Data:** `system-ui, -apple-system, "Segoe UI", Roboto, sans-serif` con `font-variant-numeric: tabular-nums` en reloj, duraciones, porcentajes, tamaños y discos.
- **Sin eyebrows ni kickers** encima de encabezados: el metadato vive inline en chips debajo o al costado del título.

## Focus, Depth & Motion

- **Focus Ring (mando / teclado):** `outline: 2px solid #F2EDE4; outline-offset: 2px; box-shadow: 0 0 0 4px rgba(110, 62, 161, 0.42);`.
- **Direct Scanout:** `geometry-corner-radius 0`, `clip-to-geometry false` y `opacity 1.0` en `niri` (`active-mode.kdl`) para consola y juegos en Polaris 10.
- **Overlay QAM (`overlay/shell.qml`):** drawer derecho `376px`, más **Toast HUD estilo Nintendo Switch** (arriba-izquierda, click-through `mask: Region {}`) y **Mini Voice Speaking HUD** (arriba-derecha, click-through `mask: Region {}`).
- **Transiciones:** `140ms cubic-bezier(0.2, 0.8, 0.2, 1)` sobre color, borde, opacidad y tamaño de carátula seleccionada.

## Profiles

- `pc` (`--scale: 1`): `1360×768` escritorio dual-monitor.
- `tv` (`--scale: 1.16`): lectura 10-foot, tiles más grandes, subtítulos secundarios ocultos.
- `mobile` (`--scale: 1.24`): cuadrículas colapsadas a 1–2 columnas, alto contraste.
- **`HDMI-A-1` seguro por defecto:** `disable_secondary_on_tv_mobile = false`.

## Shortcuts

- `F12` / `PS` / `Share+Options`: Menú rápido (QAM).
- `F10` / `Share+L1` (`View+LB`): Guardar clip instantáneo (`sane-rec`).
- `F9`: Grabación continua en `sane-rec`.
- `X` / `□`: Toggle Gamescope del juego seleccionado (vía `LaunchOptions` real en Steam).
- `Tab` / `L1` / `R1`: Cambiar sección.
