// Past dictations, newest first, grouped by day: each one's text, or its
// recording to transcribe again if it wasn't transcribed.

import { save } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { api, formatSize, message, type Config, type History, type HistoryEntry } from "../api";
import { Banner, Button, Dialog, Group, MenuButton, Row, Spinner, useDialog, useToast } from "../widgets";

/** Recordings over this many bytes get a warning: about 40 hours. */
const SPACE_WARNING = 5_000_000_000;

export function HistoryPage({ history, config }: { history: History; config: Config }) {
  const toast = useToast();
  const dialog = useDialog();
  const twelveHour = useTwelveHourClock();
  const { enabled, entries, recordings_size: size } = history;
  const turnOn = () => void api.setConfig({ ...config, history: true });

  const confirmFreeUpSpace = () =>
    dialog(
      <Dialog
        heading="Delete recordings?"
        body="Dictations keep their text, but can't be transcribed again or saved as audio. Recordings that weren't transcribed are kept."
        responses={[
          { id: "cancel", label: "Cancel" },
          { id: "old", label: "Older than a month", kind: "destructive" },
          { id: "all", label: "All", kind: "destructive" },
        ]}
        defaultResponse="cancel"
        onResponse={(response) => {
          dialog(null);
          if (response === "old") {
            const monthAgo = new Date();
            monthAgo.setMonth(monthAgo.getMonth() - 1);
            void api.freeUpSpace(monthAgo.getTime());
          } else if (response === "all") {
            void api.freeUpSpace(Number.MAX_SAFE_INTEGER);
          }
        }}
      />,
    );

  const confirmClear = () =>
    dialog(
      <Dialog
        heading="Clear history?"
        body="This deletes every dictation saved on this computer."
        responses={[
          { id: "cancel", label: "Cancel" },
          { id: "clear", label: "Clear", kind: "destructive" },
        ]}
        defaultResponse="cancel"
        onResponse={(response) => {
          dialog(null);
          if (response === "clear") void api.clearHistory();
        }}
      />,
    );

  return (
    <>
      {!enabled && entries.length > 0 && (
        <Banner title="History is off. New dictations aren't saved." button="Turn on" onClick={turnOn} />
      )}
      {size > SPACE_WARNING && (
        <Banner
          title={`Recordings are using ${formatSize(size)}. Free up space by deleting old ones.`}
          button="Free up space"
          onClick={confirmFreeUpSpace}
        />
      )}
      {entries.length === 0 ? (
        <div className="status-page">
          <h1>{enabled ? "No dictations yet" : "History is off"}</h1>
          <p>
            {enabled
              ? "Press your shortcut, speak, and press it again. What you say shows up here."
              : "Turn it on to keep what you dictate on this computer."}
          </p>
          {!enabled && (
            <Button kind="pill" onClick={turnOn}>
              Turn on history
            </Button>
          )}
        </div>
      ) : (
        <div className="page">
          <Group>
            {size > 0 && (
              <Row
                property
                title="Recordings"
                subtitle={formatSize(size)}
                suffix={<Button onClick={confirmFreeUpSpace}>Free up space</Button>}
              />
            )}
            <Row
              title="Clear history"
              subtitle="Delete every dictation"
              suffix={<Button icon="trash" tooltip="Clear history" flat onClick={confirmClear} />}
            />
          </Group>
          {byDay(entries).map(([day, dayEntries]) => (
            <Group key={day} title={day}>
              {dayEntries.map((entry) => (
                <EntryRow
                  key={entry.at_ms}
                  entry={entry}
                  transcribing={history.transcribing === entry.at_ms}
                  twelveHour={twelveHour}
                  onCopied={() => toast("Copied")}
                  onError={(e) => toast(message(e))}
                />
              ))}
            </Group>
          ))}
        </div>
      )}
    </>
  );
}

function EntryRow(props: {
  entry: HistoryEntry;
  transcribing: boolean;
  twelveHour: boolean;
  onCopied: () => void;
  onError: (e: unknown) => void;
}) {
  const { entry, transcribing } = props;
  const toast = useToast();
  const at = new Date(entry.at_ms);
  const subtitle = transcribing
    ? "Transcribing…"
    : entry.text !== undefined
      ? entry.text
      : entry.error !== undefined
        ? `Couldn't transcribe: ${entry.error}`
        : "Not transcribed";
  const retranscribe = () => void api.retranscribe(entry.at_ms);

  const saveRecording = async () => {
    const path = await save({
      title: "Save recording",
      defaultPath: `simplvoice ${fileTime(at)}.wav`,
      filters: [{ name: "WAV audio", extensions: ["wav"] }],
    });
    if (!path) return;
    try {
      await api.exportRecording(entry.at_ms, path);
      toast("Saved the recording");
    } catch (e) {
      props.onError(e);
    }
  };

  let action = null;
  if (transcribing) {
    action = <Spinner />;
  } else if (entry.text !== undefined) {
    const text = entry.text;
    action = (
      <Button
        flat
        icon="copy"
        tooltip="Copy"
        onClick={() => api.copyText(text).then(props.onCopied, props.onError)}
      />
    );
  } else if (entry.has_recording) {
    action = <Button flat icon="refresh" tooltip="Transcribe" onClick={retranscribe} />;
  }

  return (
    <Row
      property
      selectable={entry.text !== undefined && !transcribing}
      title={formatTime(at, props.twelveHour)}
      subtitle={subtitle}
      suffix={
        <>
          {action}
          <MenuButton
            icon="more"
            tooltip="More"
            items={[
              {
                label: entry.text !== undefined ? "Transcribe again" : "Transcribe",
                disabled: !entry.has_recording || transcribing,
                onSelect: retranscribe,
              },
              { label: "Save recording…", disabled: !entry.has_recording, onSelect: saveRecording },
              { label: "Delete", onSelect: () => void api.deleteHistoryEntry(entry.at_ms) },
            ]}
          />
        </>
      }
    />
  );
}

/** Follows the desktop's clock setting. */
function useTwelveHourClock() {
  const [twelveHour, setTwelveHour] = useState(false);
  useEffect(() => void api.twelveHourClock().then(setTwelveHour), []);
  return twelveHour;
}

/** Entries grouped under "Today", "Yesterday", "Monday 8 December", or with
 * the year if it isn't this year. */
function byDay(entries: HistoryEntry[]): [string, HistoryEntry[]][] {
  const groups: [string, HistoryEntry[]][] = [];
  for (const entry of entries) {
    const label = dayLabel(new Date(entry.at_ms));
    const last = groups[groups.length - 1];
    if (last && last[0] === label) last[1].push(entry);
    else groups.push([label, [entry]]);
  }
  return groups;
}

function dayLabel(at: Date): string {
  const now = new Date();
  const sameDay = (a: Date, b: Date) => a.toDateString() === b.toDateString();
  if (sameDay(at, now)) return "Today";
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (sameDay(at, yesterday)) return "Yesterday";
  const weekday = at.toLocaleDateString(undefined, { weekday: "long" });
  const month = at.toLocaleDateString(undefined, { month: "long" });
  return at.getFullYear() === now.getFullYear()
    ? `${weekday} ${at.getDate()} ${month}`
    : `${at.getDate()} ${month} ${at.getFullYear()}`;
}

function formatTime(at: Date, twelveHour: boolean): string {
  const minutes = String(at.getMinutes()).padStart(2, "0");
  if (!twelveHour) return `${String(at.getHours()).padStart(2, "0")}:${minutes}`;
  const hours = at.getHours() % 12 || 12;
  return `${hours}:${minutes} ${at.getHours() < 12 ? "AM" : "PM"}`;
}

/** "2026-12-13 09.41.05", for file names. */
function fileTime(at: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return (
    `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())} ` +
    `${pad(at.getHours())}.${pad(at.getMinutes())}.${pad(at.getSeconds())}`
  );
}
