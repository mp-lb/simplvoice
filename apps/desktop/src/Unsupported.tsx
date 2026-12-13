// The whole window on a desktop simplvoice doesn't run on yet (see
// src-tauri/src/unsupported.rs). It still updates, so it becomes the real
// app once a release supports this desktop.

import { Row, Section } from "@/components/layout";
import { UpdateRow } from "./updates";

export function Unsupported({ desktop }: { desktop: string }) {
  return (
    <div className="mx-auto flex max-w-3xl flex-col gap-6 p-4">
      <Section title="simplvoice">
        <Row
          title={`simplvoice doesn't work on ${desktop} yet`}
          subtitle="It runs on Linux (GNOME) and Apple Silicon Macs for now. Keep this app installed: it updates itself when a version for this computer is out."
        />
        <UpdateRow />
      </Section>
    </div>
  );
}
