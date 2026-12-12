// Words the model gets wrong and how to write them, with JSON import and
// export.

import { DotsThreeVerticalIcon, PlusIcon, TrashIcon } from "@phosphor-icons/react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { toast } from "sonner";
import { IconButton, Row, Section } from "@/components/layout";
import { Button } from "@/components/ui/button";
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
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { api, entryFrom, entryTo, message, type DictionaryEntry } from "../api";

const JSON_FILTER = [{ name: "JSON", extensions: ["json"] }];

/** What the edit dialog is open for: a new entry, or an existing one. */
type Editing = { entry: DictionaryEntry | null } | null;

export function DictionaryPage({ entries }: { entries: DictionaryEntry[] }) {
  const [editing, setEditing] = useState<Editing>(null);

  const importFile = async () => {
    const path = await open({ title: "Import dictionary", filters: JSON_FILTER });
    if (typeof path !== "string") return;
    api.importDictionary(path).then(
      (count) => toast(count === 1 ? "Imported 1 word" : `Imported ${count} words`),
      (e) => toast.error(message(e)),
    );
  };

  const exportFile = async () => {
    const path = await save({
      title: "Export dictionary",
      defaultPath: "simplvoice-dictionary.json",
      filters: JSON_FILTER,
    });
    if (!path) return;
    api.exportDictionary(path).then(
      () => toast("Exported the dictionary"),
      (e) => toast.error(message(e)),
    );
  };

  return (
    <>
      <Section
        title="Dictionary"
        description="Words the model gets wrong, and how to write them. simplvoice replaces them in everything you dictate. Matches whole words and ignores case."
        actions={
          <>
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button variant="ghost" size="icon-sm" aria-label="Import and export">
                  <DotsThreeVerticalIcon />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <DropdownMenuItem onSelect={importFile}>Import…</DropdownMenuItem>
                <DropdownMenuItem onSelect={exportFile}>Export…</DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
            <Button size="sm" onClick={() => setEditing({ entry: null })}>
              <PlusIcon />
              Add word
            </Button>
          </>
        }
      >
        {entries.length === 0 && (
          <Row muted title="No words yet" subtitle="Add one, or import a dictionary." />
        )}
        {entries.map((entry) => (
          <div
            key={entryFrom(entry)}
            role="button"
            tabIndex={0}
            className="cursor-pointer hover:bg-muted/50"
            onClick={() => setEditing({ entry })}
            onKeyDown={(e) => e.key === "Enter" && setEditing({ entry })}
          >
            <Row
              title={entryTo(entry)}
              subtitle={
                "word" in entry
                  ? "Word"
                  : entry.snippet
                    ? `Snippet for “${entry.from}”`
                    : `Replaces “${entry.from}”`
              }
              actions={
                <span onClick={(e) => e.stopPropagation()}>
                  <IconButton
                    label="Delete"
                    onClick={() => void api.deleteDictionaryEntry(entryFrom(entry))}
                  >
                    <TrashIcon />
                  </IconButton>
                </span>
              }
            />
          </div>
        ))}
      </Section>
      <Dialog open={editing !== null} onOpenChange={(open) => !open && setEditing(null)}>
        {editing && (
          <EditDialog
            key={editing.entry ? entryFrom(editing.entry) : ""}
            existing={editing.entry}
            close={() => setEditing(null)}
          />
        )}
      </Dialog>
    </>
  );
}

/** Adds an entry, or changes `existing`. */
function EditDialog({ existing, close }: { existing: DictionaryEntry | null; close: () => void }) {
  const [to, setTo] = useState(existing ? entryTo(existing) : "");
  const [from, setFrom] = useState(existing && "from" in existing ? existing.from : "");
  const [snippet, setSnippet] = useState(Boolean(existing && "from" in existing && existing.snippet));
  const hasFrom = from.trim() !== "";

  const submit = () => {
    if (to.trim() === "") return;
    const replacing = existing ? entryFrom(existing) : null;
    api
      .saveDictionaryEntry(replacing, from, to, hasFrom && snippet)
      .then(close, (e) => toast.error(message(e)));
  };

  return (
    <DialogContent>
      <form
        className="flex flex-col gap-4"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <DialogHeader>
          <DialogTitle>{existing ? "Edit word" : "Add word"}</DialogTitle>
          <DialogDescription>
            How to write a word, and what the model writes instead if it gets it wrong. A word on
            its own fixes its spelling and capitals.
          </DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-2">
          <Label htmlFor="to">Write as</Label>
          <Input id="to" autoFocus spellCheck={false} value={to} onChange={(e) => setTo(e.target.value)} />
        </div>
        <div className="flex flex-col gap-2">
          <Label htmlFor="from">Replacing (optional)</Label>
          <Input id="from" spellCheck={false} value={from} onChange={(e) => setFrom(e.target.value)} />
        </div>
        <div className="flex items-center gap-3">
          <Label htmlFor="snippet" className={hasFrom ? "flex-1" : "flex-1 opacity-50"}>
            <span>
              Snippet
              <span className="block text-xs font-normal text-muted-foreground">
                Write it exactly, even at the start of a sentence
              </span>
            </span>
          </Label>
          <Switch id="snippet" checked={snippet} disabled={!hasFrom} onCheckedChange={setSnippet} />
        </div>
        <DialogFooter>
          <Button type="button" variant="outline" onClick={close}>
            Cancel
          </Button>
          <Button type="submit" disabled={to.trim() === ""}>
            Save
          </Button>
        </DialogFooter>
      </form>
    </DialogContent>
  );
}
