// SPDX-License-Identifier: GPL-3.0-or-later
// Outline paths from Tabler Icons (MIT, https://tabler.io/icons).

export type IconName = "sidebar" | "inspect" | "grid" | "list" | "books" | "daily" | "cookbook" | "puzzles" | "kindle" | "clock" | "book" | "queue" | "tools" | "search" | "sort" | "settings" | "plus" | "dots" | "chevron-down" | "chevron-right" | "x" | "arrow-left" | "arrow-up" | "arrow-down" | "check" | "link" | "download" | "refresh";

const PATHS: Record<IconName, string[]> = {
  sidebar:["M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM9 4v16M5 8h1m-1 4h1"],
  inspect:["M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2Zm11 0v16m3-12h1m-1 4h1"],
  grid:["M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z"],
  list:["M8 5h13M8 12h13M8 19h13M3 5h.1M3 12h.1M3 19h.1"],
  books:["M3 4h4v16H3zM7 4h4v16H7zM13 5l4-1 4 15-4 1zM3 8h4m0 8h4"],
  daily:["M5 19a2 2 0 0 1-4 0V7h4M3 21h16a2 2 0 0 0 2-2V3H5v16M9 7h8M9 11h3v5H9zM15 11h2m-2 4h2"],
  cookbook:["M4 3v6q0 2 3 2t3-2V3M7 3v18M19 21V3q-5 3-5 10h5"],
  puzzles:["M3 4h6a3 3 0 1 1 6 0h5v6a3 3 0 1 0 0 6v5h-6a3 3 0 1 0-6 0H3v-6a3 3 0 1 0 0-6z"],
  kindle:["M6 2h12a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2ZM11 19h2"],
  queue:["M3 14h5l2 3h4l2-3h5v6H3zM12 2v10M8 6l4-4 4 4"],
  book:["M5 5a2 2 0 0 1 2-2h12v18H7a2 2 0 0 1-2-2zM5 19a2 2 0 0 1 2-2h12M9 3v14"],
  clock:["M22 12a10 10 0 1 1-20 0a10 10 0 1 1 20 0M12 6v6l4 2"],
  tools:["m3 18 12-12 3 3-12 12zM12 9l3 3M5 3v5M2.5 5.5h5M18 14v6m-3-3h6M20 2v3m-1.5-1.5h3"],
  search:["M17 10a7 7 0 1 1-14 0a7 7 0 1 1 14 0M15 15l6 6"],
  sort:["M7 20V4L3 8m4-4 4 4M17 4v16l-4-4m4 4 4-4"],
  settings: [
    "M10.325 4.317c.426 -1.756 2.924 -1.756 3.35 0a1.724 1.724 0 0 0 2.573 1.066c1.543 -.94 3.31 .826 2.37 2.37a1.724 1.724 0 0 0 1.065 2.572c1.756 .426 1.756 2.924 0 3.35a1.724 1.724 0 0 0 -1.066 2.573c.94 1.543 -.826 3.31 -2.37 2.37a1.724 1.724 0 0 0 -2.572 1.065c-.426 1.756 -2.924 1.756 -3.35 0a1.724 1.724 0 0 0 -2.573 -1.066c-1.543 .94 -3.31 -.826 -2.37 -2.37a1.724 1.724 0 0 0 -1.065 -2.572c-1.756 -.426 -1.756 -2.924 0 -3.35a1.724 1.724 0 0 0 1.066 -2.573c-.94 -1.543 .826 -3.31 2.37 -2.37c1 .608 2.296 .07 2.572 -1.065z",
    "M9 12a3 3 0 1 0 6 0a3 3 0 0 0 -6 0",
  ],
  plus: ["M12 5l0 14", "M5 12l14 0"],
  dots: ["M4 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0", "M11 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0", "M18 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0"],
  "chevron-down": ["M6 9l6 6l6 -6"],
  "chevron-right": ["M9 6l6 6l-6 6"],
  x: ["M18 6l-12 12", "M6 6l12 12"],
  "arrow-left": ["M5 12l14 0", "M5 12l6 6", "M5 12l6 -6"],
  "arrow-up": ["M12 5l0 14", "M18 11l-6 -6", "M6 11l6 -6"],
  "arrow-down": ["M12 5l0 14", "M18 13l-6 6", "M6 13l6 6"],
  check: ["M5 12l5 5l10 -10"],
  link: ["M9 15l6 -6", "M11 6l.463 -.536a5 5 0 0 1 7.071 7.072l-.534 .464", "M13 18l-.397 .534a5.068 5.068 0 0 1 -7.127 0a4.972 4.972 0 0 1 0 -7.071l.524 -.463"],
  refresh: ["M20 11a8.1 8.1 0 0 0 -15.5 -2m-.5 -4v4h4", "M4 13a8.1 8.1 0 0 0 15.5 2m.5 4v-4h-4"],
  download: ["M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2 -2v-2", "M7 11l5 5l5 -5", "M12 4l0 12"],
};

/** A small outline icon that takes the text colour; decorative, so the button carries the label. */
export default function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.75} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {PATHS[name].map((d) => (
        <path key={d} d={d} />
      ))}
    </svg>
  );
}
