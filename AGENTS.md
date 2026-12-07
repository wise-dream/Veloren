# Instructions for coding agents

This is the Wise Dream fork of Veloren. Read the upstream `README.md` and `CONTRIBUTING.md`
for the game itself. The fork's release and server infrastructure is described in
`distribution/README.md` (Russian).

## User interface: mandatory rules

Any change to what players see (menus, HUD, windows, dialogs, texts) must follow the design
system:

- `docs/design/UI_DESIGN_SYSTEM.md` — tokens and principles. In code:
  `voxygen/src/ui/ice/design/`.
- `docs/design/COMPONENTS.md` — the components and when to use each.
- `docs/design/SCREEN_STANDARDS.md` — layout, resolutions, UI scale, asynchronous data.
- `docs/design/UI_ROADMAP.md` — the plan for the screens that are not converted yet.

Rules that are easy to break:

1. Use tokens only: colours, spacing, text sizes and control sizes from `design::tokens`. No
   literal colours, sizes or paddings in screen code.
2. Build screens from `design::components`. If one is missing, add it there and to
   `COMPONENTS.md` in the same commit.
3. A screen has exactly one primary action (`ButtonKind::Primary`).
4. Focus order follows reading order. Every action is reachable with Tab / Enter / Esc, and
   the focus ring is visible.
5. Asynchronous data never moves what is already on screen. Reserve the space up front, or
   let new content appear in a flexible gap.
6. No raw errors, addresses, codes or English-only strings on screen.
   - Player-facing text goes to `assets/voxygen/i18n/<lang>/*.ftl`, with ru and en at least.
   - Errors say what happened and what to do; raw errors go to the log.
7. Text wraps, it is never cut off. Layouts must survive strings 40 % longer than English.
8. Everything fits at `layout::MIN_HEIGHT` (600 UI units) in the worst case: first visit,
   a notice with an action, longest language. Nothing overlaps or gets squashed.
9. No secrets in the client: no passwords, tokens or private keys. TLS verification is never
   weakened.

## Visual self-check: mandatory before you report UI work as done

Reasoning about how a screen "should" look is not a check. Look at real screenshots of the
real client:

1. Build:
   ```
   source distribution/release.env
   eval "$(distribution/build/version.sh --dev)"
   VELOREN_GIT_VERSION=$veloren_git_version VELOREN_USERDATA_STRATEGY=executable \
     cargo build --profile no_overflow -p veloren-voxygen --bin veloren-voxygen \
     --no-default-features --features "$CLIENT_FEATURES,egui-ui"
   ```
   Or run `distribution/dev/build-client.sh`.
2. Shoot with `distribution/dev/ui-shots.sh`. It drives the real client in Xvfb.
   - Options: `--res`, `--window`, `--scale`, `--lang`, `--settings`, `--env`.
   - For login screen states that are hard to produce live, use
     `--env VELOREN_LOGIN_PREVIEW=...` (see `fn preview` in
     `voxygen/src/menu/main/ui/mod.rs`).
3. Cover:
   - 1024×768, 1280×720, 1366×768, 1920×1080, 2560×1440 and 3440×1440;
   - windowed mode;
   - UI scales auto / 1.0 / 1.25 / 1.5;
   - ru and en;
   - every state of the screen.
4. Open and look at every image:
   - overlaps, clipped or wrapped-away words, squashed buttons;
   - focus visibility, alignment, contrast;
   - empty or overloaded areas.
5. Fix, re-shoot, look again: at least two iterations. Record what you checked and found in
   a visual audit report (example: `docs/design/audit/VISUAL_AUDIT.md`).
6. Report only scenarios you actually ran. Say plainly what was not checked.

## Releases and servers

- Never create a stable tag (`wd-vX.Y.Z` without a suffix) and never update the main game
  server without the project owner's explicit acceptance.
- Test on the isolated test server (`veloren-test`, port 14104, its own login server on
  14110). Never touch the main world or player data.
- Never read or print the main server's shared password or the auth secrets.
