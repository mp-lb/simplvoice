// Installs the system libraries simplvoice's Rust core needs on ArcNet's
// Linux release runners, beyond the Tauri ones the managed workflow installs:
// ALSA for recording, and Vulkan headers with glslc for whisper.cpp. ArcNet
// runs this package's build script before packaging, and its workflow can't
// be edited, so this is where the step goes. Does nothing anywhere else.

import { execFileSync } from "node:child_process";

if (process.platform === "linux" && process.env.GITHUB_ACTIONS === "true") {
  const packages = ["libasound2-dev", "libvulkan-dev", "glslc", "cmake", "clang", "libclang-dev"];
  const run = (args) => execFileSync("sudo", args, { stdio: "inherit" });
  run(["apt-get", "update"]);
  run(["apt-get", "install", "-y", "--no-install-recommends", ...packages]);
}
