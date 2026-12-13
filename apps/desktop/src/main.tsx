import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { Bubble, type BubbleView } from "./Bubble";
import { Toaster } from "./components/ui/sonner";
import { TooltipProvider } from "./components/ui/tooltip";
import "./index.css";
import { Unsupported } from "./Unsupported";

// Follow the desktop's light or dark style.
const dark = window.matchMedia("(prefers-color-scheme: dark)");
const applyTheme = () => document.documentElement.classList.toggle("dark", dark.matches);
applyTheme();
dark.addEventListener("change", applyTheme);

// Set by the Rust side: on a desktop simplvoice doesn't run on yet, and in
// the recording bubble's window on macOS.
declare global {
  interface Window {
    __SIMPLVOICE_UNSUPPORTED__?: string;
    __SIMPLVOICE_BUBBLE__?: BubbleView;
  }
}
const unsupported = window.__SIMPLVOICE_UNSUPPORTED__;
const bubble = window.__SIMPLVOICE_BUBBLE__;
if (bubble) document.documentElement.classList.add("bubble");

function Root() {
  if (bubble) return <Bubble initial={bubble} />;
  return (
    <TooltipProvider>
      {unsupported ? <Unsupported desktop={unsupported} /> : <App />}
      <Toaster position="bottom-center" />
    </TooltipProvider>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Root />
  </StrictMode>,
);
