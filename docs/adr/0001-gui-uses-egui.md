# The GUI uses egui

## Status

accepted (2026-12-16)

<!-- [doc->REQ-GUI-STACK] -->
## Context

The remake must not use Qt and must not use a paid dependency. The project is GPL-3.0. These forces
have the most influence on the decision:

1. The first deliverables are a dense table and a grid of cards. A list can have more than 1000
   anime, so the toolkit must draw only the visible rows.
2. The titles are frequently in Japanese. The toolkit must find a system font for them.
3. Reavo wants to try new UX models after the first deliverables. The cost of a UI change must be low.
4. Agents build this project. They must be able to test the UI without a window and without real
   user data.

## Decision

We use **egui** with **eframe**, version 0.38, and `egui_extras` for the table and the images.

- `TableBuilder` and `ScrollArea::show_rows` draw only the visible rows.
- eframe finds a system font for a character that the default fonts do not have.
- A view is a function of the state. A new UX model is a new function on the same state.
- `egui_kittest` operates the UI in a test through the accessibility tree.
- The license is MIT or Apache-2.0. Both are compatible with GPL-3.0.

## Alternatives considered

Versions and licenses are from crates.io on 2026-12-16.

- **Slint 1.19** is the strongest alternative. Its declarative language and its tools are good for
  a stable design. GPL-3.0 is one of its three licenses, and one of the other two is a paid license.
  It adds a second language to each UI change.
- **iced 0.14** has an MIT license and a clear architecture. Each interaction needs a message type
  and an update step, which makes UX experiments slower.
- **GPUI 0.3** has an Apache-2.0 license. Its development follows the needs of the Zed editor.
- **Tauri 3 and Dioxus 0.8** were alpha versions on that date. They draw in a web view. Tauri also
  needs a JavaScript or WebAssembly front end.
- **Xilem 0.5 and Floem 0.2** are young, and they have fewer ready widgets.

## Consequences

- The application does not look like a native Windows application. We own the visual design.
- An immediate-mode UI does the layout again for each frame. A view must not sort or filter the
  full list in each frame. The application keeps the result until the state changes.
- egui makes breaking changes in its minor versions. We update it on purpose, not automatically.
- egui does not draw color emoji from system fonts.
- All domain rules stay in `taiga-core`, which has no GUI dependency. If this decision is wrong, we
  replace only `taiga-gui`.
