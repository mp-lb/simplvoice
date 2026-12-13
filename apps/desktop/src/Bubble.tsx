// The recording bubble on macOS (see src-tauri/src/platform/macos/bubble.rs):
// a level meter and a stop button while recording, then how it went. GNOME
// draws its own in the shell. Looks like GNOME's: a dark pill, whatever the
// desktop's style.

import { CheckIcon, MicrophoneSlashIcon, WarningIcon } from "@phosphor-icons/react";
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState, type ReactNode } from "react";
import { on } from "./api";

export type BubbleView =
  | { kind: "recording" }
  | { kind: "transcribing" }
  | { kind: "outcome"; outcome: string };

const BARS = 32;
const FLOOR_DB = -60;

const OUTCOMES: Record<string, { text: string; badge: string; icon: ReactNode }> = {
  ok: { text: "Copied to clipboard", badge: "bg-[#30d158]", icon: <CheckIcon weight="bold" /> },
  no_speech: {
    text: "No speech detected",
    badge: "bg-white/20",
    icon: <MicrophoneSlashIcon weight="bold" />,
  },
  error: { text: "Couldn't transcribe", badge: "bg-[#ff9f0a]", icon: <WarningIcon weight="bold" /> },
  output_failed: {
    text: "Couldn't deliver text",
    badge: "bg-[#ff9f0a]",
    icon: <WarningIcon weight="bold" />,
  },
};

export function Bubble({ initial }: { initial: BubbleView }) {
  const [view, setView] = useState(initial);
  const [levels, setLevels] = useState<number[]>(() => Array(BARS).fill(0));

  useEffect(() => {
    const stops = [
      on<BubbleView>("bubble", (next) => {
        if (next.kind === "recording") setLevels(Array(BARS).fill(0));
        setView(next);
      }),
      on<number>("bubble-level", (db) =>
        setLevels((bars) => [...bars.slice(1), Math.min(1, Math.max(0, (db - FLOOR_DB) / -FLOOR_DB))]),
      ),
    ];
    return () => stops.forEach((stop) => stop());
  }, []);

  return (
    <div className="flex h-screen items-center justify-center select-none">
      <div className="flex h-[42px] w-[216px] items-center rounded-full border border-white/10 bg-[rgba(24,24,27,0.94)] text-white shadow-[0_6px_18px_rgba(0,0,0,0.35)]">
        {view.kind === "recording" ? (
          <Recording levels={levels} />
        ) : view.kind === "transcribing" ? (
          <p className="w-full animate-pulse text-center text-[13px] font-medium">Transcribing</p>
        ) : (
          <Outcome outcome={view.outcome} />
        )}
      </div>
    </div>
  );
}

function Recording({ levels }: { levels: number[] }) {
  return (
    <div className="flex w-full items-center gap-3 py-1.5 pr-1.5 pl-3.5">
      <span className="size-2 shrink-0 rounded-full bg-[#ff453a]" />
      <div className="flex h-[26px] flex-1 items-center gap-px">
        {levels.map((level, i) => (
          <span
            key={i}
            className="flex-1 rounded-full bg-white/85"
            style={{ height: `${Math.max(2, level * 26)}px` }}
          />
        ))}
      </div>
      <button
        aria-label="Stop and transcribe"
        className="flex size-[30px] shrink-0 items-center justify-center rounded-full bg-white/15 hover:bg-[rgba(255,69,58,0.85)]"
        onClick={() => void invoke("dictation", { action: "stop" })}
      >
        <span className="size-2.5 rounded-[2px] bg-white" />
      </button>
    </div>
  );
}

function Outcome({ outcome }: { outcome: string }) {
  const shown = OUTCOMES[outcome] ?? OUTCOMES.error;
  return (
    <div className="flex w-full items-center justify-center gap-2 text-[13px] font-medium">
      <span
        className={`flex size-[18px] items-center justify-center rounded-full text-[12px] ${shown.badge}`}
      >
        {shown.icon}
      </span>
      {shown.text}
    </div>
  );
}
