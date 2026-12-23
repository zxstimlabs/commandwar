// One die per command. The current metal colour and light are supplied by the dock.
const dies: Record<string, string> = {
  reports: '<path d="M2 16Q16-3 30 16Q16 35 2 16Z"/><circle cx="16" cy="16" r="6"/><circle cx="16" cy="16" r="2" fill="currentColor"/>',
  troops: '<path d="M16 2 28 6v10q0 8-12 14Q4 24 4 16V6z M16 6v20 M7 10l6 4m6 0 6-4M7 16l6 4m6 0 6-4"/>',
  commands: '<path d="M7 29V4m0 2Q13 1 21 6l8-2-5 7 4 6q-7 3-13-1t-8 0M3 29h8"/><circle cx="7" cy="3" r="1.5"/>',
  brief: '<path d="M8 4h18a3 3 0 0 1 3 3v3h-6M5 22V7a3 3 0 0 1 6 0v15m0-12h12v15a3 3 0 0 0 6 0v-3H11a4 4 0 0 1-8 0h8m-4 6h19M14 14h6m-6 4h4"/>',
  log: '<path d="M3 6h26v20H3zM3 7l13 12L29 7M3 26l10-10m6 0 10 10"/><circle cx="16" cy="17" r="3" fill="currentColor"/>',
  help: '<circle cx="16" cy="16" r="13"/><path d="M11 12a5 5 0 1 1 8 4q-3 2-3 4m0 4v.5"/>',
  original: '<path d="M3 9h6v4H3zm10 0h6v4h-6zm10 0h6v4h-6zM3 20h6v4H3zm10 0h6v4h-6zm10 0h6v4h-6z"/><path d="M11 4v24M21 4v24" stroke-dasharray="1 3"/>',
  compact: '<path d="M2 12l4 4-4 4m28-8-4 4 4 4M9 7h14v4H9zm0 7h14v4H9zm0 7h14v4H9z"/>',
  lift: '<path d="M4 21v6h24v-6M16 22V5m-8 8 8-8 8 8"/>',
  muster: '<path d="M4 7h24v19H4z" stroke-dasharray="4 4"/><path d="M9 12h5v9H9zm9 0h5v9h-5z" fill="currentColor"/>',
  general: '<path d="M16 4 19 12l8 1-6 5 2 8-7-4-7 4 2-8-6-5 8-1z" fill="currentColor"/><path d="M3 8Q-2 24 13 29M29 8q5 16-10 21M2 13l3 5m25-5-3 5"/>',
  march: '<path d="M4 24 19 9l-2-6 12 0 0 12-6-2L8 28z" fill="currentColor"/><path d="M4 15 12 7m5 21 8-8"/>',
  attack: '<path d="M4 3l6 2 16 19-2 2L5 10zM18 26l9-9M22 25l6 4M28 3l-6 2-5 6 4 4 6-5zM11 17l-6 7 3 2 6-7M5 17l9 9M4 29l6-5"/>',
  drill: '<path d="M7 28V3m0 2h19l-5 6 5 6H7m8 6h12m-5-4 5 4-5 4"/><circle cx="7" cy="3" r="1.5"/>',
  hold: '<path d="M16 2 28 6v9q0 8-12 15Q4 23 4 15V6zM16 6v19M8 10h16M8 15h16M10 20h12"/>',
  left: '<path d="M26 26v-6q0-10-10-10h-4V4L2 13l10 8v-6h4q6 0 6 6v5z" fill="currentColor"/>',
  form: '<path d="M3 8h7v5H3zm10 0h6v5h-6zm9 0h7v5h-7zM4 23h24M9 18l-5 5 5 5m14-10 5 5-5 5"/>',
  advance: '<path d="M5 6 16 16 5 26l7 0 11-10L12 6z" fill="currentColor"/><path d="M18 6l11 10-11 10"/>',
  "clear-order": '<path d="M7 7l18 18M25 7 7 25"/><circle cx="16" cy="16" r="13"/>',
};
dies.right = '<g transform="translate(32 0) scale(-1 1)">' + dies.left + '</g>';
dies.recall = '<g transform="translate(32 0) scale(-1 1)">' + dies.advance + '</g>';

export function insignia(id: string) {
  return `<svg aria-hidden="true" viewBox="0 0 32 32" fill="none" stroke="currentColor" stroke-width="1.8"
    stroke-linecap="round" stroke-linejoin="round">${dies[id] ?? dies.commands}</svg>`;
}
