const paths = {
  close: "M6 6l12 12M6 18L18 6",
  minus: "M5 12h14",
  search: "M18 10.5a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0ZM16 16l5 5",
  pin: "M8 3h8M9 3v6l-4 5v1h14v-1l-4-5V3M12 15v6",
  sliders: "M4 7h4m4 0h8M4 17h8m4 0h4M8 5v4h4V5ZM12 15v4h4v-4Z",
  folder: "M3 6a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2ZM3 10h18",
  down: "M6 9l6 6 6-6",
  install: "M12 3v12m-5-5 5 5 5-5M4 15v4a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-4",
  trash: "M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7",
  copy: "M8 8h12v13H8ZM4 16H3V3h12v1",
  link: "M10 13a5 5 0 0 0 7 .4l3-3a5 5 0 0 0-7-7l-1.5 1.5M14 11a5 5 0 0 0-7-.4l-3 3a5 5 0 0 0 7 7l1.5-1.5",
  external: "M14 4h6v6m0-6L10 14M9 5H5a1 1 0 0 0-1 1v13a1 1 0 0 0 1 1h13a1 1 0 0 0 1-1v-4",
  refresh: "M21 5v6h-6M3 19v-6h6M21 11a9 9 0 0 0-15-5M3 13a9 9 0 0 0 15 5",
};

export function icon(name: keyof typeof paths, size = 15): string {
  return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="${paths[name]}"/></svg>`;
}
