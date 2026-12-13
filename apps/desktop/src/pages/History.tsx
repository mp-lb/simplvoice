// Past dictations, newest first, grouped by day: each one's text, or its
// recording to transcribe again if it wasn't transcribed.

import { ArrowClockwiseIcon, CopyIcon, DotsThreeVerticalIcon, TrashIcon } from "@phosphor-icons/react";
import { save } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Confirm, IconButton, Row, Section } from "@/components/layout";
import { Alert, AlertAction, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Spinner } from "@/components/ui/spinner";
import { api, formatSize, message, type Config, type History, type HistoryEntry } from "../api";

/** Recordings over this many bytes get a warning: about 40 hours. */
const SPACE_WARNING = 5_000_000_000;

export function HistoryPage({ history, config }: { history: History; config: Config }) {
  const twelveHour = useTwelveHourClock();
  const [confirming, setConfirming] = useState<"free" | "clear" | null>(null);
  const { enabled, entries, recordings_size: size } = history;
  const turnOn = () => void api.setConfig({ ...config, history: true });
  const freeUpSpace = () => setConfirming("free");

  return (
    <>
      {!enabled && entries.length > 0 && (
        <Alert>
          <AlertDescription>History is off. New dictations aren't saved.</AlertDescription>
          <AlertAction>
            <Button size="sm" onClick={turnOn}>
              Turn on
            </Button>
          </AlertAction>
        </Alert>
      )}
      {size > SPACE_WARNING && (
        <Alert>
          <AlertDescription>
            Recordings are using {formatSize(size)}. Free up space by deleting old ones.
          </AlertDescription>
          <AlertAction>
            <Button size="sm" onClick={freeUpSpace}>
              Free up space
            </Button>
          </AlertAction>
        </Alert>
      )}
      {entries.length === 0 ? (
        <div className="flex flex-col items-center gap-3 py-24 text-center">
          <h1 className="text-sm font-semibold">{enabled ? "No dictations yet" : "History is off"}</h1>
          <p className="max-w-sm text-xs text-muted-foreground">
            {enabled
              ? "Press your shortcut, speak, and press it again. What you say shows up here."
              : "Turn it on to keep what you dictate on this computer."}
          </p>
          {!enabled && <Button onClick={turnOn}>Turn on history</Button>}
        </div>
      ) : (
        <>
          <Section>
            <Row
              title="Recordings"
              subtitle={size > 0 ? formatSize(size) : "None kept"}
              actions={
                <>
                  {size > 0 && (
                    <Button variant="outline" size="sm" onClick={freeUpSpace}>
                      Free up space
                    </Button>
                  )}
                  <Button variant="outline" size="sm" onClick={() => setConfirming("clear")}>
                    Clear history
                  </Button>
                </>
              }
            />
          </Section>
          {byDay(entries).map(([day, dayEntries]) => (
            <Section key={day} title={day}>
              {dayEntries.map((entry) => (
                <EntryRow
                  key={entry.at_ms}
                  entry={entry}
                  transcribing={history.transcribing === entry.at_ms}
                  twelveHour={twelveHour}
                />
              ))}
            </Section>
          ))}
        </>
      )}
      <Confirm
        open={confirming === "free"}
        onOpenChange={(open) => !open && setConfirming(null)}
        title="Delete recordings?"
        description="Dictations keep their text, but can't be transcribed again or saved as audio. Recordings that weren't transcribed are kept."
        actions={[
          [
            "Older than a month",
            () => {
              const monthAgo = new Date();
              monthAgo.setMonth(monthAgo.getMonth() - 1);
              void api.freeUpSpace(monthAgo.getTime());
            },
          ],
          ["All", () => void api.freeUpSpace(Number.MAX_SAFE_INTEGER)],
        ]}
      />
      <Confirm
        open={confirming === "clear"}
        onOpenChange={(open) => !open && setConfirming(null)}
        title="Clear history?"
        description="This deletes every dictation saved on this computer."
        actions={[["Clear", () => void api.clearHistory()]]}
      />
    </>
  );
}

function EntryRow(props: { entry: HistoryEntry; transcribing: boolean; twelveHour: boolean }) {
  const { entry, transcribing } = props;
  const at = new Date(entry.at_ms);
  const hasText = entry.text !== undefined;
  const subtitle = transcribing
    ? "Transcribing…"
    : hasText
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
    api.exportRecording(entry.at_ms, path).then(
      () => toast("Saved the recording"),
      (e) => toast.error(message(e)),
    );
  };

  let action = null;
  if (transcribing) {
    action = <Spinner className="mx-2" />;
  } else if (hasText) {
    const text = entry.text!;
    action = (
      <IconButton
        label="Copy"
        onClick={() => api.copyText(text).then(() => toast("Copied"), (e) => toast.error(message(e)))}
      >
        <CopyIcon />
      </IconButton>
    );
  } else if (entry.has_recording) {
    action = (
      <IconButton label="Transcribe" onClick={retranscribe}>
        <ArrowClockwiseIcon />
      </IconButton>
    );
  }

  return (
    <Row
      title={<span className="text-xs text-muted-foreground">{formatTime(at, props.twelveHour)}</span>}
      subtitle={<span className="text-sm">{subtitle}</span>}
      selectable={hasText && !transcribing}
      actions={
        <>
          {action}
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button variant="ghost" size="icon-sm" aria-label="More">
                <DotsThreeVerticalIcon />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuItem disabled={!entry.has_recording || transcribing} onSelect={retranscribe}>
                <ArrowClockwiseIcon />
                {hasText ? "Transcribe again" : "Transcribe"}
              </DropdownMenuItem>
              <DropdownMenuItem disabled={!entry.has_recording} onSelect={saveRecording}>
                Save recording…
              </DropdownMenuItem>
              <DropdownMenuItem
                variant="destructive"
                onSelect={() => void api.deleteHistoryEntry(entry.at_ms)}
              >
                <TrashIcon />
                Delete
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </>
      }
    />
  );
}

/** Follows the desktop's clock setting, or the locale's where the desktop
 * doesn't say (macOS keeps it in the locale). */
function useTwelveHourClock() {
  const [twelveHour, setTwelveHour] = useState(false);
  useEffect(
    () =>
      void api.twelveHourClock().then((desktop) => {
        const hourCycle = new Intl.DateTimeFormat(undefined, { hour: "numeric" }).resolvedOptions()
          .hourCycle;
        setTwelveHour(desktop ?? (hourCycle === "h11" || hourCycle === "h12"));
      }),
    [],
  );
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
