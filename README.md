# Cardfilter

A Dioxus learning project for building and exploring card pools, decks,
sideboards, and temporary idea stacks for *The Lord of the Rings LCG*.

The goal of this application is to present a workspace where the main component is 'card stacks',
where a stack could represent..

- a card pool
- a target deck
- a sideboard
- any number of scratch experiment stacks

The card pool and decks are managed separately, such that you can define a card pool
and save it for later deckbuilding; ex.. if you're on some particular expansion and want
only the Core plus some subset of expansions and APs, you could set that card pool up, save
it for later, and work on a deck.

Cards can be pushed from one stack to another, or pulled from one stack to another.

Click on a stack to go into the stack viewer with various modes (gallery, list, or single
card focus). Plenty of search and filter options exist so you can narrow in on what you're
looking for.


The same shared UI and domain code supports two local execution modes:

- **Web:** a browser client talks to a Dioxus server on the same machine.
- **Desktop:** one native process uses the local filesystem directly, with no
  HTTP server.

The source checkout includes a RingsDB metadata snapshot and comprehensive
development artwork cache. Desktop builds bundle the small metadata seed but
not the artwork cache; the in-app Asset Cache Manager constructs a per-user
artwork cache from RingsDB.

The web favicon uses `assets/favicon.ico`; the desktop window and packaged
application use the higher-resolution gold-and-forest-green **CF** heraldic
mark from `assets/icon.png`. Both files must remain tracked in the repository.
On Linux, the desktop runtime also declares the GTK/Wayland application ID
`ca.codejedi.cardfilter`, matching the bundle identifier. This lets KDE and
other Wayland desktops associate an integrated AppImage launcher with the
running window instead of showing the WebKit fallback icon. A raw AppImage or
development executable launched without an installed desktop entry can still
show a generic taskbar icon on Wayland; its embedded PNG remains correct, but
the compositor has no launcher record from which to resolve it.

## A note on Slop

There is a significant amount of both human and LLM at work here, as I'm learning Dioxus. I'm
a developer of multiple decades of experience in dozens of languages, but thought it would be
fun to pull in AI to help with the frontend UI and expressing it in both desktop and
web form. 

Think of that what you will.


## Screenshots

![Top-ish of app](/screenshots/cardfilter_top_ish.png?raw=true "Top of application")
![Stack view](/screenshots/cardfilter_scrolled_down_ish.png?raw=true "Scrolled to stack view")

[More screenshots](/screenshots "More screenshots")


## Lifecycle

The Makefile records the complete `dx` feature combinations so web and desktop
cannot accidentally be mixed. It also exports `CARDFILTER_BUILD_DATE` in
`DD-Mon-YYYY` form for Rust's compile-time `option_env!` macro; the resulting
date is shown by the top-bar **About** dialog. A reproducible or otherwise
custom date can be supplied with, for example,
`make build_desktop BUILD_DATE=27-Nov-2026`. Builds invoked directly through
Cargo or `dx`, without that environment variable, identify themselves as a
development build. The About dialog also opens an in-app keyboard reference
and a scrollable, Markdown-formatted copy of the README embedded into the build.

### Local web mode

```bash
make run_web
```

Then open the address printed by `dx` (normally `http://127.0.0.1:8080`).
The equivalent explicit command is:

```bash
dx serve --fullstack true \
  @client --web --no-default-features --features web \
  @server --server --no-default-features --features server
```

The separate `@client` and `@server` arguments are intentional: they keep
browser-only WebAssembly dependencies out of the native server process. The
Make target includes this distinction, so it is normally the easiest command
to use.

### Local desktop mode

```bash
make run_desktop
```

This opens a native Dioxus window. No browser or local server is involved. The
equivalent explicit command is:

```bash
dx serve --open false --desktop --no-default-features --features desktop --fullstack false
```

`run_desktop` is a debug/hot-reload development build. Packaged AppImage and
DMG targets use optimized release builds and are the better comparison for
end-user rendering performance. Cardfilter disables Dioxus's default native
menu bar because it can appear as empty menus under Linux desktop environments.

### Build without running

```bash
make build_web
make build_desktop
```

`build_web` produces a full-stack browser/server build. `build_desktop`
produces the native application for the current operating system and CPU
architecture.

### Clean generated files and the desktop cache

```bash
make clean
```

This removes only reproducible project output: Cargo/Dioxus build intermediates
under `target/` and packaged installers under `dist/`. It does not remove source
assets, saved card pools or decks, or the per-user desktop asset cache. Either
`make build_web` or `make build_desktop` reconstructs the applicable build.

To separately delete the desktop card database and downloaded artwork cache:

```bash
make clean_desktop_cache
```

That command asks Cardfilter's desktop backend to resolve and validate its own
OS-specific cache directory before deleting it. The `exports/` directory and
saved pool/deck files are not touched. Because this helper is compiled through
Cargo, run `make clean_desktop_cache clean` when both the cache and all newly
created build intermediates should be removed.

### Produce a Linux AppImage

Run this from a native Linux checkout:

```bash
make produce_appimage
```

This performs an optimized desktop build, places the resulting `.AppImage`
in `dist/`, and prints its absolute path. Dioxus desktop bundles are
native-platform builds, so this target deliberately stops with an explanation
on macOS or Windows. It produces an AppImage for the Linux machine's current
CPU architecture; build separately on x86-64 and ARM64 if both artifacts are
wanted.

The Linux machine needs Rust, the Dioxus CLI, and the normal Dioxus desktop
build dependencies. On Ubuntu/Debian, the dependency setup is:

```bash
sudo apt update
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev lld
cargo install dioxus-cli --version '^0.7'
dx doctor
```

After that initial machine setup, producing subsequent packages is just
`make produce_appimage`. To choose another output directory, use, for example,
`make produce_appimage APPIMAGE_OUT_DIR=release-artifacts`.

### Produce a macOS disk image

Run this from a macOS checkout:

```bash
make produce_dmg
```

This performs an optimized desktop build, places the resulting `.dmg` in
`dist/`, and prints its absolute path. It builds for the Mac's current CPU
architecture. To choose another output directory, use
`make produce_dmg DMG_OUT_DIR=release-artifacts`.

The generated disk image is suitable for direct testing and informal
distribution. Wider distribution without macOS security warnings additionally
requires an Apple Developer ID, code signing, and notarization; those credentials
are intentionally not part of this Make target.

Persistence is intentionally split into two portable JSON document formats:

- **Save/Load card pool** handles only the named card pool. Its suggested name
  is `card_pool_<pool name>.json`.
- **Save/Load decks** handles every deck and sideboard in **Deck construction**
  as one list. Its suggested name is `decks_<main deck name>.json`; the app adds
  `_1`, `_2`, and so on when necessary to suggest an unused name.

The card-pool and decks dialogs remember their destination folders separately.
Picking a folder once makes it the initial destination on later saves; if that
folder is no longer available, Cardfilter falls back to its normal exports
directory.

Both save dialogs also offer export-only **Standard Markdown** (`.md`) and
**Plain text** (`.txt`) formats. Changing the format updates the filename
extension automatically. Deck Markdown starts with `# Deck <name>` and contains
`## Deck` and `## Sideboard` sections; card-pool Markdown starts with
`# Cardpool: <name>`. Exports list readable card names and quantities. Only the
JSON documents can be loaded back into Cardfilter.

Temporary experiment/idea stacks are session-only. Save dialogs show the
destination and editable filename, offer a native folder picker, and require an
explicit **Override** if the final path already exists. Load actions use a
native JSON file picker. In web mode the picker belongs to the local Dioxus
server process; in desktop mode it belongs to the application itself.

## Development checks

```bash
make run_tests
```

This runs the formatting check, all-feature unit tests, Clippy with warnings
denied, and complete Dioxus builds for both desktop and web. For the quicker
Rust-only subset without the two Dioxus builds, use `make check`.

## Structure

```text
assets/
  card_art/              Web-mode/development artwork cache
  data/cards_all.json    Bundled metadata seed and web-mode catalog cache
data/exports/            Web-mode default portable JSON location
src/
  asset_manager.rs       Local-cache inspection, fetch progress, and deletion UI
  desktop_backend.rs     Direct desktop filesystem, picker, and network services
  domain.rs              Storage-neutral card and workspace model
  main.rs                Small executable entry point, router, and app shell
  persistence_ui.rs      Card-pool/deck save dialogs and conflict handling
  server.rs              Web server functions and source-tree cache operations
  services.rs            Shared UI boundary selecting web or desktop operations
  transfer_ui.rs         Push/pull picker dialogs and transfer manifests
  ui.rs                  Reusable Dioxus card and filter components
  workbench.rs           Workbench state, layout, and user-command orchestration
  workbench_ops.rs       Filtering, undo/redo, and transfer command helpers
```

This follows a common Rust application split: `main.rs` wires the program
together, domain and persistence code do not depend on the UI, reusable view
components live together, and the stateful feature screen owns its event
handlers. The workbench is intentionally kept as one feature module for now;
splitting each small component into its own file would add navigation overhead
without creating a useful API boundary.

UI modules call the platform-neutral functions in `services.rs`. Web builds
forward those calls to typed Dioxus server functions; desktop builds execute
them directly through `desktop_backend.rs`. Domain types do not depend on
Dioxus or the filesystem. Loading a card-pool file leaves decks and experiments
alone; loading a decks file replaces only decks and sideboards. Pool edits
never silently delete deck entries: cards that fall outside the active pool
are retained and marked unavailable.

## Asset cache

Cardfilter never loads card images directly into the gallery from RingsDB. Open
**Asset Cache Manager** in the top bar to:

- download or refresh the RingsDB card database;
- inspect cached, missing, and unavailable artwork for every catalog card;
- fetch only missing artwork, with progress and cooperative cancellation. In
  desktop mode the native worker continues while the manager or application
  window is hidden, and reopening the manager reconnects to its progress;
- retry transient failures in a later pass; or
- delete an individual cached image for cache-repair testing; and
- in desktop mode, purge the complete card database and artwork cache after an
  explicit confirmation.

The manager treats catalog records without an `imagesrc` value as “No image
source”; they are not included in the downloadable-missing count. Reload the
workbench after cache changes so the gallery recalculates its artwork flags.

Gallery views include a scale control for choosing the card-face width. The
preference is shared with the pull-card gallery and persists in
`config/uiprefs.json`. The fixed right-edge stack navigator remains available
while the card browser is scrolled and its collapsed state is persisted there
as well. The most recently selected card-pool and deck save directories are
also remembered. Desktop window geometry is intentionally not persisted: every launch
opens a centered, normally resizable window occupying 85% of the current
monitor's width and height.
`config/` sits beside the per-user `cache/` and `exports/` directories. In local web mode it is
`data/config/uiprefs.json` in the project checkout. Cache-purge operations do
not remove UI preferences.

Web mode uses `assets/data/cards_all.json` and `assets/card_art/` in the source
checkout. Desktop mode writes under the operating system's per-user application
data location (for example
`~/Library/Application Support/ca.Codejedi.Cardfilter/` on macOS), with:

```text
cache/cards_all.json
cache/card_art/
exports/
config/uiprefs.json
```

The installed application and bundled resources are treated as read-only.
Card-pool and deck documents may still be saved anywhere selected by the user.
Purging never removes the separate `exports/` directory. The bundled metadata
seed is restored when the desktop application is next launched, or the database
can be fetched immediately from Asset Cache Manager.

The current web mode is deliberately local. Turning it into a hosted multi-user
service would additionally require browser-native file transfer, authentication,
user-isolated storage, and a server-side asset-cache design.

## Keyboard shortcuts

- `Escape` closes the active Cardfilter dialog when it is safe to do so.
- `Ctrl+Space` toggles the floating stack navigator unless focus is in a text
  field, text area, or select control.
- `Ctrl+F` on Windows/Linux and `Command+F` on macOS focus and select the
  current stack's text filter. `Ctrl+G` is also accepted on Windows/Linux. If
  the main filter is hidden, the shortcut opens it first. Inside the pull-card
  picker, it targets that picker's filter instead.
- `Ctrl+S` on Windows/Linux and `Command+S` on macOS save the deck collection.
  Until a custom JSON filename has been saved successfully, the shortcut opens
  the normal save dialog. After that, it silently overwrites that chosen deck
  file. Saving with a generated filename, or exporting Markdown/plain text,
  returns the shortcut to the dialog-first behavior.
- `Tab` and `Shift+Tab` are not intercepted; the platform's normal focus order
  moves through buttons and form controls.

## Current scope

- Gallery, compact list, and visual focus/card-fan views
- Hover summaries in gallery/list views and arrow or swipe navigation in Focus
- Reusable, view-only faceted filtering whose choices follow the source stack
- Multi-select resource-cost boxes plus release-family/cycle and pack filtering
- A quantity-aware push manifest for copying or moving the filtered view
- A large pull picker with its own source, filter, gallery/list views, and selection
- Separate portable save/load formats for card pools and constructed decks
- Copy/move between stacks while preserving or explicitly adjusting quantities
- Pool, multiple deck, sideboard, and disposable experiment stacks
- Confirmed deletion of deck, sideboard, and experiment stacks with Undo support
- Non-destructive pool legality reporting
- Clone, undo, redo, native file pickers, overwrite confirmation, and atomic saves
- Responsive and reduced-motion styling
- Local-first Asset Cache Manager with resumable missing-art downloads

Authentication, remote databases, third-party publishing, and arbitrary
free-form stack placement are intentionally left for later iterations.
