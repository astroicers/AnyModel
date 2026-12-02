import { get, writable } from "svelte/store";

export interface PythonEnvInfo {
  python_found: boolean;
  python_path: string;
  python_version: string;
  venv_exists: boolean;
  venv_path: string;
  installed_packages: string[];
}

export const pythonEnvStore = writable<PythonEnvInfo | null>(null);
export const pythonLoading = writable(true);
export const pythonError = writable("");

let initRunning = false;

export async function initPython() {
  if (initRunning) return;
  initRunning = true;

  const isTauri =
    typeof window !== "undefined" && !!(window as any).__TAURI_INTERNALS__;
  if (!isTauri) {
    pythonLoading.set(false);
    initRunning = false;
    return;
  }

  pythonError.set("");
  const api = await import("../api");
  try {
    const status = await api.checkPythonEnv();
    pythonEnvStore.set(status);
  } catch (e) {
    pythonError.set(`Python 環境偵測失敗: ${e}`);
  }
  pythonLoading.set(false);
  initRunning = false;
}

async function refreshPythonQuietly() {
  const api = await import("../api");
  try {
    pythonEnvStore.set(await api.checkPythonEnv());
  } catch {}
}

export interface SetupState {
  busy: boolean;
  step: string;
  error: string;
}

// Module-level so it survives the gate components being unmounted
// (page switches, loading-state flips) while an install is running.
export const setupState = writable<SetupState>({ busy: false, step: "", error: "" });
let setupRunning = false;

export async function runPythonSetup(packages: string[]) {
  if (setupRunning) return;
  setupRunning = true;
  setupState.set({ busy: true, step: "", error: "" });
  const api = await import("../api");
  const step = (s: string) => setupState.update((v) => ({ ...v, step: s }));
  try {
    await refreshPythonQuietly();
    if (!get(pythonEnvStore)?.python_found) {
      step("正在下載並建立 Python 環境...");
      await api.setupPythonEnv();
      await refreshPythonQuietly();
    }
    const installed = (get(pythonEnvStore)?.installed_packages ?? []).map((p) => p.toLowerCase());
    for (const pkg of packages.filter((p) => !installed.includes(p.toLowerCase()))) {
      step(`正在安裝 ${pkg}（可能需要數分鐘）...`);
      await api.installPythonPackage(pkg);
    }
    setupState.set({ busy: false, step: "", error: "" });
  } catch (e) {
    setupState.set({ busy: false, step: "", error: String(e) });
  } finally {
    setupRunning = false;
    await refreshPythonQuietly();
  }
}

export async function refreshPython() {
  const isTauri =
    typeof window !== "undefined" && !!(window as any).__TAURI_INTERNALS__;
  if (!isTauri) return;

  pythonLoading.set(true);
  const api = await import("../api");
  try {
    const status = await api.checkPythonEnv();
    pythonEnvStore.set(status);
  } catch {}
  pythonLoading.set(false);
}
