/** A single consistent icon set (24px stroke icons, currentColor). */
const paths: Record<string, string> = {
  home: '<path d="M3 10.5 12 3l9 7.5"/><path d="M5.5 9.5V21h13V9.5"/><path d="M10 21v-6h4v6"/>',
  compass:
    '<circle cx="12" cy="12" r="9"/><path d="m15.5 8.5-2 5-5 2 2-5 5-2Z"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>',
  flame:
    '<path d="M12 3s5 4.2 5 8.6A5 5 0 0 1 7 12c0-1.7.8-3.2 1.8-4.3.4 1 1 1.7 1.9 2.1C10.3 7.5 11 5.4 12 3Z"/><path d="M12 21a4 4 0 0 0 4-4c0-2-1.6-3.4-2.6-4.4-.5 1-1.3 1.6-2.1 1.9.3-1.5-.1-2.7-.6-3.6C9.5 12.2 8 13.6 8 17a4 4 0 0 0 4 4Z"/>',
  sparkles:
    '<path d="M12 3l1.8 4.6L18.5 9l-4.7 1.4L12 15l-1.8-4.6L5.5 9l4.7-1.4L12 3Z"/><path d="M18.5 15.5l.9 2.2 2.1.8-2.1.8-.9 2.2-.9-2.2-2.1-.8 2.1-.8.9-2.2Z"/>',
  disc: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2.6"/><path d="M12 3a9 9 0 0 1 9 9"/>',
  mic: '<rect x="9" y="3" width="6" height="10" rx="3"/><path d="M5 11a7 7 0 0 0 14 0"/><path d="M12 18v3"/><path d="M9 21h6"/>',
  heart:
    '<path d="M12 20s-7-4.4-7-9a4 4 0 0 1 7-2.6A4 4 0 0 1 19 11c0 4.6-7 9-7 9Z"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7.5V12l3 2"/>',
  library:
    '<path d="M4 5v14"/><path d="M8.5 5v14"/><path d="M13 5.5l5 13"/>',
  list: '<path d="M8 6h13"/><path d="M8 12h13"/><path d="M8 18h13"/><path d="M3.5 6h.01"/><path d="M3.5 12h.01"/><path d="M3.5 18h.01"/>',
  download: '<path d="M12 3v12"/><path d="m7.5 10.5 4.5 4.5 4.5-4.5"/><path d="M4 20h16"/>',
  folder:
    '<path d="M3 7.5A2.5 2.5 0 0 1 5.5 5H9l2 2.5h7.5A2.5 2.5 0 0 1 21 10v7.5A2.5 2.5 0 0 1 18.5 20h-13A2.5 2.5 0 0 1 3 17.5v-10Z"/>',
  settings:
    '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06A1.7 1.7 0 0 0 15 19.4a1.7 1.7 0 0 0-1 1.56V21a2 2 0 1 1-4 0v-.09A1.7 1.7 0 0 0 9 19.4a1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.7 1.7 0 0 0 4.6 15a1.7 1.7 0 0 0-1.56-1H3a2 2 0 1 1 0-4h.09A1.7 1.7 0 0 0 4.6 9a1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.7 1.7 0 0 0 9 4.6a1.7 1.7 0 0 0 1-1.56V3a2 2 0 1 1 4 0v.09A1.7 1.7 0 0 0 15 4.6a1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.7 1.7 0 0 0 19.4 9v.09a1.7 1.7 0 0 0 1.56 1H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.51 1Z"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5"/><path d="M12 8h.01"/>',
  play: '<path d="M7 4.5v15l13-7.5-13-7.5Z" fill="currentColor" stroke="none"/>',
  pause:
    '<rect x="6.5" y="4.5" width="4" height="15" rx="1.4" fill="currentColor" stroke="none"/><rect x="13.5" y="4.5" width="4" height="15" rx="1.4" fill="currentColor" stroke="none"/>',
  next: '<path d="M5 5.5v13l9-6.5-9-6.5Z" fill="currentColor" stroke="none"/><rect x="16" y="5" width="3" height="14" rx="1.2" fill="currentColor" stroke="none"/>',
  prev: '<path d="M19 5.5v13L10 12l9-6.5Z" fill="currentColor" stroke="none"/><rect x="5" y="5" width="3" height="14" rx="1.2" fill="currentColor" stroke="none"/>',
  shuffle:
    '<path d="M17 3.5 21 7l-4 3.5"/><path d="M21 7h-4.5c-2 0-3.3 1-4.5 3"/><path d="M3 17h4.5c2 0 3.3-1 4.5-3"/><path d="M17 13.5 21 17l-4 3.5"/><path d="M21 17h-4.5c-1.4 0-2.4-.5-3.3-1.5"/><path d="M3 7h4.5c1.4 0 2.4.5 3.3 1.5"/>',
  repeat: '<path d="M4 10V9a4 4 0 0 1 4-4h12"/><path d="m17 2 3 3-3 3"/><path d="M20 14v1a4 4 0 0 1-4 4H4"/><path d="m7 22-3-3 3-3"/>',
  repeatOne:
    '<path d="M4 10V9a4 4 0 0 1 4-4h12"/><path d="m17 2 3 3-3 3"/><path d="M20 14v1a4 4 0 0 1-4 4H4"/><path d="m7 22-3-3 3-3"/><path d="M11.5 9.5 13 8.5V15" stroke-width="2"/>',
  volumeHigh:
    '<path d="M4 9.5h3.5L12 6v12L7.5 14.5H4v-5Z"/><path d="M15.5 9a4 4 0 0 1 0 6"/><path d="M18 6.5a7.5 7.5 0 0 1 0 11"/>',
  volumeMute:
    '<path d="M4 9.5h3.5L12 6v12L7.5 14.5H4v-5Z"/><path d="m16 10 4 4"/><path d="m20 10-4 4"/>',
  expand: '<path d="M9 3H3v6"/><path d="M15 21h6v-6"/><path d="M3 3l7 7"/><path d="M21 21l-7-7"/>',
  chevronDown: '<path d="m6 9.5 6 6 6-6"/>',
  chevronRight: '<path d="m9.5 6 6 6-6 6"/>',
  chevronLeft: '<path d="m14.5 6-6 6 6 6"/>',
  close: '<path d="m6 6 12 12"/><path d="m18 6-12 12"/>',
  plus: '<path d="M12 5v14"/><path d="M5 12h14"/>',
  more: '<circle cx="12" cy="5.5" r="1.4" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.4" fill="currentColor" stroke="none"/><circle cx="12" cy="18.5" r="1.4" fill="currentColor" stroke="none"/>',
  queue: '<path d="M4 6h11"/><path d="M4 11h11"/><path d="M4 16h7"/><path d="M16.5 12.5v7"/><circle cx="14.5" cy="19.5" r="2"/>',
  lyrics:
    '<path d="M4 5h16v10H9l-5 4V5Z"/><path d="M8 9h8"/><path d="M8 12h5"/>',
  trash: '<path d="M4 7h16"/><path d="M9 7V4.5h6V7"/><path d="M6 7l1 13h10l1-13"/>',
  edit: '<path d="M4 20h4L20 8l-4-4L4 16v4Z"/><path d="m14.5 5.5 4 4"/>',
  check: '<path d="m5 12.5 5 5L19 7"/>',
  refresh:
    '<path d="M20 11a8 8 0 1 0-2.3 5.7"/><path d="M20 4v7h-7"/>',
  wifiOff:
    '<path d="m3 3 18 18"/><path d="M8.5 15.5a5 5 0 0 1 7 0"/><path d="M5 12a11 11 0 0 1 3-2"/><path d="M16 10a11 11 0 0 1 3 2"/><path d="M12 19h.01"/>',
  music: '<circle cx="7" cy="17" r="3"/><circle cx="18" cy="15" r="3"/><path d="M10 17V6l11-2v11"/>',
  download2:
    '<path d="M12 4v10"/><path d="m8 10.5 4 4 4-4"/><path d="M5 18.5h14"/>',
  filter: '<path d="M4 6h16"/><path d="M7 12h10"/><path d="M10 18h4"/>',
  user: '<circle cx="12" cy="8.5" r="3.8"/><path d="M4.5 20.5a7.5 7.5 0 0 1 15 0"/>',
  shield:
    '<path d="M12 3l7.5 3v6c0 4.4-3 7.8-7.5 9-4.5-1.2-7.5-4.6-7.5-9V6L12 3Z"/><path d="m9 12 2 2 4-4"/>',
  keyboard:
    '<rect x="2.5" y="6" width="19" height="12" rx="2.5"/><path d="M6 10h.01M9.5 10h.01M13 10h.01M16.5 10h.01M6 13.5h.01M9.5 13.5h.01M13 13.5h.01M16.5 13.5h.01M8 16.5h8"/>',
  window:
    '<rect x="3" y="4" width="18" height="16" rx="2.5"/><path d="M3 9h18"/>',
  phone: '<rect x="6.5" y="2.5" width="11" height="19" rx="2.5"/><path d="M10.5 19h3"/>',
  external: '<path d="M14 4h6v6"/><path d="m20 4-8 8"/><path d="M19 14v5a1.5 1.5 0 0 1-1.5 1.5H5.5A1.5 1.5 0 0 1 4 19V6.5A1.5 1.5 0 0 1 5.5 5H10"/>',
};

export function icon(name: keyof typeof paths | string, size = 20, cls = ""): string {
  const body = paths[name] ?? paths.info;
  return `<svg viewBox="0 0 24 24" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" class="${cls}" aria-hidden="true">${body}</svg>`;
}

export const iconNames = Object.keys(paths);
