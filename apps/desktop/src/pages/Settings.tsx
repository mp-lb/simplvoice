// Checks it's running, picks a model (local or cloud), sets up cleanup and
// cloud keys, the shortcut, history, the recording bubble and starting at
// login.

import { CaretDownIcon, TrashIcon, WarningIcon, XIcon } from "@phosphor-icons/react";
import { useEffect, useState, type ReactNode } from "react";
import { toast } from "sonner";
import { Appearance } from "@/components/Appearance";
import { IconButton, Row, Section } from "@/components/layout";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Progress } from "@/components/ui/progress";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";
import {
  api,
  ENDPOINT,
  formatSize,
  message,
  OPENROUTER,
  type BubbleInfo,
  type Config,
  type ShortcutInfo,
  type Status,
} from "../api";

type Update = (change: (c: Config) => void) => void;

/** Where API keys are kept on this desktop (see src-tauri/src/platform). */
const KEYRING = navigator.userAgent.includes("Mac") ? "your Keychain" : "GNOME Keyring";

export function SettingsPage({ status }: { status: Status }) {
  const { config } = status;
  const update: Update = (change) => {
    const next = structuredClone(config);
    change(next);
    void api.setConfig(next);
  };
  return (
    <>
      <Section title="Status" description="simplvoice keeps running after you close this window.">
        <Row
          title="simplvoice is running"
          subtitle={status.text}
          actions={
            <Button variant="outline" size="sm" onClick={() => void api.quit()}>
              Quit
            </Button>
          }
        />
      </Section>
      <Models status={status} />
      <Cleanup status={status} update={update} />
      <Cloud status={status} update={update} />
      <Shortcut />
      <Section title="History">
        <SwitchRow
          id="history"
          title="Keep history"
          subtitle="Saves what you dictate on this computer, so you can copy it again later."
          checked={config.history}
          onChange={(on) => update((c) => (c.history = on))}
        />
      </Section>
      <Appearance />
      <Bubble />
      <Startup />
    </>
  );
}

function SwitchRow(props: {
  id: string;
  title: string;
  subtitle?: ReactNode;
  checked: boolean;
  disabled?: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <Row
      htmlFor={props.id}
      title={props.title}
      subtitle={props.subtitle}
      muted={props.disabled}
      actions={
        <Switch
          id={props.id}
          checked={props.checked}
          disabled={props.disabled}
          onCheckedChange={props.onChange}
        />
      }
    />
  );
}

/** A text setting that saves when applied (Enter or the Apply button). */
function Field(props: {
  label: string;
  value: string;
  password?: boolean;
  placeholder?: string;
  onApply: (value: string) => void;
}) {
  const [text, setText] = useState(props.value);
  useEffect(() => setText(props.value), [props.value]);
  const edited = text !== props.value;
  const apply = () => edited && props.onApply(text.trim());
  return (
    <div className="flex flex-col gap-1.5 px-3 py-2">
      <label className="text-xs text-muted-foreground">{props.label}</label>
      <div className="flex gap-2">
        <Input
          type={props.password ? "password" : "text"}
          value={text}
          placeholder={props.placeholder}
          spellCheck={false}
          aria-label={props.label}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && apply()}
        />
        {edited && <Button onClick={apply}>Apply</Button>}
      </div>
    </div>
  );
}

function Models({ status }: { status: Status }) {
  const { config, keys } = status;
  const setUp = "Set it up under Cloud services below.";
  const endpointReady = config.endpoint.url.trim() !== "" && config.endpoint.model.trim() !== "";
  const host = config.endpoint.url.split("://").pop()?.split("/")[0] ?? "";
  const choose = (id: string) => void api.setConfig({ ...config, model: id });

  const option = (id: string, ready: boolean, title: string, subtitle: string, actions?: ReactNode) => (
    <Row
      key={id}
      htmlFor={`model-${id}`}
      prefix={<RadioGroupItem id={`model-${id}`} value={id} disabled={!ready} />}
      title={title}
      subtitle={subtitle}
      muted={!ready}
      actions={actions}
    />
  );

  return (
    <Section title="Model" description="Models run on this computer. Nothing you say leaves it.">
      <RadioGroup value={config.model} onValueChange={choose} className="gap-0 divide-y">
        {status.models.map((model) =>
          option(
            model.id,
            model.downloaded,
            model.name,
            `${model.summary} ${formatSize(model.size)}`,
            model.progress !== null ? (
              <div className="flex w-28 items-center gap-2 text-xs text-muted-foreground">
                <Progress value={model.progress * 100} />
                {Math.round(model.progress * 100)}%
              </div>
            ) : model.downloaded ? (
              <IconButton label="Delete" onClick={() => void api.deleteModel(model.id)}>
                <TrashIcon />
              </IconButton>
            ) : (
              <Button variant="outline" size="sm" onClick={() => void api.downloadModel(model.id)}>
                Download
              </Button>
            ),
          ),
        )}
        {option(
          OPENROUTER,
          keys[OPENROUTER],
          "OpenRouter (cloud)",
          keys[OPENROUTER]
            ? `${config.openrouter.speech_model ?? config.openrouter.transcription_model}. Sends your audio to OpenRouter.`
            : `Dedicated speech models or audio chat models like Gemini. ${setUp}`,
        )}
        {option(
          ENDPOINT,
          endpointReady,
          "Speech-to-text API (cloud)",
          endpointReady
            ? `${config.endpoint.model} at ${host}. Sends your audio there.`
            : `Any OpenAI-compatible API, such as Groq. ${setUp}`,
        )}
      </RadioGroup>
    </Section>
  );
}

const cleanupLevels = [
  ["strict", "Strict", "Fix misheard words, punctuation and capitals. Keep your wording."],
  ["intent", "Correct obvious slips", "Also fix a slip of the tongue or a spoken acronym when the meaning is clear. Keep your phrasing."],
  ["clarity", "Rewrite for clarity", "Allow rephrasing and reordering while keeping every detail and your tone."],
] as const;

function Cleanup({ status, update }: { status: Status; update: Update }) {
  const [editing, setEditing] = useState(false);
  const { config } = status;
  const hasKey = status.keys[OPENROUTER];
  const instructions = config.cleanup.instructions.trim();
  return (
    <Section
      title="Cleanup"
      description="An LLM on OpenRouter fixes what the model got wrong, using your dictionary. It sends the text to OpenRouter and adds a second or so."
    >
      <SwitchRow
        id="cleanup"
        title="Clean up with an LLM"
        subtitle={hasKey ? undefined : "Add an OpenRouter API key under Cloud services below."}
        checked={config.cleanup.enabled}
        disabled={!hasKey}
        onChange={(on) => update((c) => (c.cleanup.enabled = on))}
      />
      <RadioGroup
        aria-label="Cleanup level"
        value={config.cleanup.level}
        onValueChange={(value) => {
          const level = cleanupLevels.find(([id]) => id === value)?.[0];
          if (level) update((c) => (c.cleanup.level = level));
        }}
        className="gap-0 divide-y"
      >
        {cleanupLevels.map(([level, title, subtitle]) => (
          <Row
            key={level}
            htmlFor={`cleanup-${level}`}
            prefix={<RadioGroupItem id={`cleanup-${level}`} value={level} />}
            title={title}
            subtitle={subtitle}
          />
        ))}
      </RadioGroup>
      <Field
        label="Model"
        value={config.openrouter.cleanup_model}
        onApply={(value) => update((c) => (c.openrouter.cleanup_model = value))}
      />
      <Row
        title="Your instructions"
        subtitle={<span className="line-clamp-1">{instructions || "None"}</span>}
        actions={
          <Button variant="outline" size="sm" onClick={() => setEditing(true)}>
            Edit
          </Button>
        }
      />
      <Dialog open={editing} onOpenChange={setEditing}>
        {editing && (
          <InstructionsDialog
            value={config.cleanup.instructions}
            close={(value) => {
              setEditing(false);
              if (value !== null) update((c) => (c.cleanup.instructions = value.trim()));
            }}
          />
        )}
      </Dialog>
    </Section>
  );
}

function InstructionsDialog(props: { value: string; close: (value: string | null) => void }) {
  const [text, setText] = useState(props.value);
  return (
    <DialogContent>
      <DialogHeader>
        <DialogTitle>Your instructions</DialogTitle>
        <DialogDescription>
          Add preferences that fit your cleanup level, such as “Use British spelling” or “No em dashes”.
        </DialogDescription>
      </DialogHeader>
      <Textarea autoFocus className="min-h-48" value={text} onChange={(e) => setText(e.target.value)} />
      <DialogFooter>
        <Button variant="outline" onClick={() => props.close(null)}>
          Cancel
        </Button>
        <Button onClick={() => props.close(text)}>Save</Button>
      </DialogFooter>
    </DialogContent>
  );
}

const speechModels = new Map([
  ["openai/gpt-transcribe", "OpenAI GPT Transcribe"],
  ["elevenlabs/scribe-v3", "ElevenLabs Scribe v3"],
  ["microsoft/azure-llm-speech", "Microsoft Azure LLM Speech"],
  ["assemblyai/universal-3-6-pro", "AssemblyAI Universal-3.6 Pro"],
  ["deepgram/nova-3", "Deepgram Nova-3"],
  ["google/chirp-3", "Google Chirp 3"],
  ["mistralai/voxtral-small-transcribe-3-1", "Mistral Voxtral Small 3.1"],
  ["nvidia/nemotron-3.5-transcribe", "NVIDIA Nemotron 3.5 Transcribe"],
  ["openai/whisper-large-v3", "Whisper Large v3"],
]);

function TranscriptionModel({ router, update }: { router: Config["openrouter"]; update: Update }) {
  const speech = router.speech_model;
  const chatLabel = "Audio chat (e.g. Gemini)";
  return (
    <>
      <Row
        title="Transcription model"
        actions={
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button variant="outline" size="sm">
                {speech === null ? chatLabel : speechModels.get(speech) ?? "Custom speech model"}
                <CaretDownIcon />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuRadioGroup
                value={speech ?? "chat"}
                onValueChange={(id) => update((c) => (c.openrouter.speech_model = id === "chat" ? null : id))}
              >
                <DropdownMenuRadioItem value="chat">{chatLabel}</DropdownMenuRadioItem>
                {Array.from(speechModels, ([id, name]) => (
                  <DropdownMenuRadioItem key={id} value={id}>{name}</DropdownMenuRadioItem>
                ))}
              </DropdownMenuRadioGroup>
            </DropdownMenuContent>
          </DropdownMenu>
        }
      />
      <Field
        key={speech ?? "chat"}
        label={speech === null ? "Audio chat model ID" : "Speech model ID"}
        value={speech ?? router.transcription_model}
        onApply={(value) => update((c) => {
          if (speech === null) c.openrouter.transcription_model = value;
          else c.openrouter.speech_model = value;
        })}
      />
    </>
  );
}

function Cloud({ status, update }: { status: Status; update: Update }) {
  const { config, keys } = status;
  const keyState = (name: string) => (keys[name] ? "Key added" : "No key");
  const keyField = (name: string) => (
    <>
      <Field
        password
        label="API key"
        value=""
        placeholder={keys[name] ? "Added. Type a new one to replace it." : undefined}
        onApply={(key) => void api.setKey(name, key)}
      />
      {keys[name] && (
        <Row
          title="Remove the API key"
          actions={
            <Button variant="outline" size="sm" onClick={() => void api.setKey(name, "")}>
              Remove
            </Button>
          }
        />
      )}
    </>
  );
  return (
    <Section
      title="Cloud services"
      description={`Optional, with your own API keys, which are kept in ${KEYRING}. Only what you choose to use is sent.`}
    >
      <Expander title="OpenRouter" subtitle={keyState(OPENROUTER)}>
        {keyField(OPENROUTER)}
        <TranscriptionModel router={config.openrouter} update={update} />
      </Expander>
      <Expander
        title="Speech-to-text API"
        subtitle={`OpenAI-compatible, such as Groq or a local server. ${keyState(ENDPOINT)}`}
      >
        <Field
          label="Base URL"
          value={config.endpoint.url}
          onApply={(value) => update((c) => (c.endpoint.url = value))}
        />
        {keyField(ENDPOINT)}
        <Field
          label="Model"
          value={config.endpoint.model}
          onApply={(value) => update((c) => (c.endpoint.model = value))}
        />
      </Expander>
    </Section>
  );
}

function Expander(props: { title: string; subtitle: string; children: ReactNode }) {
  return (
    <Collapsible className="group/expander">
      <CollapsibleTrigger className="w-full text-left hover:bg-muted/50">
        <Row
          title={props.title}
          subtitle={props.subtitle}
          actions={
            <CaretDownIcon className="transition-transform group-data-[state=open]/expander:rotate-180" />
          }
        />
      </CollapsibleTrigger>
      <CollapsibleContent className="divide-y border-t bg-muted/30">{props.children}</CollapsibleContent>
    </Collapsible>
  );
}

function Shortcut() {
  const [info, setInfo] = useState<ShortcutInfo | null>(null);
  const [capturing, setCapturing] = useState(false);
  useEffect(() => void api.shortcutInfo().then(setInfo), []);

  useEffect(() => {
    if (!capturing) return;
    const press = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      const mods = modifiers(e);
      if (e.key === "Escape" && mods === "") return setCapturing(false);
      const key = keyName(e);
      if (!key) return; // A modifier on its own: keep waiting.
      setCapturing(false);
      api.setShortcut(mods + key).then(setInfo, (err) => toast.error(message(err)));
    };
    window.addEventListener("keydown", press, true);
    return () => window.removeEventListener("keydown", press, true);
  }, [capturing]);

  if (!info) return null;
  if (!info.supported) {
    return (
      <Section title="Shortcut">
        <Row
          title="No GNOME custom shortcuts"
          subtitle="Bind `simplvoice toggle` in this desktop's keyboard settings."
        />
      </Section>
    );
  }
  return (
    <Section
      title="Shortcut"
      description="Press it once to start recording, and again to transcribe. The text goes to your clipboard."
    >
      <Row
        title="Start and stop dictation"
        subtitle={
          capturing ? (
            "Press the keys you want to use. Escape cancels."
          ) : info.label ? (
            <kbd className="border px-1.5 py-0.5 text-foreground">{info.label}</kbd>
          ) : (
            "Not set"
          )
        }
        actions={
          <>
            {info.label && !capturing && (
              <IconButton
                label="Remove shortcut"
                onClick={() => api.clearShortcut().then(setInfo, (e) => toast.error(message(e)))}
              >
                <XIcon />
              </IconButton>
            )}
            <Button variant="outline" size="sm" onClick={() => setCapturing(!capturing)}>
              {capturing ? "Cancel" : "Change"}
            </Button>
          </>
        }
      />
      {info.conflicts.length > 0 && (
        <Row
          className="text-destructive"
          prefix={<WarningIcon />}
          title={`Also used by ${info.conflicts.join(", ")}`}
        />
      )}
    </Section>
  );
}

/** The modifiers held, as a GTK accelerator prefix such as "<Control><Shift>". */
function modifiers(e: KeyboardEvent): string {
  return (
    (e.ctrlKey ? "<Control>" : "") +
    (e.shiftKey ? "<Shift>" : "") +
    (e.altKey ? "<Alt>" : "") +
    (e.metaKey ? "<Super>" : "")
  );
}

/** Key names as GDK spells them, by physical key where it has a letter. */
const KEYS: Record<string, string> = {
  Space: "space",
  Enter: "Return",
  NumpadEnter: "KP_Enter",
  Tab: "Tab",
  Backspace: "BackSpace",
  Delete: "Delete",
  Insert: "Insert",
  Home: "Home",
  End: "End",
  PageUp: "Page_Up",
  PageDown: "Page_Down",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  Minus: "minus",
  Equal: "equal",
  BracketLeft: "bracketleft",
  BracketRight: "bracketright",
  Semicolon: "semicolon",
  Quote: "apostrophe",
  Backquote: "grave",
  Backslash: "backslash",
  Comma: "comma",
  Period: "period",
  Slash: "slash",
  Pause: "Pause",
  ScrollLock: "Scroll_Lock",
  PrintScreen: "Print",
  Escape: "Escape",
};

const MODIFIER_KEYS = ["Control", "Shift", "Alt", "Meta", "Super", "OS", "AltGraph", "CapsLock"];

function keyName(e: KeyboardEvent): string | null {
  if (MODIFIER_KEYS.includes(e.key)) return null;
  const code = e.code;
  if (/^Key[A-Z]$/.test(code)) return code.slice(3).toLowerCase();
  if (/^Digit\d$/.test(code)) return code.slice(5);
  if (/^Numpad\d$/.test(code)) return `KP_${code.slice(6)}`;
  if (/^F\d{1,2}$/.test(e.key)) return e.key;
  return KEYS[code] ?? null;
}

function Bubble() {
  const [info, setInfo] = useState<BubbleInfo | null>(null);
  useEffect(() => void api.bubbleInfo().then(setInfo), []);
  if (!info) return null;
  return (
    <Section title="Recording bubble">
      <SwitchRow
        id="bubble"
        title="Show recording bubble"
        subtitle={info.text}
        checked={info.on}
        disabled={!info.supported}
        onChange={(on) => api.setBubble(on).then(setInfo, (e) => toast.error(message(e)))}
      />
    </Section>
  );
}

function Startup() {
  const [on, setOn] = useState<boolean | null>(null);
  useEffect(() => void api.autostartEnabled().then(setOn), []);
  if (on === null) return null;
  return (
    <Section title="Startup">
      <SwitchRow
        id="autostart"
        title="Start at login"
        subtitle="Loads the model at login, so your first dictation is instant."
        checked={on}
        onChange={(next) =>
          api.setAutostart(next).then(
            () => setOn(next),
            (e) => toast.error(message(e)),
          )
        }
      />
    </Section>
  );
}
