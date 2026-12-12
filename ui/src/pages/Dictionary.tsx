// Words the model gets wrong and how to write them, with JSON import and
// export.

import { open, save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { api, entryFrom, entryTo, message, type DictionaryEntry } from "../api";
import { Button, Dialog, Group, MenuButton, Row, Switch, useDialog, useToast } from "../widgets";

const JSON_FILTER = [{ name: "JSON", extensions: ["json"] }];

export function DictionaryPage({ entries }: { entries: DictionaryEntry[] }) {
  const toast = useToast();
  const dialog = useDialog();
  const edit = (existing: DictionaryEntry | null) =>
    dialog(<EditDialog existing={existing} close={() => dialog(null)} />);

  const importFile = async () => {
    const path = await open({ title: "Import dictionary", filters: JSON_FILTER });
    if (typeof path !== "string") return;
    try {
      const count = await api.importDictionary(path);
      toast(count === 1 ? "Imported 1 word" : `Imported ${count} words`);
    } catch (e) {
      toast(message(e));
    }
  };

  const exportFile = async () => {
    const path = await save({
      title: "Export dictionary",
      defaultPath: "simplvoice-dictionary.json",
      filters: JSON_FILTER,
    });
    if (!path) return;
    try {
      await api.exportDictionary(path);
      toast("Exported the dictionary");
    } catch (e) {
      toast(message(e));
    }
  };

  return (
    <div className="page">
      <Group
        title="Dictionary"
        description="Words the model gets wrong, and how to write them. simplvoice replaces them in everything you dictate. Matches whole words and ignores case."
        suffix={
          <>
            <MenuButton
              icon="more"
              tooltip="Import and export"
              items={[
                { label: "Import…", onSelect: importFile },
                { label: "Export…", onSelect: exportFile },
              ]}
            />
            <Button flat icon="add" tooltip="Add word" onClick={() => edit(null)} />
          </>
        }
      >
        {entries.length === 0 && (
          <Row dim title="No words yet" subtitle="Add one with the + button, or import a dictionary." />
        )}
        {entries.map((entry) => (
          <Row
            key={entryFrom(entry)}
            title={entryTo(entry)}
            subtitle={
              "word" in entry
                ? "Word"
                : entry.snippet
                  ? `Snippet for “${entry.from}”`
                  : `Replaces “${entry.from}”`
            }
            onActivate={() => edit(entry)}
            suffix={
              <Button
                flat
                icon="trash"
                tooltip="Delete"
                onClick={() => void api.deleteDictionaryEntry(entryFrom(entry))}
              />
            }
          />
        ))}
      </Group>
    </div>
  );
}

/** Adds an entry, or changes `existing`. */
function EditDialog({ existing, close }: { existing: DictionaryEntry | null; close: () => void }) {
  const toast = useToast();
  const [to, setTo] = useState(existing ? entryTo(existing) : "");
  const [from, setFrom] = useState(existing && "from" in existing ? existing.from : "");
  const [snippet, setSnippet] = useState(Boolean(existing && "from" in existing && existing.snippet));
  const hasFrom = from.trim() !== "";

  return (
    <Dialog
      heading={existing ? "Edit word" : "Add word"}
      body="How to write a word, and what the model writes instead if it gets it wrong. A word on its own fixes its spelling and capitals."
      responses={[
        { id: "cancel", label: "Cancel" },
        { id: "save", label: "Save", kind: "suggested", disabled: to.trim() === "" },
      ]}
      defaultResponse="save"
      onResponse={(response) => {
        if (response !== "save") return close();
        const replacing = existing ? entryFrom(existing) : null;
        api
          .saveDictionaryEntry(replacing, from, to, hasFrom && snippet)
          .then(close, (e) => toast(message(e)));
      }}
    >
      <div className="list">
        <label className="row entry">
          <div className="text">
            <div className="title">Write as</div>
            <input autoFocus value={to} spellCheck={false} onChange={(e) => setTo(e.target.value)} />
          </div>
        </label>
        <label className="row entry">
          <div className="text">
            <div className="title">Replacing (optional)</div>
            <input value={from} spellCheck={false} onChange={(e) => setFrom(e.target.value)} />
          </div>
        </label>
        <Row
          title="Snippet"
          subtitle="Write it exactly, even at the start of a sentence"
          dim={!hasFrom}
          suffix={
            <Switch label="Snippet" checked={snippet} disabled={!hasFrom} onChange={setSnippet} />
          }
        />
      </div>
    </Dialog>
  );
}
