# Cardfilter

A Rust/Dioxus learning project for building and exploring card pools, decks,
sideboards, and temporary idea stacks for *The Lord of the Rings LCG*.

The application is deliberately self-contained for development. It includes a
RingsDB card metadata snapshot, a comprehensive local artwork cache, local JSON
persistence, and both the Dioxus web client and server. A distributed build can
omit the card database and artwork; the in-app Asset Cache Manager can construct
the operator's local cache from RingsDB.

## Run it

```bash
dx serve --platform web --fullstack true
```

Then open the address printed by `dx` (normally `http://127.0.0.1:8080`).

Persistence is intentionally split into two portable, human-readable JSON
formats:

- **Save/Load card pool** handles only the named card pool. Its suggested name
  is `card_pool_<pool name>.json`.
- **Save/Load decks** handles the decks and sideboards in **Deck construction**.
  Its suggested name is `decks_<main deck name>.json`; the app adds `_1`, `_2`,
  and so on when necessary to suggest an unused name.

Temporary experiment/idea stacks are session-only. Save dialogs show the
destination and editable filename, offer a native folder picker, and require an
explicit **Override** if the final path already exists. Load actions use a
native JSON file picker. The initial destination is `data/exports/`; because
this is a local full-stack web app, native pickers appear on the machine running
the Dioxus server.

## Development checks

```bash
cargo fmt --all -- --check
cargo test --all-features
cargo clippy --all-targets --all-features -- -D warnings
dx build --platform web
```

## Structure

```text
assets/
  card_art/              Runtime artwork cache
  data/cards_all.json    Runtime RingsDB catalog cache
data/exports/            Default location for portable pool/deck JSON files
src/
  asset_manager.rs       Local-cache inspection, fetch progress, and deletion UI
  domain.rs              Storage-neutral card and workspace model
  main.rs                Small executable entry point, router, and app shell
  persistence_ui.rs      Card-pool/deck save dialogs and conflict handling
  server.rs              Catalog loading, native pickers, and atomic JSON writes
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

The browser UI calls typed Dioxus server functions for catalog loading,
pickers, and persistence. Domain types do not depend on Dioxus or the
filesystem. Loading a card-pool file leaves decks and experiments alone;
loading a decks file replaces only decks and sideboards. Pool edits never
silently delete deck entries: cards that fall outside the active pool are
retained and marked unavailable.

## Asset cache

Cardfilter never loads card images directly into the gallery from RingsDB. It
uses `assets/data/cards_all.json` and `assets/card_art/` as its local runtime
cache. Open **Asset Cache Manager** in the top bar to:

- download or refresh the RingsDB card database;
- inspect cached, missing, and unavailable artwork for every catalog card;
- fetch only missing artwork, with progress and cooperative cancellation;
- retry transient failures in a later pass; or
- delete an individual cached image for cache-repair testing.

The manager treats catalog records without an `imagesrc` value as “No image
source”; they are not included in the downloadable-missing count. Reload the
workbench after cache changes so the gallery recalculates its artwork flags.

## Current scope

- Gallery, compact list, and visual focus/card-fan views
- Hover summaries in gallery/list views and arrow or swipe navigation in Focus
- Reusable, view-only faceted filtering whose choices follow the source stack
- Multi-select resource-cost boxes plus release-family/cycle and pack filtering
- A quantity-aware push manifest for copying or moving the filtered view
- A large pull picker with its own source, filter, gallery/list views, and selection
- Separate portable save/load formats for card pools and constructed decks
- Copy/move between stacks while preserving or explicitly adjusting quantities
- Pool, deck, sideboard, and disposable experiment stacks
- Non-destructive pool legality reporting
- Clone, undo, redo, native file pickers, overwrite confirmation, and atomic saves
- Responsive and reduced-motion styling
- Local-first Asset Cache Manager with resumable missing-art downloads

Authentication, remote databases, third-party publishing, and arbitrary
free-form stack placement are intentionally left for later iterations.
