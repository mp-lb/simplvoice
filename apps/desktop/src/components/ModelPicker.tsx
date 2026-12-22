import { CaretDownIcon, CheckIcon, MagnifyingGlassIcon } from "@phosphor-icons/react";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";

type Choice = {
  id: string;
  ready: boolean;
  name: string;
  provider: string;
  detail?: string;
  actions?: ReactNode;
};

export function ModelPicker({
  choices,
  selected,
  choose,
  configure,
}: {
  choices: Choice[];
  selected: string;
  choose: (id: string) => void;
  configure: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [highlight, setHighlight] = useState<string>();
  const setup = useRef(false);
  const list = useId();
  const current = choices.find((item) => item.id === selected);
  const words = query.trim().toLowerCase().split(/\s+/);
  const visible = choices.filter(({ id, name, provider, detail }) => {
    const text = [id, name, provider, detail].join(" ").toLowerCase();
    return words.every((word) => text.includes(word));
  });
  const enabled = visible.filter((item) => item.ready);
  const active =
    enabled.find((item) => item.id === highlight) ??
    enabled.find((item) => item.id === selected) ??
    enabled[0];
  const activeId = active && `${list}-${visible.indexOf(active)}`;
  useEffect(() => {
    if (open && activeId) document.getElementById(activeId)?.scrollIntoView({ block: "nearest" });
  }, [open, activeId, query]);

  function pick(item?: Choice) {
    if (!item?.ready) return;
    if (item.id !== selected) choose(item.id);
    setOpen(false);
  }

  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        setQuery("");
        setHighlight(undefined);
      }}
    >
      <PopoverTrigger asChild>
        <Button variant="outline" className="w-full justify-between">
          <span className="truncate">{current?.name || "Choose a model"}</span>
          <span className="ml-auto truncate text-muted-foreground">{current?.provider}</span>
          <CaretDownIcon data-icon="inline-end" />
        </Button>
      </PopoverTrigger>
      <PopoverContent
        aria-label="Choose a transcription model"
        collisionPadding={12}
        className="max-h-[min(26rem,var(--radix-popover-content-available-height))] w-[var(--radix-popover-trigger-width)]"
        onCloseAutoFocus={(event) => {
          if (setup.current) {
            event.preventDefault();
            setup.current = false;
            configure();
          }
        }}
      >
        <div className="relative">
          <MagnifyingGlassIcon className="pointer-events-none absolute top-2 left-2 size-4 text-muted-foreground" />
          <Input
            autoFocus
            role="combobox"
            aria-label="Search models"
            aria-expanded={open}
            aria-controls={list}
            aria-activedescendant={activeId}
            aria-autocomplete="list"
            autoComplete="off"
            placeholder="Search models or providers"
            className="pl-8"
            value={query}
            onChange={(event) => {
              setQuery(event.target.value);
              setHighlight(undefined);
            }}
            onKeyDown={(event) => {
              if (event.nativeEvent.isComposing || !active) return;
              if (event.key === "Enter") {
                event.preventDefault();
                pick(active);
              } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
                event.preventDefault();
                const offset = event.key === "ArrowDown" ? 1 : -1;
                setHighlight(
                  enabled[(enabled.indexOf(active) + offset + enabled.length) % enabled.length].id,
                );
              }
            }}
          />
        </div>
        <div id={list} role="listbox" aria-label="Transcription models" className="min-h-0 overflow-y-auto">
          {visible.map((item, index) => (
            <div key={item.id} className="flex items-center gap-1">
              <button
                type="button"
                role="option"
                id={`${list}-${index}`}
                tabIndex={-1}
                disabled={!item.ready}
                aria-selected={item.id === selected}
                data-active={item === active}
                className="flex min-w-0 flex-1 items-center gap-2 rounded-md p-2 text-left hover:bg-muted disabled:opacity-60 data-[active=true]:bg-accent data-[active=true]:text-accent-foreground"
                onClick={() => pick(item)}
              >
                <span className="min-w-0 flex-1">
                  <span className="block truncate font-medium">{item.name}</span>
                  <span className="text-muted-foreground">
                    {item.provider}
                    {item.detail && ` · ${item.detail}`}
                  </span>
                </span>
                {item.id === selected && <CheckIcon aria-hidden className="size-4 shrink-0" />}
              </button>
              {item.actions}
            </div>
          ))}
        </div>
        {!visible.length && (
          <p role="status" className="text-center text-muted-foreground">
            No matching models
          </p>
        )}
        <Button
          variant="ghost"
          size="sm"
          onClick={() => {
            setup.current = true;
            setOpen(false);
          }}
        >
          Configure cloud services
        </Button>
      </PopoverContent>
    </Popover>
  );
}
