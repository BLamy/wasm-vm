// E0-T23 browser demo: load the wasm-pack module, instantiate WasmMachine, and wire its
// per-byte console callback into an xterm.js terminal. No bundler — this is an ES module
// the page imports directly; xterm.js is the UMD global `Terminal` from the pinned
// node_modules copy. Errors render IN THE TERMINAL, never only in the JS console.

import init, { FileSha256, WasmMachine, version, bench } from "./pkg/wasm_vm_wasm.js";
import { RISCV_TESTS } from "./riscv-tests.js";
import {runGpuHistoryReaderDemo} from "./session-gpu-reader-demo.js";
import { ROADMAP } from "./roadmap.js";
import { startLinuxBoot, resetDisk, tailscaleCommand } from "./loader.js";
import { startLinuxBootWorker, stopLinuxController } from "./linux-worker-host.js";
import { resolveOverlayResetSeedIdentity } from "./overlay-reset-target.js";
import { mountSessionLibrary } from "./session-library.js";
import { mountSessionTimeline } from "./session-timeline.js";
import {GPU_CHECKPOINT_BUILD_ID, SOFTWARE_CHECKPOINT_WASM_SHA256} from "./gpu-checkpoint-build.js";
import { runEventClockProbe } from "./event-clock-probe.js";
import { runInputRecordingProbe } from "./input-recording-probe.js";
import { runTimeEntropyProbe } from "./time-entropy-probe.js";
import { runDeviceCompletionsProbe } from "./device-completions-probe.js";
import {runNetworkCaptureProbe} from "./network-capture-probe.js";
import {runSessionReplayProbe} from "./session-replay-probe.js";
import {runSessionStreamedReplayProbe} from "./session-streamed-replay-probe.js";
import {runSessionKeyframeProbe} from "./session-keyframe-probe.js";
import {runSessionSeekProbe} from "./session-seek-probe.js";
import {runUnrecordedControlProbe} from "./unrecorded-control-probe.js";
import {runOwnedHttpProbe} from "./owned-http-probe.js";
import {runGpuJournalStream} from "./gpu-journal-stream-probe.js";
import {runWitnessPages} from "./witness-pages-probe.js";

// E4-T32: the complete machine runs in a worker by default. This path needs no SAB/COOP headers;
// `?worker=0` and the older `?singlethread=1` spelling are explicit main-thread
// differential/fallback switches. If Worker is genuinely unavailable, fall back once with a visible
// warning; a worker boot failure itself never starts a second machine.
const _startupQuery = new URLSearchParams(location.search);
const _startupGuest = (_startupQuery.get("guest") || _startupQuery.get("boot") || _startupQuery.get("os") || "").toLowerCase();
const _omarchyDesktopMode = _startupQuery.get("desktop") === "1" && _startupGuest === "omarchy";
// E5-T34c: the shared Replay Chrome + Node desktop is the second full-window desktop guest. It
// reuses the Omarchy desktop surface (display canvas as the keyboard/pointer host, boot overlay)
// but none of Omarchy's guest-specific readiness or GPU-session paths.
const _replayDesktopMode = _startupQuery.get("desktop") === "1" && _startupGuest === "replay-desktop";
const _desktopMode = _omarchyDesktopMode || _replayDesktopMode;
const _workerQuery = _startupQuery.get("worker");
const _singleThreadForced = _workerQuery === "0" || _startupQuery.get("singlethread") === "1";
const _workerAvailable = typeof globalThis.Worker === "function";
const _workerRequested = !_singleThreadForced;
const _useCpuWorker = _workerRequested && _workerAvailable;
const _desktopPerfHooksRequested = _startupQuery.has("testHooks") && _startupQuery.has("perfHooks");
const _desktopPerfPresentRecords = [];
let _desktopPerfGuestInstructions = null;
let _desktopPerfStatsTimer = null;
if (_workerRequested && !_workerAvailable) {
  console.warn("wasm-vm: whole-machine Worker unavailable; using the main-thread fallback");
}
const _bootLinux = _useCpuWorker ? startLinuxBootWorker : startLinuxBoot;
import { createLinuxTerminal } from "./terminal.js";
import { createFileTransferUI } from "./file-transfer.js";
import { createBootProgressSurface } from "./boot-progress.js";
import { createFencedRpc, formatRpcCommand } from "./guest-rpc.js";
import { createKeyboardBridge, createWasmKeyboardAdapter } from "./src/input/keyboard.js";
import { attachKeyboardCapture, createKeyboardCapturePolicy } from "./src/input/capture.js";
import { attachHeldKeyLifecycle } from "./src/input/held-keys.js";
import { createKeyboardReconciler } from "./src/input/reconciliation.js";
import { createAutoplayPolicy } from "./src/audio/autoplay.js";
import { AudioSink } from "./src/audio/sink.js";
import { AudioCaptureRingBuffer } from "./src/audio/capture-ring.js";
import { createMicrophonePermissionController } from "./src/audio/microphone.js";
import {
  attachPointerBridge,
  createPointerBridge,
  createWasmPointerAdapter,
  POINTER_MODES,
} from "./src/input/pointer.js";
import { PresentationController } from "./src/sink/presentation.js";
import { DisplayViewportController, desktopViewportPixelMode } from "./src/sink/viewport.js";
import { CursorController } from "./src/sink/cursor-controller.js";
import { createDesktopAgentSession } from "./desktop-agent-session.js";
import { restoreDesktopThroughHost } from "./desktop-restore.js";
import { isLoopbackOrigin } from "./cold-counter-recycling.js";
import { hasOmarchyShellBar, hasDesktopPixels } from "./omarchy-desktop-readiness.js";

const RAM_MIB = 128; // matches the native CLI default, so digests/retired line up.
const TEST_RAM_MIB = 16; // mirrors the native riscv-tests harness.
const TEST_MAX_INSTRS = 1_000_000;
const SYS_EXIT = 93n;
const TAILSCALE_STATE_KEY = "wasm-vm.tailscale-state.v1";
const NETWORK_CONFIG_KEY = "wasm-vm.network-config.v1";
const NETWORK_PROVIDERS = new Set(["offline", "websocket", "tailscale", "headscale", "relay"]);
const pageVm = globalThis.vm && typeof globalThis.vm === "object" && !Array.isArray(globalThis.vm)
  ? globalThis.vm
  : {};
if (!pageVm.stats || typeof pageVm.stats !== "object" || Array.isArray(pageVm.stats)) pageVm.stats = {};
globalThis.vm = pageVm;

// E5-T09c: the page owns the visible canvas and drains FrameSink projections through a bounded,
// latest-wins requestAnimationFrame scheduler. The controller records a private latest frame so a
// WebGL context loss can replay it through Canvas2D without re-entering the guest.
const displayCanvas = document.getElementById("ide-display-canvas");
const displayStatusEl = document.getElementById("ide-display-status");
if (_desktopMode && displayCanvas) displayCanvas.tabIndex = 0;
let presentation = null;
let displayViewport = null;
if (displayCanvas) {
  try {
    presentation = new PresentationController(displayCanvas, {
      defaultBackend: "canvas2d",
      scheduleFrames: true,
      visibilityTarget: document,
      vm: pageVm,
      onPresent: _desktopPerfHooksRequested
        ? (record) => {
          _desktopPerfPresentRecords.push(record);
          if (_desktopPerfPresentRecords.length > 4096) _desktopPerfPresentRecords.shift();
        }
        : undefined,
      now: _desktopPerfHooksRequested ? () => globalThis.performance?.now?.() ?? Date.now() : undefined,
      guestInstructions: _desktopPerfHooksRequested ? () => _desktopPerfGuestInstructions : undefined,
    });
  } catch (error) {
    if (displayStatusEl) {
      displayStatusEl.textContent = `display unavailable: ${String(error?.message || error)}`;
      displayStatusEl.dataset.state = "error";
    }
  }
}
const displayViewportEl = document.getElementById("ide-display-viewport");
if (presentation && displayViewportEl) {
  displayViewport = new DisplayViewportController({ container: displayViewportEl, presentation,
    modeForRect: _desktopMode ? desktopViewportPixelMode : undefined,
    onState: (state) => {
      if (displayStatusEl && state.error) displayStatusEl.textContent = "display: " + state.error;
    },
  });
}
let pendingGpuFrame = null, gpuFrameRequest = null;
function handleDisplayFrame(frame) {
  if ((frame?.type === 'clear' || frame?.type === 'invalidate') && pendingGpuFrame) {
    pendingGpuFrame.onRetired('cancelled'); pendingGpuFrame = null;
    if (gpuFrameRequest !== null) cancelAnimationFrame(gpuFrameRequest);
    gpuFrameRequest = null;
  }
  if (typeof frame?.onRetired === 'function') {
    if (!presentation) { frame.onRetired('failed'); return false; }
    if (pendingGpuFrame) pendingGpuFrame.onRetired('superseded');
    pendingGpuFrame = frame;
    if (gpuFrameRequest === null) {
      const request = requestAnimationFrame(() => {
        if (gpuFrameRequest !== request) return;
        gpuFrameRequest = null;
        const owned = pendingGpuFrame; pendingGpuFrame = null;
        if (!owned) return;
        try {
          const before = presentation.snapshot().drawnPresents;
          const accepted = presentation.presentNow(owned);
          displayViewport?.applyCanvasStyle();
          const after = presentation.snapshot();
          owned.onRetired(accepted && after.drawnPresents > before ? 'drawn' : 'failed',
            {backend:after.backend,resourceWidth:owned.resourceWidth,resourceHeight:owned.resourceHeight});
        } catch { owned.onRetired('failed'); }
      });
      gpuFrameRequest = request;
    }
    return true;
  }
  if (!presentation) return false;
  try {
    const reached = presentation.present(frame);
    displayViewport?.applyCanvasStyle();
    if (displayStatusEl) {
      const state = presentation.snapshot();
      displayStatusEl.textContent = `${state.backend || "none"} · ${state.width}×${state.height} · ${state.successfulPresents} presents`;
      if (state.sizeMismatch) displayStatusEl.textContent += " · waiting for guest mode set";
      displayStatusEl.dataset.state = reached ? "ready" : "degraded";
    }
    return reached;
  } catch (error) {
    if (displayStatusEl) {
      displayStatusEl.textContent = `display error: ${String(error?.message || error)}`;
      displayStatusEl.dataset.state = "error";
    }
    return false;
  }
}

function emitGuestLifecycleEvent(type, detail = {}) {
  if (!_desktopMode) return;
  try { window.dispatchEvent(new CustomEvent(type, { detail })); } catch { /* UI diagnostics only */ }
}
try {
  window.__presentation = {
    controller: () => presentation,
    state: () => presentation?.snapshot?.() ?? null,
    gpuStats: () => presentation?.snapshot?.().gpu ?? null,
    viewport: () => displayViewport?.snapshot() ?? null,
    readPixels: () => presentation?.readPixels?.() ?? null,
    dispose: () => presentation?.dispose?.(),
  };
} catch { /* worker/test scope */ }
if (_desktopPerfHooksRequested) {
  try {
    window.__desktopPerf = {
      version: "e5-t25a-v1",
      presents: () => _desktopPerfPresentRecords.map((record) => ({ ...record, rect: { ...record.rect } })),
      clearPresents: () => { _desktopPerfPresentRecords.length = 0; },
      state: () => presentation?.snapshot?.() ?? null,
      controller: () => linuxCtl ?? null,
    };
  } catch { /* test-only diagnostics must never affect the page */ }
}

const networkProviderEl = document.getElementById("network-provider");
const networkWebsocketEl = document.getElementById("network-websocket-url");
const networkRelayEl = document.getElementById("network-relay-url");
const networkRelayTokenEl = document.getElementById("network-relay-token");
const tailscaleControlEl = document.getElementById("tailscale-control-url");
const tailscaleHostnameEl = document.getElementById("tailscale-hostname");
const tailscaleAuthEl = document.getElementById("tailscale-auth-key");
const tailscaleExitNodeEl = document.getElementById("tailscale-exit-node");
const tailscaleAcceptDnsEl = document.getElementById("tailscale-accept-dns");
const tailscaleStatusEl = document.getElementById("tailscale-status");
const tailscaleLoginLinkEl = document.getElementById("tailscale-login-link");
const networkHelpEl = document.getElementById("network-help");
let tailscaleLoginPopup = null;

function loadNetworkConfig() {
  try {
    const raw = localStorage.getItem(NETWORK_CONFIG_KEY);
    if (!raw) return null;
    const value = JSON.parse(raw);
    return value && typeof value === "object" && !Array.isArray(value) ? value : null;
  } catch {
    return null;
  }
}

function persistNetworkConfig() {
  try {
    localStorage.setItem(NETWORK_CONFIG_KEY, JSON.stringify({
      provider: NETWORK_PROVIDERS.has(networkProviderEl?.value) ? networkProviderEl.value : "offline",
      websocketUrl: networkWebsocketEl?.value.trim() || "",
      relayUrl: networkRelayEl?.value.trim() || "",
      controlUrl: tailscaleControlEl?.value.trim() || "",
      hostname: tailscaleHostnameEl?.value.trim() || "wasm-vm-browser",
      exitNodeId: tailscaleExitNodeEl?.value.trim() || "",
      acceptDns: Boolean(tailscaleAcceptDnsEl?.checked),
    }));
  } catch { /* storage may be unavailable */ }
}

function restoreNetworkConfig() {
  const saved = loadNetworkConfig();
  if (!saved) return;
  if (NETWORK_PROVIDERS.has(saved.provider) && networkProviderEl) networkProviderEl.value = saved.provider;
  if (typeof saved.websocketUrl === "string" && networkWebsocketEl) networkWebsocketEl.value = saved.websocketUrl;
  if (typeof saved.relayUrl === "string" && networkRelayEl) networkRelayEl.value = saved.relayUrl;
  if (typeof saved.controlUrl === "string" && tailscaleControlEl) tailscaleControlEl.value = saved.controlUrl;
  if (typeof saved.hostname === "string" && saved.hostname && tailscaleHostnameEl) tailscaleHostnameEl.value = saved.hostname;
  if (typeof saved.exitNodeId === "string" && tailscaleExitNodeEl) tailscaleExitNodeEl.value = saved.exitNodeId;
  if (typeof saved.acceptDns === "boolean" && tailscaleAcceptDnsEl) tailscaleAcceptDnsEl.checked = saved.acceptDns;
}

restoreNetworkConfig();

function refreshNetworkHelp() {
  if (!networkHelpEl) return;
  const provider = networkProviderEl?.value ?? "offline";
  networkHelpEl.textContent = provider === "tailscale"
    ? "Public Tailscale signs in at login.tailscale.com and uses the public DERP map."
    : provider === "headscale"
      ? "Private Headscale uses the same Tailscale client against the control server above."
      : provider === "websocket"
        ? "WebSocket is the default browser transport; configure its endpoint before booting."
        : provider === "relay"
          ? "Private wvrelay is an advanced compatibility transport, separate from Headscale."
          : "Offline keeps the guest on its local network only.";
}

for (const element of [
  networkProviderEl,
  networkWebsocketEl,
  networkRelayEl,
  tailscaleControlEl,
  tailscaleHostnameEl,
  tailscaleExitNodeEl,
  tailscaleAcceptDnsEl,
]) {
  element?.addEventListener("change", () => {
    persistNetworkConfig();
    refreshNetworkHelp();
    if (element === networkProviderEl && linuxCtl && tailscaleStatusEl) {
      const labels = {
        offline: "Offline",
        websocket: "WebSocket",
        tailscale: "Public Tailscale",
        headscale: "Private Headscale",
        relay: "Private wvrelay",
      };
      tailscaleStatusEl.textContent = `${labels[networkProviderEl.value] ?? "Network"} selected; reboot the guest to apply it.`;
    }
  });
}
refreshNetworkHelp();

function showTailscaleLoginUrl(rawUrl) {
  if (typeof rawUrl !== "string" || !rawUrl.trim()) {
    if (tailscaleLoginLinkEl) tailscaleLoginLinkEl.hidden = true;
    return;
  }
  let url;
  try {
    url = new URL(rawUrl, location.href);
    if (url.protocol !== "https:" && url.protocol !== "http:") throw new Error("unsupported login URL");
  } catch {
    if (tailscaleStatusEl) tailscaleStatusEl.textContent = "Tailscale returned an invalid login URL.";
    if (tailscaleLoginLinkEl) tailscaleLoginLinkEl.hidden = true;
    return;
  }
  if (tailscaleLoginLinkEl) {
    tailscaleLoginLinkEl.href = url.href;
    tailscaleLoginLinkEl.hidden = false;
  }
  // Match almostnode's browser adapter: open a named popup once, then let the control plane
  // redirect it. Popup blockers are handled by the visible fallback link rather than by retrying
  // through another provider.
  try {
    if (!tailscaleLoginPopup || tailscaleLoginPopup.closed) {
      tailscaleLoginPopup = window.open("about:blank", "wasm-vm-tailscale-login", "popup,width=460,height=640");
    }
    if (tailscaleLoginPopup && !tailscaleLoginPopup.closed) {
      tailscaleLoginPopup.location.replace(url.href);
      tailscaleLoginPopup.focus?.();
    }
  } catch {
    // The link remains available when the browser blocks scripted popups.
  }
}

function loadTailscaleState() {
  try {
    const raw = localStorage.getItem(TAILSCALE_STATE_KEY);
    if (!raw) return null;
    const state = JSON.parse(raw);
    if (!state || typeof state !== "object" || Array.isArray(state) ||
        !Object.values(state).every((value) => typeof value === "string")) {
      throw new Error("invalid state shape");
    }
    return state;
  } catch {
    try { localStorage.removeItem(TAILSCALE_STATE_KEY); } catch { /* storage may be unavailable */ }
    return null;
  }
}

globalThis.__wasmVmTailscaleEvent = (message) => {
  if (!message || typeof message !== "object") return;
  try {
    if (message.type === "storageUpdate") {
      const snapshot = message.snapshot;
      if (snapshot && Object.keys(snapshot).length) {
        localStorage.setItem(TAILSCALE_STATE_KEY, JSON.stringify(snapshot));
      } else {
        localStorage.removeItem(TAILSCALE_STATE_KEY);
      }
      return;
    }
    if (message.type === "status") {
      // Once provisioning has started, remove the one-time key from the DOM as well as Worker/Go.
      if (tailscaleAuthEl) tailscaleAuthEl.value = "";
      const status = message.status ?? {};
      const self = status.netMap?.self;
      const identity = self?.name ? ` · ${self.name}${self.addresses?.length ? ` (${self.addresses.join(", ")})` : ""}` : "";
      if (tailscaleStatusEl) tailscaleStatusEl.textContent = `Tailscale: ${status.state ?? "unknown"}${identity}`;
      if (status.loginUrl) showTailscaleLoginUrl(status.loginUrl);
      else if (status.state === "Running" || status.state === "Stopped" || status.state === "NoState") {
        if (tailscaleLoginLinkEl) tailscaleLoginLinkEl.hidden = true;
      }
      return;
    }
    if (message.type === "failed" && tailscaleStatusEl) {
      tailscaleStatusEl.textContent = `Tailscale failed: ${message.error?.message ?? "provider stopped"}`;
      return;
    }
    if (message.type === "flowError" && tailscaleStatusEl) {
      const phase = message.phase ? ` ${message.phase}` : "";
      tailscaleStatusEl.textContent =
        `Tailscale ${message.transport ?? "flow"} ${message.stream ?? "?"}${phase} failed: ${message.message ?? "connection failed"}`;
    }
  } catch (error) {
    console.warn("wasm-vm: could not apply Tailscale UI/storage event:", error?.message || error);
    if (tailscaleStatusEl) tailscaleStatusEl.textContent = `Tailscale status update failed: ${error?.message || error}`;
  }
};

async function sendTailscaleCommand(command) {
  return linuxCtl?.backend === "whole-machine-worker"
    ? linuxCtl.tailscaleCommand(command)
    : tailscaleCommand(command);
}

document.getElementById("tailscale-login")?.addEventListener("click", async () => {
  try {
    if (networkProviderEl && !["tailscale", "headscale"].includes(networkProviderEl.value)) {
      networkProviderEl.value = "tailscale";
      if (tailscaleStatusEl) {
        tailscaleStatusEl.textContent = linuxCtl
          ? "Tailscale selected; reboot the guest to apply this network provider, then log in."
          : "Tailscale selected; boot the guest to start the Tailscale Worker, then log in.";
      }
      if (linuxCtl) return;
    }
    if (!await sendTailscaleCommand("login") && tailscaleStatusEl) {
      tailscaleStatusEl.textContent = "Boot with the Tailscale provider before requesting login.";
    }
  } catch (error) {
    if (tailscaleStatusEl) tailscaleStatusEl.textContent = `Tailscale login failed: ${error?.message || error}`;
  }
});
document.getElementById("tailscale-logout")?.addEventListener("click", async () => {
  try {
    localStorage.removeItem(TAILSCALE_STATE_KEY);
    if (tailscaleAuthEl) tailscaleAuthEl.value = "";
    if (tailscaleLoginLinkEl) tailscaleLoginLinkEl.hidden = true;
    try { tailscaleLoginPopup?.close?.(); } catch { /* popup may already be gone */ }
    tailscaleLoginPopup = null;
    const sent = await sendTailscaleCommand("logout");
    if (tailscaleStatusEl) {
      tailscaleStatusEl.textContent = sent
        ? "Tailscale logout/revocation requested; persisted browser state cleared."
        : "Persisted browser state cleared; no active Tailscale Worker.";
    }
  } catch (error) {
    if (tailscaleStatusEl) tailscaleStatusEl.textContent = `Tailscale logout failed: ${error?.message || error}`;
  }
});

// E2-T22: the terminal + its UART input bridge (fit addon, backpressure queue, key policy) live
// in terminal.js. `term` is the raw xterm.js instance the ELF-console paths keep writing to.
const ui = createLinuxTerminal(document.getElementById("term"));
const term = ui.term;

// E5-T20d: construct the shared audio context/ring early so guest PCM can be discarded while the
// browser keeps the context suspended. T20e connects the same sink to the guest's producer path;
// this layer owns only the visible autoplay state and the one gesture → resume transition.
const audioAutoplayBadge = document.getElementById("audio-autoplay-badge");
const audioCaptureEnabled = new URLSearchParams(location.search).has("audioCapture");
// E5-T21b: the query opt-in only changes the guest device's creation-time PCM advertisement. It
// does not request microphone permission or start a host capture pipeline.
const micEnabled = new URLSearchParams(location.search).has("enableMic");
const audioRateQuery = Number(new URLSearchParams(location.search).get("audioRate"));
const audioRequestedSampleRateHz = [44_100, 48_000].includes(audioRateQuery)
  ? audioRateQuery
  : 48_000;
const audioCaptureBlocks = [];
let audioSink = null;
let audioAutoplayPolicy = null;
let audioReady = Promise.resolve(false);
let audioPipelineReady = false;
const microphoneSampleRateHz = 48_000;
let microphoneRing = null;
if (micEnabled && typeof globalThis.SharedArrayBuffer === "function") {
  try {
    microphoneRing = AudioCaptureRingBuffer.allocate({ capacityFrames: 16_384 });
  } catch { /* the UI remains honest: a missing SAB path cannot claim live capture */ }
}

function showAudioAutoplayUnavailable() {
  if (!audioAutoplayBadge) return;
  audioAutoplayBadge.dataset.audioState = "unavailable";
  audioAutoplayBadge.textContent = "Audio unavailable — use a browser with AudioContext support.";
  audioAutoplayBadge.hidden = false;
}

function publishAudioGlobals() {
  window.__audioAutoplayPolicy = audioAutoplayPolicy;
  window.__audioSink = audioSink;
  window.__audioCapture = audioCaptureBlocks;
  window.__audioCaptureRing = microphoneRing;
}

function installContextOnlyAudioPolicy(context = null) {
  audioSink = null;
  audioPipelineReady = false;
  try {
    const fallbackContext = context ?? new globalThis.AudioContext({ sampleRate: 48_000 });
    audioAutoplayPolicy = createAutoplayPolicy({
      context: fallbackContext,
      sampleRateHz: Number(fallbackContext.sampleRate) || 48_000,
      badge: audioAutoplayBadge,
      target: document,
    });
    audioAutoplayPolicy.start();
    audioReady = Promise.resolve(false);
  } catch {
    audioAutoplayPolicy = null;
    audioReady = Promise.resolve(false);
    showAudioAutoplayUnavailable();
  }
  publishAudioGlobals();
}

function installAudioAutoplayPolicy() {
  if (typeof globalThis.AudioContext !== "function") {
    showAudioAutoplayUnavailable();
    audioReady = Promise.resolve(false);
    publishAudioGlobals();
    return;
  }
  try {
    const candidate = new AudioSink({
      vm: pageVm,
      requestedSampleRateHz: audioRequestedSampleRateHz,
      capture: audioCaptureEnabled,
      onCapture: (block) => {
        // Capture is a bounded test-only observability seam. Production pages leave it disabled;
        // proof pages retain enough cloned worklet quanta for sample/spectrum checks without an
        // unbounded message queue.
        if (audioCaptureBlocks.length < 32_000 && block?.samples instanceof Float32Array) {
          audioCaptureBlocks.push({ frames: Number(block.frames) || 0, samples: block.samples });
        }
      },
    });
    audioSink = candidate;
    audioAutoplayPolicy = createAutoplayPolicy({
      context: candidate.context,
      ring: candidate.ring,
      sampleRateHz: candidate.sampleRateHz,
      clockBuffer: candidate.clockBuffer,
      onUnlocked: async () => {
        // Resume can resolve before the next page task (including a guest's first PCM fill). Wait
        // briefly for that first published block so the AudioWorklet cannot burn an unobservable
        // empty quantum between the gesture and the producer; an actually silent guest still gets
        // a bounded attach rather than waiting indefinitely.
        const deadline = performance.now() + 50;
        while (candidate.ring.fillFrames === 0 && performance.now() < deadline) {
          await new Promise((resolve) => setTimeout(resolve, 1));
        }
        await candidate.connect();
      },
      badge: audioAutoplayBadge,
      target: document,
    });
    audioAutoplayPolicy.start();
    // Constructing an AudioWorkletNode can run its process callback even when Chrome reports the
    // context as running before a user gesture. Keep the node absent while locked; the policy's
    // post-resume hook creates it on the gesture that actually unlocks audio.
    audioReady = Promise.resolve().then(() => {
      audioPipelineReady = true;
      publishAudioGlobals();
      return true;
    });
  } catch {
    // A browser may expose AudioContext but no SharedArrayBuffer support. Keep the unlock UX honest
    // and omit the audio bridge instead of silently pretending that PCM is playing.
    installContextOnlyAudioPolicy();
  }
}

installAudioAutoplayPolicy();
publishAudioGlobals();
const fileTransferUI = createFileTransferUI({
  root: document.getElementById("file-transfer"),
  FileSha256,
});
if (new URLSearchParams(location.search).has("testHooks")) {
  globalThis.__wasmVmFileTransferUI = fileTransferUI;
  globalThis.__wasmVmFileSha256 = FileSha256;
}

// E5-T12c: the terminal owns a visible keyboard-capture policy. The policy runs on the terminal
// host in capture phase, ahead of xterm's handlers, while leaving the existing serial onData path
// intact. Physical transitions additionally flow through the T11 evdev bridge once a guest boots;
// the serial getty remains the byte-oriented foreground console used by the demo.
const keyboardHost = _desktopMode ? displayCanvas : document.getElementById("term");
const keyboardStateEl = document.getElementById("ide-keyboard-state");
const keyboardToggle = document.getElementById("ide-keyboard-toggle");
const keyboardReleaseButton = document.getElementById("ide-keyboard-release");
const keyboardDebugEl = document.getElementById("ide-keyboard-debug");
const keyboardDiagnostics = [];
const keyboardFrames = [];
let reservedViewToggleCount = 0;
let keyboardBridge = null;
let keyboardReconciler = null;
let keyboardLedState = { numLock: false, capsLock: false, scrollLock: false };
let keyboardLedPollTimer = null;
let keyboardReleaseCount = 0;
let keyboardLastReleaseReason = null;
let keyboardSuppressLateKeyups = false;

function setKeyboardIndicator(captured) {
  const mode = captured ? "captured" : "browser";
  if (keyboardStateEl) {
    keyboardStateEl.textContent = `Keyboard: ${mode}`;
    keyboardStateEl.dataset.captured = String(captured);
  }
  if (keyboardToggle) {
    keyboardToggle.textContent = `Capture: ${captured ? "on" : "off"}`;
    keyboardToggle.setAttribute("aria-pressed", String(captured));
  }
  document.documentElement.dataset.keyboardCapture = captured ? "on" : "off";
}

function keyboardDebugSnapshot() {
  const held = keyboardBridge?.heldCodes?.() ?? [];
  const stats = keyboardReconciler?.stats?.() ?? {
    modifierRepairs: 0,
    lockRepairs: 0,
    pendingLockRepairs: [],
  };
  return {
    held,
    modifierRepairs: stats.modifierRepairs ?? 0,
    lockRepairs: stats.lockRepairs ?? 0,
    pendingLockRepairs: stats.pendingLockRepairs ?? [],
    releaseCount: keyboardReleaseCount,
    lastReleaseReason: keyboardLastReleaseReason,
    leds: { ...keyboardLedState },
  };
}

function updateKeyboardDebug() {
  const snapshot = keyboardDebugSnapshot();
  const repairs = snapshot.modifierRepairs + snapshot.lockRepairs;
  if (keyboardDebugEl) {
    keyboardDebugEl.textContent = `Held: ${snapshot.held.length ? snapshot.held.join(", ") : "none"} · repairs: ${repairs}`;
    keyboardDebugEl.dataset.heldCount = String(snapshot.held.length);
    keyboardDebugEl.dataset.modifierRepairs = String(snapshot.modifierRepairs);
    keyboardDebugEl.dataset.lockRepairs = String(snapshot.lockRepairs);
    keyboardDebugEl.dataset.pendingLocks = snapshot.pendingLockRepairs.map((entry) => entry.kind).join(",");
    keyboardDebugEl.title = snapshot.pendingLockRepairs.length > 0
      ? `Pending lock feedback: ${snapshot.pendingLockRepairs.map((entry) => entry.kind).join(", ")}`
      : "No pending lock-key feedback";
  }
  try { window.__keyboardDebug = snapshot; } catch { /* page-only diagnostics */ }
}

const keyboardCapture = createKeyboardCapturePolicy({
  initialCaptured: true,
  // xterm's printable ASCII path intentionally waits for keypress/input after keydown. Let that
  // target keep its native sequence for letters and Space; xterm cancels it after converting to
  // serial bytes. Canvas and other guest surfaces still receive the ordinary capture decision.
  preserveDefault: (event) => event?.target?.classList?.contains("xterm-helper-textarea") && (
    event?.code === "Space" || /^[A-Za-z]$/.test(event?.key || "")
  ),
  onGuestEvent: (event) => {
    // A lifecycle release can race the browser's queued keyup for the physical keys that were
    // just cleared. Ignore that tail until the next real keydown; otherwise reconciliation would
    // observe a still-down host modifier on the late dependent keyup and immediately re-press it.
    if (event?.type === "keydown") keyboardSuppressLateKeyups = false;
    if (event?.type === "keyup" && keyboardSuppressLateKeyups) {
      return { forwarded: false, reason: "lifecycle-keyup-suppressed" };
    }
    return keyboardReconciler?.handleKeyEvent(event) ?? keyboardBridge?.handleKeyEvent(event);
  },
  onReserved: (event) => {
    reservedViewToggleCount += 1;
    try { window.__keyboardReservedToggles = reservedViewToggleCount; } catch { /* page-only hook */ }
    try {
      window.dispatchEvent(new CustomEvent("wvm:reserved-view-toggle", {
        detail: { code: event?.code || "Backquote" },
      }));
    } catch { /* the hook is optional in non-browser fixtures */ }
  },
  onDiagnostic: (entry) => {
    keyboardDiagnostics.push(entry);
    if (keyboardDiagnostics.length > 256) keyboardDiagnostics.shift();
  },
  onStateChange: setKeyboardIndicator,
});
if (keyboardHost) attachKeyboardCapture(keyboardHost, keyboardCapture, { capture: true });

function stopKeyboardLedPoll() {
  if (keyboardLedPollTimer !== null) {
    clearTimeout(keyboardLedPollTimer);
    keyboardLedPollTimer = null;
  }
}

function startKeyboardLedPoll(controller) {
  stopKeyboardLedPoll();
  const poll = async () => {
    if (linuxCtl !== controller || !keyboardReconciler) return;
    try {
      const state = await controller.keyboardLedState?.();
      if (state && typeof state === "object") {
        keyboardLedState = {
          numLock: state.numLock === true,
          capsLock: state.capsLock === true,
          scrollLock: state.scrollLock === true,
        };
        updateKeyboardDebug();
      }
    } catch {
      // LED polling is advisory; the next KeyboardEvent still supplies host modifier state.
    }
    if (linuxCtl === controller && keyboardReconciler) {
      keyboardLedPollTimer = setTimeout(() => void poll(), 250);
    }
  };
  void poll();
}

function releaseKeyboardState(reason = "manual") {
  keyboardReleaseCount += 1;
  keyboardLastReleaseReason = reason;
  keyboardSuppressLateKeyups = true;
  try { keyboardBridge?.releaseAll?.(); } catch { /* teardown may race a stopped controller */ }
  keyboardCapture.clearTransientState();
  updateKeyboardDebug();
}

function setKeyboardCaptured(value) {
  const next = keyboardCapture.setCaptured(value);
  if (!next) releaseKeyboardState("capture-off");
  updateKeyboardDebug();
  return next;
}

keyboardToggle?.addEventListener("click", () => setKeyboardCaptured(!keyboardCapture.isCaptured()));
keyboardReleaseButton?.addEventListener("click", () => releaseKeyboardState("panic-button"));
const detachKeyboardLifecycle = attachHeldKeyLifecycle({ releaseAll: releaseKeyboardState });
try {
  window.__keyboardCapture = {
    isCaptured: () => keyboardCapture.isCaptured(),
    setCaptured: setKeyboardCaptured,
    toggle: () => setKeyboardCaptured(!keyboardCapture.isCaptured()),
    heldCodes: () => keyboardBridge?.heldCodes?.() ?? [],
    heldSnapshot: () => keyboardBridge?.heldSnapshot?.() ?? [],
    releaseAll: () => releaseKeyboardState("manual"),
    stats: keyboardDebugSnapshot,
    lastReleaseReason: () => keyboardLastReleaseReason,
    pendingModifierCodes: () => keyboardCapture.pendingModifierCodes(),
    passthroughCodes: () => keyboardCapture.passthroughCodes(),
    reservedCodes: () => keyboardCapture.reservedCodes(),
    diagnostics: () => [...keyboardDiagnostics],
    frames: () => [...keyboardFrames],
  };
  window.__keyboardReservedToggles = reservedViewToggleCount;
} catch { /* page-only diagnostics */ }
updateKeyboardDebug();

const runBtn = document.getElementById("run");
const resetBtn = document.getElementById("reset");
const fileInput = document.getElementById("file");

// E2-T21: boot unmodified Linux in the browser via the loading pipeline (loader.js).
const bootLinuxBtn = document.getElementById("boot-linux");
const bootProgressEl = document.getElementById("boot-progress");
// E3-T24a: the typed, monotonic, byte-weighted boot-progress surface (additive to the per-role text).
const bootProgress = createBootProgressSurface({
  bar: document.getElementById("boot-progress-bar"),
  label: document.getElementById("boot-progress-label"),
  root: document.getElementById("boot-progress-surface"),
});
// E3-T11: the primary Alpine button boots the production chunked image. The full 512 MiB image
// remains an explicit debug fallback; it is no longer the default user path.
const bootAlpineBtn = document.getElementById("boot-alpine");
const bootAlpineFullBtn = document.getElementById("boot-alpine-full");
let linuxCtl = null;
let sessionLibrary = null;
let linuxBootPromise = null;
let linuxBootRequest = null;
let linuxActiveRequest = null;
let linuxBootGeneration = 0;
let diagnosticJitStatsTimer = null;
const linuxControllerTeardowns = new WeakMap();
const linuxRetiringRequests = new WeakSet();
const bootBtns = [bootLinuxBtn, bootAlpineBtn, bootAlpineFullBtn];
const microphoneStateEl = document.getElementById("ide-microphone-state");
const pendingMicrophoneEvents = [];
let desktopAgentSession = null;

function guestSession() {
  const request = linuxActiveRequest ?? linuxBootRequest;
  return linuxRequestIsCurrent(request) ? { key: request.key, generation: request.generation } : null;
}

function linuxRequestIsCurrent(request) {
  return Boolean(request) && (linuxActiveRequest ?? linuxBootRequest) === request &&
    !linuxRetiringRequests.has(request);
}

function updateMicrophoneIndicator(snapshot = microphoneCapture?.snapshot?.()) {
  if (!snapshot) return;
  const state = snapshot.state || "off";
  const text = state === "live"
    ? "Microphone: live"
    : state === "denied"
      ? "Microphone: denied — retry capture"
      : state === "revoked"
        ? "Microphone: revoked — retry capture"
        : snapshot.pending
          ? "Microphone: off — permission pending"
          : "Microphone: off";
  if (microphoneStateEl) {
    microphoneStateEl.textContent = text;
    microphoneStateEl.dataset.state = state;
    microphoneStateEl.dataset.pending = String(Boolean(snapshot.pending));
  }
  document.documentElement.dataset.microphoneState = state;
  document.documentElement.dataset.microphonePending = String(Boolean(snapshot.pending));
}

function notifyMicrophoneGuest(event) {
  const controller = linuxCtl;
  if (!controller) {
    pendingMicrophoneEvents.push(event);
    return null;
  }
  try { return controller.notifyCaptureEvent?.(event); } catch { return null; }
}

function flushMicrophoneGuestEvents(controller) {
  if (!controller || pendingMicrophoneEvents.length === 0) return;
  const events = pendingMicrophoneEvents.splice(0);
  for (const event of events) {
    try {
      const result = controller.notifyCaptureEvent?.(event);
      result?.catch?.(() => {});
    } catch { /* an owner replacement can retire the guest during notification */ }
  }
}

const microphoneCapture = createMicrophonePermissionController({
  enabled: micEnabled,
  ring: microphoneRing,
  sampleRateHz: microphoneSampleRateHz,
  notifyGuest: notifyMicrophoneGuest,
  onStateChange: updateMicrophoneIndicator,
});
updateMicrophoneIndicator();
try {
  window.__microphone = {
    state: () => microphoneCapture.snapshot(),
    onPcmStart: (info) => microphoneCapture.onPcmStart(info),
    retry: () => microphoneCapture.retry(),
    reset: () => microphoneCapture.reset(),
  };
} catch { /* page-only diagnostics */ }

// E5-T14b: route the terminal/desktop pointer surface to the two guest-visible T14a devices. The
// adapter is deliberately dynamic because the controller is replaced on every boot and may be a
// direct WasmLinux object or a whole-machine Worker proxy. Pointer frames remain no-ops before a
// guest is live, while the mode/Pointer Lock state remains inspectable for UI and tests.
const pointerHost = _desktopMode ? displayCanvas : document.getElementById("term");
const pointerStateEl = document.getElementById("ide-pointer-state");
const pointerToggle = document.getElementById("ide-pointer-toggle");
const pointerDebugEl = document.getElementById("ide-pointer-debug");
const cursorOverlayParent = _desktopMode
  ? document.getElementById("ide-display-viewport")
  : pointerHost;
const pointerDiagnostics = [];
const pointerFrames = [];
const cursorDiagnostics = [];
const cursorController = new CursorController({
  target: pointerHost,
  overlayParent: cursorOverlayParent,
  documentTarget: document,
  onDiagnostic: (entry) => {
    cursorDiagnostics.push(entry);
    if (cursorDiagnostics.length > 256) cursorDiagnostics.shift();
  },
  // E5-T36a: the guest's idle waits so far, asked through the same ordered channel the pointer
  // events take, so the answer is from after everything sent before the question. Only a
  // paced guest reports idle waits; without them the controller is told there is no counter.
  guestIdleCount: async () => {
    const stats = await linuxCtl?.schedulerStats?.() ?? null;
    return stats?.idleYield === true && Number.isFinite(stats.idleSleeps) ? stats.idleSleeps : null;
  },
});
const pointerControllerProxy = {
  sendTabletEvent: (...args) => linuxCtl?.sendTabletEvent?.(...args),
  syncTablet: () => linuxCtl?.syncTablet?.(),
  sendMouseEvent: (...args) => linuxCtl?.sendMouseEvent?.(...args),
  syncMouse: () => linuxCtl?.syncMouse?.(),
};

function updatePointerIndicator(snapshot = pointerBridge?.state?.()) {
  if (!snapshot) return;
  try { cursorController.setPointerState(snapshot); } catch (error) {
    cursorDiagnostics.push({ reason: "cursor-pointer-state-error", error: String(error?.message || error) });
    if (cursorDiagnostics.length > 256) cursorDiagnostics.shift();
  }
  const relative = snapshot.mode === POINTER_MODES.RELATIVE;
  if (pointerStateEl) {
    pointerStateEl.textContent = `Pointer: ${relative ? "relative" : "absolute"}`;
    pointerStateEl.dataset.mode = snapshot.mode;
    pointerStateEl.dataset.locked = String(snapshot.pointerLocked);
  }
  if (pointerToggle) {
    pointerToggle.textContent = relative ? "Pointer: relative" : "Pointer: absolute";
    pointerToggle.setAttribute("aria-pressed", String(relative));
    pointerToggle.disabled = !linuxCtl;
  }
  if (pointerDebugEl) {
    const wheel = snapshot.wheelRemainders || { horizontal: 0, vertical: 0 };
    pointerDebugEl.textContent = `Buttons: ${snapshot.heldButtons.length || "none"} · frames: ${pointerFrames.length} · wheel: ${wheel.horizontal}/${wheel.vertical}`;
    pointerDebugEl.dataset.heldCount = String(snapshot.heldButtons.length);
    pointerDebugEl.dataset.frameCount = String(pointerFrames.length);
    pointerDebugEl.dataset.wheelHorizontal = String(wheel.horizontal);
    pointerDebugEl.dataset.wheelVertical = String(wheel.vertical);
    pointerDebugEl.dataset.locked = String(snapshot.pointerLocked);
  }
  document.documentElement.dataset.pointerMode = snapshot.mode;
}

const pointerBridge = createPointerBridge(createWasmPointerAdapter(pointerControllerProxy), {
  target: pointerHost,
  documentTarget: document,
  isReady: () => Boolean(linuxCtl),
  getRect: () => pointerHost?.getBoundingClientRect?.() ?? null,
  onDiagnostic: (entry) => {
    pointerDiagnostics.push(entry);
    if (pointerDiagnostics.length > 256) pointerDiagnostics.shift();
  },
  onFrame: (frame) => {
    pointerFrames.push(frame);
    if (pointerFrames.length > 512) pointerFrames.shift();
    // E5-T36a: the guest-space position just sent (only absolute frames carry coordinates), for
    // inferring the hotspot of a cursor image the device did not describe. The absolute axes
    // span the guest output; the controller starts inference over when that output changes size.
    const sent = frame?.coordinates;
    const guest = presentation?.snapshot?.();
    if (sent && guest?.width > 0 && guest?.height > 0) {
      cursorController.notePointer(
        Math.floor((sent.x * guest.width) / 32768), Math.floor((sent.y * guest.height) / 32768),
        guest.width, guest.height);
    }
    updatePointerIndicator();
  },
  onStateChange: updatePointerIndicator,
});
const detachPointerBridge = pointerHost
  ? attachPointerBridge(pointerHost, pointerBridge, { documentTarget: document, windowTarget: window })
  : () => {};
pointerToggle?.addEventListener("click", () => {
  if (linuxCtl) pointerBridge.toggleMode();
});
try {
  window.__pointer = {
    mode: () => pointerBridge.mode(),
    state: () => pointerBridge.state(),
    setMode: (mode, options) => pointerBridge.setMode(mode, options),
    toggle: () => pointerBridge.toggleMode(),
    requestRelative: () => pointerBridge.requestRelative(),
    exitRelative: () => pointerBridge.exitRelative(),
    handleWheel: (event) => pointerBridge.handleWheel(event),
    handleFocusLoss: (reason) => pointerBridge.handleFocusLoss(reason),
    heldButtons: () => pointerBridge.heldButtons(),
    wheelRemainders: () => pointerBridge.wheelRemainders(),
    diagnostics: () => [...pointerDiagnostics],
    frames: () => [...pointerFrames],
  };
} catch { /* page-only diagnostics */ }
try {
  window.__cursor = {
    state: () => cursorController.snapshot(),
    descriptor: () => cursorController.descriptor(),
    handle: (event) => cursorController.handle(event),
    diagnostics: () => [...cursorDiagnostics],
    reset: () => cursorController.reset(),
    // Forget the hotspots inferred so far (E5-T36a's browser proof: several "first time"
    // approaches). The positions sent are kept.
    resetHotspotInference: () => cursorController.resetHotspotInference(),
  };
} catch { /* page-only diagnostics */ }
updatePointerIndicator();

function teardownLinuxController(controller, { natural = false } = {}) {
  if (!controller) return Promise.resolve();
  const prior = linuxControllerTeardowns.get(controller);
  if (prior) return prior;
  // The whole-machine runtime owns release/close before natural DONE and terminates immediately
  // afterward, so never send post-termination RPCs. Main-thread controllers still need their
  // idempotent stop/release/close sequence on every terminal outcome.
  const teardown = natural && controller.backend === "whole-machine-worker"
    ? Promise.resolve()
    : stopLinuxController(controller);
  linuxControllerTeardowns.set(controller, teardown);
  return teardown;
}

function clearLinuxOwnerUi({ clearBootError = true } = {}) {
  cancelActiveStream?.();
  rejectPendingGuestExecs();
  // The controller has already been stopped by the time owner UI is cleared. Drop the bridge
  // without sending post-termination key-up RPCs; the capture policy resets transient state when
  // the next boot installs a fresh bridge.
  stopKeyboardLedPoll();
  try { desktopAgentSession?.close("desktop controller retired"); } catch { /* teardown may already be closed */ }
  desktopAgentSession = null;
  try {
    if (window.__agentChannel) window.__agentChannel = null;
    if (window.__desktopAgentChannel) window.__desktopAgentChannel = null;
  } catch { /* page-only diagnostic */ }
  try { keyboardBridge?.resetHeld?.(); } catch { /* a failed controller may already be gone */ }
  keyboardBridge = null;
  keyboardReconciler = null;
  keyboardLedState = { numLock: false, capsLock: false, scrollLock: false };
  keyboardCapture.clearTransientState();
  keyboardSuppressLateKeyups = false;
  keyboardLastReleaseReason = "controller-retired";
  updateKeyboardDebug();
  pendingMicrophoneEvents.length = 0;
  microphoneCapture.reset();
  updateMicrophoneIndicator();
  try { pointerBridge?.reset?.({ emit: false, exitLock: true }); } catch { /* pointer lock may already be gone */ }
  try { cursorController.reset(); } catch { /* a failed controller may already be gone */ }
  updatePointerIndicator();
  ui.detachSink();
  fileTransferUI.attachController(null);
  clearInterval(gpuStatsTimer);
  gpuStatsTimer = null;
  if (diagnosticJitStatsTimer !== null) {
    clearInterval(diagnosticJitStatsTimer);
  diagnosticJitStatsTimer = null;
  }
  if (_desktopPerfStatsTimer !== null) {
    clearInterval(_desktopPerfStatsTimer);
    _desktopPerfStatsTimer = null;
  }
  _desktopPerfGuestInstructions = null;
  // Quota/read-only controls are controller capabilities, not ordinary page chrome. Destroy their
  // children and generation marker when the owner retires so a visible or retained old button can
  // never act on whichever controller happens to occupy the global slot next.
  for (const id of ["quota-dialog", "ro-banner"]) {
    const control = document.getElementById(id);
    if (!control) continue;
    control.style.display = "none";
    control.replaceChildren();
    delete control.dataset.linuxOwnerGeneration;
    if (id === "quota-dialog") delete control.dataset.hits;
  }
  try { window.__linuxOwnerUiForTest = null; } catch { /* page-only diagnostic */ }
  for (const key of [
    "linuxManifest", "linuxBackend", "jitPolicy", "jitResidency", "jitThreshold", "jitJalr", "jitRegion", "jitColdCounterRecycling", "interpreter", "jitStats",
  ]) {
    delete document.documentElement.dataset[key];
  }
  try {
    window.__jit = null;
    window.__executionPolicy = null;
  } catch { /* page-only diagnostics */ }
  if (clearBootError) lastBootError = null;
  setRunBanner(null);
  setGuestChip(null);
  resetGuestReady();
}

function clearLinuxControllerOwner(controller) {
  // Cleanup can race a replacement boot. Only the controller that still owns the page may clear
  // shared UI/metadata; a late DONE from an older generation must leave the replacement untouched.
  if (!controller || linuxCtl !== controller) return false;
  linuxCtl = null;
  displayViewport?.setController(null);
  linuxActiveRequest = null;
  try {
    if (window.__linuxCtl === controller) window.__linuxCtl = null;
  } catch { /* page-only diagnostic */ }
  clearLinuxOwnerUi();
  sessionLibrary?.ownerChanged();
  return true;
}

function clearLinuxBootClaim(request) {
  // A constructor/pre-READY rejection has no controller yet, but onClaim already owns the visible
  // guest/manifest/banner. Clear that claim only while it is still the current unowned generation;
  // preserve lastBootError so the initiating caller receives the typed boot failure.
  if (!request || linuxCtl ||
      (linuxBootRequest !== request && linuxActiveRequest !== request)) return false;
  if (linuxBootRequest === request) linuxBootRequest = null;
  if (linuxActiveRequest === request) linuxActiveRequest = null;
  clearLinuxOwnerUi({ clearBootError: false });
  return true;
}

async function retireLinuxController(controller, { natural = false } = {}) {
  // Fence agent writes immediately, including reconnect timers while teardown is still pending.
  if (controller && linuxCtl === controller) {
    const request = linuxActiveRequest ?? linuxBootRequest;
    if (request) linuxRetiringRequests.add(request);
    desktopAgentSession?.close("desktop controller retiring");
  }
  let cleanupError = null;
  try {
    await teardownLinuxController(controller, { natural });
  } catch (error) {
    cleanupError = error;
  }
  const cleared = clearLinuxControllerOwner(controller);
  if (cleanupError) throw cleanupError;
  return cleared;
}

function linuxRequestCanRenderOwnerUi(request, controller) {
  if (!request) return false;
  if (controller) return linuxCtl === controller && linuxActiveRequest === request;
  // Storage/writer callbacks may fire while _bootLinux is still acquiring the lock, before its
  // controller Promise resolves. Only the currently claimed, controller-less boot may render then.
  return !linuxCtl && linuxBootRequest === request;
}

function markLinuxOwnerControl(element, request) {
  element.dataset.linuxOwnerGeneration = String(request.generation);
}

function linuxOwnerControlIsCurrent(element, request, controller) {
  return element?.dataset.linuxOwnerGeneration === String(request.generation) &&
    linuxRequestCanRenderOwnerUi(request, controller);
}

function renderLinuxQuotaDialog(request, getController, { usage, quota, unsaved }) {
  const controller = getController();
  if (!linuxRequestCanRenderOwnerUi(request, controller)) return;
  const el = document.getElementById("quota-dialog");
  if (!el) return;
  markLinuxOwnerControl(el, request);
  const pct = quota ? `${((usage / quota) * 100) | 0}%` : "full";
  el.style.display = "block";
  // The pending descriptor has NOT been acknowledged: the guest cannot mistake RAM-only bytes
  // for a successful write. Retry may persist it; read-only returns EIO for it.
  const warn = unsaved
    ? ' <b>One write is waiting for durable storage and has not been acknowledged</b> — free browser storage and Retry to complete it, or Continue read-only to return an I/O error.'
    : "";
  el.innerHTML =
    `<b>Storage full</b> (${pct} of ${(quota / 1048576) | 0}MB). The VM is paused.${warn} ` +
    '<b>Deleting files inside Alpine will not reclaim browser storage because discard/TRIM is not implemented.</b> ' +
    '<button id="q-retry">Free browser storage & retry</button> ' +
    '<button id="q-ro">Continue read-only</button> ' +
    '<button id="q-reset">Reset disk…</button>';
  el.dataset.hits = String((Number(el.dataset.hits) || 0) + 1);
  term.writeln("\r\n\x1b[7m STORAGE FULL — VM paused. Free browser storage then Retry, Continue read-only, or Reset disk. Guest rm cannot reclaim origin quota without TRIM. \x1b[0m");

  document.getElementById("q-retry").onclick = async () => {
    const owner = getController();
    if (!linuxOwnerControlIsCurrent(el, request, owner)) return;
    el.style.display = "none";
    try { await owner.resumeAfterQuota?.(); } catch (error) {
      if (linuxCtl === owner) {
        term.writeln(`\r\n\x1b[31mcould not resume after quota: ${error?.message || error}\x1b[0m`);
      }
    }
  };
  document.getElementById("q-ro").onclick = async () => {
    const owner = getController();
    if (!linuxOwnerControlIsCurrent(el, request, owner)) return;
    el.style.display = "none";
    try { await owner.continueReadOnly?.(); } catch (error) {
      if (linuxCtl === owner) {
        term.writeln(`\r\n\x1b[31mcould not enter read-only mode: ${error?.message || error}\x1b[0m`);
      }
      return;
    }
    if (!linuxOwnerControlIsCurrent(el, request, owner)) return;
    const ro = document.getElementById("ro-banner");
    if (ro) {
      markLinuxOwnerControl(ro, request);
      ro.style.display = "block";
      ro.textContent = "read-only: storage full — the waiting and all future guest writes return I/O errors";
    }
  };
  document.getElementById("q-reset").onclick = async () => {
    const owner = getController();
    if (!linuxOwnerControlIsCurrent(el, request, owner)) return;
    const typed = prompt('This deletes every saved change to the Alpine disk. Type RESET to confirm:');
    if (typed !== "RESET" || !linuxOwnerControlIsCurrent(el, request, owner)) return;
    const resetManifestUrl = request.imageManifestUrl ?? "./releases/chunked-alpine/manifest.json";
    let resetSeedIdentity;
    try {
      resetSeedIdentity = await resolveOverlayResetSeedIdentity(owner);
    } catch (error) {
      term.writeln(`\r\n\x1b[31mreset refused: ${error?.message || error}\x1b[0m`);
      return;
    }
    el.style.display = "none";
    // close THIS tab's IndexedDB connection before deleteDatabase, or deletion can block forever.
    let cleared = false;
    try { cleared = await retireLinuxController(owner); } catch {}
    if (!cleared || linuxCtl || linuxBootPromise || linuxActiveRequest || linuxBootRequest) return;
    try {
      // Delete only the namespace owned by this exact warm snapshot release. The legacy per-base
      // overlay (and older warm releases) remain untouched and recoverable.
      await resetDisk(resetManifestUrl, resetSeedIdentity);
      // A programmatic replacement can claim the page while deletion is pending. Do not let this
      // old capability rewrite its status or buttons after the new claim.
      if (linuxCtl || linuxBootPromise || linuxActiveRequest || linuxBootRequest) return;
      term.writeln("\r\n\x1b[33mdisk reset — reboot for a pristine filesystem\x1b[0m");
      setStatus("disk reset — click Boot to start fresh");
      bootBtns.forEach((button) => button && !button.dataset.unavailable && (button.disabled = false));
    } catch (error) {
      if (!linuxCtl && !linuxBootPromise) {
        term.writeln(`\r\n\x1b[31mreset failed: ${error.message || error}\x1b[0m`);
      }
    }
  };
}

function renderLinuxWriterStatus(request, getController, { readOnly }) {
  const controller = getController();
  if (!linuxRequestCanRenderOwnerUi(request, controller)) return;
  const el = document.getElementById("ro-banner");
  if (!el) return;
  markLinuxOwnerControl(el, request);
  if (!readOnly) {
    el.style.display = "none";
    el.replaceChildren();
    return;
  }
  el.style.display = "block";
  el.innerHTML =
    'read-only: disk in use by another tab — writes are rejected (guest mounts / ro). ' +
    '<button id="ro-retry">retry as writer</button>';
  document.getElementById("ro-retry").addEventListener("click", async () => {
    const owner = getController();
    if (!linuxOwnerControlIsCurrent(el, request, owner)) return;
    let cleared = false;
    try { cleared = await retireLinuxController(owner); } catch {}
    if (!cleared || linuxCtl || linuxBootPromise || linuxActiveRequest || linuxBootRequest) return;
    el.style.display = "none";
    bootBtns.forEach((button) => button && !button.dataset.unavailable && (button.disabled = false));
    setStatus("retrying as writer — click the boot button again");
    term.writeln("\r\n\x1b[33mretry-as-writer: click the Boot button again (lock re-probed at boot)\x1b[0m");
  });
  term.writeln("\x1b[33mREAD-ONLY: another tab holds the disk — guest will mount / ro\x1b[0m");
}

function runLinuxBoot(opts, banner, { requestKey = opts.manifestUrl, onClaim = null } = {}) {
  if (linuxCtl) {
    const sameOwner = linuxActiveRequest?.key === requestKey;
    return Promise.resolve({
      winner: linuxActiveRequest?.key ?? null,
      manifestUrl: linuxActiveRequest?.manifestUrl ?? null,
      already: sameOwner,
      conflict: !sameOwner,
    });
  }
  if (linuxBootPromise) {
    if (linuxBootRequest?.key !== requestKey) {
      return Promise.resolve({
        winner: linuxBootRequest?.key ?? null,
        manifestUrl: linuxBootRequest?.manifestUrl ?? null,
        already: false,
        conflict: true,
      });
    }
    return linuxBootPromise;
  }
  const request = {
    key: requestKey,
    manifestUrl: opts.manifestUrl ?? null,
    imageManifestUrl: opts.imageManifestUrl ?? null,
    sessionSoftware: opts.sessionSoftware === true,
    generation: ++linuxBootGeneration,
  };
  linuxBootRequest = request;
  let joined;
  // Publish the single-flight promise before invoking any boot code. This closes the auto-boot vs
  // click/programmatic race even if a Worker constructor synchronously calls back into the page.
  // Guest-specific chip/banner mutations also live behind the winning claim, so a different flavor
  // that joins this promise cannot make the UI lie about which artifacts own the one Worker.
  joined = Promise.resolve()
    .then(() => {
      onClaim?.();
      document.documentElement.dataset.linuxManifest = request.manifestUrl ?? "";
      return runLinuxBootOwned(opts, banner, request);
    })
    .then(() => ({ winner: request.key, manifestUrl: request.manifestUrl, already: false }))
    .finally(() => {
      if (linuxBootRequest === request) linuxBootRequest = null;
      if (linuxBootPromise === joined) linuxBootPromise = null;
    });
  linuxBootPromise = joined;
  return joined;
}

async function runLinuxBootOwned(opts, banner, request) {
  bootBtns.forEach((b) => b && (b.disabled = true));
  term.reset();
  // E5-T20e: do not let the guest probe virtio-snd before the AudioWorklet module has either
  // connected successfully or been explicitly downgraded to the context-only fallback.
  const softwareSession = opts.sessionSoftware === true;
  if (!softwareSession) await audioReady;
  const audioBootEnabled = !softwareSession && !opts.sessionGpuCheckpoint && audioPipelineReady && audioSink !== null;
  if (_workerRequested && !_workerAvailable) {
    term.writeln("\x1b[33m[whole-machine Worker unavailable; using explicit main-thread fallback]\x1b[0m");
  }
  // (No info banner in the terminal — the status bar shows boot/guest state; the console is just the
  // guest's own output.) `banner` is still used by setStatus below.
  void banner;
  const query = new URLSearchParams(location.search);
  // Resolve the execution policy on the page and pass only concrete values to the worker. A worker
  // has its own URL (linux-worker.js), so reading location.search there would silently ignore the
  // user's A/B selection. Explicit page query parameters win over per-guest defaults.
  const jitQuery = query.get("jit");
  const selectedFastInterpreter = query.has("slowInterp")
    ? query.get("slowInterp") !== "1"
    : (opts.fastInterpreter ?? true);
  const selectedJit = jitQuery === "0"
    ? false
    : jitQuery === "1"
      ? true
      : (opts.jit ?? true);
  const thresholdCandidate = query.has("jitThreshold")
    ? Number(query.get("jitThreshold"))
    : Number(opts.jitThreshold ?? 512);
  // Measured cold Node startup is slower with aggressive tier-up (32..256). Threshold 512 is the
  // conservative production policy; lower thresholds remain explicit profiling knobs.
  const selectedJitThreshold = Number.isFinite(thresholdCandidate) && thresholdCandidate >= 1
    ? Math.floor(thresholdCandidate)
    : 512;
  const selectedJitResidency = query.get("jitResidency") ?? opts.jitResidency ?? "repack-off";
  const selectedJitJalr = query.has("jalr")
    ? query.get("jalr") !== "0"
    : (opts.jitJalr ?? true);
  const selectedJitRegion = query.has("region")
    ? query.get("region") !== "0"
    : (opts.jitRegion ?? true);
  const selectedProfile = query.has("profile")
    ? query.get("profile") === "1"
    : Boolean(opts.profile);
  const quantumCandidate = query.has("quantum") ? Number(query.get("quantum")) : Number(opts.quantum ?? 500_000);
  const selectedQuantum = Number.isFinite(quantumCandidate)
    ? Math.max(1_000, Math.min(500_000, Math.floor(quantumCandidate)))
    : 500_000;
  const websocketRelay = opts.slirpWebsocket ?? query.get("slirpWebsocket") ?? networkWebsocketEl?.value ?? "";
  const privateRelay = opts.slirpRelay ?? query.get("slirpRelay") ?? networkRelayEl?.value ?? "";
  const slirpDoh = softwareSession ? "" : opts.slirpDoh ?? query.get("slirpDoh") ?? "";
  const selectedProvider = networkProviderEl?.value ?? "offline";
  const slirpProvider = softwareSession ? "offline" : opts.slirpProvider ?? query.get("slirpProvider") ??
    (opts.slirpTailscale
      ? "tailscale"
      : query.has("slirpWebsocket") || websocketRelay
        ? "websocket"
        : query.has("slirpRelay") || privateRelay
          ? "relay"
          : selectedProvider);
  const slirpRelay = slirpProvider === "websocket" ? websocketRelay : privateRelay;
  const slirpTailscale = softwareSession ? null : opts.slirpTailscale ?? (["tailscale", "headscale"].includes(slirpProvider) ? {
    workerUrl: "./tailscale-worker.js",
    config: {
      wasmUrl: "./tailscale-connect/main.wasm",
      controlUrl: tailscaleControlEl?.value.trim() || undefined,
      hostname: tailscaleHostnameEl?.value.trim() || "wasm-vm-browser",
      authKey: tailscaleAuthEl?.value || undefined,
      state: loadTailscaleState(),
      acceptDns: Boolean(tailscaleAcceptDnsEl?.checked),
      useExitNode: Boolean(tailscaleExitNodeEl?.value.trim()),
      exitNodeId: tailscaleExitNodeEl?.value.trim() || null,
    },
  } : null);
  if (networkProviderEl) networkProviderEl.value = slirpProvider;
  if (slirpRelay) {
    term.writeln(`\x1b[90m[network: slirp outbound via ${slirpRelay}]\x1b[0m`);
  }
  const pct = {};
  const bootT0 = (typeof performance !== "undefined" ? performance.now() : Date.now());
  let restoredReadyPending = false;
  bootProgress.begin();
  resetGuestReady();
  const imageLen = opts.imageLen ?? 536870912; // chunked image length; for byte-fraction honesty
  let bootController = null;
  let setupFailed = false;
  const agentSession = createDesktopAgentSession({
    request,
    isCurrent: () => desktopAgentSession === agentSession && linuxRequestIsCurrent(request),
    onError: (error) => console.warn("wasm-vm: desktop agent channel:", error?.message || error),
  });
  desktopAgentSession = agentSession;
  const ownerUi = {
    onQuota: (detail) => renderLinuxQuotaDialog(request, () => bootController, detail),
    onWriterStatus: (detail) => renderLinuxWriterStatus(request, () => bootController, detail),
  };
  if (query.has("testHooks")) {
    window.__linuxOwnerUiForTest = {
      generation: request.generation,
      quota: ownerUi.onQuota,
      writerStatus: ownerUi.onWriterStatus,
    };
  }
  try {
    bootController = await _bootLinux({
      ...opts,
      // E4-T30: production fast interpreter by default; `?slowInterp=1` preserves the legacy
      // instruction-at-a-time A/B path. Pass it as DATA so the whole-machine worker sees the page's
      // choice instead of trying to read the worker script URL.
      fastInterpreter: selectedFastInterpreter,
      // `?turbo=0` is the A/B switch for the turbo run loop (interpreter-only execution).
      turbo: query.has("turbo") ? query.get("turbo") !== "0" : opts.turbo,
      // E4-T40c4: `?pages=N` compiles a code page after N block entries (0 = off).
      pageUnits: query.has("pages") ? Number(query.get("pages")) || 0 : opts.pageUnits,
      // E4-T33 bounded compiled handles make JIT safe to request, and the restored-Node screen is
      // faster with JIT at the shipping threshold. Keep it on for the isolated production path;
      // `?jit=0` remains the explicit interpreter A/B and rollback switch.
      jit: selectedJit,
      jitThreshold: selectedJitThreshold,
      jitResidency: selectedJitResidency,
      jitJalr: selectedJitJalr,
      jitRegion: selectedJitRegion,
      profile: selectedProfile,
      quantum: selectedQuantum,
      startPaused: query.has("testHooks") && query.has("startPaused"),
      // The raw worker is never part of the production controller. A test-only hook can inject a
      // malformed protocol frame to prove fatal handling without reopening an arbitrary RPC API.
      onWorker: query.has("testHooks")
        ? (worker) => { window.__linuxWorkerForTest = worker; }
        : undefined,
      workerHeartbeatIntervalMs: query.has("testHooks") ? 50 : undefined,
      workerHeartbeatTimeoutMs: query.has("workerHeartbeatTimeoutMs")
        ? Math.max(1, Number(query.get("workerHeartbeatTimeoutMs")) || 1)
        : query.has("testHooks") ? 300 : undefined,
      // The authenticated GPU warm artifact is large: allow its download and
      // reconstruction to finish on slower links. The loader separately bounds
      // fresh-frame/CPU readiness after reconstruction to 30 seconds.
      workerBootTimeoutMs: query.has("workerBootTimeoutMs")
        ? Math.max(1, Number(query.get("workerBootTimeoutMs")) || 1)
        : opts.virgl && opts.bootSnapshot !== false ? 600_000 : undefined,
      // E3-net: `?slirpNet` in the URL boots with the slirp local stack (real DHCP/ARP/ICMP) instead
      // of the loopback backend — so the guest can pull a real IP and reach the gateway.
      slirpNet: softwareSession ? false : opts.slirpNet ?? (
        opts.fileTransfer || query.has("slirpNet") || slirpProvider !== "offline" || !!slirpDoh
      ),
      slirpProvider,
      slirpRelay,
      slirpRelayToken: slirpProvider === "relay" || slirpProvider === "websocket"
        ? opts.slirpRelayToken ?? networkRelayTokenEl?.value ?? ""
        : "",
      slirpTailscale,
      slirpDoh,
      slirpLeaseSecs: opts.slirpLeaseSecs ?? query.get("slirpLeaseSecs") ?? 86400,
      slirpMtu: opts.slirpMtu ?? query.get("slirpMtu") ?? 1500,
      // E5-T20e: these SABs are the only audio state crossing into the whole-machine worker. The
      // loader omits the bridge entirely on the context-only fallback path.
      audioSharedBuffer: audioBootEnabled ? audioSink.ring.sharedBuffer : null,
      audioClockBuffer: audioBootEnabled ? audioSink.clockBuffer : null,
      audioCapacityFrames: audioBootEnabled ? audioSink.ring.capacityFrames : 0,
      audioSampleRateHz: audioBootEnabled ? audioSink.sampleRateHz : 0,
      captureSharedBuffer: softwareSession || opts.sessionGpuCheckpoint ? null : microphoneRing?.sharedBuffer ?? null,
      captureCapacityFrames: softwareSession || opts.sessionGpuCheckpoint ? 0 : microphoneRing?.capacityFrames ?? 0,
      captureSampleRateHz: !softwareSession && !opts.sessionGpuCheckpoint && microphoneRing ? microphoneSampleRateHz : 0,
      enableMic: !softwareSession && !opts.sessionGpuCheckpoint && (opts.enableMic ?? micEnabled),
      onCaptureStart: (info) => {
        void microphoneCapture.onPcmStart(info);
      },
      // E5-T06d: keep display rendering on the page even when the guest machine itself runs in a
      // worker; the worker protocol copies each frame once before this callback sees it.
      onDisplayFrame: handleDisplayFrame,
      // E5-T15c: cursor-plane events bypass framebuffer pacing and update the page-owned CSS/
      // overlay controller directly. The controller copies UPDATE pixels synchronously and
      // handles MOVE with a transform-only write.
      onCursorState: (frame) => {
        try { cursorController.handle(frame); } catch (error) {
          cursorDiagnostics.push({ reason: "cursor-callback-error", error: String(error?.message || error) });
          if (cursorDiagnostics.length > 256) cursorDiagnostics.shift();
        }
      },
      onGpuEvent: (event) => {
        if (!linuxRequestIsCurrent(request)) return;
        if (event.type === "qualified") {
          document.documentElement.dataset.gpuQualified = "true";
          if (gpuStatusEl) gpuStatusEl.textContent = "GPU qualified. Starting the accelerated guest…";
        } else if (event.type === "context-lost") showGpuStatus({lost:true,qualified:false});
      },
      onState: (s) => {
        if (!linuxRequestIsCurrent(request)) return;
        emitGuestLifecycleEvent("wvm:guest-state", { state: s });
        // E4 restore-on-first-load: a visible stopwatch instead of the "booting" progress bar when
        // the shipped boot snapshot is being restored.
        if (s === "restoring") {
          setStatus("restoring host from build-time snapshot…");
          term.writeln("\x1b[90m[fast-boot: restoring host from a build-time snapshot instead of booting Linux]\x1b[0m");
        } else if (s === "restored") {
          const secs = (((typeof performance !== "undefined" ? performance.now() : Date.now()) - bootT0) / 1000).toFixed(2);
          setStatus(`host restored in ${secs}s`);
          term.writeln(`\x1b[32m[fast-boot: host ready in ${secs}s (restored, no Linux boot)]\x1b[0m`);
          // A restored guest is frozen at its shell prompt and emits NO console output, so the
          // prompt-in-stream detector below (which normally calls markGuestReady) never fires. Signal
          // readiness explicitly here so the Docker/IDE tabs unlock and isGuestReady() is true. (The
          // prompt itself is nudged into view after startLinuxBoot returns, once linuxCtl exists.)
          // startLinuxBoot invokes this callback before it returns its controller. Defer the public
          // ready signal until linuxCtl and every async test/UI hook below are installed.
          restoredReadyPending = true;
          setStatus(`linux: ${s}`);
        }
        bootProgress.onState(s);
      },
      onProgress: (role, loaded, total) => {
        if (!linuxRequestIsCurrent(request)) return;
        emitGuestLifecycleEvent("wvm:guest-progress", { phase: role, loaded, total });
        pct[role] = total ? `${((loaded / total) * 100) | 0}%` : `${(loaded / 1048576).toFixed(1)}MB`;
        bootProgressEl.textContent = Object.entries(pct).map(([k, v]) => `${k} ${v}`).join("  ");
        bootProgress.onProgress(role, loaded, total);
      },
      onOutput: (u8) => {
        if (!linuxRequestIsCurrent(request)) return;
        // Background control-plane RPCs (container ps/logs/exec and restore-time cache priming)
        // still flow through the real console subscriber, but never leak their shell echo or
        // fencing marker into the user's terminal. Foreground guest input remains unchanged.
        if (!quietGuestExec) ui.write(u8);
        emitConsole(u8);
        // E3-T24a: the honest 100% signal is a usable prompt, detected in the guest console stream.
        try {
          const s = new TextDecoder().decode(u8);
          if (!quietGuestExec) emitGuestLifecycleEvent("wvm:guest-output", { text: s });
          bootProgress.scanOutput(s);
          scanReplayDesktopOutput(s);
          promptTail = (promptTail + s).slice(-200);
          // xterm answers the guest's cursor-position query with a CSI sequence (for example
          // ESC[6n) immediately after the prompt. Strip terminal control sequences before matching
          // the visible shell suffix so that a usable prompt cannot be masked by its own reply.
          const promptText = promptTail.replace(/\x1b(?:\[[0-?]*[ -/]*[@-~]|[ -/]*[@-~])/g, "");
          const omarchyPrompt = currentGuestKind === "omarchy" &&
            /\[[\w.-]+@[\w.-]+ [^\]]+\]\$\s*$/.test(promptText);
          if (omarchyPrompt || /[^\w][\w.-]*:~#\s*$/.test(promptText) || /[~\/]\s*#\s*$/.test(promptText)) {
            markGuestReady();
          }
        } catch {}
      },
      onAgentOutput: (bytes) => { if (!softwareSession) agentSession.receive(bytes); },
      onError: (e) => {
        if (!linuxRequestIsCurrent(request)) return;
        const message = e?.message || String(e);
        term.writeln(`\x1b[31mboot error: ${message}\x1b[0m`);
        bootProgress.fail(message);
        emitGuestLifecycleEvent("wvm:guest-error", { message });
      },
      // E3-T10: storage indicator (usage/quota/persist grant) at boot.
      onStorage: ({ usage, quota, granted }) => {
        const el = document.getElementById("storage-indicator");
        const warning = document.getElementById("storage-warning");
        if (el && quota != null) {
          const mb = (n) => (n / 1048576).toFixed(0);
          el.textContent = `storage ${mb(usage)}/${mb(quota)} MB${granted ? " (persistent)" : " (best-effort)"}`;
          el.style.display = "inline";
        }
        // There is no reliable cross-browser private-mode bit. A denied persist() request is the
        // actionable condition in either private browsing or ordinary best-effort storage, so warn
        // honestly in both cases instead of guessing why the browser denied durable storage.
        if (warning) {
          warning.style.display = granted ? "none" : "block";
          warning.textContent =
            "Storage is best-effort: changes may be evicted, and private/incognito storage is temporary. Export anything important.";
        }
        term.writeln(`\x1b[90m[storage: ${quota != null ? `${((usage / quota) * 100) | 0}% of ${(quota / 1048576) | 0}MB` : "n/a"}, persist=${granted}]\x1b[0m`);
        if (!granted) term.writeln("\x1b[33m[storage warning: best-effort; private/incognito changes are temporary]\x1b[0m");
      },
      // E3-T10: storage quota hit — the VM is PAUSED; show the actionable dialog. The three
      // choices map to loader controller actions (retry after freeing space / continue
      // read-only / reset disk). No option silently drops a durable write.
      onQuota: ownerUi.onQuota,
      // E3-T09: single-writer status. RO → banner + a retry-as-writer affordance (reboot;
      // the Web Lock is re-probed — succeeds once the writer tab is gone).
      onWriterStatus: ownerUi.onWriterStatus,
    });
    if (!agentSession.isCurrent()) {
      await teardownLinuxController(bootController);
      return;
    }
    linuxCtl = bootController;
    clearInterval(gpuStatsTimer);
    if (opts.virgl) {
      const publishGpu = async () => { if (linuxCtl === bootController) showGpuStatus(await bootController.gpuStats()); };
      void publishGpu();
      gpuStatsTimer = setInterval(() => void publishGpu().catch(() => {}), 2000);
    }
    try {
      if (!softwareSession) agentSession.attach(bootController);
      window.__agentChannel = softwareSession ? null : agentSession.channel;
      window.__desktopAgentChannel = softwareSession ? null : agentSession.channel;
    } catch (error) {
      console.warn("wasm-vm: desktop agent bridge unavailable:", error?.message || error);
      agentSession.close("desktop agent unavailable");
    }
    displayViewport?.setController(softwareSession ? null : bootController);
    if (!softwareSession) flushMicrophoneGuestEvents(linuxCtl);
    updatePointerIndicator();
    const ctlForRelease = bootController;
    keyboardBridge = createKeyboardBridge(createWasmKeyboardAdapter(linuxCtl), {
      onDiagnostic: (entry) => {
        keyboardDiagnostics.push({ ...entry, source: "evdev-bridge" });
        if (keyboardDiagnostics.length > 256) keyboardDiagnostics.shift();
        updateKeyboardDebug();
      },
      onFrame: (frame) => {
        keyboardFrames.push(frame);
        if (keyboardFrames.length > 512) keyboardFrames.shift();
        updateKeyboardDebug();
      },
    });
    linuxActiveRequest = request;
    keyboardReconciler = createKeyboardReconciler(keyboardBridge, {
      getGuestLedState: () => keyboardLedState,
      onDiagnostic: (entry) => {
        keyboardDiagnostics.push({ ...entry, source: "keyboard-reconciler" });
        if (keyboardDiagnostics.length > 256) keyboardDiagnostics.shift();
      },
      onStatsChange: updateKeyboardDebug,
    });
    startKeyboardLedPoll(ctlForRelease);
    updateKeyboardDebug();
    let settlementHandled = false;
    const finalizeSettlement = async (state, error = null) => {
      if (settlementHandled) return;
      settlementHandled = true;
      let cleared = false;
      try {
        cleared = await retireLinuxController(ctlForRelease, { natural: true });
      } catch (cleanupError) {
        console.warn("wasm-vm: terminal controller cleanup failed:", cleanupError?.message || cleanupError);
      }
      // A replacement can be in-flight while linuxCtl is temporarily null. The owner-generation
      // result, not merely the current controller slot, decides whether this old settlement may
      // touch shared status/buttons.
      if (!cleared || setupFailed || linuxCtl) return;
      bootBtns.forEach((b) => b && !b.dataset.unavailable && (b.disabled = false));
      if (error) {
        const message = error?.message || String(error);
        setStatus(`linux worker fatal: ${message} — reload with ?worker=0 for the main-thread fallback`);
        term.writeln(`\r\n\x1b[31mwhole-machine worker stopped: ${message} — use ?worker=0 for the main-thread fallback\x1b[0m`);
        emitGuestLifecycleEvent("wvm:guest-error", { message });
        return;
      }
      // E2-T26: surface the T17 terminal ExitReason as a distinct HALTED state, not just a status
      // string — the machine is gone; you must re-boot from a fresh Machine.
      const halt = { poweroff: "powered off", reboot: "rebooted (halted)", error: "error" };
      const reason = halt[state] || (state?.startsWith?.("exited")
        ? state
        : state?.startsWith?.("fail") ? state : null);
      if (reason) {
        setStatus(`⏻ machine halted — ${reason}`);
        term.writeln(`\r\n\x1b[7m machine halted (${reason}) — click "Boot Linux"/"Boot Alpine" to boot a fresh machine \x1b[0m`);
        emitGuestLifecycleEvent("wvm:guest-halted", { message: reason });
      } else {
        setStatus(`linux: ${state}`);
      }
    };
    // Attach lifecycle ownership immediately after READY, before policy/stats UI awaits. A failed
    // setup RPC can therefore never orphan an already-running Worker or main-thread storage handle.
    ctlForRelease.whenDone.then(
      (state) => { void finalizeSettlement(state); },
      (error) => { void finalizeSettlement(null, error); },
    );
    // E4-T22 test hook: expose the boot controller (worker proxy or main-thread) so a Playwright driver
    // can drive input / time workloads. Inert for users.
    try { window.__linuxCtl = linuxCtl; } catch { /* worker scope */ }
    document.documentElement.dataset.linuxBackend = linuxCtl.backend ?? "main-thread";
    if (query.has("testHooks") && query.has("testFailInitialJitStats")) {
      throw new Error("injected initial jitStats setup failure");
    }
    const initialJit = await linuxCtl.jitStats?.() ?? null;
    const jitPolicy = !selectedJit
      ? (query.get("jit") === "0" ? "forced-off" : "disabled-by-caller")
      : initialJit?.hasExecutor
        ? "enabled"
        : globalThis.crossOriginIsolated ? "unavailable-no-executor" : "unavailable-no-isolation";
    const backend = linuxCtl.backend ?? "main-thread";
    const interpreter = selectedFastInterpreter ? "fast" : "legacy";
    document.documentElement.dataset.jitPolicy = jitPolicy;
    document.documentElement.dataset.jitResidency = initialJit?.jitResidencyPolicy
      ?? selectedJitResidency;
    document.documentElement.dataset.jitColdCounterRecycling = String(
      Boolean(initialJit?.coldCounterRecycling?.enabled),
    );
    document.documentElement.dataset.jitThreshold = String(selectedJitThreshold);
    document.documentElement.dataset.jitJalr = String(selectedJitJalr);
    document.documentElement.dataset.jitRegion = String(selectedJitRegion);
    document.documentElement.dataset.interpreter = interpreter;
    window.__jit = {
      enabled: Boolean(initialJit?.hasExecutor),
      threshold: selectedJitThreshold,
      reason: jitPolicy,
      ...(initialJit ?? {}),
    };
    window.__executionPolicy = {
      backend,
      interpreter,
      jit: jitPolicy,
      jitColdCounterRecycling: initialJit?.coldCounterRecycling ?? null,
      jitResidency: document.documentElement.dataset.jitResidency,
      jitThreshold: selectedJitThreshold,
      jitJalr: selectedJitJalr,
      jitRegion: selectedJitRegion,
      quantum: selectedQuantum,
    };
    const jitLabel = jitPolicy === "enabled"
      ? `JIT enabled, threshold ${selectedJitThreshold}`
      : jitPolicy === "forced-off"
        ? "JIT forced off by ?jit=0"
        : jitPolicy.startsWith("unavailable-")
          ? (jitPolicy === "unavailable-no-isolation"
              ? "JIT requested but unavailable without cross-origin isolation"
              : "JIT requested but this machine exposes no compiled executor")
          : "JIT disabled by caller";
    term.writeln(`\x1b[90m[execution: ${backend}; ${interpreter} interpreter; ${jitLabel}; quantum ${selectedQuantum}]\x1b[0m`);
    window.__jitStats = async () => await linuxCtl?.jitStats?.() ?? null;
    const readSchedulerStats = async () => {
      const stats = await linuxCtl?.schedulerStats?.() ?? null;
      const retired = stats?.retiredInstructions;
      if (typeof retired === "number" && Number.isSafeInteger(retired) && retired >= 0) {
        _desktopPerfGuestInstructions = retired;
      }
      return stats;
    };
    window.__schedulerStats = readSchedulerStats;
    if (_desktopPerfHooksRequested) {
      const sampleGuestInstructions = async () => {
        if (linuxCtl !== ctlForRelease) return;
        try { await readSchedulerStats(); } catch { /* perf attribution is diagnostic-only */ }
      };
      void sampleGuestInstructions();
      _desktopPerfStatsTimer = setInterval(sampleGuestInstructions, 50);
    }
    window.__workerRpcStats = async () => await linuxCtl?.workerRpcStats?.() ?? null;
    // Test-only bridge for the worker's existing stats RPC. The browser automation surface runs
    // in an isolated world and cannot read page-owned expando functions such as __jitStats, so a
    // diagnostic run may mirror the same returned object into a DOM data attribute. This is inert
    // unless both query flags are present and never participates in execution or UI policy.
    if (query.has("testHooks") && query.has("diagnosticStats")) {
      document.documentElement.dataset.jitStats = JSON.stringify(initialJit ?? {});
      const publishDiagnosticJitStats = async () => {
        if (linuxCtl !== ctlForRelease) return;
        try {
          const stats = await ctlForRelease.jitStats?.();
          if (stats) document.documentElement.dataset.jitStats = JSON.stringify(stats);
        } catch { /* a diagnostic mirror must never affect the guest */ }
      };
      void publishDiagnosticJitStats();
      diagnosticJitStatsTimer = setInterval(() => void publishDiagnosticJitStats(), 500);
    }
    // A visibilitychange may have happened while _bootLinux was still awaiting READY, when linuxCtl
    // was null and the event handler had nothing to pause. Reconcile once before advertising ready.
    if (document.hidden && !presentation?.snapshot?.().scheduler) {
      try { await ctlForRelease.pause(); } catch { /* terminal settlement owns the visible error */ }
    }
    // The shipped Node snapshot deliberately drops Linux's page cache to keep the RAM artifact
    // small. Without a short prime, the first user command has to fault in the Node ELF, shared
    // libraries, and common built-ins and can look like a cold boot even though the guest restored.
    // Keep that prime explicit. It runs on the guest's single hart, so starting it behind the
    // user's back makes an immediately-entered command compete with an invisible Node process.
    // `?nodeWarmup=1` remains available for controlled delayed-command experiments.
    const nodeWarmupEnabled = restoredReadyPending && currentGuestKind === "node-alpine" &&
      query.get("nodeWarmup") === "1" && !query.has("startPaused") && !document.hidden;
    if (nodeWarmupEnabled && linuxCtl === ctlForRelease) {
      document.documentElement.dataset.nodeWarmup = "scheduled";
      void guestExec(
        "node -e 'for (const m of [\"fs\",\"path\",\"util\",\"events\",\"stream\",\"buffer\"]) require(m)' >/dev/null 2>&1 &",
        120000,
        (bytes) => ctlForRelease.sendInput?.(bytes),
        { quiet: true },
      ).then((warm) => {
        document.documentElement.dataset.nodeWarmup = warm.exit === 0 ? "complete" : "failed";
      }).catch((error) => {
        // A warmup failure must never turn a usable restored shell into a failed boot. The next
        // command simply pays the normal cold-cache cost; keep the failure out of the terminal.
        document.documentElement.dataset.nodeWarmup = "failed";
        console.warn("wasm-vm: background Node cache prime failed; continuing:", error?.message || error);
      });
    } else if (restoredReadyPending && currentGuestKind === "node-alpine") {
      document.documentElement.dataset.nodeWarmup = query.get("nodeWarmup") === "1"
        ? "deferred"
        : "disabled";
    }
    if (linuxCtl === ctlForRelease && restoredReadyPending) {
      // Restores resume at an already-usable prompt and therefore never emit one of the cold-boot
      // READY_MARKERS. Complete both readiness surfaces together: markGuestReady() unlocks the UI,
      // while the typed ready event stops the 250 ms fetchStats poll below. Leaving the latter dark
      // caused an otherwise-idle whole-machine Worker to receive four diagnostic RPCs per second.
      bootProgress.dispatch({ kind: "ready" });
      markGuestReady();
      watchReplayDesktopPixels();
    }
    // A restored guest is parked at its shell prompt with no pending output; send a newline so the
    // shell re-renders its prompt instead of showing a blank terminal. (markGuestReady has already
    // fired through the deferred restored-ready block above.) Best-effort — a cold boot ignores this.
    try {
      if (!softwareSession && linuxCtl?.restoredFromBootSnapshot?.()) linuxCtl.sendInput?.(new Uint8Array([0x0d]));
    } catch { /* prompt nudge is best-effort */ }
    fileTransferUI.attachController(opts.fileTransfer ? linuxCtl : null);
    // E3-T24a: a lazy/chunked image reports no per-fetch bytes, so drive the byte-weighted `chunk`
    // phase from the loader's running counter until the prompt is reached or the boot ends.
    if (typeof linuxCtl.fetchStats === "function") {
      const pollChunks = async () => {
        if (!linuxCtl || bootProgress.state.ready || bootProgress.state.error) return;
        try {
          const stats = await linuxCtl.fetchStats?.();
          if (stats) {
            if (stats.error) bootProgress.fail(String(stats.error));
            else if (stats.bytes > 0) bootProgress.onChunkBytes(stats.bytes, imageLen);
          }
        } catch (error) {
          // A fatal worker path rejects all pending RPCs and separately settles whenDone. Let that
          // single terminal path own the visible diagnostic instead of creating a page rejection.
          if (linuxCtl === ctlForRelease) console.debug("chunk stats stopped:", error?.message || error);
        }
        if (linuxCtl === ctlForRelease) setTimeout(pollChunks, 250);
      };
      setTimeout(pollChunks, 250);
    }
    // Route terminal keystrokes/paste to the guest's ttyS0 via the backpressure bridge.
    ui.attachSink((bytes) => {
      // Defense-in-depth: the wasm machine rejects re-entrant sendInput (a console/output callback
      // must not drive the machine — it throws while runChunk holds the borrow). If that throw were
      // allowed to unwind through the terminal's pump(), pump would skip resetting `draining` and the
      // input queue would jam permanently — bricking the terminal. Contain it here so pump completes.
      // Well-behaved callers (docker.js) already defer input out of the callback; this is the net.
      // Logged at error level so the Playwright console-error gate catches any future callback-driven
      // input regression instead of it failing silently.
      if (!linuxCtl) return;
      try {
        linuxCtl.sendInput(bytes);
      } catch (e) {
        console.error("dropped a terminal input chunk:", e?.message || e);
      }
    });
    // Fit the rendered grid to the page (no stty-hint line printed — the terminal auto-fits on resize).
    ui.fitNow();
    // The guest is live and the input sink is attached. A desktop session owns the display canvas
    // as its keyboard/pointer surface; the editor profiles keep the terminal's original focus UX.
    if (_desktopMode) displayCanvas?.focus();
    else if (!softwareSession) ui.focus();
    sessionLibrary?.ownerChanged();
  } catch (e) {
    setupFailed = true;
    if (bootController) {
      try {
        await retireLinuxController(bootController);
      } catch (cleanupError) {
        console.warn("wasm-vm: failed boot cleanup:", cleanupError?.message || cleanupError);
      }
    }
    lastBootError = e.message || String(e); // surfaced to the Docker tab's typed-error path
    term.writeln(`\x1b[31mcannot boot: ${e.message || e}\x1b[0m`);
    emitGuestLifecycleEvent("wvm:guest-error", { message: lastBootError });
    if (opts.virgl) {
      for (const id of ["gpu-retry", "gpu-cold-retry"]) {
        const action = document.getElementById(id); if (action) action.hidden = false;
      }
      if (gpuStatusEl) gpuStatusEl.textContent = "The GPU desktop could not start. Try a cold GPU boot or software rendering.";
      document.documentElement.dataset.gpuBootError = "true";
      setOsLauncherVisible(true, "The GPU desktop could not start. Retry Omarchy, or choose a recovery option.");
    }
    setStatus(opts.virgl ? "GPU desktop could not start. Choose a cold boot or software rendering below." : _useCpuWorker
      ? `linux worker fatal: ${lastBootError} — reload with ?worker=0 for the main-thread fallback`
      : `cannot boot: ${lastBootError}`);
    bootBtns.forEach((b) => b && !b.dataset.unavailable && (b.disabled = false));
    if (!bootController) clearLinuxBootClaim(request);
    else if (linuxCtl === bootController) clearLinuxControllerOwner(bootController);
  }
}
if (bootLinuxBtn) {
  bootLinuxBtn.addEventListener("click", () =>
    runLinuxBoot(
      { manifestUrl: "./artifacts.json" },
      "booting unmodified Linux 6.6.63 + busybox in wasm…",
      { requestKey: "busybox", onClaim: () => setGuestChip("busybox") },
    ));
}
if (bootAlpineBtn) {
  bootAlpineBtn.addEventListener("click", () =>
    runLinuxBoot(
      {
        // E3-T11 production default: the deterministic rootfs is fetched lazily by immutable,
        // content-addressed chunks. No full-image request occurs.
        manifestUrl: "./artifacts-alpine.json",
        mode: "chunked",
        imageManifestUrl: R2_ASSETS + "/chunked-alpine/manifest.json",
        // E3-T03: `?cacheBudgetMib=N` boots with an N-MiB cache to exercise eviction (0 → 256 default).
        cacheBudgetMib: Number(new URLSearchParams(location.search).get("cacheBudgetMib")) || 0,
        // E3-T05: `?persist=1` persists the CoW overlay to IndexedDB (writes survive a reload).
        persist: new URLSearchParams(location.search).get("persist") === "1",
        // E3-T08 test hook: ?persistMax=N sets the dirty-bytes backpressure threshold.
        persistMax: Number(new URLSearchParams(location.search).get("persistMax")) || undefined,
        ramMib: 256,
        fileTransfer: true,
      },
      "booting production Alpine via LAZY CHUNK FETCH — only touched chunks download; ~minutes to login:…",
      { requestKey: "alpine", onClaim: () => setGuestChip("alpine") },
    ));
}
if (bootAlpineFullBtn) {
  bootAlpineFullBtn.addEventListener("click", () =>
    runLinuxBoot(
      { manifestUrl: "./artifacts-alpine.json", mode: "disk", ramMib: 256, fileTransfer: true },
      "debug boot: loading the full Alpine ext4 image before virtio-blk startup…",
      { requestKey: "alpine", onClaim: () => setGuestChip("alpine") },
    ));
}
// E4-T01/T02 browser-evidence hooks (additive, test-only): the served index.html on this branch
// does not expose the #boot-alpine button, so provide a programmatic trigger that runs the SAME
// chunked lazy-fetch Alpine boot the button would, plus a wasm-readiness getter so a Playwright
// driver can wait before booting. Inert unless called.
window.__wasmReady = () => wasmReady;
window.__bootAlpineChunked = () =>
  runLinuxBoot(
    {
      manifestUrl: "./artifacts-alpine.json",
      mode: "chunked",
      imageManifestUrl: R2_ASSETS + "/chunked-alpine/manifest.json",
      cacheBudgetMib: 0,
      ramMib: 256,
      fileTransfer: true,
    },
    "E4 browser profiling boot (chunked Alpine, lazy fetch)",
    { requestKey: "alpine", onClaim: () => setGuestChip("alpine") },
  );
// E4-T28e test-only hook: attach the locally pinned GCC overlay as a real second virtio-blk drive
// while booting the real Alpine guest. It is deliberately absent from the production UI and only
// exists when the verifier opts into `?testHooks=1`.
if (new URLSearchParams(location.search).has("testHooks")) {
  window.__bootGccInteractive = () =>
    runLinuxBoot(
      {
        manifestUrl: "./artifacts-alpine.json",
        mode: "chunked",
        imageManifestUrl: "./releases/chunked-alpine/manifest.json",
        bootProfileUrl: null,
        persist: false,
        bootSnapshot: false,
        ramMib: 256,
        extraDiskUrl: "./gcc-overlay/gcc.ext4",
        extraDiskSha256: "f53445f65b5e32b9fe3c47e0f84c52c850da2c747edae0abca60e9592a758c4a",
      },
      "E4-T28e GCC interactive browser proof",
      { requestKey: "gcc", onClaim: () => setGuestChip("alpine") },
    );
  // E5-T34a test-only hook: a COLD (no snapshot, no persistence) local chunked Alpine boot. Pass
  // `{ wholeImageUrl, wholeImageSha256, wholeImageSize }` for whole-image prefill, or nothing for
  // the lazy per-chunk baseline the prefill must match.
  window.__bootAlpineChunkedCold = (extra = {}) =>
    runLinuxBoot(
      {
        manifestUrl: "./artifacts-alpine.json",
        mode: "chunked",
        imageManifestUrl: "./releases/chunked-alpine/manifest.json",
        bootProfileUrl: null,
        persist: false,
        bootSnapshot: false,
        ramMib: 256,
        ...extra,
      },
      extra.wholeImageUrl ? "E5-T34a whole-image prefill boot" : "E5-T34a lazy chunked baseline boot",
      { requestKey: "alpine", onClaim: () => setGuestChip("alpine") },
    );
}
// ── Docker tab ⇄ real boot bridge ─────────────────────────────────────────────
// The Docker "Run" button drives the SAME real boot machinery as this Terminal tab — it never
// simulates a shell. For busybox we boot the real busybox userland on RISC-V Linux (the initramfs
// boot, which works everywhere incl. GitHub Pages) and land the user at the real `#` prompt.
// HONEST SCOPE: this runs the real busybox multi-call binary; it is NOT the wvrun/OCI-overlay
// isolation path (unshare + overlay + pivot_root), which is built and native-tested
// (crates/cli/tests/boot_wvrun.rs) but not yet baked into the served in-browser image.
const runBannerEl = document.getElementById("run-banner");
let currentRunBanner = null;
function setRunBanner(html) {
  currentRunBanner = html;
  // Deliberately a no-op now: the Demo tab's blue status bar shows guest/boot state, so we keep the
  // terminal free of info banners. (Signature kept — callers still invoke it.)
  void html;
  if (!runBannerEl) return;
  runBannerEl.style.display = "none";
  return;
  // eslint-disable-next-line no-unreachable
  if (html != null) runBannerEl.innerHTML = html;
}

// The REAL guest console byte stream, tapped for anyone who wants it (the Docker tab attaches its
// output pane here). These are the EXACT bytes written to xterm via onOutput above — not a separate
// buffer that JS fills. `lastBootError` is the message from the most recent failed boot so the
// Docker tab can render a typed error instead of falling back to anything canned.
const consoleSubscribers = new Set();
function emitConsole(u8) {
  for (const fn of consoleSubscribers) {
    try { fn(u8); } catch { /* a broken subscriber must not break the console */ }
  }
}
// Shared, serialized fenced RPC into the guest — the Docker tab AND the IDE tab use this to run shell
// commands (`wvrun ps`, `ls`, `cat`, writing files, …) and read their output. Sends `<cmd>; printf
// '\n__WVEND_<id>_%s\n' $?` and delegates complete-marker parsing to guest-rpc.js. Requires the guest at
// a shell (see isGuestReady). Serialized via a promise chain so callers don't interleave.
let execChain = Promise.resolve();
let execSeq = 0;
// A live stream owns the one tty until stop() has proved that the shell is back at a command
// boundary. Merely queueing Ctrl-C is not enough: a foreground command can still flush output after
// the callback that requested stop() returns, and the next fenced RPC would then ingest that tail.
// The barrier resolves only after a private no-op fence has run after Ctrl-C; queued RPCs await it.
let streamBarrier = Promise.resolve();
let activeStream = false;
let cancelActiveStream = null;
let quietGuestExec = false;
const pendingGuestExecs = new Set();
class GuestBridgeError extends Error {
  constructor(code, message) {
    super(message);
    this.name = "GuestBridgeError";
    this.code = code;
  }
}
function rejectPendingGuestExecs() {
  const error = new GuestBridgeError("GUEST_STOPPED", "guest stopped while an RPC was pending");
  for (const pending of [...pendingGuestExecs]) pending.reject(error);
}
function guestExec(cmd, timeoutMs = 60000, sendBytes = null, options = {}) {
  const task = async () => {
    const streamStopError = await streamBarrier;
    if (streamStopError) throw streamStopError;
    // A checkpoint opens with its exact pending UART bytes. IDE directory probes are commands
    // too: do not append one to a paused software session before the user chooses Resume.
    const owner = linuxCtl;
    if (owner && linuxActiveRequest?.sessionSoftware && await owner.isPaused()) {
      throw new GuestBridgeError("GUEST_PAUSED", "Checkpoint guest is paused; choose Resume before running commands");
    }
    if (owner !== linuxCtl) throw new GuestBridgeError("GUEST_STOPPED", "guest changed before an RPC started");
    return new Promise((resolve, reject) => {
      if (!linuxCtl) return reject(new GuestBridgeError("GUEST_UNAVAILABLE", "guest not up"));
      const quiet = options?.quiet === true;
      if (quiet) quietGuestExec = true;
      const rid = `${Date.now().toString(36)}${execSeq++}`;
      const parser = createFencedRpc(rid);
      let timer = null;
      let sendTimer = null;
      let settled = false;
      let entry = null;
      let onc;
      const cleanup = () => {
        if (timer !== null) clearTimeout(timer);
        if (sendTimer !== null) clearTimeout(sendTimer);
        if (onc) consoleSubscribers.delete(onc);
        if (entry) pendingGuestExecs.delete(entry);
        if (quiet) quietGuestExec = false;
      };
      const finish = (settler) => {
        if (settled) return;
        settled = true;
        cleanup();
        settler();
      };
      entry = { reject: (error) => finish(() => reject(error)) };
      pendingGuestExecs.add(entry);
      onc = (u8) => {
        const result = parser.feed(u8);
        if (!result) return;
        finish(() => resolve(result));
      };
      consoleSubscribers.add(onc);
      timer = setTimeout(
        () => finish(() => reject(new GuestBridgeError("GUEST_TIMEOUT", "guest command timed out"))),
        timeoutMs,
      );
      sendTimer = setTimeout(() => {
        sendTimer = null;
        const bytes = new TextEncoder().encode(formatRpcCommand(cmd, rid));
        // Boot-time cache priming runs before the terminal input sink is attached. It still uses
        // the real controller input bridge, but accepts a direct sender for that one serialized
        // command; normal callers continue through the terminal backpressure queue.
        if (sendBytes) sendBytes(bytes);
        else ui.typeBytes(bytes);
      }, 0);
    });
  };
  execChain = execChain.then(task, task);
  return execChain;
}
let lastBootError = null;
// Large boot artifacts (kernel, initramfs, the ~130 MB chunked Alpine image) are hosted on Cloudflare
// R2, not on Pages — this keeps the Pages deploy small and under the 25 MiB/file limit. `?assetBase=`
// overrides (e.g. local dev serving its own copies via serve-dev). The manifests' relative
// `releases/…` URLs are rewritten to this base at deploy time (tools/deploy-cloudflare.sh).
const R2_ASSETS =
  new URLSearchParams(location.search).get("assetBase") ||
  "https://pub-c7188e40d3a0463183db72f9dd03cae2.r2.dev";
// Whether the Alpine (container-capable) artifacts are deployed — set by the load-time probe below.
let alpineAvailable = false;
// E3.6-T05: whether the node-preinstalled Alpine artifacts are deployed (the default flavor).
let nodeAlpineAvailable = false;
// E5.5-T03a: whether the immutable Omarchy desktop manifest is present. Its 4 GiB image is
// chunked on R2 and deliberately does not participate in Alpine's persistent overlay/snapshot path.
let omarchyAvailable = false;
// E5-T34c: the shared Replay Chrome 108 + Node 26 desktop. Its boot manifest names the kernel, the
// chunk manifest and the whole-image .img.gz; null until the load-time probe has read it.
let replayDesktopManifest = null;
const graphicsSelect = document.getElementById("desktop-graphics");
if (graphicsSelect) graphicsSelect.value = _startupQuery.get("gpu") === "0" || !_useCpuWorker ? "software" : "gpu";
const gpuStatusEl = document.getElementById("gpu-status");
let gpuStatsTimer = null;
function showGpuStatus(stats) {
  if (!gpuStatusEl || !stats) return;
  document.documentElement.dataset.gpuQualified = String(Boolean(stats.qualified));
  if (stats.lost) {
    const retry = document.getElementById("gpu-retry"); if (retry) retry.hidden = false;
    gpuStatusEl.textContent = "GPU connection lost. Reload to restart, or choose software rendering in the launcher.";
    emitGuestLifecycleEvent("wvm:guest-error", { message: gpuStatusEl.textContent, gpuContextLost: true });
  } else if (stats.qualified) {
    const counts = stats.counters ?? {};
    gpuStatusEl.textContent = `GPU active · ${counts.completed ?? 0} completed jobs · ${counts.draws ?? 0} draws · ${counts.exchanges ?? 0} transfers`;
  }
}
// Guest readiness: flips true when the booted guest reaches a usable shell prompt. The Docker/IDE tabs
// gate on this; a `wvm:guest-ready` window event fires once per boot. Reset when a new boot starts.
let guestReady = false;
let desktopReady = false;
let promptTail = "";
let desktopReadinessGeneration = 0;
let desktopReadinessTimer = null;
function watchOmarchyDesktop() {
  if (!_omarchyDesktopMode) return;
  const generation = desktopReadinessGeneration;
  const check = async () => {
    if (generation !== desktopReadinessGeneration || !guestReady) return;
    try {
      // This is the real compositor's IPC, through the existing serialized guest console bridge.
      // A boot/restoration event alone must never hide the loading/error surface.
      const result = await guestExec("XDG_RUNTIME_DIR=/run/user/1000 hyprctl -i 0 -j layers", 300000, null, { quiet: true });
      if (generation !== desktopReadinessGeneration || !guestReady) return;
      if (result.exit === 0 && hasOmarchyShellBar(JSON.parse(result.stdout))
        && presentation?.snapshot().successfulPresents > 0 && hasDesktopPixels(presentation.readPixels())) {
        desktopReady = true;
        emitGuestLifecycleEvent("wvm:desktop-ready");
        return;
      }
    } catch { /* A compositor that is still starting is not a successful desktop. */ }
    if (generation === desktopReadinessGeneration && guestReady) desktopReadinessTimer = setTimeout(check, 5000);
  };
  desktopReadinessTimer = setTimeout(check, 1000);
}
// E5-T34c: the Replay desktop's root monitor prints REPLAY_DESKTOP_READY on the serial console
// only after sway has mapped both the Chrome window and the Node terminal AND Chrome reported its
// smoke-page PASS title (tools/replay-desktop/rootfs/usr/local/sbin/replay-desktop-monitor). The
// marker alone never uncovers the canvas: real, non-uniform presented pixels are also required.
let replayDesktopTail = "";
let replayDesktopMarkerSeen = false;
function scanReplayDesktopOutput(text) {
  if (!_replayDesktopMode || currentGuestKind !== "replay-desktop" || replayDesktopMarkerSeen) return;
  replayDesktopTail = (replayDesktopTail + text).slice(-4096);
  if (!/REPLAY_DESKTOP_READY uptime=/.test(replayDesktopTail)) return;
  watchReplayDesktopPixels();
}
// E5-T34e: a warm restore resumes AFTER the guest printed REPLAY_DESKTOP_READY (the snapshot was
// captured on that marker), so the restored path enters the same pixel gate directly.
function watchReplayDesktopPixels() {
  if (!_replayDesktopMode || currentGuestKind !== "replay-desktop" || replayDesktopMarkerSeen) return;
  replayDesktopMarkerSeen = true;
  markGuestReady();
  const generation = desktopReadinessGeneration;
  const check = () => {
    if (generation !== desktopReadinessGeneration || !guestReady) return;
    if (presentation?.snapshot().successfulPresents > 0 && hasDesktopPixels(presentation.readPixels())) {
      desktopReady = true;
      emitGuestLifecycleEvent("wvm:desktop-ready");
      return;
    }
    desktopReadinessTimer = setTimeout(check, 1000);
  };
  desktopReadinessTimer = setTimeout(check, 250);
}
function markGuestReady() {
  if (guestReady) return;
  guestReady = true;
  try { window.dispatchEvent(new Event("wvm:guest-ready")); } catch {}
  watchOmarchyDesktop();
}
function resetGuestReady() {
  desktopReadinessGeneration++;
  clearTimeout(desktopReadinessTimer);
  guestReady = false;
  desktopReady = false;
  promptTail = "";
  replayDesktopTail = "";
  replayDesktopMarkerSeen = false;
  try { window.dispatchEvent(new Event("wvm:guest-booting")); } catch {}
}

// E3.6-T05: shared body for the Alpine-family chunked/restore boots (bare Alpine + node-Alpine). Both
// use the SAME chunked base (R2 chunked-alpine) + the SAME persistent restore path; only the manifest
// (which names the RAM snapshot + overlay-delta to restore) and the guest chip differ.
async function bootAlpineFlavor(manifestUrl, chip, imageManifestUrl, bootProfileUrl) {
  const _imgManifest = imageManifestUrl || (R2_ASSETS + "/chunked-alpine/manifest.json");
  // The deployed R2 Alpine release ships its matching ordered first-touch profile. Pass an explicit
  // value for each caller: Node-Alpine has no restore-bound profile yet, so it intentionally remains
  // on demand + sequential readahead.
  const _bootProfile = bootProfileUrl ?? null;
  // Return-visit fast-restore is handled in loader.js: the RAM restore is armed whenever a coherent,
  // unmodified overlay is present (not only on a fresh seed), so reloads restore instead of cold-booting;
  // a MODIFIED overlay is rejected by restoreDecisionCode → cold boot. `?keep`/`?persist=1`/`?noSnapshot`
  // are honored in the loader.
  const _bootArgs = new URLSearchParams(location.search).has("e3t12dSingleUser")
    ? "root=/dev/vda rw console=ttyS0 earlycon=sbi init=/bin/sh"
    : undefined;
  const boot = await runLinuxBoot(
    {
      manifestUrl,
      mode: "chunked",
      imageManifestUrl: _imgManifest,
      bootProfileUrl: _bootProfile,
      bootargs: _bootArgs,
      cacheBudgetMib: Number(new URLSearchParams(location.search).get("cacheBudgetMib")) || 0,
      // The restore needs the persistent (IndexedDB overlay) path: the seeded post-boot disk delta
      // lives in that overlay. Default ON so the shipped RAM snapshot + delta restore in ~1s;
      // `?persist=0` forces the non-persistent lazy boot (no restore).
      persist: new URLSearchParams(location.search).get("persist") !== "0",
      // `?noSnapshot` disables the boot-snapshot restore (cold-boot baseline for A/B timing).
      bootSnapshot: !new URLSearchParams(location.search).has("noSnapshot"),
      ramMib: 256,
      fileTransfer: true,
    },
    "booting production Alpine via LAZY CHUNK FETCH — only touched chunks download…",
    {
      requestKey: chip,
      onClaim: () => {
        lastBootError = null;
        setRunBanner(
          'Booting <b>Alpine</b> (lazy chunk fetch)… restoring a build-time snapshot — the console below is the real guest.',
        );
        setGuestChip(chip);
      },
    },
  );
  if (boot?.winner !== chip) {
    return { ok: false, conflict: true, error: `${boot?.winner ?? "another guest"} boot already owns the VM` };
  }
  return linuxCtl
    ? { ok: true, ...(boot?.already ? { already: true } : {}) }
    : { ok: false, error: lastBootError || "boot failed" };
}

// Omarchy is a fresh graphical demo session on every launch. Its paired warm image is restored
// into memory; it never reuses/mutates an Alpine disk or waits for another tab's writer lock.
async function bootOmarchy() {
  const query = new URLSearchParams(location.search);
  const assetBase = query.get("omarchyAssetBase") || R2_ASSETS;
  const accelerated = graphicsSelect?.value !== "software" && _useCpuWorker && !query.has("persist");
  delete document.documentElement.dataset.gpuBootError;
  for (const id of ["gpu-retry", "gpu-cold-retry"]) {
    const action = document.getElementById(id); if (action) action.hidden = true;
  }
  if (gpuStatusEl) gpuStatusEl.textContent = accelerated ? "Checking GPU support…" : "Software desktop snapshot selected.";
  const boot = await runLinuxBoot(
    {
      manifestUrl: accelerated ? "./artifacts-omarchy-virgl.json" : "./artifacts-omarchy.json",
      virgl: accelerated,
      gpuRuntime: accelerated && !query.has("noSnapshot") ? "published-factory-v1" : undefined,
      interactiveClock: accelerated ? "paced-on-keyboard" : undefined,
      gpuTrace: query.has("testHooks") && query.has("gpuTrace"),
      mode: "chunked",
      requestImageManifestBaseUrl: assetBase.replace(/\/+$/, ""),
      bootProfileUrl: null,
      bootargs: "root=/dev/vda rw console=ttyS0 earlycon=sbi plymouth.enable=0",
      cacheBudgetMib: Number(query.get("omarchyCacheMib")) || 256,
      decodedCacheEntries: query.get("decodedCacheEntries") ?? "4096",
      // Explicit cold/persistent options are diagnostic capture tools; the launcher's default is
      // an independent in-memory copy of the shipped desktop, including on repeat visits.
      persist: query.get("persist") === "1",
      freshDesktop: !accelerated && !query.has("noSnapshot") && !query.has("persist"),
      bootSnapshot: !query.has("noSnapshot"),
      ramMib: 1024,
      imageLen: 4 * 1024 * 1024 * 1024,
      fileTransfer: false,
      slirpNet: false,
      slirpProvider: "offline",
      enableMic: false,
      guestClock: "icount",
      icountDivider: Number(query.get("omarchyDivider")) || 64,
      jitAdmissionProbe: query.get("jitAdmissionProbe") === "1",
      jitColdCounterRecycling: query.get("jitColdCounterRecycling") === "1" && isLoopbackOrigin(location),
      fastInterpreter: true,
      jit: true,
      quantum: 500_000,
    },
    "booting the Omarchy graphical desktop on RISC-V…",
    {
      requestKey: "omarchy",
      onClaim: () => {
        lastBootError = null;
        setRunBanner(
          "Booting <b>Omarchy</b> (immutable desktop image)… the display and serial console are live guest output.",
        );
        setGuestChip("omarchy");
        if (osLauncherStatusEl) osLauncherStatusEl.textContent = query.has("noSnapshot")
          ? "Starting Omarchy — downloading the desktop chunks it needs."
          : "Restoring Omarchy’s desktop and graphics…";
      },
    },
  );
  if (boot?.winner !== "omarchy") {
    return { ok: false, conflict: true, error: `${boot?.winner ?? "another guest"} boot already owns the VM` };
  }
  return linuxCtl
    ? { ok: true, ...(boot?.already ? { already: true } : {}) }
    : { ok: false, error: lastBootError || "boot failed" };
}

// E5-T34c: the shared Replay Chrome 108 + Node 26 desktop (the E5-T34b image). A cold boot of a
// read-only ext4 with the E5-T34a whole-image prefill: ONE streamed .img.gz request, every 256 KiB
// chunk then sliced from that verified JS-side buffer, so there is no per-chunk network fetch. The
// device layout matches the native E5-T34b harness (tools/replay-desktop/native-boot.mjs): the
// browser assembly's keyboard/tablet/mouse + software virtio-gpu, the 6.6.63 kernel, JIT with
// deterministic instruction time divided by 64. RAM is 1 GiB (the browser Omarchy size), not the
// native 2 GiB: guest RAM is one wasm32 allocation and 2048 MiB = 2^31 B exceeds isize::MAX, so
// `Machine::try_new` refuses it. E5-T34b measured a 182 MiB guest RAM high-water mark.
// E5-T34e: when the manifest carries the warm `bootSnapshot` (captured at REPLAY_DESKTOP_READY by
// tools/build-replay-desktop-snapshot.sh from this exact image and device layout), it downloads in
// parallel with the image and is restored instead of the cold boot; the loader cold-boots if it is
// absent, declared for another image/kernel/layout, or refused by the wasm coherence guard.
// `?noSnapshot` forces the cold boot.
const REPLAY_DESKTOP_BOOTARGS =
  "root=/dev/vda ro rootfstype=ext4 rootwait init=/sbin/init console=ttyS0 earlycon=sbi quiet loglevel=4";
function replayDesktopBootOptions(manifest) {
  const artifacts = manifest?.artifacts ?? {};
  const chunks = artifacts.chunkManifest;
  const whole = artifacts.wholeImage;
  if (typeof chunks?.url !== "string" || typeof whole?.url !== "string"
    || !/^[0-9a-f]{64}$/u.test(whole.uncompressedSha256 ?? "") || !Number.isSafeInteger(whole.uncompressedSize)) {
    throw new Error("Replay desktop manifest is missing its chunk manifest or whole image");
  }
  const absolute = (url) => new URL(url, location.href).href;
  const warm = Boolean(artifacts.bootSnapshot) && !new URLSearchParams(location.search).has("noSnapshot");
  return {
    manifestUrl: "./artifacts-replay-desktop.json",
    mode: "chunked",
    imageManifestUrl: absolute(chunks.url),
    bootProfileUrl: null,
    wholeImageUrl: absolute(whole.url),
    wholeImageSha256: whole.uncompressedSha256,
    wholeImageSize: whole.uncompressedSize,
    bootargs: REPLAY_DESKTOP_BOOTARGS,
    persist: false,
    bootSnapshot: warm,
    readOnlyRootSnapshot: warm,
    ramMib: 1024,
    fileTransfer: false,
    slirpNet: false,
    slirpProvider: "offline",
    enableMic: false,
    guestClock: "icount",
    icountDivider: 64,
    // An idle guest keeps real time and lets the worker sleep (E5-T37b); the restored snapshot is
    // a retire-count one either way. `?pace=0` restores the unpaced clock for an A/B.
    interactiveClock: new URLSearchParams(location.search).get("pace") === "0" ? undefined : "paced",
    fastInterpreter: true,
    // Interpreter only: on this desktop the JIT retired 27% of instructions and recompiled most
    // of what it installed, and was slower than the interpreter (E4-T40a). Without it the turbo
    // run loop takes over (E4-T40b). `?jit=1` restores the JIT for an A/B.
    jit: false,
    // A click in Chrome runs through about 200,000 distinct code blocks. With 16384 slots the
    // interpreter re-decoded 300,000-380,000 blocks per click; with 262144 it re-decodes a few
    // thousand (E4-T40d). `?decodedCacheEntries=16384` restores the old size for an A/B.
    decodedCacheEntries: new URLSearchParams(location.search).get("decodedCacheEntries") ?? 262144,
    // E4-T40c4: compiled page units for the hottest code pages (a page compiles after 131072 block
    // entries into it). At that threshold a click settles at ~150 ms against ~165 ms without units
    // and `node -e` takes ~0.82 s against ~1.18 s; lower thresholds compile too much (2048: ~33 new
    // pages per click, slower than the interpreter). `?pages=0` turns units off, `?pages=N` picks N.
    pageUnits: 131072,
    quantum: 500_000,
  };
}
// E5-T43f: the Replay desktop's network. The guest's virtio-net runs the slirp stack in the page; its
// outbound TCP/UDP goes through one WebSocket to the public relay (E5-T43a, a Cloudflare Worker in
// front of wvrelay), which needs a short-lived token for this page's origin from the relay's /token.
// DNS goes over DoH from the page. Fail closed: no token, no network, the desktop still boots and
// the page says the network is off. `?net=0` turns it off without asking the relay anything.
const REPLAY_DESKTOP_RELAY = "https://wasm-vm-relay.brett-lamy.workers.dev";
const REPLAY_DESKTOP_TOKEN_TIMEOUT_MS = 8000;
async function replayDesktopNetwork(search = location.search, fetchImpl = fetch) {
  if (new URLSearchParams(search).get("net") === "0") return { state: "disabled", reason: "?net=0" };
  try {
    const response = await fetchImpl(`${REPLAY_DESKTOP_RELAY}/token`, {
      cache: "no-store", credentials: "omit", signal: AbortSignal.timeout(REPLAY_DESKTOP_TOKEN_TIMEOUT_MS),
    });
    if (!response.ok) throw new Error(`the relay answered ${response.status}`);
    const body = await response.json();
    if (typeof body?.token !== "string" || !body.token
      || typeof body.ws !== "string" || !body.ws.startsWith("wss://")) {
      throw new Error("the relay's token answer is malformed");
    }
    return { state: "online", token: body.token, ws: body.ws };
  } catch (error) {
    return { state: "off", reason: error?.name === "TimeoutError" ? "the relay did not answer" : String(error?.message || error) };
  }
}
function showReplayDesktopNetwork(network) {
  document.documentElement.dataset.replayNetwork = network.state;
  const text = network.state === "online"
    ? "network: online through the relay"
    : `network: off (${network.reason})`;
  try { window.__replayDesktopNetwork = { state: network.state, reason: network.reason ?? null }; } catch { /* test hook */ }
  (network.state === "off" ? console.warn : console.info)(`wasm-vm: Replay desktop ${text}`);
  if (network.state !== "off") return;
  // Only a failure is shown on the desktop itself; `?net=0` is the user's own choice.
  let el = document.getElementById("replay-network-off");
  if (!el) {
    el = document.createElement("div");
    el.id = "replay-network-off";
    el.setAttribute("role", "status");
    el.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:50;padding:6px 10px;border-radius:6px;"
      + "background:rgba(60,20,20,.9);color:#fdd;font:12px/1.3 system-ui,sans-serif;cursor:pointer";
    el.title = "Click to dismiss";
    el.addEventListener("click", () => el.remove());
    document.body.appendChild(el);
  }
  el.textContent = `Network off: ${network.reason}. The desktop runs offline; reload to retry.`;
}
async function bootReplayDesktop() {
  let options;
  try {
    options = replayDesktopBootOptions(replayDesktopManifest);
  } catch (error) {
    return { ok: false, error: error?.message || String(error) };
  }
  const network = await replayDesktopNetwork();
  showReplayDesktopNetwork(network);
  if (network.state === "online") {
    options = { ...options, slirpNet: true, slirpProvider: "websocket", slirpWebsocket: network.ws,
      slirpRelayToken: network.token };
  }
  const boot = await runLinuxBoot(
    options,
    "booting the shared Replay Chrome 108 + Node 26 desktop on RISC-V…",
    {
      requestKey: "replay-desktop",
      onClaim: () => {
        lastBootError = null;
        setRunBanner(options.readOnlyRootSnapshot
          ? "Starting the <b>Replay desktop</b> (the whole image and its warm snapshot download together, then it resumes)… the display and serial console are live guest output."
          : "Booting the <b>Replay desktop</b> (one whole-image download, then a cold boot)… the display and serial console are live guest output.",
        );
        setGuestChip("replay-desktop");
        if (osLauncherStatusEl) osLauncherStatusEl.textContent = options.readOnlyRootSnapshot
          ? "Downloading the Replay desktop image and its warm snapshot…"
          : "Downloading the whole Replay desktop image…";
      },
    },
  );
  if (boot?.winner !== "replay-desktop") {
    return { ok: false, conflict: true, error: `${boot?.winner ?? "another guest"} boot already owns the VM` };
  }
  return linuxCtl
    ? { ok: true, ...(boot?.already ? { already: true } : {}) }
    : { ok: false, error: lastBootError || "boot failed" };
}

async function preflightGpuSessionCandidate(id, checkpoint, database) {
  const {SessionStore} = await import('./session-store.js');
  const {SessionGpuCheckpoints} = await import('./session-gpu-checkpoints.js');
  const store = await SessionStore.open(database);
  let savedProfile;
  try { savedProfile = (await store.withReadLease(() => new SessionGpuCheckpoints(store).admit(
    id, checkpoint, GPU_CHECKPOINT_BUILD_ID, SOFTWARE_CHECKPOINT_WASM_SHA256))).pair.profile; }
  finally { await store.close(); }
  // The candidate is signed, but its saved limits must also fit this physical browser GPU.
  const [{qualifyVirglHost}, {selectCheckpointProfile}] = await Promise.all([
    import('./renderer/virgl-command/production.mjs'),
    import('./renderer/virgl-command/checkpoint-profile.mjs'),
  ]);
  const probe = new OffscreenCanvas(1, 1);
  const gl = probe.getContext('webgl2', {antialias:false,alpha:true,depth:true,stencil:true,
    failIfMajorPerformanceCaveat:true});
  try { selectCheckpointProfile(await qualifyVirglHost(gl), savedProfile); }
  finally { gl?.getExtension('WEBGL_lose_context')?.loseContext(); }
}

window.wvmDemo = {
  guestSession,
  isGuestUp: () => !!linuxCtl,
  async setDisplay(width, height) { return await linuxCtl?.setDisplay?.(width, height) ?? false; },
  async displayStats() { return await linuxCtl?.displayStats?.() ?? null; },
  async gpuStats() { return await linuxCtl?.gpuStats?.() ?? null; },
  async captureGpuSession(id, checkpoint, database = 'wasm-vm-sessions-v1') {
    const controller = linuxCtl;
    if (!controller?.gpuSessionConfiguration || !desktopReady) throw Error('A ready accelerated desktop is required');
    const {SessionStore} = await import('./session-store.js');
    const {SessionGpuCheckpoints} = await import('./session-gpu-checkpoints.js');
    const store = await SessionStore.open(database);
    try {
      if (linuxCtl !== controller) throw Error('Accelerated guest changed before capture');
      const result = await new SessionGpuCheckpoints(store).captureController(id, checkpoint, controller);
      if (linuxCtl !== controller) throw Error('Accelerated guest changed during capture');
      return result;
    } finally { await store.close(); }
  },
  async preflightGpuSession(id, checkpoint, database = 'wasm-vm-sessions-v1') {
    if (linuxBootPromise) throw Error('Another guest is booting');
    const incumbent = linuxCtl;
    await preflightGpuSessionCandidate(id, checkpoint, database);
    if (linuxBootPromise || linuxCtl !== incumbent) throw Error('Original guest changed during GPU admission');
    return {admitted:true};
  },
  async restoreGpuSession(id, checkpoint, database = 'wasm-vm-sessions-v1') {
    if (linuxBootPromise) throw Error('Another guest is booting');
    const query = new URLSearchParams(location.search);
    const incumbent = linuxCtl;
    // Reject a foreign, incomplete or unsupported pair before retiring the live owner.
    await preflightGpuSessionCandidate(id, checkpoint, database);
    if (linuxBootPromise || linuxCtl !== incumbent) throw Error('Original guest changed during GPU admission');
    if (incumbent) await retireLinuxController(incumbent);
    if (linuxCtl || linuxBootPromise) throw Error('Another guest owns the page');
    const key = 'gpu-session-' + crypto.randomUUID();
    const boot = await runLinuxBoot({manifestUrl:'./artifacts-omarchy-virgl.json',
      sessionGpuCheckpoint:{database,id,checkpoint},virgl:true,mode:'chunked',
      bootSnapshot:false,persist:false,slirpNet:false,slirpProvider:'offline',enableMic:false,
      gpuTrace:query.has('testHooks')&&query.has('gpuTrace'),
      fileTransfer:false,ramMib:1024,guestClock:'icount',icountDivider:64,
      interactiveClock:'paced-on-keyboard',jit:true,quantum:500_000,imageLen:4*1024*1024*1024},
    'restoring an accelerated session checkpoint',
    {requestKey:key,onClaim:()=>{lastBootError=null;setGuestChip('omarchy');}});
    if (boot.winner !== key || !linuxCtl) throw Error(lastBootError || 'Accelerated checkpoint did not restore');
    return {restored:await linuxCtl.restoredFromBootSnapshot(),epoch:(await linuxCtl.gpuStats()).epoch};
  },
  async loseGpuContext(when="now") { return await linuxCtl?.loseGpuContext?.(when) ?? false; },
  // E5-T20d/T20e: inspect the real context/ring pair without exposing a second unlock path.
  audioAutoplay: () => audioAutoplayPolicy,
  audioSink: () => audioSink,
  audioReady: () => audioReady,
  audioPipelineReady: () => audioPipelineReady,
  microphone: () => microphoneCapture.snapshot(),
  microphoneStart: (info) => microphoneCapture.onPcmStart(info),
  microphoneRetry: () => microphoneCapture.retry(),
  async audioOutputReady() {
    return Boolean(await linuxCtl?.audioOutputReady?.());
  },
  async audioCaptureReady() {
    return Boolean(await linuxCtl?.audioCaptureReady?.());
  },
  async captureState() {
    return await linuxCtl?.captureState?.() ?? null;
  },
  // Subscribe to the real guest console stream (Uint8Array chunks). Returns an unsubscribe fn.
  onConsole(fn) { consoleSubscribers.add(fn); return () => consoleSubscribers.delete(fn); },
  // Inject bytes through the REAL terminal input bridge — the same backpressure queue → ttyS0 RX
  // path that keystrokes and paste take. This is NOT a side channel: it is exactly how a human types.
  sendInput(bytes) { ui.typeBytes(bytes); },
  // Focus the real terminal so the user can keep typing after a programmatic run.
  focusTerminal() { ui.focus(); },
  // Boot the real busybox userland. Resolves { ok:true } once the guest is running, { ok:true,
  // already:true } if it was already up, or { ok:false, error } if the real boot path refused to
  // start (e.g. a manifest/integrity failure) — the caller must show that error, never fall back.
  async runBusybox() {
    const boot = await runLinuxBoot(
      { manifestUrl: "./artifacts.json" },
      "booting the real busybox userland on RISC-V Linux (in wasm)…",
      {
        requestKey: "busybox",
        onClaim: () => {
          lastBootError = null;
          setRunBanner(
            'Booting a real RISC-V Linux guest → <b>busybox</b> userland… watch the console below; ' +
            'you will land at the <code>#</code> shell prompt in a few seconds.',
          );
          setGuestChip("busybox");
        },
      },
    );
    if (boot?.winner !== "busybox") {
      return { ok: false, conflict: true, error: `${boot?.winner ?? "another guest"} boot already owns the VM` };
    }
    return linuxCtl
      ? { ok: true, ...(boot?.already ? { already: true } : {}) }
      : { ok: false, error: lastBootError || "boot failed" };
  },
  // Boot the ALPINE guest (chunked, lazy-fetch) — the one that ships `wvrun` + baked OCI bundles at
  // /opt/containers, so the Docker tab can run REAL containers. Resolves { ok:true } once running,
  // { ok:true, already:true } if already up, or { ok:false, error } if the boot refused/failed. Needs
  // the Alpine artifacts to be deployed (artifacts-alpine.json + releases/chunked-alpine/).
  async bootAlpine() {
    return bootAlpineFlavor(
      "./artifacts-alpine.json",
      "alpine",
      undefined,
      // The refreshed production base has no separately published profile yet. Passing null keeps
      // the optional probe off the network (a missing optional asset would otherwise surface as a
      // browser 404) while sequential readahead still covers cold chunk demand.
      null,
    );
  },
  // E3.6-T05: boot the NODE-preinstalled Alpine guest — same chunked base + restore machinery, but the
  // shipped RAM snapshot + overlay-delta land at a shell with `node` already on PATH (no boot, no apk
  // wait). This is the default autoboot flavor. Needs artifacts-node-alpine.json (built by
  // tools/build-node-alpine-snapshot.sh) deployed alongside the chunked-alpine base.
  async bootNodeAlpine() {
    // E3.6-T05: node-preinstalled Alpine restore. Node is baked into a re-chunked base
    // (chunked-node-alpine), so it is lazy-loaded from that base on cache-miss disk reads exactly like
    // Node is baked INTO its own re-chunked base (chunked-node-alpine on R2), so node's files
    // lazy-load from that base on cache-miss reads exactly like the OS. The shipped RAM snapshot is
    // small (page cache dropped before capture) and the overlay-delta tiny (boot writes ∪ drift). The
    // snapshot in artifacts-node-alpine.json is stamped to the chunked-node-alpine base_hash.
    return bootAlpineFlavor(
      "./artifacts-node-alpine.json",
      "node-alpine",
      R2_ASSETS + "/chunked-node-alpine/manifest.json",
      // The plain-Alpine first-touch profile is actively harmful for the separately re-chunked
      // Node base: it speculatively fetched ~90 unused chunks during a one-line Node command. Until
      // a restore-bound Node profile is recorded, demand + sequential readahead is faster and exact.
      null,
    );
  },
  // Boot the Omarchy desktop image. This is intentionally a separate entry point from the Alpine
  // flavor helper: Omarchy is a cold immutable 4 GiB guest today, so no persistent overlay or
  // Alpine warm snapshot may be selected for it.
  async bootOmarchy() {
    return bootOmarchy();
  },
  // E5-T34c: the shared Replay Chrome 108 + Node 26 desktop (whole-image prefill, cold boot).
  async bootReplayDesktop() {
    return bootReplayDesktop();
  },
  replayDesktopArtifactsPresent: () => replayDesktopManifest !== null,
  // True only once the booted guest actually has the container runtime (Alpine, not the busybox
  // initramfs). The Docker tab uses this to know whether it can run wvrun.
  alpineArtifactsPresent: () => alpineAvailable,
  // True once the booted guest has reached a usable shell prompt (Docker/IDE tabs gate on this).
  isGuestReady: () => guestReady,
  // E3-T12e: public Docker-tab snapshot surface. The loader already restores a coherent
  // persistent snapshot before advertising the guest as ready; this wrapper keeps the visible
  // control on the same real controller and pauses a live guest around the durable save boundary.
  async snapshotStatus() {
    const controller = linuxCtl;
    if (!controller?.snapshotDecision || !controller?.snapshotGeneration) {
      return { available: false, decision: "missing", generation: null, restored: false };
    }
    try {
      const [decision, generation] = await Promise.all([
        controller.snapshotDecision(),
        controller.snapshotGeneration(),
      ]);
      return {
        available: true,
        decision: String(decision || "missing"),
        generation: Number(generation),
        restored: Boolean(controller.restoredFromBootSnapshot?.()),
      };
    } catch (error) {
      return {
        available: false,
        decision: "error",
        generation: null,
        restored: false,
        code: "SNAPSHOT_STATUS_FAILED",
        error: error?.message || String(error),
      };
    }
  },
  async snapshotSave() {
    const controller = linuxCtl;
    if (!controller?.snapshotSave) {
      return { ok: false, code: "SNAPSHOT_UNAVAILABLE", error: "persistent snapshot support is unavailable" };
    }
    const started = performance.now();
    let wasPaused = false;
    try { wasPaused = Boolean(await controller.isPaused?.()); } catch {}
    try {
      if (!wasPaused) await controller.pause?.();
      // The snapshot contains RAM/page-cache state while the overlay is the durable disk view.
      // Flush any guest writes at the same paused boundary first, so the saved generation and the
      // serialized machine describe one coherent filesystem rather than a RAM-only write.
      const overlayStable = (stats) => !stats ||
        (Number(stats.pendingBlocks || 0) === 0 && !stats.flushWaiting && !stats.writeWaiting);
      for (let snapshotAttempt = 0; snapshotAttempt < 20; snapshotAttempt += 1) {
        if (controller.persist) {
          for (let attempt = 0; attempt < 20; attempt += 1) {
            await controller.persist();
            if (!controller.persistStats) break;
            const stats = await controller.persistStats();
            if (overlayStable(stats)) {
              // A guest WRITE can enqueue its overlay block in the tick that delivered the fenced
              // command marker. Require a second idle sample after yielding so that late queue work
              // cannot advance the generation immediately after the snapshot is recorded.
              await new Promise((resolve) => setTimeout(resolve, 50));
              if (overlayStable(await controller.persistStats())) break;
            }
            await new Promise((resolve) => setTimeout(resolve, 25));
          }
        }
        try {
          await controller.snapshotSave();
          break;
        } catch (error) {
          // Core quiescence may acknowledge the durable WRITE and then park
          // the next queued WRITE. Flush that new batch before trying again;
          // preserve its refusal until the disk/RAM pair is actually coherent.
          if (snapshotAttempt === 19 || !String(error?.message || error).startsWith("not_quiesced:")) throw error;
          await new Promise((resolve) => setTimeout(resolve, 25));
        }
      }
      const state = await this.snapshotStatus();
      return { ok: true, elapsedMs: performance.now() - started, ...state };
    } catch (error) {
      const raw = error?.message || String(error);
      const code = raw === "read_only"
        ? "SNAPSHOT_READ_ONLY"
        : raw === "not_persistent"
          ? "SNAPSHOT_NOT_PERSISTENT"
          : error?.code || "SNAPSHOT_SAVE_FAILED";
      return { ok: false, code, error: raw, elapsedMs: performance.now() - started };
    } finally {
      if (!wasPaused) {
        try { await controller.resume?.(); } catch {}
      }
    }
  },
  // Run a shell command in the guest, resolve { stdout, exit } (shared, serialized — see guestExec).
  exec: (cmd, timeoutMs, options) => guestExec(cmd, timeoutMs, null, options),
  // E3.5-T05e canonical name: a fenced request/response RPC over the one console. Serialized so
  // back-to-back callers can't interleave; the END marker embeds the guest-computed `$?`, so a
  // command's own echo can never satisfy its own (unique-id) marker. Returns { stdout, exit }.
  run: (cmd, timeoutMs, options) => guestExec(cmd, timeoutMs, null, options),
  // E3.5-T05e: probe the BOOTED guest (not the load-time asset check) for the container runtime —
  // true only when `/usr/local/bin/wvrun` is executable AND `/opt/containers/index.json` exists.
  // The public busybox build has neither, so this fails closed there (no pretense of a runtime).
  async hasContainerRuntime() {
    if (!linuxCtl) return false;
    // The Alpine snapshot resumes before its runtime files' chunks are necessarily resident. The
    // first probe can therefore observe a guest-side EIO while the demand fetch is being scheduled;
    // retry the same real in-guest predicate a bounded number of times so callers do not mistake
    // that transient cache miss for the busybox-only image. A genuinely absent runtime still fails
    // closed after the bounded attempts.
    for (let attempt = 0; attempt < 3; attempt += 1) {
      try {
        const r = await guestExec(
          "test -x /usr/local/bin/wvrun && test -f /opt/containers/index.json && echo WVRUN_OK",
          15000,
        );
        if (r.exit === 0 && r.stdout.includes("WVRUN_OK")) return true;
      } catch {
        return false;
      }
    }
    return false;
  },
  // E3.5-T05e: a long-lived STREAMING channel over the same console for `wvrun logs -f <id>` and
  // interactive `exec -it`. Unlike run()/exec() (fenced request/response), this stays open: it taps
  // the real console stream, splits on newlines (ANSI/CR stripped like exec), and calls onLine(line)
  // for each. The returned handle's stop() sends Ctrl-C to end the follow/interactive command WITHOUT
  // killing the guest shell, and send(bytes) feeds the interactive side (-it). A stream monopolizes
  // the one console until stop() or the command's private completion fence — that is the honest
  // single-tty multiplexing this task requires. `options.onEnd` receives { exit, error, natural }.
  stream(cmd, onLine, options = {}) {
    if (!linuxCtl) throw new Error("guest not up");
    if (activeStream) throw new Error("a guest stream is already active");
    activeStream = true;
    const dec = new TextDecoder();
    let buf = "";
    let stopped = false;
    let sawBegin = false;
    let finished = false;
    let stopRequested = false;
    let finishStream;
    const streamRid = `${Date.now().toString(36)}${execSeq++}`;
    const streamMarker = `__WVEND_${streamRid}_`;
    const stoppedAt = new Promise((resolve) => {
      finishStream = (error = null, exit = null, natural = false) => {
        if (finished) return;
        finished = true;
        stopped = true;
        consoleSubscribers.delete(onc);
        if (drainOnc) consoleSubscribers.delete(drainOnc);
        if (stopTimer) clearTimeout(stopTimer);
        activeStream = false;
        cancelActiveStream = null;
        // Let later callers proceed even when the stop handshake failed; the error is delivered to
        // the RPC that was waiting on this barrier, and a fresh caller can make its own decision.
        streamBarrier = Promise.resolve();
        try { options?.onEnd?.({ error, exit, natural, stopped: stopRequested }); } catch { /* consumer cleanup is best effort */ }
        resolve(error);
      };
    });
    cancelActiveStream = () => finishStream(new GuestBridgeError("GUEST_STOPPED", "guest stopped during a live stream"));
    streamBarrier = stoppedAt;
    let drainOnc = null;
    let stopTimer = null;
    const onc = (u8) => {
      buf += dec.decode(u8, { stream: true }).replace(/\x1b\[[0-9;?]*[ -/]*[@-~]/g, "").replace(/\r/g, "");
      let nl;
      while ((nl = buf.indexOf("\n")) !== -1) {
        const line = buf.slice(0, nl);
        buf = buf.slice(nl + 1);
        // The shell echo can wrap at arbitrary terminal widths, so it is not a reliable boundary.
        // Discard every line until the exact guest-emitted nonce BEGIN fence, then expose only the
        // stream payload before the existing nonce END fence.
        if (!sawBegin) {
          if (line === `__WVBEGIN_${streamRid}`) sawBegin = true;
          continue;
        }
        if (line.startsWith(streamMarker)) {
          const exitText = line.slice(streamMarker.length);
          if (/^\d+$/.test(exitText)) {
            finishStream(null, Number(exitText), true);
            continue;
          }
        }
        if (!stopped) {
          try { onLine(line); } catch { /* a broken consumer must not break the stream */ }
        }
      }
    };
    consoleSubscribers.add(onc);
    setTimeout(() => ui.typeBytes(new TextEncoder().encode(formatRpcCommand(cmd, streamRid))), 0);
    return {
      // Interactive input for `exec -it`. Deferred via setTimeout(0) because a consumer may call
      // this from inside onLine (which runs in the console-emit loop); driving the machine
      // synchronously from there trips the re-entrancy guard and the bytes get dropped.
      send: (bytes) => { if (!finished) setTimeout(() => ui.typeBytes(bytes), 0); },
      stop: () => {
        if (finished) return stoppedAt;
        stopRequested = true;
        stopped = true;
        buf = "";
        // Keep the stream subscriber attached while the foreground command drains. It is muted by
        // `stopped`, but retaining it prevents those bytes from becoming the next RPC's input.
        const stopRid = `${Date.now().toString(36)}${execSeq++}`;
        const drainParser = createFencedRpc(stopRid);
        drainOnc = (u8) => {
          if (drainParser.feed(u8)) finishStream();
        };
        consoleSubscribers.add(drainOnc);
        stopTimer = setTimeout(
          () => finishStream(new Error("guest stream stop timed out")),
          10000,
        );
        // Ctrl-C ends the follow/interactive command. Deferred for the same re-entrancy reason:
        // stop() is typically called from within onLine (a console callback). The private fence is
        // queued after Ctrl-C and can complete only once the shell has accepted the interrupt.
        setTimeout(() => {
          try {
            ui.typeBytes(new Uint8Array([0x03]));
            setTimeout(() => {
              try {
                ui.typeBytes(new TextEncoder().encode(formatRpcCommand(":", stopRid)));
              } catch (error) {
                finishStream(error);
              }
            }, 0);
          } catch (error) {
            finishStream(error);
          }
        }, 0);
        return stoppedAt;
      },
    };
  },
};

// E9-T06: library actions share the ordinary page's one-controller ownership protocol.
// Restore admission and actual-topology construction finish privately before the old guest retires.
void mountSessionTimeline(document.getElementById('session-timeline'),{
  pauseLive:async()=>{await linuxCtl?.pause();},
}).then(timeline=>{if(_startupQuery.has('testHooks'))window.__sessionTimeline=timeline;});
void mountSessionLibrary(document.getElementById("session-library"), {
  current: () => linuxCtl ? {controller: linuxCtl, profile: Boolean(linuxActiveRequest?.sessionSoftware),
    accelerated: Boolean(linuxCtl.gpuSessionConfiguration
      && linuxActiveRequest?.manifestUrl === './artifacts-omarchy-virgl.json'),
    ready: linuxActiveRequest?.manifestUrl === './artifacts-omarchy-virgl.json' ? desktopReady : guestReady} : null,
  captureGpu: (id, checkpoint) => window.wvmDemo.captureGpuSession(id, checkpoint),
  async replaceGpu({id, checkpoint}) {
    if (!_omarchyDesktopMode) {
      await window.wvmDemo.preflightGpuSession(id, checkpoint);
      const destination = new URL(location.pathname, location.href);
      for (const [key, value] of [['guest', 'omarchy'], ['gpu', '1'], ['desktop', '1'],
        ['noAutoBoot', '1'], ['gpuSessionId', id], ['gpuSessionPoint', checkpoint]])
        destination.searchParams.set(key, value);
      destination.hash = 'ide';
      location.assign(destination.href);
      return {navigating:true};
    }
    await window.wvmDemo.restoreGpuSession(id, checkpoint);
    return linuxCtl;
  },
  async replace(checkpoint) {
    const response = await fetch("./session-software-fixture.json");
    if (!response.ok) throw Error("Checkpoint guest configuration unavailable");
    const fixture = await response.json();
    const options = {sessionSoftware: true, manifestUrl: fixture.boot_manifest, mode: "chunked",
      imageManifestUrl: fixture.image_manifest, baseUrl: fixture.base_url, bootProfileUrl: null,
      persist: false, bootSnapshot: false, ramMib: fixture.ram_mib, bootargs: fixture.bootargs,
      guestClock: "icount", icountDivider: 10, slirpNet: false, slirpProvider: "offline", enableMic: false,
      sessionCheckpoint: checkpoint};
    if (checkpoint) {
      const candidate = await _bootLinux(options);
      await stopLinuxController(candidate);
    }
    if (linuxBootPromise) await linuxBootPromise;
    if (linuxCtl) await retireLinuxController(linuxCtl);
    if (linuxCtl || linuxBootPromise) throw Error("Another guest owns the page");
    const key = "session-" + crypto.randomUUID();
    const boot = await runLinuxBoot(options, "offline checkpoint guest", {
      requestKey: key, onClaim: () => {lastBootError = null; setGuestChip("alpine");},
    });
    if (boot.winner !== key || !linuxCtl) throw Error(lastBootError || "Checkpoint guest did not start");
    return linuxCtl;
  },
}).then(library => {
  sessionLibrary = library;
  if (_startupQuery.has("testHooks")) window.__sessionLibrary = library;
});

// E2-T22: "Fit" re-fits the rendered grid to the panel and surfaces the matching `stty` line.
// A serial console carries no out-of-band winsize, so resize is cooperative: if a guest is live
// the button types the `stty rows R cols C` straight into it, so vi/top use the full area.
const termFitBtn = document.getElementById("term-fit");
const sttyHintEl = document.getElementById("stty-hint");
if (termFitBtn) {
  termFitBtn.addEventListener("click", () => {
    ui.fitNow();
    const hint = ui.sttyHint();
    if (sttyHintEl) sttyHintEl.textContent = hint;
    if (linuxCtl) ui.typeBytes(new TextEncoder().encode(hint + "\n"));
  });
}
// Test hook: Playwright drives keyboard input + reads the backpressure high-water via this.
window.__term = ui;

// E2-T23 legacy fallback: without the T09d display scheduler, idle the executor while the tab is
// hidden. The production scheduler keeps the guest live and drains display work on its bounded
// timer, so serial output remains observable in a hidden tab.
document.addEventListener("visibilitychange", () => {
  if (!linuxCtl || presentation?.snapshot?.().scheduler) return;
  const pending = document.hidden ? linuxCtl.pause() : linuxCtl.resume();
  void Promise.resolve(pending).catch(() => {});
});
// Test hook for the timekeeping spec — drive pause/resume without a real tab switch.
window.__linux = {
  pause: () => linuxCtl?.pause(),
  resume: () => linuxCtl?.resume(),
  isPaused: async () => Boolean(await linuxCtl?.isPaused?.()),
  // E4: did this boot skip the Linux boot by restoring the shipped boot snapshot?
  restoredFromBootSnapshot: () => !!linuxCtl?.restoredFromBootSnapshot?.(),
};
// E5-T26e: the browser round-trip harness supplies the live T23d Channel. Keep the composition
// boundary on the page so it can call the actual T22 PresentationController, including its clear
// and viewport policy, while the guest transaction remains behind the worker-safe controller.
window.__desktopRestore = (snapshot, hostViewport, agentChannel) =>
  restoreDesktopThroughHost({
    controller: linuxCtl,
    agentChannel: agentChannel ?? desktopAgentSession?.channel,
    presentation,
    viewportController: displayViewport,
  }, snapshot, hostViewport);
// E3-T21c proof hook: the UI must not mistake an attached controller for guest-agent readiness.
window.__fileTransferReady = async () =>
  Promise.all([0, 1].map(async (slot) => Boolean(await linuxCtl?.fileTransferReady?.(slot))));
// E3-T02 test hook: the chunked-boot lazy-fetch instrumentation ({ fetches, bytes, error } | null).
window.__chunkedStats = async () => await linuxCtl?.fetchStats?.() ?? null;
// E3-T15 test hook: counters from the production DHCP server for the current guest boot.
window.__dhcpStats = async () => await linuxCtl?.dhcpStats?.() ?? null;
// E3-T05 test hook: force a durable flush of the overlay to IndexedDB (Promise → blocks persisted).
window.__persist = () => linuxCtl?.persist?.() ?? Promise.resolve(0);
// E3-T10 proof hook: `{ pendingBlocks, pendingBytes, flushWaiting, writeWaiting }`.
window.__persistStats = async () => await linuxCtl?.persistStats?.() ?? null;
// E3-T12d resume-snapshot hooks (persistent boot only) — a Playwright spec drives save → advance gen
// → decision === "stale", and save → reload → decision === "resume".
// Take + durably persist a whole-machine resume snapshot; resolves true on success.
window.__snapshotSave = async () => {
  if (!linuxCtl?.snapshotSave) return false;
  await linuxCtl.snapshotSave();
  return true;
};
// The resume-vs-cold-boot verdict for the persisted snapshot against the live machine identity.
window.__snapshotDecision = async () => linuxCtl?.snapshotDecision?.() ?? "missing";
// Advance the overlay commit generation (invalidates a prior snapshot → "stale"). Returns new gen.
window.__snapshotAdvanceGen = async () => await linuxCtl?.snapshotAdvanceGen?.() ?? 0;
// Current overlay generation, including the value reconstructed from durable metadata on reopen.
window.__snapshotGeneration = async () => await linuxCtl?.snapshotGeneration?.() ?? 0;
// AC3 export/import: raw persisted-blob bytes out, and persist an external blob into this base's store.
window.__snapshotExport = async () => linuxCtl?.snapshotExport?.() ?? null;
window.__snapshotRestore = async () => linuxCtl?.snapshotRestore?.() ?? "missing";
window.__snapshotImport = async (bytes) => {
  if (!linuxCtl?.snapshotImport) return false;
  await linuxCtl.snapshotImport(bytes);
  return true;
};

const statusEl = document.getElementById("status");
const versionEl = document.getElementById("version");
const suiteRunBtn = document.getElementById("suite-run");
const suiteStopBtn = document.getElementById("suite-stop");
const suiteHeatmap = document.getElementById("suite-heatmap");
const suiteStatus = document.getElementById("suite-status");
const suiteCount = document.getElementById("suite-count");
const metricTotal = document.getElementById("metric-total");
const metricPass = document.getElementById("metric-pass");
const metricFail = document.getElementById("metric-fail");
const metricDone = document.getElementById("metric-done");
const eventClockRun = document.getElementById("event-clock-run");
const eventClockStatus = document.getElementById("event-clock-status");
let eventClockRunning = false;
let eventClockResult = null;
let inputRecordingRunning=false,inputRecordingResult=null;
const inputRecordingRun=document.getElementById('input-recording-run'),inputRecordingStatus=document.getElementById('input-recording-status');
let networkCaptureRunning=false,networkCaptureResult=null;
const networkCaptureRun=document.getElementById("network-capture-run"),networkCaptureStatus=document.getElementById("network-capture-status");
let sessionReplayRunning=false,sessionReplayResult=null;
const sessionReplayRun=document.getElementById("session-replay-run"),sessionReplayStatus=document.getElementById("session-replay-status");
let streamedReplayResult=null;
const streamedReplayRun=document.getElementById("streamed-replay-run"),streamedReplayStatus=document.getElementById("streamed-replay-status");
let sessionKeyframeRunning=false,sessionKeyframeResult=null;
const sessionKeyframeRun=document.getElementById("session-keyframe-run"),sessionKeyframeStatus=document.getElementById("session-keyframe-status");
let gpuJournalRunning=false,gpuJournalResult=null;
let gpuReaderResult=null;
const gpuReaderRun=document.getElementById("gpu-history-reader-run"),gpuReaderStatus=document.getElementById("gpu-history-reader-status");
let witnessPagesRunning=false,witnessPagesResult=null;
const witnessPagesRun=document.getElementById("witness-pages-run"),witnessPagesStatus=document.getElementById("witness-pages-status");
const gpuJournalRun=document.getElementById("gpu-journal-stream-run"),gpuJournalStatus=document.getElementById("gpu-journal-stream-status");
let ownedHttpRunning=false,ownedHttpResult=null;
const ownedHttpRun=document.getElementById("owned-http-run"),ownedHttpStatus=document.getElementById("owned-http-status");
let unrecordedRunning=false,unrecordedResult=null;
const unrecordedRun=document.getElementById("unrecorded-control-run"),unrecordedStatus=document.getElementById("unrecorded-control-status");
let sessionSeekRunning=false,sessionSeekResult=null;
const sessionSeekRun=document.getElementById("session-seek-run"),sessionSeekStatus=document.getElementById("session-seek-status");
let deviceCompletionsRunning=false,deviceCompletionsResult=null;
const deviceCompletionsRun=document.getElementById("device-completions-run"),deviceCompletionsStatus=document.getElementById("device-completions-status");
let timeEntropyRunning=false,timeEntropyResult=null;
const timeEntropyRun=document.getElementById('time-entropy-run'),timeEntropyStatus=document.getElementById('time-entropy-status');
const suiteProgressBar = document.getElementById("suite-progress-bar");
const hoverCard = document.getElementById("hover-card");
const hoverName = document.getElementById("hover-name");
const hoverStatus = document.getElementById("hover-status");
const hoverDetail = document.getElementById("hover-detail");

const GROUP_ORDER = ["rv64ui-p", "rv64um-p", "rv64ua-p", "rv64uf-p", "rv64ud-p", "rv64uc-p", "rv64mi-p"];

// A test tap: every byte delivered to the terminal is also recorded here so an automated
// check can assert byte-exact delivery independent of how xterm.js renders it (angle 5).
window.__consoleBytes = [];

let currentElf = null; // Uint8Array of the ELF to run
let currentName = "hello.elf";
let running = false; // serialize runs — overlapping clicks must not interleave output
let suiteRunning = false;
let suiteStopRequested = false;
let wasmReady = false;

const suiteDots = new Map();
const suiteResults = new Map();
const suiteGroups = new Map();
const suiteGroupMeta = new Map();
window.__suiteResults = suiteResults;

function setStatus(text) {
  statusEl.textContent = text;
}

// The terminal-bar chip that tells the user which guest userland the CLI runs in: `root@busybox` /
// `root@alpine`. Called when a boot starts; cleared when the machine halts. (The host is `wasm-vm`, the
// guest hostname, but the useful distinction for the user is which userland/runtime is live.)
let currentGuestKind = null;
const panelIdeEl = document.getElementById("panel-ide");
const osLauncherEl = document.getElementById("os-launcher");
const osLauncherStatusEl = document.getElementById("os-launcher-status");
const osOptionButtons = [...document.querySelectorAll("[data-os]")];
const osOptionMeta = new Map(
  [...document.querySelectorAll("[data-os-meta]")].map((el) => [el.dataset.osMeta, el]),
);

function setOsLauncherVisible(visible, message = null) {
  if (visible) {
    delete panelIdeEl?.dataset.osSelected;
    if (osLauncherEl) osLauncherEl.hidden = false;
  } else {
    if (panelIdeEl) panelIdeEl.dataset.osSelected = "true";
    if (osLauncherEl) osLauncherEl.hidden = true;
  }
  if (message && osLauncherStatusEl) osLauncherStatusEl.textContent = message;
}

function setOsOptionAvailability(kind, available, detail) {
  const button = osOptionButtons.find((el) => el.dataset.os === kind);
  const meta = osOptionMeta.get(kind);
  if (button && kind !== "busybox") button.disabled = !available;
  if (meta) {
    meta.dataset.state = available ? "ready" : "unavailable";
    meta.textContent = available ? detail : "unavailable on this host";
  }
}

function setGuestChip(kind) {
  currentGuestKind = kind;
  if (kind) {
    document.documentElement.dataset.linuxGuest = kind;
    setOsLauncherVisible(false);
  } else {
    delete document.documentElement.dataset.linuxGuest;
    setOsLauncherVisible(true, "Select a guest to start the shared VM.");
  }
  const el = document.getElementById("ide-term-who");
  if (!el) return;
  if (kind) {
    el.textContent = kind === "omarchy" ? "omarchy@omarchy-demo"
      : kind === "replay-desktop" ? "desktop@replay-desktop" : `root@${kind}`;
    el.title = kind === "node-alpine"
      ? "Alpine Linux userland with Node.js preinstalled — container-capable (wvrun / OCI)"
      : kind === "alpine"
      ? "Alpine Linux userland — container-capable (wvrun / OCI)"
      : kind === "omarchy"
      ? "Omarchy desktop image — Hyprland, Foot, and Quickshell"
      : kind === "replay-desktop"
      ? "Replay desktop image — sway with Replay Chrome 108 and a Node 26 terminal"
      : "busybox userland (initramfs)";
    el.hidden = false;
  } else {
    el.hidden = true;
  }
}

function setSuiteStatus(text) {
  suiteStatus.textContent = text;
}

function writeByte(b) {
  window.__consoleBytes.push(b);
  term.write(Uint8Array.of(b));
}

function yieldToPaint() {
  return new Promise((resolve) => requestAnimationFrame(resolve));
}

function statusLabel(status) {
  if (status === "pass") return "Passed";
  if (status === "fail") return "Failed";
  if (status === "error") return "Error";
  if (status === "running") return "Running";
  return "Queued";
}

function testGroup(name) {
  const match = name.match(/^(rv\d+[a-z]+-p)-/);
  return match ? match[1] : "other";
}

function groupIndex(group) {
  const index = GROUP_ORDER.indexOf(group);
  return index === -1 ? GROUP_ORDER.length : index;
}

function groupTests() {
  const grouped = new Map();
  for (const name of RISCV_TESTS) {
    const group = testGroup(name);
    if (!grouped.has(group)) grouped.set(group, []);
    grouped.get(group).push(name);
  }
  return [...grouped.entries()].sort((a, b) => {
    const order = groupIndex(a[0]) - groupIndex(b[0]);
    return order || a[0].localeCompare(b[0]);
  });
}

function renderSuiteHeatmap() {
  suiteCount.textContent = `${RISCV_TESTS.length} riscv-tests binaries`;
  metricTotal.textContent = String(RISCV_TESTS.length);
  suiteHeatmap.replaceChildren();
  suiteDots.clear();
  suiteResults.clear();
  suiteGroups.clear();
  suiteGroupMeta.clear();

  for (const [group, names] of groupTests()) {
    suiteGroups.set(group, names);
    const groupRow = document.createElement("div");
    groupRow.className = "test-group";
    groupRow.dataset.group = group;

    const label = document.createElement("div");
    label.className = "group-label";
    label.textContent = group;
    const meta = document.createElement("span");
    meta.className = "group-meta";
    meta.textContent = `${names.length} tests`;
    label.append(meta);
    suiteGroupMeta.set(group, meta);

    const grid = document.createElement("div");
    grid.className = "dot-grid";
    for (const name of names) {
      const dot = document.createElement("button");
      dot.type = "button";
      dot.className = "test-dot";
      dot.dataset.status = "pending";
      dot.dataset.name = name;
      dot.setAttribute("aria-label", `${name}: queued`);
      dot.addEventListener("mouseenter", () => showHoverCard(name, dot));
      dot.addEventListener("focus", () => showHoverCard(name, dot));
      dot.addEventListener("mouseleave", hideHoverCard);
      dot.addEventListener("blur", hideHoverCard);
      grid.append(dot);
      suiteDots.set(name, dot);
      suiteResults.set(name, { status: "pending", retired: null, detail: "" });
    }

    groupRow.append(label, grid);
    suiteHeatmap.append(groupRow);
  }
  updateSuiteSummary();
}

function updateSuiteDot(name, result) {
  suiteResults.set(name, result);
  const dot = suiteDots.get(name);
  if (!dot) return;
  dot.dataset.status = result.status;
  dot.setAttribute("aria-label", `${name}: ${statusLabel(result.status)}`);
  updateSuiteSummary();
  if (!hoverCard.hidden && hoverCard.dataset.name === name) {
    renderHoverCard(name);
  }
}

function resetSuiteDots() {
  hideHoverCard();
  for (const name of RISCV_TESTS) {
    updateSuiteDot(name, { status: "pending", retired: null, detail: "" });
  }
}

function updateSuiteSummary() {
  let pass = 0;
  let fail = 0;
  let done = 0;
  for (const result of suiteResults.values()) {
    if (result.status === "pass") pass += 1;
    if (result.status === "fail" || result.status === "error") fail += 1;
    if (result.status === "pass" || result.status === "fail" || result.status === "error") {
      done += 1;
    }
  }
  metricPass.textContent = String(pass);
  metricFail.textContent = String(fail);
  metricDone.textContent = String(done);
  suiteProgressBar.style.width = `${(done / RISCV_TESTS.length) * 100}%`;

  for (const [group, names] of suiteGroups) {
    let groupPass = 0;
    let groupFail = 0;
    let groupDone = 0;
    for (const name of names) {
      const status = suiteResults.get(name).status;
      if (status === "pass") groupPass += 1;
      if (status === "fail" || status === "error") groupFail += 1;
      if (status === "pass" || status === "fail" || status === "error") groupDone += 1;
    }
    const meta = suiteGroupMeta.get(group);
    if (meta) {
      meta.textContent =
        groupDone === names.length
          ? `${groupPass} pass, ${groupFail} fail`
          : `${groupDone}/${names.length} done`;
    }
  }

  refreshRoadmapLive();
}

// ── Roadmap progress panel ──────────────────────────────────────────────────
// Renders the 9-epic capability manifest (roadmap.js). Capabilities bound to a live
// riscv-tests group re-derive their status from the browser suite results after a run:
// a static "verified" row is promoted to "live" (all bound tests passed here) or flagged
// "regressed" (any failed). Rows with no bound group keep their offline evidence (RISCOF/CI).
const roadmapGrid = document.getElementById("roadmap-grid");
const roadmapSub = document.getElementById("roadmap-sub");
const roadmapCaps = [];

function makeEl(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

// The live riscv-tests binaries a capability is proven by: names under its group prefix,
// optionally narrowed to those whose name includes one of `filter`.
function capLiveNames(cap) {
  if (!cap.group) return [];
  return RISCV_TESTS.filter((name) => {
    if (!name.startsWith(cap.group)) return false;
    if (!cap.filter) return true;
    return cap.filter.some((f) => name.includes(f));
  });
}

function renderRoadmap() {
  const doneEpics = ROADMAP.filter((e) => e.status === "done").length;
  roadmapSub.textContent =
    `${doneEpics} / ${ROADMAP.length} epics complete · bound capabilities light up live as the suite runs`;
  roadmapGrid.replaceChildren();
  roadmapCaps.length = 0;

  for (const epic of ROADMAP) {
    const card = makeEl("div", `epic-card ${epic.status}`);
    const head = makeEl("div", "epic-head");
    head.append(
      makeEl("span", "epic-tag", epic.epic),
      makeEl("span", "epic-name", epic.title),
      makeEl("span", "epic-state",
        epic.status === "done" ? "complete"
          : epic.status === "next" ? "in progress"
          : epic.status === "cancelled" ? "cancelled"
          : "planned"),
    );
    const list = makeEl("ul", "cap-list");
    for (const cap of epic.caps) {
      const row = makeEl("li", "cap");
      const pip = makeEl("span", `cap-pip ${cap.status}`);
      const body = makeEl("div");
      body.append(makeEl("span", "cap-name", cap.name));
      const evEl = cap.evidence ? makeEl("span", "cap-ev", cap.evidence) : null;
      if (evEl) body.append(evEl);
      row.append(pip, body);
      list.append(row);
      roadmapCaps.push({
        pip,
        evEl,
        base: { status: cap.status, evidence: cap.evidence },
        names: capLiveNames(cap),
        probe: cap.probe,
      });
    }
    card.append(head, makeEl("div", "epic-blurb", epic.blurb), list);
    roadmapGrid.append(card);
  }
}

function refreshRoadmapLive() {
  const gpuReaderCap=ROADMAP.flatMap(epic=>epic.caps).find(cap=>cap.probe==="gpu-history-reader");
  document.getElementById("gpu-history-reader-pip").className="cap-pip "+(gpuReaderResult?.status==="passed"?"live":gpuReaderResult?.status==="failed"?"regressed":gpuReaderCap.status);
  const witnessCap=ROADMAP.flatMap(epic=>epic.caps).find(cap=>cap.probe==="witness-pages");
  document.getElementById("witness-pages-pip").className="cap-pip "+(witnessPagesResult?.status==="passed"?"live":witnessPagesResult?.status==="failed"?"regressed":witnessCap.status);
  const gpuJournalCap=ROADMAP.flatMap(epic=>epic.caps).find(cap=>cap.probe==="gpu-journal-stream");
  document.getElementById("gpu-journal-stream-pip").className="cap-pip "+(gpuJournalResult?.status==="passed"?"live":gpuJournalResult?.status==="failed"?"regressed":gpuJournalCap.status);
  const httpCap=ROADMAP.flatMap(epic=>epic.caps).find(cap=>cap.probe==="owned-http");
  document.getElementById("owned-http-pip").className="cap-pip "+(ownedHttpResult?.status==="passed"?"live":ownedHttpResult?.status==="failed"?"regressed":httpCap.status);
  const offCap=ROADMAP.flatMap(epic=>epic.caps).find(cap=>cap.probe==="unrecorded-control");
  document.getElementById("unrecorded-control-pip").className="cap-pip "+(unrecordedResult?.status==="passed"?"live":unrecordedResult?.status==="failed"?"regressed":offCap.status);
  const replayCap=ROADMAP.flatMap(epic=>epic.caps).find(cap=>cap.probe==="session-replay");
  document.getElementById("session-replay-pip").className="cap-pip "+(sessionReplayResult?.status==="passed"?"live":sessionReplayResult?.status==="failed"?"regressed":replayCap.status);
  const streamedCap=ROADMAP.flatMap(epic=>epic.caps).find(cap=>cap.probe==="streamed-replay");
  document.getElementById("streamed-replay-pip").className="cap-pip "+(streamedReplayResult?.status==="passed"?"live":streamedReplayResult?.status==="failed"?"regressed":streamedCap.status);
  const keyframeCap=ROADMAP.flatMap(epic=>epic.caps).find(cap=>cap.probe==="session-keyframe");
  document.getElementById("session-keyframe-pip").className="cap-pip "+(sessionKeyframeResult?.status==="passed"?"live":sessionKeyframeResult?.status==="failed"?"regressed":keyframeCap.status);
  const seekCap=ROADMAP.flatMap(epic=>epic.caps).find(cap=>cap.probe==="session-seek");
  document.getElementById("session-seek-pip").className="cap-pip "+(sessionSeekResult?.status==="passed"?"live":sessionSeekResult?.status==="failed"?"regressed":seekCap.status);
  const networkCap=ROADMAP.flatMap(epic=>epic.caps).find(cap=>cap.probe==="network-capture");
  document.getElementById("network-capture-pip").className="cap-pip "+(networkCaptureResult?.status==="passed"?"live":networkCaptureResult?.status==="failed"?"regressed":networkCap.status);
  const deviceCap=ROADMAP.flatMap(epic=>epic.caps).find(cap=>cap.probe==="device-completions");
  document.getElementById("device-completions-pip").className=`cap-pip ${deviceCompletionsResult?.status==="passed"?"live":deviceCompletionsResult?.status==="failed"?"regressed":deviceCap.status}`;
  const clockCap = ROADMAP.flatMap(epic => epic.caps).find(cap => cap.probe === "event-clock");
  document.getElementById("event-clock-pip").className = `cap-pip ${eventClockResult?.status === "passed" ? "live" : eventClockResult?.status === "failed" ? "regressed" : clockCap.status}`;
  const sourceCap=ROADMAP.flatMap(epic=>epic.caps).find(cap=>cap.probe==='time-entropy');
  document.getElementById('time-entropy-pip').className=`cap-pip ${timeEntropyResult?.status==='passed'?'live':timeEntropyResult?.status==='failed'?'regressed':sourceCap.status}`;
  const inputCap=ROADMAP.flatMap(epic=>epic.caps).find(cap=>cap.probe==='input-recording');
  document.getElementById('input-recording-pip').className=`cap-pip ${inputRecordingResult?.status==='passed'?'live':inputRecordingResult?.status==='failed'?'regressed':inputCap.status}`;
  for (const rc of roadmapCaps) {
    if(rc.probe==="gpu-history-replay"){const state=gpuReaderResult?.replay?.status;rc.pip.className="cap-pip "+(state==="passed"?"live":gpuReaderResult?.status==="failed"?"regressed":rc.base.status);if(rc.evEl)rc.evEl.textContent=state==="passed"?"Both long histories replayed through every authenticated witness window in private GPU workers · live in browser; full desktop qualification remains separate":rc.base.evidence;continue;}
    if(rc.probe==="gpu-history-reader"){const state=gpuReaderResult?.status;rc.pip.className="cap-pip "+(state==="passed"?"live":state==="failed"?"regressed":rc.base.status);if(rc.evEl)rc.evEl.textContent=state==="passed"?"Complete native input and disk histories read through bounded authenticated windows · live in browser; full desktop qualification remains separate":rc.base.evidence;continue;}
    if(rc.probe==="witness-pages"){const state=witnessPagesResult?.status;rc.pip.className="cap-pip "+(state==="passed"?"live":state==="failed"?"regressed":rc.base.status);if(rc.evEl)rc.evEl.textContent=state==="passed"?"130 native state witnesses, bounded pages and complete storage-only archive transfer · live in browser; full desktop qualification remains separate":rc.base.evidence;continue;}
    if(rc.probe==="gpu-journal-stream"){const state=gpuJournalResult?.status;rc.pip.className="cap-pip "+(state==="passed"?"live":state==="failed"?"regressed":rc.base.status);if(rc.evEl)rc.evEl.textContent=state==="passed"?"4,100 native inputs and 256 distinct block reads retained across bounded checkpoint intervals; a full parked-read keyframe replays to the final witness · live in browser; full desktop playback remains in qualification":rc.base.evidence;continue;}
    if(rc.probe==="owned-http"){const state=ownedHttpResult?.status;rc.pip.className="cap-pip "+(state==="passed"?"live":state==="failed"?"regressed":rc.base.status);if(rc.evEl)rc.evEl.textContent=state==="passed"?"Full Alpine fetches ten real HTTP bodies with recording off/on; closed-server replay matches the whole machine · live in browser":rc.base.evidence;continue;}
    if(rc.probe==="unrecorded-control"){const state=unrecordedResult?.status;rc.pip.className="cap-pip "+(state==="passed"?"live":state==="failed"?"regressed":rc.base.status);if(rc.evEl)rc.evEl.textContent=state==="passed"?"Linux boot excerpt runs with capture OFF and refuses history APIs · live in browser; no performance result":rc.base.evidence;continue;}
    if(rc.probe==="session-replay"){const state=sessionReplayResult?.status;rc.pip.className="cap-pip "+(state==="passed"?"live":state==="failed"?"regressed":rc.base.status);if(rc.evEl)rc.evEl.textContent=state==="passed"?"Pinned Linux, exact interpreter/JIT state and rejected unbranched input · live in browser":rc.base.evidence;continue;}
    if(rc.probe==="streamed-replay"){const state=streamedReplayResult?.status;rc.pip.className="cap-pip "+(state==="passed"?"live":state==="failed"?"regressed":rc.base.status);if(rc.evEl)rc.evEl.textContent=state==="passed"?"Two exact native windows, carried pending input and failed stale/malformed handoffs · live in browser":rc.base.evidence;continue;}
    if(rc.probe==="session-keyframe"){const state=sessionKeyframeResult?.status;rc.pip.className="cap-pip "+(state==="passed"?"live":state==="failed"?"regressed":rc.base.status);if(rc.evEl)rc.evEl.textContent=state==="passed"?"Two persisted RAM deltas, exact restore, missing ancestor refusal and shared retention · live in browser":rc.base.evidence;continue;}
    if(rc.probe==="session-seek"){const state=sessionSeekResult?.status;rc.pip.className="cap-pip "+(state==="passed"?"live":state==="failed"?"regressed":rc.base.status);if(rc.evEl)rc.evEl.textContent=state==="passed"?"Persisted keyframe seek, independent state digest and 100 superseded requests · live in browser":rc.base.evidence;continue;}
    if(rc.probe==="network-capture"){const state=networkCaptureResult?.status;rc.pip.className="cap-pip "+(state==="passed"?"live":state==="failed"?"regressed":rc.base.status);if(rc.evEl)rc.evEl.textContent=state==="passed"?"Guest network bytes, offline replay and transport suppression · live in browser":rc.base.evidence;continue;}
    if(rc.probe==="device-completions"){const state=deviceCompletionsResult?.status;rc.pip.className=`cap-pip ${state==="passed"?"live":state==="failed"?"regressed":rc.base.status}`;if(rc.evEl)rc.evEl.textContent=state==="passed"?"Guest block including 1.125 MiB COW DMA, file-agent and audio, pending restore and durable completion order · live in browser":rc.base.evidence;continue;}
    if(rc.probe==='time-entropy'){
      const state=timeEntropyResult?.status;rc.pip.className=`cap-pip ${state==='passed'?'live':state==='failed'?'regressed':rc.base.status}`;
      if(rc.evEl)rc.evEl.textContent=state==='passed'?'Actual guest time/RNG, pause, exact replay and typed divergences · live in browser':state==='failed'?'Time/entropy check failed in this browser':rc.base.evidence;
      continue;
    }
    if(rc.probe==='input-recording'){
      const state=inputRecordingResult?.status;rc.pip.className=`cap-pip ${state==='passed'?'live':state==='failed'?'regressed':rc.base.status}`;
      if(rc.evEl)rc.evEl.textContent=state==='passed'?'Guest UART/evdev delivery, durable reopen and live-input refusal · live in browser':state==='failed'?'Input recording check failed in this browser':rc.base.evidence;
      continue;
    }
    if (rc.probe === "event-clock") {
      const state = eventClockResult?.status;
      rc.pip.className = `cap-pip ${state === "passed" ? "live" : state === "failed" ? "regressed" : rc.base.status}`;
      if (rc.evEl) {
        rc.evEl.textContent = state === "passed" ? "Interpreter/JIT boundaries, event order and restore · live in browser"
          : state === "failed" ? "Execution boundary check failed in this browser" : rc.base.evidence;
        rc.evEl.className = `cap-ev${state === "passed" ? " live" : state === "failed" ? " regressed" : ""}`;
      }
      continue;
    }
    if (rc.names.length === 0) continue; // no live binding — keep static evidence
    let pass = 0;
    let done = 0;
    for (const name of rc.names) {
      const status = suiteResults.get(name)?.status;
      if (status === "pass") { pass += 1; done += 1; }
      else if (status === "fail" || status === "error") { done += 1; }
    }
    let cls = rc.base.status;
    let ev = rc.base.evidence;
    let evCls = "cap-ev";
    if (done > 0 && pass < done) {
      cls = "regressed";
      ev = `${done - pass} of ${rc.names.length} FAILED in-browser`;
      evCls = "cap-ev regressed";
    } else if (done === rc.names.length && done > 0) {
      cls = "live";
      ev = `${pass}/${rc.names.length} passing · live in browser`;
      evCls = "cap-ev live";
    }
    rc.pip.className = `cap-pip ${cls}`;
    if (rc.evEl) {
      rc.evEl.textContent = ev;
      rc.evEl.className = evCls;
    }
  }
}

function setInteractiveState() {
  const busy = witnessPagesRunning ||gpuJournalRunning || ownedHttpRunning || unrecordedRunning || running || suiteRunning || eventClockRunning || inputRecordingRunning || timeEntropyRunning || deviceCompletionsRunning || networkCaptureRunning || sessionReplayRunning || sessionKeyframeRunning || sessionSeekRunning;
  witnessPagesRun.disabled=busy||!wasmReady;
  gpuJournalRun.disabled=busy||!wasmReady;
  gpuReaderRun.disabled=busy||!wasmReady;
  ownedHttpRun.disabled=busy||!wasmReady;
  unrecordedRun.disabled=busy||!wasmReady;
  sessionReplayRun.disabled=busy||!wasmReady;
  streamedReplayRun.disabled=busy||!wasmReady;
  sessionKeyframeRun.disabled=busy||!wasmReady;
  sessionSeekRun.disabled=busy||!wasmReady;
  inputRecordingRun.disabled=busy||!wasmReady;
  timeEntropyRun.disabled=busy||!wasmReady;
  deviceCompletionsRun.disabled=busy||!wasmReady;
  networkCaptureRun.disabled=busy||!wasmReady;
  eventClockRun.disabled = busy || !wasmReady;
  runBtn.disabled = busy || !wasmReady;
  resetBtn.disabled = busy || !wasmReady;
  benchBtn.disabled = busy || !wasmReady;
  fileInput.disabled = busy || !wasmReady;
  suiteRunBtn.disabled = busy || !wasmReady;
  suiteStopBtn.disabled = !suiteRunning;
}

function renderHoverCard(name) {
  const result = suiteResults.get(name) || { status: "pending", retired: null, detail: "" };
  hoverCard.dataset.name = name;
  hoverName.textContent = name;
  hoverStatus.className = `hover-status ${result.status}`;
  hoverStatus.textContent = statusLabel(result.status);
  const retired = result.retired == null ? "retired: -" : `retired: ${result.retired.toLocaleString()}`;
  hoverDetail.textContent = result.detail ? `${retired}; ${result.detail}` : retired;
}

function placeHoverCard(target) {
  const rect = target.getBoundingClientRect();
  const gap = 8;
  const width = hoverCard.offsetWidth || 320;
  const height = hoverCard.offsetHeight || 92;
  const maxX = window.innerWidth - width - 12;
  let left = Math.min(Math.max(12, rect.left), Math.max(12, maxX));
  let top = rect.bottom + gap;
  if (top + height > window.innerHeight - 12) {
    top = rect.top - height - gap;
  }
  if (top < 12) top = 12;
  hoverCard.style.left = `${left}px`;
  hoverCard.style.top = `${top}px`;
}

function showHoverCard(name, target) {
  renderHoverCard(name);
  hoverCard.hidden = false;
  placeHoverCard(target);
}

function hideHoverCard() {
  hoverCard.hidden = true;
  hoverCard.removeAttribute("data-name");
}

function classifyRiscvTest(machine, status) {
  const retired = status.retired ?? null;
  if (status.kind === "exited") {
    if (status.code === 0) {
      return { status: "pass", retired, detail: "exit 0" };
    }
    return { status: "fail", retired, detail: `HTIF exit ${status.code}` };
  }
  if (status.kind === "trapped" && status.cause === "EcallFromM") {
    const regs = machine.registers();
    const a7 = regs[18];
    const a0 = regs[11];
    if (a7 === SYS_EXIT) {
      if (a0 === 0n) {
        return { status: "pass", retired, detail: "ecall exit 0" };
      }
      return { status: "fail", retired, detail: `case #${a0 >> 1n}` };
    }
    return { status: "fail", retired, detail: `ecall a7=${a7}` };
  }
  if (status.kind === "trapped") {
    return { status: "fail", retired, detail: `trap ${status.cause} tval=${status.tval}` };
  }
  return { status: "fail", retired, detail: "max-instrs reached" };
}

async function runRiscvTest(name) {
  updateSuiteDot(name, { status: "running", retired: null, detail: "loading" });
  await yieldToPaint();

  let machine;
  try {
    const res = await fetch(`./assets/riscv-tests/${name}`);
    if (!res.ok) {
      throw new Error(`HTTP ${res.status}`);
    }
    const elf = new Uint8Array(await res.arrayBuffer());
    machine = new WasmMachine(TEST_RAM_MIB);
    // Keep the live browser suite on the same predecoded/block-cache path as
    // the Linux demo so it exercises E4-T05's fast interpreter capability.
    if (typeof machine.setFastInterpreter === "function") {
      machine.setFastInterpreter(true);
    }
    machine.loadElf(elf);
    updateSuiteDot(name, { status: "running", retired: null, detail: "running" });
    await yieldToPaint();
    const status = machine.run(TEST_MAX_INSTRS);
    const result = classifyRiscvTest(machine, status);
    const digest = machine.stateDigest().slice(0, 12);
    result.detail = `${result.detail}; ${digest}`;
    return result;
  } catch (e) {
    return {
      status: "error",
      retired: null,
      detail: e.message || String(e),
    };
  } finally {
    if (machine) {
      machine.free();
    }
  }
}

async function runSuite() {
  if (witnessPagesRunning ||gpuJournalRunning || running || suiteRunning || !wasmReady) return;
  suiteRunning = true;
  suiteStopRequested = false;
  setInteractiveState();
  resetSuiteDots();
  term.writeln("\x1b[36mrunning riscv-tests in browser wasm\x1b[0m");
  const started = performance.now();
  try {
    for (const [index, name] of RISCV_TESTS.entries()) {
      if (suiteStopRequested) {
        setSuiteStatus(`stopped at ${index}/${RISCV_TESTS.length}`);
        break;
      }
      setSuiteStatus(`${index + 1}/${RISCV_TESTS.length} ${name}`);
      const result = await runRiscvTest(name);
      updateSuiteDot(name, result);
      if (result.status !== "pass") {
        term.writeln(`\x1b[31m${name}: ${result.detail}\x1b[0m`);
      }
    }
    if (!suiteStopRequested) {
      const elapsed = ((performance.now() - started) / 1000).toFixed(1);
      const failed = Number(metricFail.textContent);
      setSuiteStatus(`complete in ${elapsed}s`);
      term.writeln(`\x1b[36mriscv-tests complete: ${metricPass.textContent} passed, ${failed} failed\x1b[0m`);
    }
  } finally {
    suiteRunning = false;
    suiteStopRequested = false;
    setInteractiveState();
  }
}

// Run the current ELF on a FRESH machine (Reset semantics are automatic: every Run builds
// a new WasmMachine, so there is no stale state to leak between runs).
async function run() {
  if (witnessPagesRunning ||gpuJournalRunning || running || suiteRunning) return; // guard: ignore re-entrant/rapid clicks
  if (!currentElf) {
    setStatus("no ELF loaded");
    return;
  }
  running = true;
  setInteractiveState();
  try {
    let machine;
    try {
      machine = new WasmMachine(RAM_MIB);
    } catch (e) {
      term.writeln(`\x1b[31mcannot create machine: ${e}\x1b[0m`);
      return;
    }
    machine.setConsole(writeByte);
    try {
      machine.loadElf(currentElf);
    } catch (e) {
      // Bad ELF → render the loader error IN THE TERMINAL, keep the page usable.
      term.writeln(`\x1b[31m${currentName}: ${e.message || e}\x1b[0m`);
      setStatus(`load error`);
      machine.free();
      return;
    }
    let status;
    try {
      status = machine.run(100_000_000);
    } catch (e) {
      term.writeln(`\x1b[31mrun error: ${e.message || e}\x1b[0m`);
      setStatus("run error");
      machine.free();
      return;
    }
    const digest = machine.stateDigest();
    machine.free();
    if (status.kind === "exited") {
      setStatus(`exited code=${status.code} retired=${status.retired}`);
    } else if (status.kind === "trapped") {
      term.writeln(`\x1b[33mtrap: ${status.cause} (tval=${status.tval})\x1b[0m`);
      setStatus(`trapped ${status.cause} retired=${status.retired}`);
    } else {
      setStatus(`max-instrs reached retired=${status.retired}`);
    }
    console.debug(`[wasm-vm] ${currentName} digest=${digest}`);
  } finally {
    running = false;
    setInteractiveState();
  }
}

function reset() {
  if (witnessPagesRunning ||gpuJournalRunning || running || suiteRunning) return;
  term.reset();
  window.__consoleBytes = [];
  setStatus(`ready — ${currentName}`);
}

fileInput.addEventListener("change", async (ev) => {
  const file = ev.target.files && ev.target.files[0];
  if (!file) return;
  try {
    currentElf = new Uint8Array(await file.arrayBuffer());
    currentName = file.name;
    term.reset();
    window.__consoleBytes = [];
    setStatus(`loaded ${currentName} (${currentElf.length} bytes) — click Run`);
  } catch (e) {
    term.writeln(`\x1b[31mcould not read ${file.name}: ${e}\x1b[0m`);
  }
});

// E0-T24: MIPS baseline in the browser. Runs >= 10^7 retired instructions of loops.elf on
// the trace-off path and reports MIPS = retired / ms / 1000.
const benchBtn = document.getElementById("bench");
function runBench() {
  if (witnessPagesRunning ||gpuJournalRunning || running || suiteRunning) return;
  running = true;
  setInteractiveState();
  setStatus("benchmarking…");
  // Defer so the disabled/label paint before the synchronous bench blocks the thread.
  setTimeout(() => {
    try {
      const { retired, ms } = bench(10_000_000);
      const mips = retired / ms / 1000;
      const line = `browser MIPS=${mips.toFixed(1)} (retired=${retired}, ${ms.toFixed(0)} ms)`;
      term.writeln(`\x1b[36m${line}\x1b[0m`);
      setStatus(line);
      console.debug(`[wasm-vm] bench ${line}`);
    } catch (e) {
      term.writeln(`\x1b[31mbench error: ${e.message || e}\x1b[0m`);
      setStatus("bench error");
    } finally {
      running = false;
      setInteractiveState();
    }
  }, 0);
}

runBtn.addEventListener("click", run);
resetBtn.addEventListener("click", reset);
benchBtn.addEventListener("click", runBench);
suiteRunBtn.addEventListener("click", runSuite);
witnessPagesRun.addEventListener('click',async()=>{
 if(witnessPagesRunning||gpuJournalRunning||ownedHttpRunning||unrecordedRunning||running||suiteRunning||eventClockRunning||inputRecordingRunning||timeEntropyRunning||deviceCompletionsRunning||networkCaptureRunning||sessionReplayRunning||sessionKeyframeRunning||sessionSeekRunning||!wasmReady)return;
 witnessPagesRunning=true;witnessPagesResult=null;witnessPagesStatus.textContent='Recording native state witnesses…';setInteractiveState();refreshRoadmapLive();
 try{
  witnessPagesResult=await runWitnessPages({notify:row=>{witnessPagesStatus.textContent=`${row.witnesses}/130 native witnesses · ${row.checkpoints} saved checkpoints`;}});
  witnessPagesStatus.textContent=witnessPagesResult.status==='passed'?'Passed · 130 native witnesses remain in authenticated pages after cleanup and a complete local archive transfer. Playback is still being qualified.':'Failed · '+(witnessPagesResult.error??'incomplete witness history').split('\n')[0];
 }catch(error){witnessPagesResult={status:'failed',error:String(error)};witnessPagesStatus.textContent='Failed · '+error.message;}
 finally{if(_startupQuery.has('testHooks'))globalThis.__witnessPagesReport=witnessPagesResult;witnessPagesStatus.dataset.status=witnessPagesResult.status;witnessPagesRunning=false;refreshRoadmapLive();setInteractiveState();}
});
gpuReaderRun.addEventListener('click',async()=>{
 if(witnessPagesRunning||gpuJournalRunning||ownedHttpRunning||unrecordedRunning||running||suiteRunning||eventClockRunning||inputRecordingRunning||timeEntropyRunning||deviceCompletionsRunning||networkCaptureRunning||sessionReplayRunning||sessionKeyframeRunning||sessionSeekRunning||!wasmReady)return;
 gpuJournalRunning=true;gpuReaderResult=null;gpuReaderStatus.textContent='Recording and reading the complete test histories…';setInteractiveState();refreshRoadmapLive();
 try{
  gpuReaderResult=await runGpuHistoryReaderDemo({notify:row=>{gpuReaderStatus.textContent=row.stage==='replay'?row.message:`${row.variant==='count'?'Input':'Disk'} history · ${row.receipts} receipts`;}});
  gpuReaderStatus.textContent='Passed · both complete histories replayed through every authenticated witness window in the browser.';
 }catch(error){gpuReaderResult={status:'failed',failure:String(error)};gpuReaderStatus.textContent='Failed · '+error.message;}
 finally{if(_startupQuery.has('testHooks'))globalThis.__gpuHistoryReaderReport=gpuReaderResult;gpuReaderStatus.dataset.status=gpuReaderResult.status;gpuJournalRunning=false;refreshRoadmapLive();setInteractiveState();}
});
gpuJournalRun.addEventListener('click',async()=>{
 if(witnessPagesRunning||gpuJournalRunning||ownedHttpRunning||unrecordedRunning||running||suiteRunning||eventClockRunning||inputRecordingRunning||timeEntropyRunning||deviceCompletionsRunning||networkCaptureRunning||sessionReplayRunning||sessionKeyframeRunning||sessionSeekRunning||!wasmReady)return;
 gpuJournalRunning=true;gpuJournalResult=null;gpuJournalStatus.textContent='Recording the input and disk test histories…';setInteractiveState();refreshRoadmapLive();
 try{
  const recorded=await runGpuJournalStream({fullAtBlockMid:true,notify:row=>{gpuJournalStatus.textContent=`${row.variant==='count'?'Input':'Disk'} history · ${row.receipts} receipts · ${row.blocks} disk reads`;}});
  gpuJournalResult={...recorded,status:recorded.status==='recorded'?'passed':'failed'};
  gpuJournalStatus.textContent=gpuJournalResult.status==='passed'?'Passed · inputs and disk results are authenticated, and the parked full keyframe replays to the final witness. Full desktop playback is still being qualified.':'Failed · '+(recorded.cases.find(row=>row.error)?.error??'incomplete history').split('\n')[0];
 }catch(error){gpuJournalResult={status:'failed',failure:String(error)};gpuJournalStatus.textContent='Failed · '+error.message;}
 finally{if(_startupQuery.has('testHooks'))globalThis.__gpuJournalStreamReport=gpuJournalResult;gpuJournalStatus.dataset.status=gpuJournalResult.status;gpuJournalRunning=false;refreshRoadmapLive();setInteractiveState();}
});
ownedHttpRun.addEventListener('click',async()=>{
 if(witnessPagesRunning||gpuJournalRunning||ownedHttpRunning||unrecordedRunning||running||suiteRunning||eventClockRunning||inputRecordingRunning||timeEntropyRunning||deviceCompletionsRunning||networkCaptureRunning||sessionReplayRunning||sessionKeyframeRunning||sessionSeekRunning||!wasmReady)return;
 ownedHttpRunning=true;ownedHttpResult=null;ownedHttpStatus.textContent='Booting Alpine for the HTTP check…';setInteractiveState();refreshRoadmapLive();
 try{
  ownedHttpResult=await runOwnedHttpProbe({onProgress:progress=>{ownedHttpStatus.textContent=progress.phase==='replay-start'?'Replaying with the live HTTP server closed…':progress.phase==='replay-end'?'Comparing the complete machine…':`Alpine ${progress.mode??''} · ${progress.server?.server?.requests?.reduce((a,b)=>a+b,0)??0}/10 HTTP requests`;}});
  ownedHttpStatus.textContent=ownedHttpResult.status==='passed'?'Passed · ten real HTTP bodies agree with recording off/on and exact offline replay.':'Failed · '+ownedHttpResult.error;
 }catch(error){ownedHttpResult={status:'failed',failure:String(error)};ownedHttpStatus.textContent='Failed · '+error.message;}
 finally{if(_startupQuery.has('testHooks'))globalThis.__ownedHttpReport=ownedHttpResult;ownedHttpStatus.dataset.status=ownedHttpResult.status;ownedHttpRunning=false;refreshRoadmapLive();setInteractiveState();}
});
unrecordedRun.addEventListener('click',async()=>{
 if(witnessPagesRunning||gpuJournalRunning||unrecordedRunning||running||suiteRunning||eventClockRunning||inputRecordingRunning||timeEntropyRunning||deviceCompletionsRunning||networkCaptureRunning||sessionReplayRunning||sessionKeyframeRunning||sessionSeekRunning||!wasmReady)return;
 unrecordedRunning=true;unrecordedResult=null;unrecordedStatus.textContent='Preparing Linux with recording off…';setInteractiveState();refreshRoadmapLive();
 try{unrecordedResult=await runUnrecordedControlProbe({onProgress:message=>{unrecordedStatus.textContent=message;}});unrecordedStatus.textContent='Passed · Linux boot excerpt completed with recording off. Performance measurements remain pending.';}
 catch(error){unrecordedResult={status:'failed',failure:String(error)};unrecordedStatus.textContent='Failed · '+error.message;}
 finally{if(_startupQuery.has('testHooks'))globalThis.__unrecordedControlReport=unrecordedResult;unrecordedStatus.dataset.status=unrecordedResult.status;unrecordedRunning=false;refreshRoadmapLive();setInteractiveState();}
});
sessionReplayRun.addEventListener('click',async()=>{
 if(witnessPagesRunning||gpuJournalRunning||running||suiteRunning||eventClockRunning||inputRecordingRunning||timeEntropyRunning||deviceCompletionsRunning||networkCaptureRunning||sessionReplayRunning||!wasmReady)return;
 sessionReplayRunning=true;sessionReplayResult=null;sessionReplayStatus.textContent='Preparing the pinned Linux recording…';setInteractiveState();refreshRoadmapLive();
 try{sessionReplayResult=await runSessionReplayProbe({onProgress:message=>{sessionReplayStatus.textContent=message;}});sessionReplayStatus.textContent='Passed · saved Alpine session matches interpreter and JIT replay, including disk DMA, and refuses unbranched input.';}
 catch(error){sessionReplayResult={status:'failed',failure:String(error)};sessionReplayStatus.textContent='Failed · '+error.message;}
 finally{if(_startupQuery.has('testHooks'))globalThis.__sessionReplayReport=sessionReplayResult;sessionReplayStatus.dataset.status=sessionReplayResult.status;sessionReplayRunning=false;refreshRoadmapLive();setInteractiveState();}
});
streamedReplayRun.addEventListener('click',async()=>{
 if(witnessPagesRunning||gpuJournalRunning||running||suiteRunning||eventClockRunning||inputRecordingRunning||timeEntropyRunning||deviceCompletionsRunning||networkCaptureRunning||sessionReplayRunning||sessionKeyframeRunning||sessionSeekRunning||!wasmReady)return;
 sessionReplayRunning=true;streamedReplayResult=null;streamedReplayStatus.textContent='Replaying two bounded Linux windows…';setInteractiveState();refreshRoadmapLive();
 try{streamedReplayResult=await runSessionStreamedReplayProbe();streamedReplayStatus.textContent='Passed · exact native state and pending input cross the handoff; stale and malformed windows stop before guest work.';}
 catch(error){streamedReplayResult={status:'failed',failure:String(error)};streamedReplayStatus.textContent='Failed · '+error.message;}
 finally{if(_startupQuery.has('testHooks'))globalThis.__streamedReplayReport=streamedReplayResult;streamedReplayStatus.dataset.status=streamedReplayResult.status;sessionReplayRunning=false;refreshRoadmapLive();setInteractiveState();}
});
sessionKeyframeRun.addEventListener('click',async()=>{
 if(witnessPagesRunning||gpuJournalRunning||running||suiteRunning||eventClockRunning||inputRecordingRunning||timeEntropyRunning||deviceCompletionsRunning||networkCaptureRunning||sessionReplayRunning||sessionKeyframeRunning||!wasmReady)return;
 sessionKeyframeRunning=true;sessionKeyframeResult=null;sessionKeyframeStatus.textContent='Preparing exact Linux keyframes…';setInteractiveState();refreshRoadmapLive();
 try{sessionKeyframeResult=await runSessionKeyframeProbe({onProgress:message=>{sessionKeyframeStatus.textContent=message;}});
  sessionKeyframeStatus.textContent='Passed · two RAM deltas restore exact Linux state; missing ancestors refuse and shared pages survive deletion.';}
 catch(error){sessionKeyframeResult={status:'failed',failure:String(error)};sessionKeyframeStatus.textContent='Failed · '+error.message;}
 finally{if(_startupQuery.has('testHooks'))globalThis.__sessionKeyframeReport=sessionKeyframeResult;
  sessionKeyframeStatus.dataset.status=sessionKeyframeResult.status;sessionKeyframeRunning=false;refreshRoadmapLive();setInteractiveState();}
});
sessionSeekRun.addEventListener('click',async()=>{
 if(witnessPagesRunning||gpuJournalRunning||running||suiteRunning||eventClockRunning||inputRecordingRunning||timeEntropyRunning||deviceCompletionsRunning||networkCaptureRunning||sessionReplayRunning||sessionKeyframeRunning||sessionSeekRunning||!wasmReady)return;
 sessionSeekRunning=true;sessionSeekResult=null;sessionSeekStatus.textContent='Preparing saved Linux history…';setInteractiveState();refreshRoadmapLive();
 try{sessionSeekResult=await runSessionSeekProbe({onProgress:message=>{sessionSeekStatus.textContent=message;},
  onRender:text=>{document.getElementById('session-seek-render').textContent=text;}});
  sessionSeekStatus.textContent='Passed · exact keyframe seeks, forward/reverse steps and latest-only scrubbing.';}
 catch(error){sessionSeekResult={status:'failed',failure:String(error)};sessionSeekStatus.textContent='Failed · '+error.message;}
 finally{if(_startupQuery.has('testHooks'))globalThis.__sessionSeekReport=sessionSeekResult;
  sessionSeekStatus.dataset.status=sessionSeekResult.status;sessionSeekRunning=false;refreshRoadmapLive();setInteractiveState();}
});
networkCaptureRun.addEventListener('click',async()=>{
 if(witnessPagesRunning||gpuJournalRunning||running||suiteRunning||eventClockRunning||inputRecordingRunning||timeEntropyRunning||deviceCompletionsRunning||networkCaptureRunning||!wasmReady)return;
 networkCaptureRunning=true;networkCaptureResult=null;networkCaptureStatus.textContent='Recording one safe request, then replaying offline…';setInteractiveState();refreshRoadmapLive();
 try{networkCaptureResult=await runNetworkCaptureProbe();networkCaptureStatus.textContent='Passed · offline replays and timer order agree; one network request.';}
 catch(error){networkCaptureResult={status:'failed',failure:String(error)};networkCaptureStatus.textContent='Failed · '+error.message;}
 finally{if(_startupQuery.has('testHooks'))globalThis.__networkCaptureReport=networkCaptureResult;networkCaptureStatus.dataset.status=networkCaptureResult.status;networkCaptureRunning=false;refreshRoadmapLive();setInteractiveState();}
});
deviceCompletionsRun.addEventListener('click',async()=>{
  if(witnessPagesRunning||gpuJournalRunning||running||suiteRunning||eventClockRunning||inputRecordingRunning||timeEntropyRunning||deviceCompletionsRunning||networkCaptureRunning||!wasmReady)return;
  deviceCompletionsRunning=true;deviceCompletionsResult=null;deviceCompletionsStatus.textContent='Recording and replaying device deliveries…';setInteractiveState();refreshRoadmapLive();
  try{deviceCompletionsResult=await runDeviceCompletionsProbe();deviceCompletionsStatus.textContent='Passed · disk, file and audio bytes agree after replay and restore.';}
  catch(error){deviceCompletionsResult={status:'failed',failure:String(error)};deviceCompletionsStatus.textContent='Failed · '+error.message;}
  finally{if(_startupQuery.has('testHooks'))globalThis.__deviceCompletionsReport=deviceCompletionsResult;deviceCompletionsStatus.dataset.status=deviceCompletionsResult.status;deviceCompletionsRunning=false;refreshRoadmapLive();setInteractiveState();}
});
timeEntropyRun.addEventListener('click',async()=>{
  if(witnessPagesRunning||gpuJournalRunning||running||suiteRunning||eventClockRunning||inputRecordingRunning||timeEntropyRunning||deviceCompletionsRunning||networkCaptureRunning||!wasmReady)return;
  timeEntropyRunning=true;timeEntropyResult=null;timeEntropyStatus.textContent='Recording and replaying guest time and random bytes…';setInteractiveState();refreshRoadmapLive();
  try{timeEntropyResult=await runTimeEntropyProbe({onPaused:_startupQuery.has('testHooks')?globalThis.__timeEntropyPausedHook:undefined});timeEntropyStatus.textContent='Passed · guest time and bytes agree; replay made zero live provider calls.';}
  catch(error){timeEntropyResult={status:'failed',failure:String(error)};timeEntropyStatus.textContent='Failed · '+error.message;}
  finally{if(_startupQuery.has('testHooks'))globalThis.__timeEntropyReport=timeEntropyResult;
    timeEntropyStatus.dataset.status=timeEntropyResult.status;timeEntropyRunning=false;refreshRoadmapLive();setInteractiveState();}
});
inputRecordingRun.addEventListener('click',async()=>{
  if(witnessPagesRunning||gpuJournalRunning||running||suiteRunning||eventClockRunning||inputRecordingRunning||timeEntropyRunning||deviceCompletionsRunning||networkCaptureRunning||!wasmReady)return;
  inputRecordingRunning=true;inputRecordingResult=null;inputRecordingStatus.textContent='Checking delivered inputs and reopening the saved prefix…';setInteractiveState();refreshRoadmapLive();
  try{inputRecordingResult=await runInputRecordingProbe();inputRecordingStatus.textContent='Passed · guest bytes, saved input order and replay input refusal agree.';}
  catch(error){inputRecordingResult={status:'failed',failure:String(error)};inputRecordingStatus.textContent='Failed · '+error.message;}
  finally{if(_startupQuery.has('testHooks'))globalThis.__inputRecordingReport=inputRecordingResult;
    inputRecordingStatus.dataset.status=inputRecordingResult.status;inputRecordingRunning=false;refreshRoadmapLive();setInteractiveState();}
});
eventClockRun.addEventListener("click", async () => {
  if (witnessPagesRunning ||gpuJournalRunning || running || suiteRunning || eventClockRunning || !wasmReady) return;
  eventClockRunning = true;
  eventClockResult = null;
  eventClockStatus.textContent = "Checking exact execution boundaries…";
  setInteractiveState();
  refreshRoadmapLive();
  try {
    eventClockResult = await runEventClockProbe(WasmMachine);
    eventClockStatus.textContent = "Passed · interpreter and JIT agree on stops, event order and restored counters.";
  } catch (error) {
    eventClockResult = {status: "failed", failure: String(error)};
    eventClockStatus.textContent = `Failed · ${error.message}`;
  } finally {
    if (_startupQuery.has("testHooks")) globalThis.__eventClockReport = eventClockResult;
    eventClockStatus.dataset.status = eventClockResult.status;
    eventClockRunning = false;
    refreshRoadmapLive();
    setInteractiveState();
  }
});
suiteStopBtn.addEventListener("click", () => {
  suiteStopRequested = true;
  setSuiteStatus("stopping...");
});
renderSuiteHeatmap();
renderRoadmap();
setInteractiveState();

// Boot: init the wasm module, then fetch the embedded default hello.elf.
(async () => {
  await init();
  wasmReady = true;
  versionEl.textContent = `core ${version()}`;
  setInteractiveState();
  setStatus(`core ${version()} — loading hello.elf…`);
  setSuiteStatus("ready");
  try {
    const res = await fetch("./assets/hello.elf");
    currentElf = new Uint8Array(await res.arrayBuffer());
    currentName = "hello.elf";
    setStatus(`ready — hello.elf`);
    window.__ready = true; // signal for automated tests
  } catch (e) {
    setStatus(`failed to load hello.elf: ${e}`);
  }
  // Alpine availability probe (Brett 2026-07-06): the 512 MB Alpine artifacts are LOCAL-ONLY
  // by design (served by tools/serve-dev.sh — never deployed to GitHub Pages). Instead of a
  // mid-boot "boot error", detect absence up front and disable the Alpine buttons with an
  // explanation; the busybox boot works everywhere.
  try {
    const probe = await fetch("./artifacts-alpine.json", { method: "GET", cache: "no-store" });
    const text = probe.ok ? await probe.text() : "";
    const present = probe.ok && !text.trimStart().startsWith("<");
    alpineAvailable = present;
    if (!present) {
      const why =
        "Alpine's image (with wvrun + baked OCI bundles) isn't deployed to this host yet — clone the repo and run: bash tools/serve-dev.sh";
      for (const b of [bootAlpineBtn, bootAlpineFullBtn]) {
        if (b) {
          b.disabled = true;
          b.dataset.unavailable = "1"; // survives the generic boot-button re-enable
          b.title = why;
        }
      }
      const note = document.createElement("div");
      note.className = "version";
      note.style.cssText = "margin-top:4px; opacity:.7;";
      note.textContent = "Alpine boots need local artifacts — " + why;
      bootAlpineBtn?.parentElement?.appendChild(note);
    }
  } catch {
    /* probe failure = treat as absent; buttons already work locally */
  }
  // E3.6-T05: probe for the NODE-preinstalled Alpine manifest (the default flavor). Present on the
  // deploy (shipped alongside the chunked base); absent on a bare local checkout, in which case the
  // default falls back to the busybox fast-restore below.
  try {
    const probe = await fetch("./artifacts-node-alpine.json", { method: "GET", cache: "no-store" });
    const text = probe.ok ? await probe.text() : "";
    nodeAlpineAvailable = probe.ok && !text.trimStart().startsWith("<");
  } catch {
    nodeAlpineAvailable = false;
  }
  // Omarchy is a separate immutable 4 GiB guest. Probe its small local manifest here; its chunk set
  // is fetched lazily from R2 only after the user explicitly chooses the desktop.
  try {
    const probe = await fetch("./artifacts-omarchy.json", { method: "GET", cache: "no-store" });
    const text = probe.ok ? await probe.text() : "";
    omarchyAvailable = probe.ok && !text.trimStart().startsWith("<");
  } catch {
    omarchyAvailable = false;
  }
  // E5-T34c: the Replay desktop manifest is small; the image itself downloads only on launch.
  try {
    const probe = await fetch("./artifacts-replay-desktop.json", { method: "GET", cache: "no-store" });
    const text = probe.ok ? await probe.text() : "";
    const parsed = probe.ok && !text.trimStart().startsWith("<") ? JSON.parse(text) : null;
    replayDesktopManifest = parsed && replayDesktopBootOptions(parsed) ? parsed : null;
  } catch {
    replayDesktopManifest = null;
  }
  setOsOptionAvailability("omarchy", omarchyAvailable, "ready · 4 GiB desktop");
  {
    const gz = replayDesktopManifest?.artifacts?.wholeImage?.size;
    const warm = replayDesktopManifest?.artifacts?.bootSnapshot?.size;
    const mib = (n) => (Number.isFinite(n) ? Math.round(n / 1048576) : "?");
    setOsOptionAvailability("replay-desktop", replayDesktopManifest !== null, Number.isFinite(warm)
      ? `ready · ${mib(gz)} + ${mib(warm)} MiB download, warm resume`
      : `ready · one ${mib(gz)} MiB download`);
  }
  setOsOptionAvailability("node-alpine", nodeAlpineAvailable, "ready · fast restore");
  setOsOptionAvailability("alpine", alpineAvailable, "ready · fast restore");

  // The Demo tab now waits for an explicit OS choice. Query-driven boots remain available for
  // embeds and deterministic browser proofs, but an absent artifact is a visible error rather than
  // a silent fallback to a different guest identity.
  const _bootQ = new URLSearchParams(location.search);
  const _guest = (_bootQ.get("guest") || _bootQ.get("boot") || _bootQ.get("os") || "").toLowerCase();
  const runConfiguredAutoBoot = () => {
    if (_guest === "omarchy") {
      return omarchyAvailable
        ? window.wvmDemo.bootOmarchy()
        : Promise.resolve({ ok: false, error: "Omarchy image manifest is not published on this host" });
    }
    if (_guest === "replay-desktop") {
      return replayDesktopManifest !== null
        ? window.wvmDemo.bootReplayDesktop()
        : Promise.resolve({ ok: false, error: "Replay desktop image manifest is not published on this host" });
    }
    if (_guest === "node-alpine" || _guest === "nodealpine") {
      return nodeAlpineAvailable
        ? window.wvmDemo.bootNodeAlpine()
        : Promise.resolve({ ok: false, error: "Alpine + Node.js image manifest is not published on this host" });
    }
    if (_guest === "alpine") {
      return alpineAvailable
        ? window.wvmDemo.bootAlpine()
        : Promise.resolve({ ok: false, error: "Alpine image manifest is not published on this host" });
    }
    if (_guest === "busybox") return window.wvmDemo.runBusybox();
    return Promise.resolve({ ok: false, error: "choose an OS from the Demo tab" });
  };
  const startGuestChoice = (kind, { navigateToDesktop = true } = {}) => {
    const normalized = kind === "nodealpine" ? "node-alpine" : kind;
    const available = normalized === "busybox" ||
      (normalized === "omarchy" && omarchyAvailable) ||
      (normalized === "replay-desktop" && replayDesktopManifest !== null) ||
      (normalized === "node-alpine" && nodeAlpineAvailable) ||
      (normalized === "alpine" && alpineAvailable);
    if (!available) {
      if (osLauncherStatusEl) osLauncherStatusEl.textContent = `${normalized} is not available on this host.`;
      return Promise.resolve({ ok: false, error: `${normalized} image unavailable` });
    }
    if (normalized === "omarchy" && navigateToDesktop && !_omarchyDesktopMode) {
      const next = new URL(location.href);
      next.searchParams.set("guest", "omarchy");
      if (graphicsSelect?.value === "software") next.searchParams.set("gpu", "0");
      else next.searchParams.delete("gpu");
      next.searchParams.set("desktop", "1");
      next.hash = "ide";
      location.assign(next.href);
      return Promise.resolve({ ok: true, navigating: true });
    }
    // The Replay desktop is a full-window desktop session too: the display canvas must own the
    // keyboard and pointer, which is fixed when the page loads.
    if (normalized === "replay-desktop" && navigateToDesktop && !_replayDesktopMode) {
      const next = new URL(location.href);
      next.searchParams.set("guest", "replay-desktop");
      next.searchParams.set("desktop", "1");
      next.hash = "ide";
      location.assign(next.href);
      return Promise.resolve({ ok: true, navigating: true });
    }
    const method = normalized === "omarchy"
      ? window.wvmDemo.bootOmarchy
      : normalized === "replay-desktop"
      ? window.wvmDemo.bootReplayDesktop
      : normalized === "node-alpine"
        ? window.wvmDemo.bootNodeAlpine
        : normalized === "alpine"
          ? window.wvmDemo.bootAlpine
          : window.wvmDemo.runBusybox;
    if (osLauncherStatusEl) osLauncherStatusEl.textContent = `Starting ${normalized}…`;
    return Promise.resolve().then(() => method()).then((outcome) => {
      if (outcome?.ok === false && osLauncherStatusEl) {
        osLauncherStatusEl.textContent = `Could not start ${normalized}: ${outcome.error || "boot failed"}`;
      }
      return outcome;
    });
  };
  for (const button of osOptionButtons) {
    button.addEventListener("click", () => {
      if (!button.disabled) void startGuestChoice(button.dataset.os);
    });
  }
  // The launcher island (web/ui) presses these buttons; it waits for this marker so a press made
  // while the manifests are still being probed is not lost.
  document.documentElement.dataset.launcherReady = "true";
  if (_bootQ.has("testHooks")) {
    window.__runConfiguredAutoBootForTest = () => startGuestChoice(_guest, { navigateToDesktop: false });
    window.__linuxBootStateForTest = () => ({
      active: linuxActiveRequest?.key ?? null,
      inFlight: linuxBootRequest?.key ?? null,
      manifest: document.documentElement.dataset.linuxManifest ?? null,
      guest: currentGuestKind,
      guestReady,
      runBanner: currentRunBanner,
      lastBootError,
    });
    window.__retireLinuxControllerForTest = async () => {
      const controller = linuxCtl;
      if (!controller) return false;
      return retireLinuxController(controller);
    };
  }
  const gpuSessionId = _bootQ.get('gpuSessionId');
  const gpuSessionPoint = _bootQ.get('gpuSessionPoint');
  if (gpuSessionId !== null || gpuSessionPoint !== null) {
    if (!_omarchyDesktopMode || _guest !== 'omarchy' || !_bootQ.has('noAutoBoot')
      || !/^[A-Za-z0-9_.:/-]{1,64}$/.test(gpuSessionId ?? '')
      || !/^[A-Za-z0-9_.:/-]{1,64}$/.test(gpuSessionPoint ?? '')) {
      lastBootError = 'Invalid accelerated session route';
      emitGuestLifecycleEvent('wvm:guest-error', {message:lastBootError});
    } else {
      setTimeout(() => {
        void window.wvmDemo.restoreGpuSession(gpuSessionId, gpuSessionPoint).catch(error => {
          lastBootError = error?.message || String(error);
          emitGuestLifecycleEvent('wvm:guest-error', {message:lastBootError});
          setStatus(`GPU checkpoint could not open: ${lastBootError}`);
        });
      }, 400);
    }
  } else if (_guest && !linuxCtl && !_bootQ.has("noAutoBoot")) {
    setTimeout(() => {
      try {
        // Invoke the production callback synchronously so its single-flight ownership is claimed
        // before the diagnostic event. A same-task test listener can then attack it with another
        // flavor without replacing the real 400 ms auto-boot path.
        const autoBoot = Promise.resolve(runConfiguredAutoBoot());
        if (_bootQ.has("testHooks")) {
          window.__configuredAutoBootPromise = autoBoot;
          window.dispatchEvent(new Event("wvm:auto-boot-started"));
        }
        void autoBoot.catch(() => {});
      } catch {}
    }, 400);
  } else if (!_guest && osLauncherStatusEl) {
    osLauncherStatusEl.textContent = "Select a guest to start the shared VM.";
  }
  // The riscv-tests suite no longer auto-runs on load (Brett 2026-07-06): 126 in-browser
  // binaries take real time and CPU — run it via the "Run tests" button instead. The
  // roadmap capabilities stay in their static state until a run promotes them.
})();
