# Designing the Slint toolbox

**Start with one reusable settings row.** Use it in Score Explorer’s Sources page, then try it in a second tool before deciding what belongs in a shared library. A source with a long path should leave **Configure** and **Rescan** in the same columns as every other source. That small example tests layout, resizing, keyboard focus, themes and Rust callbacks together.

This is a redesign proposal. It describes how to evolve the 0.1.0 preview without rewriting the working score engine.

## What “more declarative” means here

Today [Rust draws the Sources page](../slint/src/tools/panels.rs). It calculates each row’s position, subtracts widths from the right edge for the buttons and tests whether the pointer falls inside those rectangles. [The window adapter](../slint/src/window.rs) builds a list of panels, labels, images, lines and symbols. [Slint renders those primitives](../slint/ui/main.slint) and routes most pointer events back through a window-sized `TouchArea`.

That let the port reuse the Nuklear browser and keep memory low. The cost shows up during redesign. Changing a row’s height can require edits to its drawing code, hit areas, scrolling and tests. A drawn label also needs extra work to behave like a keyboard-accessible button.

With a declarative row, Rust supplies the source name, path, identity and current scan state. Slint lays out the row, styles its children and owns focus. Clicking **Rescan** sends the source identity back to Rust. A longer title, wider font, different theme or narrower window can change the layout without changing the scan logic.

## One component, two tools

This example was checked in Slint 1.19.1 using two rows of different path lengths, including a busy row. It uses standard buttons to keep the example small. The shared row places the label and detail, then accepts the controls provided by each tool through [`@children`](https://docs.slint.dev/docs/slint/guide/language/coding/positioning-and-layouts/#container-components-children).

```slint
import { Button } from "std-widgets.slint";

export component SettingsRow inherits HorizontalLayout {
    in property <string> label;
    in property <string> detail;
    spacing: 12px;
    VerticalLayout {
        horizontal-stretch: 1;
        alignment: center;
        Text { text: root.label; font-weight: 600; }
        Text { text: root.detail; overflow: elide; }
    }
    @children
}

export component SourceRow inherits SettingsRow {
    in property <string> source-key;
    in property <bool> busy;
    callback configure(string);
    callback rescan(string);

    Button {
        text: "Configure";
        enabled: !root.busy;
        clicked => { root.configure(root.source-key); }
    }
    Button {
        text: "Rescan";
        enabled: !root.busy;
        clicked => { root.rescan(root.source-key); }
    }
}
```

A music tool could reuse `SettingsRow` with a folder picker. It would never need to know what a score source is. The Score Explorer adapter should resolve a stable source key in Rust when handling the callback. A row number can refer to a different source after a sort or rescan. Rust should also reject conflicting scan requests even if a button was briefly enabled.

For the finished design, show the full path on focus or in the configuration view, give repeated actions accessible names that identify their source, and switch to a stacked layout when translated actions need more room.

## What to share across Svelte and Slint

| Scope | Owns | Example |
| --- | --- | --- |
| Toolbox shell | Active tool, navigation, theme, window shortcuts, restoration of focus | Switching from Score Explorer to a replay viewer and back restores the selected score and scroll position |
| Reusable controls | Layout, spacing, keyboard behavior, focus rings, disabled and busy states | Settings row, search field, paired range fields, removable filter, progress display, confirmation dialog |
| Individual tool | How shared controls are combined and what their actions mean | Score card, PP if FC, attempt history, retry reason, progression chart |
| Rust services | Files, indexing, credential storage, calculation rules, background work and cancellation | A rescan can finish after the user switches tools, and the shell can show progress |

Keep one design vocabulary and two small component libraries. A Svelte component can use CSS and snippets, while its Slint counterpart uses layouts, properties and callbacks. Agree on the values and events that each control exposes. For example, a range filter takes two optional bounds and supports clearing either one independently. Both versions should handle empty, invalid and reversed bounds the same way.

- **Theme first.** Start from the existing [nine theme IDs](../src/lib/themes.ts), [CSS variables](../src/themes.css) and [Rust palette](../slint/src/theme.rs). Define named roles such as `surface`, `text-muted`, `accent`, `focus-ring` and `danger`, plus spacing, radii and type sizes. A single versioned data file can generate CSS variables and Slint palette values at build time. Keep saved theme IDs stable and test a live switch with a dialog open.
- **State belongs to its owner.** Use a [Slint global](https://docs.slint.dev/docs/slint/reference/language/globals/) for shared appearance within a window. Keep the selected player, filter draft and retry list local to Score Explorer. Persist toolbox preferences separately from per-tool settings. Opening a second tool should never silently change the first tool’s filters.
- **Protect the memory advantage.** Keep the score catalog in Rust. Expose a model of visible summaries with stable IDs, fetch thumbnails on demand and release offscreen artwork. A [Slint ListView](https://docs.slint.dev/docs/slint/reference/std-widgets/views/listview/) creates delegates for visible rows, but a fully cloned Rust model would still cost memory. For cards, virtualize rows of cards. Keep custom drawing for the graph or replay playfield where coordinates have real meaning.

## Suggested migration order

1. **Move Sources first.** Implement the example beside the existing page. Verify short, long and Unicode paths, two sources with similar names, keyboard-only actions, scan errors and a narrow window. Replace the old hit testing for that page once the new row works.
2. **Extract shell and controls.** Move the sidebar, settings navigation and search/filter bar into components. Test reusing the same controls with a second tool’s data. Extract only the pieces that actually repeat.
3. **Move the large views last.** Preserve the score query, selection IDs and artwork cache. Compare cards and tables against the same real library before and after each change. The Windows 0.1.0 baseline was 62.5 MiB in cards and 56.6 MiB in the table with 61,206 plays. Treat these as reference measurements for this machine.
4. **Exercise the whole toolbox.** Navigate between tools repeatedly while a scan runs. Verify that closed tools release images and stop timers, focus returns to the right control, and memory settles after each switch. Test all nine themes, keyboard navigation, high DPI and long labels on Windows, macOS and Linux. Keep [offscreen screenshots](../slint/src/diagnostics.rs) for visual regression checks and move behavior tests toward named controls so moving a button does not break the test.
