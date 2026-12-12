// The window: History (the default), Dictionary and Settings. It starts from
// a snapshot of the controller and keeps up with the events it sends.

import { useEffect, useState } from "react";
import { api, message, on, type DictionaryEntry, type History, type Snapshot, type Status } from "./api";
import { Icon, type IconName } from "./icons";
import { DictionaryPage } from "./pages/Dictionary";
import { HistoryPage } from "./pages/History";
import { SettingsPage } from "./pages/Settings";
import { Overlays, useToast } from "./widgets";

type Tab = "history" | "dictionary" | "settings";

const TABS: [Tab, string, IconName][] = [
  ["history", "History", "history"],
  ["dictionary", "Dictionary", "dictionary"],
  ["settings", "Settings", "settings"],
];

export function App() {
  return (
    <Overlays>
      <Window />
    </Overlays>
  );
}

function Window() {
  const toast = useToast();
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [tab, setTab] = useState<Tab>("history");

  useEffect(() => {
    const stops = [
      on<Status>("status", (status) => setSnapshot((s) => s && { ...s, status })),
      on<History>("history", (history) => setSnapshot((s) => s && { ...s, history })),
      on<DictionaryEntry[]>("dictionary", (dictionary) =>
        setSnapshot((s) => s && { ...s, dictionary }),
      ),
      on<string>("error", toast),
    ];
    api
      .snapshot()
      .then((s) => {
        setSnapshot(s);
        // Without a model there's nothing to dictate with, so start in Settings.
        if (!s.status.has_model) setTab("settings");
      })
      .catch((e) => toast(message(e)));
    return () => stops.forEach((stop) => stop());
  }, [toast]);

  if (!snapshot) return null;
  return (
    <div className="window">
      <nav className="switcher" aria-label="Pages">
        {TABS.map(([id, label, icon]) => (
          <button
            key={id}
            type="button"
            aria-current={tab === id ? "page" : undefined}
            onClick={() => setTab(id)}
          >
            <Icon name={icon} />
            {label}
          </button>
        ))}
      </nav>
      {/* While the Tauri rebuild is on trial, so it's never mistaken for the GTK app. */}
      <div className="build-banner">New version, built with Tauri</div>
      <main>
        {tab === "history" && <HistoryPage history={snapshot.history} config={snapshot.status.config} />}
        {tab === "dictionary" && <DictionaryPage entries={snapshot.dictionary} />}
        {tab === "settings" && <SettingsPage status={snapshot.status} />}
      </main>
    </div>
  );
}
