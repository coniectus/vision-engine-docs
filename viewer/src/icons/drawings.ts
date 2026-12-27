/**
 * What the class icons do not have: members, data, guides, marks and export formats, drawn for this app on the same
 * grid of 24 with the same line and round ends. Each is its lines, then what is filled.
 */
const circle = (x: number, y: number, r: number) => `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0z`;

export const drawings = {
  /* Members */
  property: ["M3.5 3.5h8.5l8.5 8.5-8.5 8.5L3.5 12z", circle(8, 8, 1.7)],
  method: ["M17.5 4.5c-3.5-1.5-5 .5-5.5 3.5l-2 9c-.6 3-2.2 4-5 3M7.5 10h9"],
  callback: ["M8.5 4L3.5 9l5 5M3.5 9H14a6 6 0 0 1 6 6v5.5"],
  create: ["M5 3.5h14a1.5 1.5 0 0 1 1.5 1.5v14a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 19V5A1.5 1.5 0 0 1 5 3.5zM12 8v8M8 12h8"],
  constant: ["M4.5 9h15M4.5 15h15"],
  item: [circle(12, 12, 7), circle(12, 12, 2.6)],
  lock: ["M6 10.5h12a1.5 1.5 0 0 1 1.5 1.5v7a1.5 1.5 0 0 1-1.5 1.5H6A1.5 1.5 0 0 1 4.5 19v-7A1.5 1.5 0 0 1 6 10.5zM7.5 10.5V7.5a4.5 4.5 0 0 1 9 0v3"],
  plug: ["M8.5 3v5M15.5 3v5M5 8h14v3a7 7 0 0 1-14 0zM12 18v3.5"],
  block: ["M12 3l8 3-1 8-7 7-7-7-1-8zM9 9l6 6M15 9l-6 6"],
  wait: ["M5 3h14M5 21h14M7 3c0 5.5 5 6 5 9s-5 3.5-5 9M17 3c0 5.5-5 6-5 9s5 3.5 5 9"],

  /* Data and libraries */
  library: ["M3.5 4H9v16.5H3.5zM9 4h5.5v16.5H9zM15.5 6l4-1.5 2 14.5-4 1z"],
  clock: [`${circle(12, 12, 9)}M12 6.5V12l4 2.5`],
  dice: ["M6 3.5h12A2.5 2.5 0 0 1 20.5 6v12a2.5 2.5 0 0 1-2.5 2.5H6A2.5 2.5 0 0 1 3.5 18V6A2.5 2.5 0 0 1 6 3.5z", circle(8, 8, 1.6) + circle(12, 12, 1.6) + circle(16, 16, 1.6)],
  math: ["M3.5 7H10M6.75 3.75v6.5M14 7h6.5M4.5 14.5l5 5M9.5 14.5l-5 5M14 15h6.5M14 19h6.5"],
  bytes: ["M2.5 7h19v10h-19zM15.2 7v10", "M2.5 7h6.4v10H2.5z"],
  bug: ["M7.5 11a4.5 4.5 0 0 1 9 0v4.5a4.5 4.5 0 0 1-9 0zM7.5 13H3M16.5 13H21M8 9L4.5 5.5M16 9l3.5-3.5M8 17.5L4.5 21M16 17.5l3.5 3.5M12 11v9"],

  /* Guides */
  book: ["M12 6C9.5 4 6 3.5 2.5 4v14.5c3.5-.5 7 0 9.5 2 2.5-2 6-2.5 9.5-2V4C18 3.5 14.5 4 12 6zM12 6v14.5"],
  learn: ["M12 4.5L1.5 9.5l10.5 5 10.5-5zM6 12v5c3.5 3 8.5 3 12 0v-5M22.5 9.5V16"],
  gauge: ["M4.5 19a9.5 9.5 0 1 1 15 0M12 14.5l4.5-6", circle(12, 14.5, 2)],

  /* What happened */
  improvement: ["M12 20.5V4M5 11l7-7 7 7"],
  fix: ["M20.5 7L17 10.5 13.5 7 17 3.5a6 6 0 0 0-7.7 7.7L3.3 17.2a2.5 2.5 0 0 0 3.5 3.5l6-6A6 6 0 0 0 20.5 7z"],
  added: ["M12 4.5v15M4.5 12h15"],
  removed: ["M4.5 12h15"],

  /* Export formats */
  editor: ["M4.5 4h15A1.5 1.5 0 0 1 21 5.5v13a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18.5v-13A1.5 1.5 0 0 1 4.5 4zM7 9l3.5 3L7 15M12.5 16H17"],
  typescript: ["M4.5 3h15A1.5 1.5 0 0 1 21 4.5v15a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 19.5v-15A1.5 1.5 0 0 1 4.5 3zM6 10.5h6M9 10.5V18M18 11.2c-1.5-1.2-4-.7-4 1 0 2.3 4.3 1.3 4.3 3.7 0 2-3 2.5-4.8 1"],
  vision: ["M2.5 4.5h5L12 14l4.5-9.5h5L13.5 20h-3z"],
} satisfies Record<string, [line: string, solid?: string]>;
