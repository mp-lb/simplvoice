// Symbolic icons in the style of GNOME's, drawn in the current text colour.

const paths = {
  copy: "M5 1h7a2 2 0 0 1 2 2v7h-2V3H5zM2 5a1 1 0 0 1 1-1h7a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1zm2 1v7h5V6z",
  refresh:
    "M8 2a6 6 0 0 1 5.2 3H11v2h5V2h-2v1.4A8 8 0 0 0 0 8h2a6 6 0 0 1 6-6m6 6a6 6 0 0 1-11.2 3H5V9H0v5h2v-1.4A8 8 0 0 0 16 8z",
  more: "M8 1.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3m0 5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3m0 5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3",
  trash: "M6 1h4l1 1h3v2H2V2h3zM3 5h10l-1 10H4zm3 2v6h1V7zm3 0v6h1V7z",
  add: "M7 2h2v5h5v2H9v5H7V9H2V7h5z",
  clear: "M3.5 2 8 6.5 12.5 2 14 3.5 9.5 8l4.5 4.5-1.5 1.5L8 9.5 3.5 14 2 12.5 6.5 8 2 3.5z",
  warning: "M8 1 15.5 14h-15zm-1 4v5h2V5zm0 6v2h2v-2z",
  mic: "M8 1a2.5 2.5 0 0 1 2.5 2.5v4a2.5 2.5 0 0 1-5 0v-4A2.5 2.5 0 0 1 8 1M3 7h1.5a3.5 3.5 0 0 0 7 0H13a5 5 0 0 1-4 4.9V14h2v1.5H5V14h2v-2.1A5 5 0 0 1 3 7",
  server: "M2 2h12v5H2zm2 2v1h2V4zm-2 5h12v5H2zm2 2v1h2v-1z",
  history: "M8 1a7 7 0 1 1-7 7h2a5 5 0 1 0 1.5-3.5L6 6H1V1l1.5 1.5A7 7 0 0 1 8 1m-1 3h2v3.6l2.7 1.6-1 1.7L7 8.7z",
  dictionary: "M3 1h9a1 1 0 0 1 1 1v10H4a1 1 0 0 0 0 2h9v1H4a3 3 0 0 1-3-3V3a2 2 0 0 1 2-2m2 3v2h6V4z",
  settings:
    "M7 1h2l.4 2a5 5 0 0 1 1.3.6l1.7-1.1 1.4 1.4-1.1 1.7q.4.6.6 1.3l2 .4v2l-2 .4a5 5 0 0 1-.6 1.3l1.1 1.7-1.4 1.4-1.7-1.1a5 5 0 0 1-1.3.6L9 15H7l-.4-2a5 5 0 0 1-1.3-.6l-1.7 1.1-1.4-1.4 1.1-1.7a5 5 0 0 1-.6-1.3L1 9V7l2-.4q.2-.7.6-1.3L2.5 3.6 3.9 2.2l1.7 1.1A5 5 0 0 1 6.6 3zm1 4.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5",
} as const;

export type IconName = keyof typeof paths;

export function Icon({ name }: { name: IconName }) {
  return (
    <svg className="icon" viewBox="0 0 16 16" aria-hidden="true">
      <path d={paths[name]} fill="currentColor" fillRule="evenodd" />
    </svg>
  );
}
