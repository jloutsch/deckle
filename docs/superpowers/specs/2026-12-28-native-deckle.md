# Deckle 0.20 · Desktop and web appearance

## Direction

Combine the approved Native Library grid with the Librarian list and inspector.
Use Gallery graphite surfaces when the OS requests dark mode. Keep one React
implementation across desktop and web. Use the host window, fonts and standard
controls. No imitation traffic lights. Keep the version at 0.19.0 until release.

## Shell

One collapsible sidebar owns Books, Daily, Cookbook, Puzzles, Devices and
Settings. Keep destinations accessible on small screens. Place library shortcuts
and an accurate queue count in the sidebar. Use a contextual toolbar for title,
search and actions. Settings keeps its own section navigation and Back control.
Persist sidebar and library view preferences locally. Respect keyboard focus,
reduced motion, high contrast, narrow windows and long translated strings.
Prefer Segoe UI and tighter radii on Windows, Apple system type on macOS and
system UI elsewhere. Switch light/dark live. Use a single blue accent, neutral
backgrounds and separators. Reserve warning and error colors for actual status.

## Books

Default to an ungrouped responsive cover grid. Support a compact sortable list
with title and author. Keep search, series grouping and gaps, multiple selection,
connected reader filtering, cross-device search and editing. Show a toggled
inspector with cover and real metadata. Launch appropriate tools with the
selected file. Preserve the full drawer for advanced editing. With a library,
collapse the delivery queue to a bottom bar with count and primary action.
Expand for per-book actions, progress, export and binding. Keep the full drop
target for users without a library. No loss of queue state on navigation.

## Other sections

Apply the same navigation, grouped controls, neutral surfaces, typography and
focus states to Daily including The Serial, Cookbook, Puzzles, Devices,
Settings, onboarding, dialogs and book tools. Preserve art, semantic legends,
cover designs and typeset ebook/newspaper previews. Do not change generated
books, reader protocols, privacy defaults or delivery behavior.

## Verification

Compare the existing 0.19.0 web build to the new build with the same isolated
public EPUBs and empty-device fixture. Exercise grid/list, inspector actions,
queue, search, settings, narrow layouts and OS theme switching. Check desktop
and web builds, frontend tests and inline PR images. Label browser fixtures and
distinguish them from native device or window verification.
