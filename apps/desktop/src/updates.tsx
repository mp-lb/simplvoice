import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Row } from "@/components/layout";
import { Button } from "@/components/ui/button";
import { message } from "./api";

// Closing the main window destroys its webview. Check again on each open
// and periodically if the window stays open across releases.
const checkInterval = 60 * 60 * 1000;

export function UpdateRow({ busy = false }: { busy?: boolean }) {
  const [update, setUpdate] = useState<Update | null>(null);
  const [installing, setInstalling] = useState(false);

  useEffect(() => {
    let stopped = false;
    let timer: number;
    async function checkForUpdate() {
      let next: Update | null = null;
      try {
        next = await check();
        if (next && !stopped) {
          await next.download();
          if (!stopped) {
            setUpdate(next);
            return;
          }
        }
      } catch (error) {
        console.warn("Couldn’t check for or download an update", error);
      }
      if (!stopped) timer = window.setTimeout(checkForUpdate, checkInterval);
      await next?.close();
    }
    timer = window.setTimeout(checkForUpdate, 0);
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, []);

  if (!update) return null;
  const install = async () => {
    setInstalling(true);
    try {
      await update.install();
      await relaunch();
    } catch (e) {
      toast.error(`Couldn't install the update: ${message(e)}`);
      setInstalling(false);
    }
  };
  return (
    <Row
      title={`simplvoice ${update.version} is ready`}
      subtitle={busy ? "Finish dictating to update." : `You have ${update.currentVersion}.`}
      actions={
        <Button size="sm" disabled={installing || busy} onClick={() => void install()}>
          {installing ? "Installing…" : "Install and restart"}
        </Button>
      }
    />
  );
}
