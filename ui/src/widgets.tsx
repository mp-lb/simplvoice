// The building blocks of the window, after libadwaita's: groups of rows,
// switches, text rows with an apply button, menus, dialogs and toasts.

import {
  createContext,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { Icon, type IconName } from "./icons";

export function Group(props: {
  title?: string;
  description?: ReactNode;
  suffix?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="group">
      {(props.title || props.suffix) && (
        <header>
          <div>
            {props.title && <h2>{props.title}</h2>}
            {props.description && <p>{props.description}</p>}
          </div>
          {props.suffix && <div className="suffix">{props.suffix}</div>}
        </header>
      )}
      <div className="list">{props.children}</div>
    </section>
  );
}

export function Row(props: {
  title: ReactNode;
  subtitle?: ReactNode;
  prefix?: ReactNode;
  suffix?: ReactNode;
  /** Subtitle first and larger, as for a property. */
  property?: boolean;
  /** Lets the subtitle be selected, for text to copy. */
  selectable?: boolean;
  dim?: boolean;
  warning?: boolean;
  onActivate?: () => void;
}) {
  const className = [
    "row",
    props.property && "property",
    props.selectable && "selectable",
    props.dim && "dim",
    props.warning && "warning",
    props.onActivate && "activatable",
  ]
    .filter(Boolean)
    .join(" ");
  return (
    <div
      className={className}
      onClick={props.onActivate}
      role={props.onActivate ? "button" : undefined}
      tabIndex={props.onActivate ? 0 : undefined}
      onKeyDown={(e) => {
        if (props.onActivate && (e.key === "Enter" || e.key === " ") && e.target === e.currentTarget) {
          e.preventDefault();
          props.onActivate();
        }
      }}
    >
      {props.prefix && <div className="prefix">{props.prefix}</div>}
      <div className="text">
        <div className="title">{props.title}</div>
        {props.subtitle && <div className="subtitle">{props.subtitle}</div>}
      </div>
      {props.suffix && (
        <div className="suffix" onClick={(e) => e.stopPropagation()}>
          {props.suffix}
        </div>
      )}
    </div>
  );
}

export function Switch(props: {
  checked: boolean;
  disabled?: boolean;
  onChange: (on: boolean) => void;
  label: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={props.checked}
      aria-label={props.label}
      className="switch"
      disabled={props.disabled}
      onClick={() => props.onChange(!props.checked)}
    >
      <span />
    </button>
  );
}

/** A row with a switch that the whole row toggles. */
export function SwitchRow(props: {
  title: string;
  subtitle?: ReactNode;
  checked: boolean;
  disabled?: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <Row
      title={props.title}
      subtitle={props.subtitle}
      dim={props.disabled}
      onActivate={props.disabled ? undefined : () => props.onChange(!props.checked)}
      suffix={
        <Switch
          label={props.title}
          checked={props.checked}
          disabled={props.disabled}
          onChange={props.onChange}
        />
      }
    />
  );
}

export function Button(props: {
  children?: ReactNode;
  icon?: IconName;
  tooltip?: string;
  flat?: boolean;
  kind?: "suggested" | "destructive" | "pill";
  disabled?: boolean;
  onClick: () => void;
}) {
  const className = [
    "button",
    props.flat && "flat",
    props.icon && !props.children && "icon-only",
    props.kind,
  ]
    .filter(Boolean)
    .join(" ");
  return (
    <button
      type="button"
      className={className}
      title={props.tooltip}
      aria-label={props.tooltip}
      disabled={props.disabled}
      onClick={props.onClick}
    >
      {props.icon && <Icon name={props.icon} />}
      {props.children}
    </button>
  );
}

/** A text field row that saves when applied (Enter or the check button). */
export function EntryRow(props: {
  title: string;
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
    <label className="row entry">
      <div className="text">
        <div className="title">{props.title}</div>
        <input
          type={props.password ? "password" : "text"}
          value={text}
          placeholder={props.placeholder}
          spellCheck={false}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && apply()}
        />
      </div>
      {edited && (
        <div className="suffix">
          <Button kind="suggested" tooltip="Apply" onClick={apply}>
            Apply
          </Button>
        </div>
      )}
    </label>
  );
}

/** A row that shows more rows when opened. */
export function ExpanderRow(props: { title: string; subtitle?: string; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <div className={`expander${open ? " open" : ""}`}>
      <Row
        title={props.title}
        subtitle={props.subtitle}
        onActivate={() => setOpen(!open)}
        suffix={<span className="chevron" aria-hidden="true" />}
      />
      {open && <div className="nested">{props.children}</div>}
    </div>
  );
}

export function Banner(props: { title: string; button: string; onClick: () => void }) {
  return (
    <div className="banner">
      <span>{props.title}</span>
      <Button onClick={props.onClick}>{props.button}</Button>
    </div>
  );
}

export function Spinner() {
  return <span className="spinner" role="progressbar" aria-label="Working" />;
}

export function ProgressBar({ fraction }: { fraction: number }) {
  return (
    <div className="progress" role="progressbar" aria-valuenow={Math.round(fraction * 100)}>
      <div style={{ width: `${fraction * 100}%` }} />
      <span>{Math.round(fraction * 100)}%</span>
    </div>
  );
}

export type MenuItem = { label: string; disabled?: boolean; onSelect: () => void };

/** A button that opens a menu below it. */
export function MenuButton(props: { icon: IconName; tooltip: string; items: MenuItem[] }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: Event) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false);
    };
    const escape = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", escape);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", escape);
    };
  }, [open]);
  return (
    <div className="menu-button" ref={ref}>
      <Button flat icon={props.icon} tooltip={props.tooltip} onClick={() => setOpen(!open)} />
      {open && (
        <div className="menu" role="menu">
          {props.items.map((item) => (
            <button
              key={item.label}
              type="button"
              role="menuitem"
              disabled={item.disabled}
              onClick={() => {
                setOpen(false);
                item.onSelect();
              }}
            >
              {item.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

// Dialogs.

export type Response = {
  id: string;
  label: string;
  kind?: "suggested" | "destructive";
  disabled?: boolean;
};

export function Dialog(props: {
  heading: string;
  body?: ReactNode;
  children?: ReactNode;
  responses: Response[];
  /** The response Enter picks. */
  defaultResponse?: string;
  onResponse: (id: string | null) => void;
}) {
  const respond = props.onResponse;
  useEffect(() => {
    const escape = (e: KeyboardEvent) => e.key === "Escape" && respond(null);
    document.addEventListener("keydown", escape);
    return () => document.removeEventListener("keydown", escape);
  }, [respond]);
  return (
    <div className="backdrop" onMouseDown={(e) => e.target === e.currentTarget && respond(null)}>
      <form
        className="dialog"
        role="dialog"
        aria-label={props.heading}
        onSubmit={(e) => {
          e.preventDefault();
          const chosen = props.responses.find((r) => r.id === props.defaultResponse);
          if (chosen && !chosen.disabled) respond(chosen.id);
        }}
      >
        <h2>{props.heading}</h2>
        {props.body && <p>{props.body}</p>}
        {props.children}
        <div className="responses">
          {props.responses.map((r) => (
            <button
              key={r.id}
              type={r.id === props.defaultResponse ? "submit" : "button"}
              className={`button ${r.kind ?? ""}`}
              disabled={r.disabled}
              onClick={r.id === props.defaultResponse ? undefined : () => respond(r.id)}
            >
              {r.label}
            </button>
          ))}
        </div>
      </form>
    </div>
  );
}

/** Shows one dialog at a time over the window. */
const DialogContext = createContext<(dialog: ReactNode | null) => void>(() => {});
export const useDialog = () => useContext(DialogContext);

// Toasts.

type Toast = { id: number; text: string };
const ToastContext = createContext<(text: string) => void>(() => {});
export const useToast = () => useContext(ToastContext);

export function Overlays({ children }: { children: ReactNode }) {
  const [dialog, setDialog] = useState<ReactNode | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const next = useRef(0);
  const toast = useRef((text: string) => {
    const id = next.current++;
    setToasts((all) => [...all.filter((t) => t.text !== text), { id, text }]);
    setTimeout(() => setToasts((all) => all.filter((t) => t.id !== id)), 5000);
  }).current;
  return (
    <DialogContext.Provider value={setDialog}>
      <ToastContext.Provider value={toast}>
        {children}
        {dialog}
        <div className="toasts" aria-live="polite">
          {toasts.map((t) => (
            <div key={t.id} className="toast">
              <span>{t.text}</span>
              <Button
                flat
                icon="clear"
                tooltip="Dismiss"
                onClick={() => setToasts((all) => all.filter((x) => x.id !== t.id))}
              />
            </div>
          ))}
        </div>
      </ToastContext.Provider>
    </DialogContext.Provider>
  );
}
