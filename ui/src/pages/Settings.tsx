// Checks it's running, picks a model (local or cloud), sets up cleanup and
// cloud keys, the shortcut, history, the recording bubble and starting at
// login.

import { useEffect, useState } from "react";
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
import { Icon } from "../icons";
import {
  Button,
  Dialog,
  EntryRow,
  ExpanderRow,
  Group,
  ProgressBar,
  Row,
  SwitchRow,
  useDialog,
  useToast,
} from "../widgets";

export function SettingsPage({ status }: { status: Status }) {
  const { config } = status;
  const update = (change: (c: Config) => void) => {
    const next = structuredClone(config);
    change(next);
    void api.setConfig(next);
  };
  return (
    <div className="page">
      <Group title="Status" description="simplvoice keeps running after you close this window.">
        <Row
          title="simplvoice is running"
          subtitle={status.text}
          prefix={<Icon name="mic" />}
          suffix={<Button onClick={() => void api.quit()}>Quit</Button>}
        />
      </Group>
      <Models status={status} />
      <Cleanup status={status} update={update} />
      <Cloud status={status} update={update} />
      <Shortcut />
      <Group title="History">
        <SwitchRow
          title="Keep history"
          subtitle="Saves what you dictate on this computer, so you can copy it again later."
          checked={config.history}
          onChange={(on) => update((c) => (c.history = on))}
        />
      </Group>
      <Bubble />
      <Startup />
    </div>
  );
}

function Models({ status }: { status: Status }) {
  const { config, keys } = status;
  const selected = config.model;
  const setUp = "Set it up under Cloud services below.";
  const endpointReady = config.endpoint.url.trim() !== "" && config.endpoint.model.trim() !== "";
  const host = config.endpoint.url.split("://").pop()?.split("/")[0] ?? "";

  const radio = (id: string, ready: boolean) => (
    <input
      type="radio"
      name="model"
      aria-label="Use this model"
      checked={id === selected}
      disabled={!ready}
      onChange={() => void api.setConfig({ ...config, model: id })}
    />
  );
  const choose = (id: string, ready: boolean) =>
    ready && id !== selected ? () => void api.setConfig({ ...config, model: id }) : undefined;

  return (
    <Group title="Model" description="Models run on this computer. Nothing you say leaves it.">
      {status.models.map((model) => (
        <Row
          key={model.id}
          title={model.name}
          subtitle={`${model.summary} ${formatSize(model.size)}`}
          prefix={radio(model.id, model.downloaded)}
          onActivate={choose(model.id, model.downloaded)}
          suffix={
            model.progress !== null ? (
              <ProgressBar fraction={model.progress} />
            ) : model.downloaded ? (
              <Button
                flat
                icon="trash"
                tooltip="Delete"
                onClick={() => void api.deleteModel(model.id)}
              />
            ) : (
              <Button onClick={() => void api.downloadModel(model.id)}>Download</Button>
            )
          }
        />
      ))}
      <Row
        title="OpenRouter"
        subtitle={
          keys[OPENROUTER]
            ? `${config.openrouter.transcription_model}. Sends your audio to OpenRouter.`
            : `An audio model like Gemini, with your dictionary as hints. ${setUp}`
        }
        prefix={
          <>
            {radio(OPENROUTER, keys[OPENROUTER])}
            <Icon name="server" />
          </>
        }
        onActivate={choose(OPENROUTER, keys[OPENROUTER])}
      />
      <Row
        title="Speech-to-text API"
        subtitle={
          endpointReady
            ? `${config.endpoint.model} at ${host}. Sends your audio there.`
            : `Any OpenAI-compatible API, such as Groq. ${setUp}`
        }
        prefix={
          <>
            {radio(ENDPOINT, endpointReady)}
            <Icon name="server" />
          </>
        }
        onActivate={choose(ENDPOINT, endpointReady)}
      />
    </Group>
  );
}

type Update = (change: (c: Config) => void) => void;

function Cleanup({ status, update }: { status: Status; update: Update }) {
  const dialog = useDialog();
  const { config } = status;
  const hasKey = status.keys[OPENROUTER];
  const instructions = config.cleanup.instructions.trim();
  return (
    <Group
      title="Cleanup"
      description="An LLM on OpenRouter fixes what the model got wrong, using your dictionary. It sends the text to OpenRouter and adds a second or so."
    >
      <SwitchRow
        title="Clean up with an LLM"
        subtitle={hasKey ? undefined : "Add an OpenRouter API key under Cloud services below."}
        checked={config.cleanup.enabled}
        disabled={!hasKey}
        onChange={(on) => update((c) => (c.cleanup.enabled = on))}
      />
      <EntryRow
        title="Model"
        value={config.openrouter.cleanup_model}
        onApply={(value) => update((c) => (c.openrouter.cleanup_model = value))}
      />
      <Row
        title="Your instructions"
        subtitle={<span className="one-line">{instructions || "None"}</span>}
        suffix={
          <Button
            onClick={() =>
              dialog(
                <InstructionsDialog
                  value={config.cleanup.instructions}
                  close={(value) => {
                    dialog(null);
                    if (value !== null) update((c) => (c.cleanup.instructions = value.trim()));
                  }}
                />,
              )
            }
          >
            Edit
          </Button>
        }
      />
    </Group>
  );
}

function InstructionsDialog(props: { value: string; close: (value: string | null) => void }) {
  const [text, setText] = useState(props.value);
  return (
    <Dialog
      heading="Your instructions"
      body="Cleanup already fixes misheard words, punctuation and capitals, using your dictionary. Add anything else you want, such as “Use British spelling” or “No em dashes”."
      responses={[
        { id: "cancel", label: "Cancel" },
        { id: "save", label: "Save", kind: "suggested" },
      ]}
      defaultResponse="save"
      onResponse={(response) => props.close(response === "save" ? text : null)}
    >
      <textarea autoFocus value={text} onChange={(e) => setText(e.target.value)} />
    </Dialog>
  );
}

function Cloud({ status, update }: { status: Status; update: Update }) {
  const { config, keys } = status;
  const keyState = (name: string) => (keys[name] ? "Key added" : "No key");
  const keyRow = (name: string) => (
    <EntryRow
      password
      title="API key"
      value=""
      placeholder={keys[name] ? "Added. Type a new one to replace it." : undefined}
      onApply={(key) => void api.setKey(name, key)}
    />
  );
  return (
    <Group
      title="Cloud services"
      description="Optional, with your own API keys, which are kept in GNOME Keyring. Only what you choose to use is sent."
    >
      <ExpanderRow title="OpenRouter" subtitle={keyState(OPENROUTER)}>
        {keyRow(OPENROUTER)}
        <EntryRow
          title="Transcription model"
          value={config.openrouter.transcription_model}
          onApply={(value) => update((c) => (c.openrouter.transcription_model = value))}
        />
        {keys[OPENROUTER] && <RemoveKey name={OPENROUTER} />}
      </ExpanderRow>
      <ExpanderRow
        title="Speech-to-text API"
        subtitle={`OpenAI-compatible, such as Groq or a local server. ${keyState(ENDPOINT)}`}
      >
        <EntryRow
          title="Base URL"
          value={config.endpoint.url}
          onApply={(value) => update((c) => (c.endpoint.url = value))}
        />
        {keyRow(ENDPOINT)}
        <EntryRow
          title="Model"
          value={config.endpoint.model}
          onApply={(value) => update((c) => (c.endpoint.model = value))}
        />
        {keys[ENDPOINT] && <RemoveKey name={ENDPOINT} />}
      </ExpanderRow>
    </Group>
  );
}

function RemoveKey({ name }: { name: string }) {
  return (
    <Row
      title="Remove the API key"
      suffix={<Button onClick={() => void api.setKey(name, "")}>Remove</Button>}
    />
  );
}

function Shortcut() {
  const toast = useToast();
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
      api.setShortcut(mods + key).then(setInfo, (err) => toast(message(err)));
    };
    window.addEventListener("keydown", press, true);
    return () => window.removeEventListener("keydown", press, true);
  }, [capturing, toast]);

  if (!info) return null;
  if (!info.supported) {
    return (
      <Group
        title="Shortcut"
        description="This desktop has no GNOME custom shortcuts. Bind `simplvoice toggle` in its keyboard settings."
      >
        {null}
      </Group>
    );
  }
  return (
    <Group
      title="Shortcut"
      description="Press it once to start recording, and again to transcribe. The text goes to your clipboard."
    >
      <Row
        title="Start and stop dictation"
        subtitle={
          capturing ? "Press the keys you want to use. Escape cancels." : (info.label ?? "Not set")
        }
        suffix={
          <>
            {info.label && !capturing && (
              <Button
                flat
                icon="clear"
                tooltip="Remove shortcut"
                onClick={() => api.clearShortcut().then(setInfo, (e) => toast(message(e)))}
              />
            )}
            <Button onClick={() => setCapturing(!capturing)}>
              {capturing ? "Cancel" : "Change"}
            </Button>
          </>
        }
      />
      {info.conflicts.length > 0 && (
        <Row warning prefix={<Icon name="warning" />} title={`Also used by ${info.conflicts.join(", ")}`} />
      )}
    </Group>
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
  const toast = useToast();
  const [info, setInfo] = useState<BubbleInfo | null>(null);
  useEffect(() => void api.bubbleInfo().then(setInfo), []);
  if (!info) return null;
  return (
    <Group title="Recording bubble">
      <SwitchRow
        title="Show recording bubble"
        subtitle={info.text}
        checked={info.on}
        disabled={!info.supported}
        onChange={(on) => api.setBubble(on).then(setInfo, (e) => toast(message(e)))}
      />
    </Group>
  );
}

function Startup() {
  const toast = useToast();
  const [on, setOn] = useState<boolean | null>(null);
  useEffect(() => void api.autostartEnabled().then(setOn), []);
  if (on === null) return null;
  return (
    <Group title="Startup">
      <SwitchRow
        title="Start at login"
        subtitle="Loads the model at login, so your first dictation is instant."
        checked={on}
        onChange={(next) =>
          api.setAutostart(next).then(
            () => setOn(next),
            (e) => toast(message(e)),
          )
        }
      />
    </Group>
  );
}
