// The window: History (the default), Dictionary and Settings. It starts from
// a snapshot of the controller and keeps up with the events it sends.

import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import {
  api,
  message,
  on,
  type DictionaryEntry,
  type History,
  type Snapshot,
  type Status,
} from "./api";
import { DictionaryPage } from "./pages/Dictionary";
import { HistoryPage } from "./pages/History";
import { SettingsPage } from "./pages/Settings";
import { UpdateRow } from "./updates";

export function App() {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [tab, setTab] = useState("history");

  useEffect(() => {
    const stops = [
      on<Status>("status", (status) => setSnapshot((s) => s && { ...s, status })),
      on<History>("history", (history) => setSnapshot((s) => s && { ...s, history })),
      on<DictionaryEntry[]>("dictionary", (dictionary) =>
        setSnapshot((s) => s && { ...s, dictionary }),
      ),
      on<string>("error", (error) => toast.error(error)),
    ];
    api
      .snapshot()
      .then((s) => {
        setSnapshot(s);
        // Without a model there's nothing to dictate with, so start in Settings.
        if (!s.status.has_model) setTab("settings");
      })
      .catch((e) => toast.error(message(e)));
    return () => stops.forEach((stop) => stop());
  }, []);

  if (!snapshot) return null;
  return (
    <Tabs value={tab} onValueChange={setTab} className="flex h-full flex-col gap-0">
      <div className="border-b">
        <div className="mx-auto flex max-w-3xl items-center gap-3 px-4 py-2">
          <TabsList>
            <TabsTrigger value="history">History</TabsTrigger>
            <TabsTrigger value="dictionary">Dictionary</TabsTrigger>
            <TabsTrigger value="settings">Settings</TabsTrigger>
          </TabsList>
          <span className="ml-auto text-xs text-muted-foreground">{snapshot.status.text}</span>
        </div>
        <div className="mx-auto max-w-3xl px-4">
          <UpdateRow busy={snapshot.status.state !== "idle"} />
        </div>
      </div>
      <div className="flex-1 overflow-y-auto">
        <div className="mx-auto flex max-w-3xl flex-col gap-6 p-4">
          <TabsContent value="history" className="flex flex-col gap-6">
            <HistoryPage history={snapshot.history} config={snapshot.status.config} />
          </TabsContent>
          <TabsContent value="dictionary" className="flex flex-col gap-6">
            <DictionaryPage entries={snapshot.dictionary} />
          </TabsContent>
          <TabsContent value="settings" className="flex flex-col gap-6">
            <SettingsPage status={snapshot.status} />
          </TabsContent>
        </div>
      </div>
    </Tabs>
  );
}
