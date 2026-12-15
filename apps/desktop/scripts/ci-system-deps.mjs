// Installs the system libraries simplvoice's Rust core needs on ArcNet's
// Linux release runners, beyond the Tauri ones the managed workflow installs:
// ALSA for recording, and Vulkan headers with glslc for whisper.cpp. ArcNet
// runs this package's build script before packaging, and its workflow can't
// be edited, so this is where the step goes. Does nothing anywhere else.

import { execFileSync } from "node:child_process";
import { globSync, readFileSync } from "node:fs";

if (process.platform === "linux" && process.env.GITHUB_ACTIONS === "true") {
  // whisper-rs-sys does not track changes to GGML_NATIVE. Never reuse a
  // cached library compiled for another runner's CPU.
  const caches = globSync("src-tauri/target/**/release/build/whisper-rs-sys*/**/out/build/CMakeCache.txt");
  if (caches.some((path) => /^GGML_NATIVE:BOOL=ON$/m.test(readFileSync(path, "utf8")))) {
    execFileSync("cargo", ["clean", "--release", "-p", "whisper-rs-sys"], { cwd: "src-tauri" });
  }

  const packages = ["libasound2-dev", "libvulkan-dev", "glslc", "cmake", "clang", "libclang-dev"];
  const run = (args) => execFileSync("sudo", args, { stdio: "inherit" });
  run(["apt-get", "update"]);
  run(["apt-get", "install", "-y", "--no-install-recommends", ...packages]);
}
