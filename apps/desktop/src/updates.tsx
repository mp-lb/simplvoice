import { BundleType, getBundleType } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { useEffect, useState } from "react";

import { Row } from "@/components/layout";
import { Button } from "@/components/ui/button";
import { message } from "./api";

// Closing the main window destroys its webview. Check again on each open
// and periodically if the window stays open across releases.
const checkInterval = 60 * 60 * 1000;

export function UpdateRow({ busy = false }: { busy?: boolean }) {
  const [update, setUpdate] = useState<{ version: string; currentVersion: string; install: () => Promise<void> } | null>(null);
  const [error, setError] = useState("");
  const [installing, setInstalling] = useState(false);

  useEffect(() => {
    let stopped = false;
    let timer: number;
    async function checkForUpdate() {
      let next: Update | null = null;
      try {
        next = await check();
        if (next && !stopped) {
          const candidate = next;
          let install = () => candidate.install();
          if (await getBundleType() === BundleType.Rpm) {
            const rid = await invoke<number>("download_rpm", { rid: candidate.rid });
            install = () => invoke<void>("install_rpm", { rid });
          } else {
            await candidate.download();
          }
          if (!stopped) {
            setUpdate({ version: candidate.version, currentVersion: candidate.currentVersion, install });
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
    setError("");
    setInstalling(true);
    try {
      await update.install();
      await relaunch();
    } catch (e) {
      setError(message(e));
      setInstalling(false);
    }
  };
  return (
    <Row
      title={`simplvoice ${update.version} is ready`}
      selectable
      subtitle={error ? <span role="alert">{error}</span> : busy ? "Finish dictating to update." : `You have ${update.currentVersion}.`}
      actions={
        <Button size="sm" disabled={installing || busy} onClick={() => void install()}>
          {installing ? "Installing…" : "Install and restart"}
        </Button>
      }
    />
  );
}
