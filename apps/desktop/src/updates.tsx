// Updates from simplvoice's releases. The window checks once when it opens
// and downloads a new version in the background; the user installs it from
// Settings. Builds from source have no release feed, so the check fails
// there and nothing shows.

import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Row } from "@/components/layout";
import { Button } from "@/components/ui/button";
import { message } from "./api";

let downloaded: Promise<Update | null> | undefined;

/** The downloaded update, once the window's one check finds one. */
function downloadUpdate() {
  downloaded ??= check()
    .then(async (update) => {
      await update?.download();
      return update;
    })
    .catch(() => null);
  return downloaded;
}

export function UpdateRow() {
  const [update, setUpdate] = useState<Update | null>(null);
  const [installing, setInstalling] = useState(false);

  useEffect(() => {
    void downloadUpdate().then(setUpdate);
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
      subtitle={`You have ${update.currentVersion}.`}
      actions={
        <Button size="sm" disabled={installing} onClick={() => void install()}>
          {installing ? "Installing…" : "Install and restart"}
        </Button>
      }
    />
  );
}
