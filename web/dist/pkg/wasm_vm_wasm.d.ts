/* tslint:disable */
/* eslint-disable */

/**
 * Incremental SHA-256 for browser `File.stream()` inputs. The UI hashes in bounded chunks before
 * offering a WVFT upload, avoiding `File.arrayBuffer()` and its whole-file heap spike.
 */
export class FileSha256 {
    free(): void;
    [Symbol.dispose](): void;
    finish(): string;
    constructor();
    update(bytes: Uint8Array): void;
}

export class SessionDeviceLease {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
}

export class SessionNetworkLease {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
}

/**
 * Bounded, fixed real RV64 workload used by the public time/entropy check. This proof board
 * cannot load a Linux session, acquire network/media adapters, or execute past its declared end.
 */
export class SessionSourceProbe {
    free(): void;
    [Symbol.dispose](): void;
    applyRecordedLifecycle(code: any, transition: string, sequence: string, ordinal: any, retired: string): void;
    control(code: any): void;
    finishReplay(): void;
    frame(): Uint8Array;
    guestBytes(): Uint8Array;
    hostReads(): any;
    constructor(divider: any, tape: Uint8Array | null | undefined, host_mode: any);
    observationTape(): Uint8Array;
    policy(): any;
    position(): any;
    runUntil(target: string, quantum: any): any;
    takeDeliveries(): any;
    traceText(): string;
}

/**
 * A single owned Wasm allocation filled by bounded decompressor chunks. It exposes no raw
 * pointer or full-size JS export; ownership is consumed exactly once at restore.
 */
export class SnapshotBuffer {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Uint8Array is a JS handle, not Vec<u8>: copy directly into the one staging allocation.
     */
    append(chunk: Uint8Array): void;
    byteLength(): number;
    constructor(expected: number);
    sha256(): string;
}

export class WasmGpuTransport {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Does not borrow Machine: a sink may complete synchronously during dispatch.
     */
    complete(epoch: string, sequence: string, exchange_sequence: string, outcome_code: number, gpu_complete: boolean, applied_commands: number, draws: number): void;
    /**
     * Exact identities and row arithmetic are validated by core before RAM access.
     */
    gatherInput(epoch: string, sequence: string, exchange_sequence: string, resource_id: number, resource_generation: string, backing_generation: string, offset: string, row_bytes: number, row_stride: number, row_count: number): any;
    gatherLayeredInput(epoch: string, sequence: string, exchange_sequence: string, resource_id: number, resource_generation: string, backing_generation: string, offset: string, row_bytes: number, row_stride: number, row_count: number, layer_stride: number, layer_count: number): any;
    scatterLayeredOutput(epoch: string, sequence: string, exchange_sequence: string, resource_id: number, resource_generation: string, backing_generation: string, offset: string, row_bytes: number, row_stride: number, row_count: number, layer_stride: number, layer_count: number, bytes: Uint8Array): any;
    scatterOutput(epoch: string, sequence: string, exchange_sequence: string, resource_id: number, resource_generation: string, backing_generation: string, offset: string, row_bytes: number, row_stride: number, row_count: number, bytes: Uint8Array): any;
}

/**
 * E2-T21: a browser-side unmodified-Linux boot. Unlike [`WasmMachine`] (bare-metal ELF + a
 * Uart0 stub), this assembles the full `virt` platform (CLINT/PLIC/16550/virtio/goldfish-RTC/
 * syscon/built-in SBI) via the SHARED [`Machine::place_and_boot`] and boots a kernel `Image`
 * + optional initramfs. Console is chunked: all guest output (SBI `earlycon` + the 16550
 * `ttyS0`) accumulates in a buffer that each `runChunk` flushes to a JS callback as one
 * `Uint8Array`; host keystrokes queued via `sendInput` feed the 16550 RX. The JS host drives
 * the machine off `requestAnimationFrame`/`setTimeout` (workers/SAB are Epic 4).
 */
export class WasmLinux {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Advance the overlay commit generation and return the new value. A stored snapshot taken before
     * the advance now fails the coherence guard (`"stale"`) — this is how a durable overlay commit
     * invalidates a now-inconsistent CPU/RAM snapshot.
     */
    advanceOverlayGeneration(): number;
    /**
     * Trusted replay adapter seam. Every supplied key and outcome is checked; ordinary input
     * methods cannot reach it. T14 will own authenticated cursor admission and execution.
     */
    applyRecordedInput(channel: any, transition: string, sequence: string, ordinal: any, retired: string, bytes: Uint8Array, expected: Array<any>): void;
    applySoftwareRamDeltaChunk(bytes: Uint8Array): number;
    /**
     * E5-T21d: attach the page-owned microphone ring as the guest's capture source. The ring is
     * allocated before boot but contains no host media handle; permission remains lazy until the
     * guest emits its first successful capture PCM_START edge.
     */
    attachAudioCapture(shared_buffer: SharedArrayBuffer, capacity_frames: number, sample_rate_hz: number): void;
    /**
     * E5-T20e: connect this assembled guest to the page-owned AudioWorklet ring and render clock.
     * The buffers are validated against the T20a header before ownership crosses into the core;
     * an invalid or missing sound device is a hard boot-configuration error rather than silent
     * playback loss.
     */
    attachAudioOutput(shared_buffer: SharedArrayBuffer, clock_buffer: SharedArrayBuffer, capacity_frames: number, sample_rate_hz: number): void;
    /**
     * E5-T06d: attach the page-owned presentation callback after the machine has been assembled.
     * The callback receives `{ scanout, rect, resourceWidth, resourceHeight, pixels }`, where
     * `pixels` is a temporary `Uint32Array` view over wasm memory. The browser sink must copy it
     * synchronously before returning so context-loss replay owns its latest frame.
     */
    attachDisplay(callback: Function): boolean;
    attachVirgl(host_words: Uint32Array, format_roles: Uint32Array, renderer: string, callback: Function): void;
    /**
     * E5-T21d: report whether this guest owns the page-provided capture ring.
     */
    audioCaptureReady(): boolean;
    /**
     * E5-T20e: report whether this guest owns the page-provided ring sink. Kept separate from
     * `AudioWorkletSink.stats()` so a browser proof can distinguish an attached guest bridge from
     * a standalone synthetic ring producer.
     */
    audioOutputReady(): boolean;
    beginExactBranch(native: Uint8Array, queues: any, renderer_digest?: Uint8Array | null): void;
    beginExactReplay(initial_resume: Uint8Array, events: Array<any>, witnesses: Array<any>, end: any, initial_queues?: any | null, gpu_options?: any | null): void;
    beginFileUpload(slot: number, name: string, total: number, sha256_hex: string): number;
    /**
     * E3-T03 dev-mode recorder: the ordered first-touch chunk-access list of this boot as a JSON
     * array — write it to `boot-profile.json` next to the manifest to enable boot-profile prefetch.
     * Empty `[]` for a non-chunked boot.
     */
    bootProfile(): string;
    canContinueExactBranch(): boolean;
    cancelFileDownload(id: number): void;
    cancelFileUpload(stream: number): void;
    cancelOwnedLocalHttp(): any;
    /**
     * Own a bounded disk delta after draining original disk work, without retiring instructions.
     * The owner must keep execution paused and join this Promise before releasing storage. Each
     * pass resolves actual pending fetch/durability work before retrying native quiescence.
     * The exact u64 generation is encoded without crossing the legacy f64 generation API.
     */
    captureDiskDelta(): Promise<Uint8Array>;
    /**
     * Synchronous owned copy of the selected replay. Callers never receive its mutable VM.
     */
    captureExactBranch(renderer_digest?: Uint8Array | null): any;
    /**
     * Freeze RAM pages, CPU/devices and the genuine pending result frontier together.
     * The caller owns the paused guest until finishSoftwareRamEpoch acknowledges publication.
     */
    captureExactGpuKeyframe(renderer_digest: Uint8Array, full: boolean): any;
    /**
     * Exact COW bytes from the same ephemeral disk backend used by the guest.
     * Persistent and secondary-drive shapes explicitly remain outside this factory profile.
     */
    captureGpuDiskDelta(): Uint8Array;
    /**
     * Native witness only, deliberately not an admitted full provider checkpoint.
     */
    captureInputWitness(): any;
    /**
     * Begin a full keyframe and freeze the dirty set until its store publication resolves.
     */
    captureSoftwareBaseKeyframe(context_bytes: Uint8Array): Promise<Uint8Array>;
    /**
     * The loader fences all host mutations and execution until this bounded Promise settles.
     * Pending block fetches/durability drain without CPU execution; final serialization has no
     * await, callback or borrow release between architectural state, COW map and UART queues.
     */
    captureSoftwareCheckpoint(context_bytes: Uint8Array): Promise<Uint8Array>;
    /**
     * Capture CPU/devices/disk/host queues while RAM is represented by separately streamed
     * dirty-page objects. The caller must hold the guest paused until it acknowledges the epoch.
     */
    captureSoftwareDeltaKeyframe(context_bytes: Uint8Array): Promise<Uint8Array>;
    /**
     * E3-T10 (critic BUG-4): close the IndexedDB connection so a `deleteDatabase` (reset-disk)
     * can proceed instead of blocking on our open handle. Call before wiping; the machine must
     * not persist afterward. No-op off the persistent path.
     */
    closeStorage(): void;
    /**
     * This deliberately borrows only the independent mailbox. It can be called
     * synchronously by begin_job while Machine/GpuState are already borrowed.
     */
    complete(epoch: string, sequence: string, exchange_sequence: string, outcome_code: number, gpu_complete: boolean, applied_commands: number, draws: number): void;
    /**
     * E5-T26e: acknowledge a fresh application HELLO from the host T23d Channel. The console
     * transport must already be open; a true result is the only value accepted by the browser
     * restore bridge before it asks the core to publish a desktop snapshot.
     */
    confirmAgentHello(): boolean;
    /**
     * Append exactly one bounded window to the same private VM. The supplied predecessor and
     * expected host queues are owned copies of the authenticated prior endpoint. Every mismatch
     * poisons this candidate before the next tape or guest work is admitted.
     */
    continueExactReplay(predecessor: string, events: Array<any>, witnesses: Array<any>, end: any, expected_queues: any, gpu_options?: any | null): void;
    dismissFileDownload(id: number): boolean;
    dismissFileUpload(stream: number): boolean;
    /**
     * E5-T06d: report whether a page presentation callback owns the assembled GPU sink.
     */
    displayReady(): boolean;
    /**
     * Inspect actual GPU state. Advertised dimensions and bound resource dimensions are
     * deliberately separate: only guest SET_SCANOUT can change the latter. EDID is a copy.
     */
    displayStats(): any;
    /**
     * Drain original queued GPU work while paused, without executing another guest instruction.
     */
    drainGpuCheckpointBoundary(): boolean;
    enableGpuCommandTrace(): void;
    /**
     * E4-T29 Phase 2 (browser Linux path): attach the in-wasm JIT executor to THIS Linux guest and
     * arm tier-up. The accelerated interpreter remains the fallback for cold/untranslatable blocks;
     * the caller gates this on `crossOriginIsolated`.
     */
    enableJit(threshold: number): void;
    /**
     * E4-T38: enable the Linux browser JIT under one explicit residency policy. See
     * [`WasmMachine::enable_jit_with_policy`] for the policy labels and cap semantics.
     */
    enableJitWithPolicy(threshold: number, residency_policy: string): void;
    /**
     * E4-T40c4: run the turbo loop's compiled tier (page units) on THIS Linux guest, compiling a
     * physical code page after `threshold` block entries into it. Guest-visible results are
     * identical with and without it.
     */
    enablePageUnits(threshold: number): void;
    exactBranchNetworkOffline(): boolean;
    exactCompleteDeviceRequest(lease: SessionDeviceLease, status: any, frames: any, bytes: Uint8Array): void;
    exactCompleteNetworkEvent(lease: SessionNetworkLease, input: Uint8Array): void;
    exactDeviceRequests(): any;
    exactGpuSessionEpoch(): string;
    exactGpuSessionState(): Uint8Array;
    exactGpuSessionTopology(): string;
    exactGpuSessionWitness(): any;
    exactLeaseDeviceRequest(id: string): SessionDeviceLease;
    exactLeaseNetworkRequest(id: string): SessionNetworkLease;
    exactNetworkRequests(): any;
    /**
     * Return the complete native/host predecessor after a bounded replay window. The receipt
     * is observational; continuation recomputes it from the still-private candidate.
     */
    exactReplayFrontier(): string;
    exactSessionHostQueues(): any;
    exactSessionWitness(include_resume: boolean): any;
    /**
     * E3-T02: fetch (and hash-verify) every chunk the device is parked on, populating the store so
     * the next `runChunk` completes the parked reads. Resolves to the number of chunks newly made
     * resident. No-op (0) for a non-chunked boot. Must not run concurrently with `runChunk` (both
     * borrow the machine); the JS driver alternates them.
     */
    fetchPending(): Promise<number>;
    /**
     * E3-T02/T03 instrumentation: `{ fetches, bytes, error, cache }` — chunk fetches + bytes
     * transferred (pass-4 acceptance), the first fetch error (or null), and the E3-T03 cache metrics
     * `{ hits, misses, evictions, residentBytes, budgetBytes }`. A non-chunked boot reports zeros.
     */
    fetchStats(): any;
    fileTransferReady(slot: number): boolean;
    fileTransferStatus(): string;
    finishFileDownload(id: number, success: boolean): void;
    finishSoftwareRamEpoch(committed: boolean): void;
    /**
     * Exact identities and row arithmetic are validated by core before RAM access.
     */
    gatherInput(epoch: string, sequence: string, exchange_sequence: string, resource_id: number, resource_generation: string, backing_generation: string, offset: string, row_bytes: number, row_stride: number, row_count: number): Uint8Array;
    gatherLayeredInput(epoch: string, sequence: string, exchange_sequence: string, resource_id: number, resource_generation: string, backing_generation: string, offset: string, row_bytes: number, row_stride: number, row_count: number, layer_stride: number, layer_count: number): Uint8Array;
    /**
     * E4-T01: the accumulated profile as a plain JS object — `{ totalNs, sampleCount, walkCount,
     * collisions, regions: [{ pc, samples, pct }], subsystems: [{ name, ns }] }` — mirroring the
     * `getStats` surface the UI already consumes. `pc` is a hex string (a guest PC exceeds 2^53).
     * `top_k` (E4-T40c1) bounds the regions returned (default 10).
     */
    getProfile(top_k?: number | null): any;
    gpuCommandTrace(): string;
    /**
     * Read-only state: does not sample the clock or consume jump notifications. mtime is a decimal
     * string so worker structured cloning cannot round a guest u64 through JavaScript Number.
     */
    guestClockState(): any;
    /**
     * E3-T10: whether the overlay has unpersisted (dirty) blocks. In persistent writer mode these
     * belong to a virtio WRITE that has not been acknowledged; the quota dialog uses this to say
     * Retry may still complete it, while Continue returns IOERR.
     */
    hasUnpersisted(): boolean;
    /**
     * Persist an externally supplied snapshot blob (AC3 import) into the snapshot store for THIS boot's
     * base image. The blob is bound to this base's namespace; a foreign blob imported here still fails
     * the coherence guard on restore. Framing-corrupt input is replaced by a corrupt marker, and a
     * same-size payload mutation is checked against the digest of the previously published snapshot;
     * both paths make the next decision typed `"corrupt"` rather than falsely `"resume"`. The live
     * machine and overlay are not mutated. The write counter keeps lease release behind this full
     * namespace mutation. Error `"not_persistent"` off the persistent path.
     */
    importStoredSnapshot(blob: Uint8Array): Promise<void>;
    /**
     * Inspect the actual host-side keyboard input queue and its bounded-drop counters.
     * A null result means that this machine was assembled without the virtio-input keyboard.
     * This is diagnostic-only: it does not drain, resize, or otherwise mutate the device.
     */
    inputDeviceStats(): any;
    /**
     * Pause=0, resume=1, stop=2. These controls consume the same ordered before-boundary keys.
     */
    inputLifecycle(control: any): void;
    inputPosition(): any;
    invalidateVirgl(): void;
    /**
     * E4-T29: the "JIT actually ran" proof for the browser Linux guest. Returns
     * `{hasExecutor, compiledBlocks, executedBlocks, retiredViaJit}` read straight from the installed
     * executor — `executedBlocks > 0` is the definitive evidence translated code executed (not merely
     * that `enableJit` was called). `hasExecutor:false` means no JIT is attached at all.
     */
    jitStats(): any;
    /**
     * Return the latest host-owned LED state reported by the guest keyboard driver. A null
     * result means that this machine was assembled without the virtio-input keyboard capability.
     */
    keyboardLedState(): any;
    loadAcceleratedSnapshotBlob(blob: Uint8Array, renderer_digest: Uint8Array): any;
    /**
     * Restore machine state from a resume blob (all-or-nothing; the coherence header is validated
     * FIRST). A rejected blob is mapped through [`resume::ColdBootReason`] so the JS boundary gets the
     * typed reason (`"missing"`/`"corrupt"`/`"foreign_build"`/`"foreign_image"`/`"stale"`) in the error
     * message rather than a device-internal string. NOT async (pure state application).
     */
    loadSnapshotBlob(blob: Uint8Array): void;
    markExactBranchReplayOffline(): void;
    /**
     * Assemble the platform and boot. `initrd` empty = none; `bootargs` empty = the default
     * `console=ttyS0 earlycon=sbi`. `output(bytes: Uint8Array)` receives console output.
     */
    constructor(ram_mib: number, kernel: Uint8Array, initrd: Uint8Array, bootargs: string, output: Function, enable_mic: boolean);
    /**
     * E3-T02: boot from a CHUNKED image fetched lazily over HTTP. Instead of a full disk `Vec`, take
     * the image `manifest` JSON and the `base_url` its chunks live under (must end in `/`). A guest
     * disk read of an absent chunk parks (deferred virtio-blk completion) until `fetchPending`
     * retrieves and hash-verifies that chunk. No full-image download ever happens.
     */
    static newChunkedDisk(ram_mib: number, kernel: Uint8Array, manifest_json: string, base_url: string, cache_budget_mib: number, boot_profile: Uint32Array, bootargs: string, output: Function, enable_mic: boolean): WasmLinux;
    /**
     * E3-T05: like [`Self::new_chunked_disk`], but the copy-on-write overlay is persisted to
     * IndexedDB — guest writes survive a tab reload. Async: opens the image-namespaced DB (checking
     * its recorded base binding against the manifest — a mismatch/older-version is a typed error, not
     * silent reuse), loads any previously persisted blocks, and boots over them. Call `persistPending`
     * to flush new writes durably (its Promise resolves on the IndexedDB transaction `complete`).
     */
    static newChunkedDiskPersistent(ram_mib: number, kernel: Uint8Array, manifest_json: string, base_url: string, cache_budget_mib: number, boot_profile: Uint32Array, bootargs: string, read_only: boolean, output: Function, seed_identity: string | null | undefined, enable_mic: boolean): Promise<WasmLinux>;
    /**
     * Boot from a chunked base image plus a validated, in-memory `WVOD1` copy-on-write seed.
     * The delta is bound to the manifest's base hash and image length, and its generation is
     * stamped into the whole-machine resume coherence header. This constructor never opens or
     * writes IndexedDB; `saveSnapshot` remains the raw in-memory resume surface while the
     * persisted snapshot APIs stay `not_persistent`.
     */
    static newChunkedDiskSeeded(ram_mib: number, kernel: Uint8Array, manifest_json: string, base_url: string, cache_budget_mib: number, boot_profile: Uint32Array, bootargs: string, output: Function, enable_mic: boolean, delta_bytes: Uint8Array): WasmLinux;
    /**
     * E4-T28e: boot the normal lazy Alpine root disk with one additional read-only virtio-blk
     * image. The extra image is passed by value so the fetched overlay becomes one resident Rust
     * buffer; it is never compiled or transformed on the host. The first free slot after browser
     * Linux's net/rng/keyboard/tablet/mouse reservation is used, leaving `/dev/vdb` as the second
     * block device.
     */
    static newChunkedDiskWithExtra(ram_mib: number, kernel: Uint8Array, manifest_json: string, base_url: string, cache_budget_mib: number, boot_profile: Uint32Array, extra_disk: Uint8Array, bootargs: string, output: Function, enable_mic: boolean): WasmLinux;
    /**
     * E2-T26 capstone: boot from a virtio-blk DISK image (e.g. the Alpine ext4 rootfs) instead of
     * an initramfs. `disk` is MOVED into an in-memory `BlockBackend` (one wasm-side copy — the T21
     * single-copy discipline; a `&[u8]` + `.to_vec()` would double-allocate 512 MB). Default
     * bootargs mount `/dev/vda` as root.
     */
    static newDisk(ram_mib: number, kernel: Uint8Array, disk: Uint8Array, bootargs: string, output: Function, enable_mic: boolean): WasmLinux;
    /**
     * Fresh one-GiB, pure ICount/64 GPU session. Historical paced profiles do not enter here.
     * This uses the production Linux platform assembly, including owned I/O providers.
     */
    static newExactGpuSession(kernel: Uint8Array, manifest_json: string, bootargs: string, output: Function, replay: boolean): WasmLinux;
    /**
     * Pinned 256 MiB RV64 Linux software-session images. It installs owned block, network,
     * agent, RTC and entropy boundaries before boot, and never creates a live transport while
     * replaying. The caller supplies the immutable base chunks to the recording broker.
     */
    static newExactSession(kernel: Uint8Array, manifest_json: string, bootargs: string, output: Function, replay: boolean): WasmLinux;
    /**
     * Same one-GiB pure ICount/64 owned-provider profile without a recorder.
     */
    static newUnrecordedGpuSession(kernel: Uint8Array, manifest_json: string, bootargs: string, output: Function): WasmLinux;
    /**
     * Same pinned software profile and owned providers, with all capture disabled.
     * This live control cannot create, restore, export or masquerade as recorded history.
     */
    static newUnrecordedSession(kernel: Uint8Array, manifest_json: string, bootargs: string, output: Function): WasmLinux;
    nextSoftwareRamDeltaChunk(from_page: number): any;
    /**
     * E3-T21d: the persistent driver calls this right after `persistPending` so a durable IndexedDB
     * flush pause — during which the guest is frozen and cannot ACK or heartbeat an in-flight file
     * transfer — does not accrue against the WVFT idle-timeout budget. No-op when nothing is
     * transferring or off the slirp path.
     */
    noteFileTransferPersist(): void;
    /**
     * E5-T21d: turn a host capture lifecycle failure into the existing bounded virtio-snd input
     * XRUN event. The event is delivered through the guest's eventq at the next run boundary;
     * PCM rxq buffers continue to complete with zero-filled, clock-paced data.
     */
    notifyCaptureEvent(event: string): boolean;
    /**
     * Opt into only 10.0.2.2:9191/e9/1..10, once for this VM's lifetime.
     * The core refuses replay/offline construction before entering the factory.
     */
    openOwnedLocalHttp(): void;
    /**
     * The current overlay commit generation (the snapshot coherence's third binding). `u64` fits
     * exactly in an `f64` for every realistic generation count.
     */
    overlayGeneration(): number;
    /**
     * Independent payload-free tripwire. No replay VM or snapshot owns this value.
     */
    static ownedLocalHttpFactoryEntries(): string;
    /**
     * Aggregate counters only; no additional frame, request or observation history.
     */
    ownedLocalHttpState(): any;
    /**
     * E4-T40c4: the compiled tier's counters, or `null` while it is off.
     */
    pageUnitStats(): any;
    /**
     * E3-T02: the chunk indices the virtio-blk device is currently parked on (guest reads awaiting a
     * lazy fetch). Empty for a non-chunked boot or when nothing is parked. The JS driver calls this
     * after each `runChunk` and, if non-empty, awaits `fetchPending` before the next `runChunk`.
     */
    pendingChunks(): Uint32Array;
    pendingSoftwareRamPages(): number;
    /**
     * E3-T05: durably flush the overlay's pending writes to IndexedDB. Resolves to the number of
     * blocks persisted; its Promise resolves only after the IndexedDB transaction `complete` event
     * (`durability` per the store), so a caller that awaits it knows the writes survive a reload. A
     * block re-written during the flush is NOT marked persisted (generation guard) and is flushed
     * next call — never lost. No-op (0) for a non-persistent boot. Must not run concurrently with
     * `runChunk` (both borrow the machine); the JS driver alternates them.
     */
    persistPending(): Promise<number>;
    /**
     * Convenience: take a resume snapshot AND durably persist it to the snapshot IndexedDB store in one
     * call. The `RefCell` borrow is scoped to `save_resume` + reading `snapshot_base`; the store I/O
     * runs after it is dropped, never across the borrow. The write counter keeps a lease release
     * from handing the namespace to another tab until this async operation has committed. No-op
     * error `"not_persistent"` off the persistent path (there is no snapshot store to write to).
     */
    persistSnapshot(): Promise<void>;
    /**
     * E3-T08/E3-T10 persistence pressure —
     * `{ pendingBlocks, pendingBytes, flushWaiting, writeWaiting }`. The JS pump persists
     * immediately when a guest WRITE or FLUSH is parked awaiting durable commit; pending bytes
     * over the configured threshold remain the generic write-back backpressure signal. Zeros for
     * non-persistent boots.
     */
    persistStats(): any;
    /**
     * Install the same owned observation adapter that T14's replay driver installs before its
     * initial full restore. This candidate has no live providers and no admitted replay plan.
     */
    prepareSoftwareKeyframeCandidate(): void;
    /**
     * Fixed 64-step work budget. Drain `more` before executing another CPU chunk;
     * `blocked` requires capturing observations or letting the guest consume RX.
     */
    pumpOwnedLocalHttp(): any;
    pushFileUpload(stream: number, bytes: Uint8Array, finished: boolean): number;
    /**
     * Read the persisted snapshot blob back (reassembled), or `null` if none is stored / not on the
     * persistent path. Async (IndexedDB). This is the export/debug surface; production restore uses
     * [`Self::restore_stored_snapshot`] so the blob never crosses the wasm/JS boundary as a second
     * whole-payload copy.
     */
    readStoredSnapshot(): Promise<any>;
    rebaseGuestClock(): void;
    /**
     * Permanently relinquish this machine's snapshot-writer role. Web Locks releases are dynamic:
     * another tab may acquire the same namespace while this controller is still alive, so the
     * construction-time read-only bit alone is not a sufficient fence for a stale controller. New
     * writes are fenced immediately, while writes that already passed the check are allowed to
     * finish before this method resolves. There is intentionally no inverse operation; a new
     * machine must acquire the writer lock before it can save or import snapshots.
     */
    relinquishSnapshotWriter(): Promise<void>;
    requestExactBranchGoLive(): void;
    /**
     * The header-level resume-vs-cold-boot verdict for `stored` (the reassembled blob, or `None`),
     * against THIS boot's build identity + base binding + `current_generation`. Returns the stable
     * code (`"resume"`/`"missing"`/`"corrupt"`/`"foreign_build"`/`"foreign_image"`/`"stale"`). The
     * raw resume decision uses the in-memory resume identity, independent of IndexedDB.
     */
    restoreDecisionCode(stored: Uint8Array | null | undefined, current_generation: number): string;
    /**
     * E5-T26e: restore the versioned desktop envelope after the host Channel has completed its
     * fresh HELLO intersection. The returned JSON-safe report is consumed by the T22 viewport
     * owner; this call never silently attests success when the live console/device composition is
     * unavailable.
     */
    restoreDesktopSnapshot(blob: Uint8Array, host_width: number, host_height: number): any;
    /**
     * Consume one streamed container without another JS-to-Wasm snapshot copy. The same complete
     * framing, identity and transactional component checks run before any guest mutation.
     */
    restoreSnapshotBuffer(buffer: SnapshotBuffer): string;
    /**
     * Only a private seeded candidate is admitted by the loader. Native callers additionally get
     * a complete byte comparison of its COW map, not merely a generation comparison (siblings may
     * share generations). All fallible checks precede the first CPU/device/host-queue mutation.
     */
    restoreSoftwareCheckpoint(bytes: Uint8Array, expected_context: Uint8Array): void;
    restoreSoftwareDeltaKeyframe(bytes: Uint8Array, expected_context: Uint8Array, expected_ram_digest: Uint8Array): void;
    /**
     * Load and, only when coherent, apply the persisted snapshot directly inside wasm. The stored
     * blob is held by one Rust allocation while the coherence header is checked and the machine is
     * restored; unlike `readStoredSnapshot` this path does not create a JS `Uint8Array` boundary copy.
     * Returns the same typed decision code as `restoreDecisionCode`, with no machine mutation for a
     * missing, corrupt, foreign, or stale snapshot.
     */
    restoreStoredSnapshot(): Promise<string>;
    /**
     * Run up to `max_instrs`, drain console output to the JS callback, feed queued input to the
     * 16550 RX, and return `{ done: bool, state: string|null, retired: number }`. A persistent caller may pass
     * `persist_max_dirty_bytes`; execution then yields as soon as the write-back queue reaches
     * that limit so JS can durably drain it before the guest can race arbitrarily far ahead.
     * `state` is `"poweroff"`, `"reboot"`, `"fail:<code>"`, `"exited:<code>"`, or
     * `"trap:<cause>"` once terminal.
     */
    runChunk(max_instrs: number, persist_max_dirty_bytes?: number | null): any;
    /**
     * One cancellable browser replay quantum. The caller owns the candidate until `reached`
     * and can discard it between calls without publishing any partial machine state.
     */
    runExactReplayChunkTo(target: any, quantum: number): any;
    runExactReplayToEnd(quantum: number): any;
    saveAcceleratedSnapshot(renderer_digest: Uint8Array): Uint8Array;
    /**
     * E5-T26f: take the live GPU/input/sound/agent component state at one bounded scheduler
     * boundary. The core composes the existing codecs; this boundary only owns the JS byte copy.
     */
    saveDesktopSnapshot(): any;
    /**
     * Take a whole-machine resume snapshot and return its bytes as a `Uint8Array`. NOT async and NOT
     * persisting — kept synchronous so the `RefCell` borrow is never held across an `await` (the JS
     * caller may drive persistence itself, or use [`Self::persist_snapshot`]). `save_resume` quiesces
     * virtio-blk first; if the in-flight set cannot drain, the error message starts with
     * `"not_quiesced"` so the caller can retry rather than treat it as a hard failure; any other error
     * starts with `"save_error"`.
     */
    saveSnapshot(): any;
    scatterLayeredOutput(epoch: string, sequence: string, exchange_sequence: string, resource_id: number, resource_generation: string, backing_generation: string, offset: string, row_bytes: number, row_stride: number, row_count: number, layer_stride: number, layer_count: number, bytes: Uint8Array): void;
    scatterOutput(epoch: string, sequence: string, exchange_sequence: string, resource_id: number, resource_generation: string, backing_generation: string, offset: string, row_bytes: number, row_stride: number, row_count: number, bytes: Uint8Array): void;
    seedExactGpuRam(native: Uint8Array, renderer_digest: Uint8Array): void;
    /**
     * Private restore candidate: validate the full ancestor envelope, then seed only RAM.
     * Its disk generation may be older than the target; the final delta envelope is bound to
     * the target candidate's disk generation before CPU/devices are committed.
     */
    seedSoftwareRamFromCheckpoint(base_frame: Uint8Array): void;
    /**
     * The exact journal's T14 initial checkpoint is already a full native resume. Admit its
     * strict empty-queue envelope as a RAM ancestor without asking T14 to duplicate 256 MiB.
     */
    seedSoftwareRamFromExactStart(frame: Uint8Array): void;
    /**
     * E5-T26f: enqueue one owned host-to-guest frame on the named virtio-console agent port.
     * Returning the accepted byte count lets the page Channel fail closed on bounded
     * backpressure instead of silently reporting that a frame was delivered.
     */
    sendAgentInput(bytes: Uint8Array): number;
    /**
     * Queue host keystrokes for the guest's `ttyS0` (fed to the RX FIFO across `runChunk`s).
     */
    sendInput(bytes: Uint8Array): void;
    /**
     * Queue one guest-visible evdev keyboard event. Call `syncKeyboard` after the host's
     * keydown/keyup event (or after a batch of related events) to publish the frame with its
     * `SYN_REPORT`; browser repeat events must not call this method as key-downs.
     */
    sendKeyboardEvent(event_type: number, code: number, value: number): void;
    /**
     * Queue one guest-visible relative-mouse event. Call `syncMouse` after the complete DOM
     * pointer frame so the guest receives exactly one `EV_SYN/SYN_REPORT` terminator.
     */
    sendMouseEvent(event_type: number, code: number, value: number): void;
    /**
     * Queue one guest-visible absolute-tablet event. Call `syncTablet` after the complete DOM
     * pointer frame so the guest receives exactly one `EV_SYN/SYN_REPORT` terminator.
     */
    sendTabletEvent(event_type: number, code: number, value: number): void;
    sessionSourcePolicy(): any;
    /**
     * Arm after restore, before execution; not exposed as a general Worker mutation RPC.
     */
    setAdmissionProbe(enabled: boolean): boolean;
    /**
     * E4-T39: toggle static region chaining without rebuilding the generated modules.
     */
    setChaining(on: boolean): void;
    /**
     * Select after restore, before execution; not a general Worker mutation RPC.
     */
    setColdCounterRecycling(enabled: boolean): boolean;
    /**
     * E5-T26k: select one bounded decoded-cache capacity, without coercing JavaScript values.
     * E4-T40d: 262144 joins the list for the Replay desktop (see the core setter).
     */
    setDecodedCacheEntries(value: any): void;
    /**
     * E3-T10: flip the disk to read-only at runtime — the "continue read-only" choice after a
     * storage-quota hit. Subsequent guest writes get EIO (VIRTIO_BLK_F_RO / BlockError::ReadOnly)
     * so the guest sees an honest I/O error instead of a silently-undurable write. No-op off the
     * persistent path. Returns true if a disk flag was flipped.
     */
    setDiskReadOnly(): boolean;
    /**
     * Request a preferred display mode. This does not resize a guest resource or claim the
     * compositor has adopted the mode. Validate both JS values before borrowing/mutating state.
     */
    setDisplay(width: any, height: any): boolean;
    /**
     * E4-T39: toggle generated dynamic-return (`jalr`) chaining independently of static regions.
     */
    setDynamicChaining(on: boolean): void;
    /**
     * E4-T30: select the production interpreter fast path for a browser Linux guest. It combines
     * physical-entry predecode reuse with the proven <=128-retire interrupt/device batching. The
     * caller can turn it off for a byte-identical legacy A/B; enabling JIT later turns it back on
     * because the compiled tier consumes the same block-discovery front end.
     */
    setFastInterpreter(on: boolean): void;
    setFileDownloadReady(ready: boolean): void;
    /**
     * E5-T26i: opt in to realm-monotonic guest time, or retain the deterministic ICount oracle.
     * Unsupported labels and unavailable performance sources refuse before any clock mutation.
     */
    setGuestClock(mode: string): void;
    /**
     * Explicit deterministic retirements-per-tick selection; never silently coerce JS input.
     */
    setICountDivider(value: any): void;
    setInputPointerMode(relative: boolean): void;
    /**
     * E5-T34a: install the whole raw base image (already downloaded + SHA-256 checked by the
     * loader) as the chunk source, so every chunk is served from it with no network request. The
     * `Uint8Array` stays in JS memory; each chunk is sliced, hash-verified, and cached on demand.
     * Errors unless this is a chunked boot and `image.length == manifest.image_len`.
     */
    setLocalImage(image: Uint8Array): void;
    /**
     * Explicit loader pause/resume only. Background gaps keep the core catch-up policy.
     * E5-T37b: host policy for an idle guest under the paced ICount clock (see
     * `Machine::set_paced_idle_policy`). `yield_to_host` must be a boolean; `max_busy_lag_ms`
     * is `undefined`/`null` (unbounded) or a finite number of milliseconds from 0 to one hour.
     * Anything else is refused before the machine is touched. Inert in other clock modes.
     */
    setPacedIdlePolicy(yield_to_host: any, max_busy_lag_ms: any): void;
    /**
     * E4-T01: arm/disarm the hot-PC + subsystem-time profiler for this boot. Arming injects a
     * `performance.now()`-backed [`JsHostTimer`]; sampling is 1-in-~1024 retires + cold-path-only
     * timing (~0 overhead). Returns `false` if no `performance` object is available to arm it.
     */
    setProfiling(on: boolean): boolean;
    /**
     * A/B switch for the turbo run loop, which is on by default and engages whenever the fast
     * interpreter runs without the JIT. Guest-visible results are identical either way.
     */
    setTurbo(on: boolean): void;
    /**
     * Device map of the standard Linux constructor, using the authoritative platform constants.
     */
    softwareCheckpointTopology(): string;
    softwareRamDigest(): string;
    /**
     * E4 restore-on-first-load (busybox boot-snapshot): stamp THIS machine's coherence identity so a
     * shipped, build-time boot snapshot can be restored on the initramfs path (which otherwise has no
     * snapshot identity). This explicitly stamps the raw resume identity and the snapshot namespace.
     *
     * The core identity is [`build_core_hash`] (the crate version), so a snapshot produced by a
     * DIFFERENT build fails the `CoreHashMismatch` guard and the caller falls back to a cold boot —
     * the guard is bound, never bypassed. `base_id` (32 bytes) binds the snapshot to a specific
     * kernel+initramfs pair (the JS caller derives it from the boot manifest's artifact hashes); a
     * snapshot for a different kernel/initramfs fails `BaseImageMismatch`. Overlay generation stays 0
     * (the initramfs path has no durable overlay to invalidate against).
     */
    stampBootSnapshotIdentity(base_id: Uint8Array): void;
    /**
     * Begin an input-only prefix at the caller's paused initial checkpoint. Provider completeness
     * is deliberately not asserted here. Replay mode installs an ingress firewall, not a runner.
     */
    startInputCapture(replay: boolean): void;
    startInputSourceCapture(): void;
    /**
     * Final/current guest-RAM SHA-256 for browser evidence. This is the `mem_digest` portion of the
     * native snapshot contract; registers and device state are intentionally not encoded here.
     */
    stateDigest(): string;
    /**
     * Publish the current host keyboard frame by appending `EV_SYN/SYN_REPORT`.
     */
    syncKeyboard(): void;
    /**
     * Publish the current host relative-mouse frame with `EV_SYN/SYN_REPORT`.
     */
    syncMouse(): void;
    /**
     * Publish the current host absolute-tablet frame with `EV_SYN/SYN_REPORT`.
     */
    syncTablet(): void;
    /**
     * E5-T26f: drain complete guest-to-host agent frames after a run slice. The returned copy is
     * transferred through the worker protocol and then decoded by the page-owned T23d Channel.
     */
    takeAgentOutput(): Uint8Array;
    /**
     * Receipts and every owned readback transfer atomically out of the native window.
     */
    takeExactGpuBatch(): any;
    takeExactSessionDeliveries(): any;
    takeFileDownloadChunk(id: number): Uint8Array;
    /**
     * E5-T37b: milliseconds of host time until the timer the guest went idle waiting for, if
     * the last `runChunk` ended at such a `wfi`; 0 otherwise. Reading it clears it.
     */
    takeIdleWaitMs(): number;
    takeInputDeliveries(): any;
    /**
     * Actual work and capture-state diagnostics for the explicit OFF control only.
     */
    unrecordedControlState(): any;
    /**
     * E5-T21d: expose the input PCM lifecycle edge to the page. `startCount` increments only for
     * successful guest PCM_START requests; the page uses it to make getUserMedia lazy and to
     * re-request after a later guest retry without polling host media state speculatively.
     */
    virtioSndCaptureState(): any;
    /**
     * E5-T21b: expose the assembled sound configuration for browser diagnostics. This is a
     * read-only construction proof; the input stream metadata comes from the same core state that
     * answers guest PCM_INFO, and no host capture handle is created by reading it.
     */
    virtioSndConfig(): any;
}

/**
 * JS-facing handle over [`wasm_vm_core::Machine`].
 */
export class WasmMachine {
    free(): void;
    [Symbol.dispose](): void;
    completeDeviceRequest(lease: SessionDeviceLease, status: any, frames: any, bytes: Uint8Array): void;
    completeNetworkEvent(lease: SessionNetworkLease, input: Uint8Array): void;
    deliverEventBoundary(): void;
    deviceRequests(): any;
    /**
     * E4-T29 Phase 2: attach the in-wasm (browser) JIT executor to this machine and arm tier-up.
     * Mirrors the native CLI `--jit` wiring (constructs the executor, calls `set_executor`, turns on
     * the block cache + interrupt batching + hotness discovery) so a booted browser guest executes
     * translated blocks. The interpreter stays the oracle: with the JIT off (this never called) the
     * run loop is byte-identical to the pre-T29 path. `threshold` is the hotness count before a block
     * is nominated for compilation (1 = eager, for tests). The caller is responsible for gating this
     * on `crossOriginIsolated` (E4-T22 `selectJitBackend`) — see `web/cpu-isolation.js`.
     */
    enableJit(threshold: number): void;
    /**
     * E4-T38: attach the browser JIT with one explicit residency screen. `repack-off` is the
     * current single-pass batcher with the conservative 24-module browser cap; `cap-256` and
     * `cap-1024` retain the same translator and eviction policy while changing only the live-batch
     * cap. Validate and apply the policy before publishing the executor so a bad benchmark label
     * cannot leave a partially initialized machine.
     */
    enableJitWithPolicy(threshold: number, residency_policy: string): void;
    eventPosition(): any;
    finishNetworkReplay(cursor: string): void;
    /**
     * E2-T20: the interrupt/trap counters + storm/WFI diagnosis as a JS object
     * `{ retired, wfi, exceptions:[16], interrupts:[16], claims:[32], storm:bool, wfiReport:string|null }`.
     * E2-T26's UI surfaces these so a browser boot that death-spirals shows a diagnosis instead
     * of a silently-pinned tab.
     */
    getStats(): any;
    installDeviceSession(configuration: string, replay: any): void;
    installNetworkSession(replay: any): void;
    /**
     * Diagnostic witness for direct Wasm JIT stores that entered RAM's dirty-page path.
     */
    jitDirectStoreMarks(): number;
    /**
     * E4-T31: the bare-metal wrapper's authoritative compiled-tier counters. This mirrors the
     * Linux wrapper and lets hosts distinguish a bounded JIT run from an interpreted trace run.
     */
    jitStats(): any;
    leaseDeviceRequest(id: string): SessionDeviceLease;
    leaseNetworkRequest(id: string): SessionNetworkLease;
    /**
     * Load a bare-metal rv64 ELF. A malformed image throws a `JsError` naming the
     * `ElfError` variant and leaves the machine usable (RAM is validated before it is
     * written).
     */
    loadElf(bytes: Uint8Array): void;
    networkCursor(): string;
    networkRequests(): any;
    networkSessionReplay(): boolean;
    /**
     * Construct a machine with `ram_mib` MiB of zeroed guest RAM and a UART0 console
     * wired to a (initially unset) JS callback. A `ram_mib` too large to allocate throws
     * a catchable `JsError` — never a wasm `unreachable` abort that would poison the
     * module (the allocation goes through `try_reserve_exact`).
     */
    constructor(ram_mib: number);
    /**
     * Size of guest RAM in bytes.
     */
    ramLen(): number;
    readDeviceMemory(address: string, length: any): Uint8Array;
    /**
     * The 33 architectural registers as a `BigUint64Array`: `[pc, x0, x1, …, x31]`.
     */
    registers(): BigUint64Array;
    replayDeviceCompletion(transition: string, retired: string, sequence: string, ordinal: any, bytes: Uint8Array): void;
    replayNetworkEvent(transition: string, retired: string, sequence: string, ordinal: any, input: Uint8Array): void;
    restoreEventCheckpoint(bytes: Uint8Array): void;
    /**
     * Run up to `max_instrs` instructions, returning a status object:
     * `{ kind: "exited"|"trapped"|"max", code?, cause?, tval?, retired }`.
     */
    run(max_instrs: number): any;
    runEventUntil(transition: string, max_work: number): any;
    saveEventCheckpoint(): Uint8Array;
    /**
     * Explicit boot diagnostic only; does not enable profiling or change JIT policy.
     */
    setAdmissionProbe(enabled: boolean): boolean;
    /**
     * E4-T39: toggle static region chaining without rebuilding the generated modules.
     */
    setChaining(on: boolean): void;
    /**
     * Explicit local admission trial selection; no implicit JIT/profiling/timer change.
     */
    setColdCounterRecycling(enabled: boolean): boolean;
    /**
     * Install (or replace) the per-byte console callback: `fn(byte: number)`.
     */
    setConsole(cb: Function): void;
    /**
     * E4-T39: toggle generated dynamic-return (`jalr`) chaining independently of static regions.
     */
    setDynamicChaining(on: boolean): void;
    /**
     * Arm or disarm the same profiler used by the Linux wrapper. Browser-JIT entry clocks follow
     * this state, while their deterministic structural counters remain enabled in both modes.
     */
    setProfiling(on: boolean): boolean;
    /**
     * Enable or disable canonical instruction tracing (appended to an internal buffer;
     * drain it with `takeTrace`).
     */
    setTrace(on: boolean): void;
    stageEventPending(transition: string, pending: boolean): string;
    /**
     * Own a RAM payload now; apply it only at the named before-transition boundary. This is the
     * common effect path used by forthcoming provider adapters, not a live browser callback.
     */
    stageEventWrite(transition: string, address: string, bytes: Uint8Array): string;
    /**
     * Select a single-hart deterministic board and begin a fresh exact coordinate. Validate
     * host numbers before wasm integer coercion; wide event positions always use strings.
     */
    startEventClock(harts: any, divider: any): void;
    /**
     * SHA-256 of guest RAM as 64 lowercase hex chars (matches the CLI `--dump-state`).
     */
    stateDigest(): string;
    /**
     * Step up to `n` instructions, returning how many retired. Same engine as `run`
     * (HTIF is consulted), but the caller reads a plain count instead of a status object.
     */
    step(n: number): number;
    takeDeviceDeliveries(): any;
    takeEventDeliveries(): any;
    takeNetworkDeliveries(): any;
    /**
     * Take and clear the accumulated canonical trace.
     */
    takeTrace(): string;
}

/**
 * Instructions-per-second baseline (E0-T24), node + browser side. Runs `loops.elf` on the
 * trace-off (`run`) path repeatedly until at least `target_instrs` instructions have
 * retired (`≥ 10^7` keeps JS↔wasm boundary chatter out of the measurement), and returns a
 * `{ retired, ms }` object timed with `Date.now()`. MIPS = `retired / ms / 1000`. Each run
 * retires exactly the golden count (a reload is a clean reset), so `retired` is exact.
 */
export function bench(target_instrs: number): any;

export function initLogging(): void;

/**
 * E3-T10: the IndexedDB database name that holds a given image's durable overlay — so the
 * "reset disk" flow can `indexedDB.deleteDatabase(name)` for THIS image only (a second image's
 * overlay, in a different DB, survives). Same derivation the durable store uses
 * (`overlay_store_name(base_hash)` for legacy boots, or the exact shipped RAM+delta pair's
 * independent seed namespace), so it always matches. Omitting `seed_identity` preserves the
 * legacy name.
 */
export function overlayDbName(manifest_json: string, seed_identity?: string | null): string;

/**
 * E4 Alpine restore-on-load: seed the IndexedDB copy-on-write overlay for this chunked image with the
 * shipped `WVOD1` overlay-delta (the ~1 MB set of post-boot-dirtied 4 KiB blocks) BEFORE constructing
 * the persistent machine, so a subsequent [`WasmLinux::new_chunked_disk_persistent`]'s `load_blocks()`
 * picks them up and the restored guest's cache-miss disk reads return the *post-boot* block content.
 *
 * Coherence is bound, not bypassed:
 * * the delta's `base_binding`/`image_len` must match this manifest's `base_hash`/`image_len`
 *   (`delta_base_mismatch` otherwise) — a delta for a different chunked base is rejected;
 * * a brand-new (no meta, no blocks) store is seeded, while an existing store is accepted only when
 *   its valid meta and complete block-index/value set exactly equal the delta. Any changed, added, or
 *   removed user block is left untouched and returns `false`, forcing the paired RAM snapshot to be
 *   skipped and the normal cold boot to continue over that existing overlay.
 *
 * Returns `true` iff the delta was freshly seeded or the existing overlay is byte-exact, `false` for
 * any other existing state. Returning `false` never writes to the store.
 * The paired RAM snapshot rides the same overlay generation (0 for a fresh store); the restore's
 * `restoreDecisionCode` guard enforces the core-hash + base + generation triple before `loadSnapshotBlob`.
 */
export function seedOverlayDelta(manifest_json: string, delta_bytes: Uint8Array, seed_identity?: string | null): Promise<boolean>;

/**
 * Installed exact GPU identity, without constructing or restoring a machine.
 */
export function sessionExactGpuIdentity(): string;

/**
 * Decode the small native envelope before durable publication or replay admission.
 */
export function sessionGpuResultInfo(bytes: Uint8Array): any;

/**
 * Inspect only an already authenticated SESSION_CLOCK section. This API creates no VM.
 */
export function sessionInspectClockOrigin(value: any): string;

/**
 * Configure the DHCP lease duration for subsequent boots (used by the renewal acceptance).
 */
export function setSlirpDhcpLeaseSeconds(seconds: number): void;

/**
 * Configure the RFC 8484 wire-format DoH endpoint. Empty restores the production default.
 */
export function setSlirpDohEndpoint(endpoint: string): void;

/**
 * Configure the DHCP-advertised link MTU for subsequent boots.
 */
export function setSlirpMtu(mtu: number): void;

/**
 * Choose the slirp local network stack (vs the default loopback) for subsequent boots.
 */
export function setSlirpNet(on: boolean): void;

/**
 * Configure the WebSocket relay used for outbound TCP on subsequent slirp boots. An empty URL
 * keeps the local-only DHCP/ARP/ICMP stack.
 */
export function setSlirpRelay(url: string): void;

/**
 * Stage a short-lived relay credential for exactly the next boot. It is kept out of URLs and
 * consumed when the connector is constructed, so a later boot cannot silently replay it.
 */
export function setSlirpRelayToken(token: string): void;

/**
 * Configure the dedicated Tailscale provider Worker for the next slirp boot. The structured
 * config is consumed when the Worker starts; credentials are never placed in the Worker URL.
 * Empty `url` selects no Tailscale provider and drops any previously staged config.
 */
export function setSlirpTailscaleWorker(url: string, config: any): void;

/**
 * Snapshot the current boot's production DHCP exchanges for evidence and diagnostics.
 */
export function slirpDhcpStats(): string;

/**
 * Send a credential-free lifecycle command to the active provider Worker. Returns false when
 * no Tailscale provider owns this boot (relay/offline selection never creates a Worker).
 */
export function slirpTailscaleCommand(command: string): boolean;

/**
 * The core crate version, exposed to JS.
 */
export function version(): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_filesha256_free: (a: number, b: number) => void;
    readonly __wbg_snapshotbuffer_free: (a: number, b: number) => void;
    readonly __wbg_wasmlinux_free: (a: number, b: number) => void;
    readonly __wbg_wasmmachine_free: (a: number, b: number) => void;
    readonly bench: (a: number) => [number, number, number];
    readonly filesha256_finish: (a: number) => [number, number, number, number];
    readonly filesha256_new: () => number;
    readonly filesha256_update: (a: number, b: number, c: number) => [number, number];
    readonly initLogging: () => void;
    readonly overlayDbName: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly seedOverlayDelta: (a: number, b: number, c: number, d: number, e: number, f: number) => any;
    readonly snapshotbuffer_append: (a: number, b: any) => [number, number];
    readonly snapshotbuffer_byteLength: (a: number) => number;
    readonly snapshotbuffer_new: (a: number) => [number, number, number];
    readonly snapshotbuffer_sha256: (a: number) => [number, number];
    readonly version: () => [number, number];
    readonly wasmlinux_advanceOverlayGeneration: (a: number) => [number, number, number];
    readonly wasmlinux_attachAudioCapture: (a: number, b: any, c: number, d: number) => [number, number];
    readonly wasmlinux_attachAudioOutput: (a: number, b: any, c: any, d: number, e: number) => [number, number];
    readonly wasmlinux_attachDisplay: (a: number, b: any) => [number, number, number];
    readonly wasmlinux_audioCaptureReady: (a: number) => [number, number, number];
    readonly wasmlinux_audioOutputReady: (a: number) => [number, number, number];
    readonly wasmlinux_beginFileUpload: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number];
    readonly wasmlinux_bootProfile: (a: number) => [number, number, number, number];
    readonly wasmlinux_cancelFileDownload: (a: number, b: number) => [number, number];
    readonly wasmlinux_cancelFileUpload: (a: number, b: number) => [number, number];
    readonly wasmlinux_closeStorage: (a: number) => [number, number];
    readonly wasmlinux_confirmAgentHello: (a: number) => [number, number, number];
    readonly wasmlinux_dismissFileDownload: (a: number, b: number) => [number, number, number];
    readonly wasmlinux_dismissFileUpload: (a: number, b: number) => [number, number, number];
    readonly wasmlinux_displayReady: (a: number) => [number, number, number];
    readonly wasmlinux_displayStats: (a: number) => [number, number, number];
    readonly wasmlinux_enableJit: (a: number, b: number) => [number, number];
    readonly wasmlinux_enableJitWithPolicy: (a: number, b: number, c: number, d: number) => [number, number];
    readonly wasmlinux_enablePageUnits: (a: number, b: number) => [number, number];
    readonly wasmlinux_fetchPending: (a: number) => any;
    readonly wasmlinux_fetchStats: (a: number) => [number, number, number];
    readonly wasmlinux_fileTransferReady: (a: number, b: number) => [number, number, number];
    readonly wasmlinux_fileTransferStatus: (a: number) => [number, number, number, number];
    readonly wasmlinux_finishFileDownload: (a: number, b: number, c: number) => [number, number];
    readonly wasmlinux_getProfile: (a: number, b: number) => [number, number, number];
    readonly wasmlinux_guestClockState: (a: number) => [number, number, number];
    readonly wasmlinux_hasUnpersisted: (a: number) => [number, number, number];
    readonly wasmlinux_importStoredSnapshot: (a: number, b: number, c: number) => any;
    readonly wasmlinux_inputDeviceStats: (a: number) => [number, number, number];
    readonly wasmlinux_jitStats: (a: number) => [number, number, number];
    readonly wasmlinux_keyboardLedState: (a: number) => [number, number, number];
    readonly wasmlinux_loadSnapshotBlob: (a: number, b: number, c: number) => [number, number];
    readonly wasmlinux_new: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: any, i: number) => [number, number, number];
    readonly wasmlinux_newChunkedDisk: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: any, n: number) => [number, number, number];
    readonly wasmlinux_newChunkedDiskPersistent: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: any, o: number, p: number, q: number) => any;
    readonly wasmlinux_newChunkedDiskSeeded: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: any, n: number, o: number, p: number) => [number, number, number];
    readonly wasmlinux_newChunkedDiskWithExtra: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number, o: any, p: number) => [number, number, number];
    readonly wasmlinux_newDisk: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: any, i: number) => [number, number, number];
    readonly wasmlinux_newExactSession: (a: number, b: number, c: number, d: number, e: number, f: number, g: any, h: number) => [number, number, number];
    readonly wasmlinux_newUnrecordedSession: (a: number, b: number, c: number, d: number, e: number, f: number, g: any) => [number, number, number];
    readonly wasmlinux_noteFileTransferPersist: (a: number) => [number, number];
    readonly wasmlinux_notifyCaptureEvent: (a: number, b: number, c: number) => [number, number, number];
    readonly wasmlinux_overlayGeneration: (a: number) => [number, number, number];
    readonly wasmlinux_pageUnitStats: (a: number) => [number, number, number];
    readonly wasmlinux_pendingChunks: (a: number) => [number, number, number, number];
    readonly wasmlinux_persistPending: (a: number) => any;
    readonly wasmlinux_persistSnapshot: (a: number) => any;
    readonly wasmlinux_persistStats: (a: number) => [number, number, number];
    readonly wasmlinux_pushFileUpload: (a: number, b: number, c: number, d: number, e: number) => [number, number, number];
    readonly wasmlinux_readStoredSnapshot: (a: number) => any;
    readonly wasmlinux_rebaseGuestClock: (a: number) => [number, number];
    readonly wasmlinux_relinquishSnapshotWriter: (a: number) => any;
    readonly wasmlinux_restoreDecisionCode: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly wasmlinux_restoreDesktopSnapshot: (a: number, b: number, c: number, d: number, e: number) => [number, number, number];
    readonly wasmlinux_restoreSnapshotBuffer: (a: number, b: number) => [number, number, number, number];
    readonly wasmlinux_restoreStoredSnapshot: (a: number) => any;
    readonly wasmlinux_runChunk: (a: number, b: number, c: number) => [number, number, number];
    readonly wasmlinux_saveDesktopSnapshot: (a: number) => [number, number, number];
    readonly wasmlinux_saveSnapshot: (a: number) => [number, number, number];
    readonly wasmlinux_sendAgentInput: (a: number, b: number, c: number) => [number, number, number];
    readonly wasmlinux_sendInput: (a: number, b: number, c: number) => [number, number];
    readonly wasmlinux_sendKeyboardEvent: (a: number, b: number, c: number, d: number) => [number, number];
    readonly wasmlinux_sendMouseEvent: (a: number, b: number, c: number, d: number) => [number, number];
    readonly wasmlinux_sendTabletEvent: (a: number, b: number, c: number, d: number) => [number, number];
    readonly wasmlinux_setAdmissionProbe: (a: number, b: number) => [number, number, number];
    readonly wasmlinux_setChaining: (a: number, b: number) => [number, number];
    readonly wasmlinux_setColdCounterRecycling: (a: number, b: number) => [number, number, number];
    readonly wasmlinux_setDecodedCacheEntries: (a: number, b: any) => [number, number];
    readonly wasmlinux_setDiskReadOnly: (a: number) => [number, number, number];
    readonly wasmlinux_setDisplay: (a: number, b: any, c: any) => [number, number, number];
    readonly wasmlinux_setDynamicChaining: (a: number, b: number) => [number, number];
    readonly wasmlinux_setFastInterpreter: (a: number, b: number) => [number, number];
    readonly wasmlinux_setFileDownloadReady: (a: number, b: number) => [number, number];
    readonly wasmlinux_setGuestClock: (a: number, b: number, c: number) => [number, number];
    readonly wasmlinux_setICountDivider: (a: number, b: any) => [number, number];
    readonly wasmlinux_setLocalImage: (a: number, b: any) => [number, number];
    readonly wasmlinux_setPacedIdlePolicy: (a: number, b: any, c: any) => [number, number];
    readonly wasmlinux_setProfiling: (a: number, b: number) => [number, number, number];
    readonly wasmlinux_setTurbo: (a: number, b: number) => [number, number];
    readonly wasmlinux_stampBootSnapshotIdentity: (a: number, b: number, c: number) => [number, number];
    readonly wasmlinux_stateDigest: (a: number) => [number, number, number, number];
    readonly wasmlinux_syncKeyboard: (a: number) => [number, number];
    readonly wasmlinux_syncMouse: (a: number) => [number, number];
    readonly wasmlinux_syncTablet: (a: number) => [number, number];
    readonly wasmlinux_takeAgentOutput: (a: number) => [number, number, number];
    readonly wasmlinux_takeFileDownloadChunk: (a: number, b: number) => [number, number, number];
    readonly wasmlinux_takeIdleWaitMs: (a: number) => [number, number, number];
    readonly wasmlinux_unrecordedControlState: (a: number) => [number, number, number];
    readonly wasmlinux_virtioSndCaptureState: (a: number) => [number, number, number];
    readonly wasmlinux_virtioSndConfig: (a: number) => [number, number, number];
    readonly wasmmachine_enableJit: (a: number, b: number) => [number, number];
    readonly wasmmachine_enableJitWithPolicy: (a: number, b: number, c: number, d: number) => [number, number];
    readonly wasmmachine_getStats: (a: number) => [number, number, number];
    readonly wasmmachine_jitStats: (a: number) => [number, number, number];
    readonly wasmmachine_loadElf: (a: number, b: number, c: number) => [number, number];
    readonly wasmmachine_new: (a: number) => [number, number, number];
    readonly wasmmachine_ramLen: (a: number) => [number, number, number];
    readonly wasmmachine_registers: (a: number) => [number, number, number];
    readonly wasmmachine_run: (a: number, b: number) => [number, number, number];
    readonly wasmmachine_setAdmissionProbe: (a: number, b: number) => [number, number, number];
    readonly wasmmachine_setChaining: (a: number, b: number) => [number, number];
    readonly wasmmachine_setColdCounterRecycling: (a: number, b: number) => [number, number, number];
    readonly wasmmachine_setConsole: (a: number, b: any) => [number, number];
    readonly wasmmachine_setDynamicChaining: (a: number, b: number) => [number, number];
    readonly wasmmachine_setProfiling: (a: number, b: number) => [number, number, number];
    readonly wasmmachine_setTrace: (a: number, b: number) => [number, number];
    readonly wasmmachine_stateDigest: (a: number) => [number, number, number, number];
    readonly wasmmachine_step: (a: number, b: number) => [number, number, number];
    readonly wasmmachine_takeTrace: (a: number) => [number, number, number, number];
    readonly sessionInspectClockOrigin: (a: any) => [number, number, number, number];
    readonly wasmlinux_beginExactBranch: (a: number, b: any, c: any, d: number) => [number, number];
    readonly wasmlinux_beginExactReplay: (a: number, b: any, c: any, d: any, e: any, f: number, g: number) => [number, number];
    readonly wasmlinux_canContinueExactBranch: (a: number) => [number, number, number];
    readonly wasmlinux_captureExactBranch: (a: number, b: number) => [number, number, number];
    readonly wasmlinux_continueExactReplay: (a: number, b: number, c: number, d: any, e: any, f: any, g: any, h: number) => [number, number];
    readonly wasmlinux_exactBranchNetworkOffline: (a: number) => [number, number, number];
    readonly wasmlinux_exactReplayFrontier: (a: number) => [number, number, number, number];
    readonly wasmlinux_exactSessionHostQueues: (a: number) => [number, number, number];
    readonly wasmlinux_exactSessionWitness: (a: number, b: number) => [number, number, number];
    readonly wasmlinux_markExactBranchReplayOffline: (a: number) => [number, number];
    readonly wasmlinux_requestExactBranchGoLive: (a: number) => [number, number];
    readonly wasmlinux_runExactReplayChunkTo: (a: number, b: any, c: number) => [number, number, number];
    readonly wasmlinux_runExactReplayToEnd: (a: number, b: number) => [number, number, number];
    readonly wasmlinux_takeExactSessionDeliveries: (a: number) => [number, number, number];
    readonly __wbg_wasmgputransport_free: (a: number, b: number) => void;
    readonly wasmgputransport_complete: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number) => [number, number];
    readonly wasmgputransport_gatherInput: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number, o: number, p: number, q: number) => [number, number, number];
    readonly wasmgputransport_gatherLayeredInput: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number, o: number, p: number, q: number, r: number, s: number) => [number, number, number];
    readonly wasmgputransport_scatterLayeredOutput: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number, o: number, p: number, q: number, r: number, s: number, t: number, u: number) => [number, number, number];
    readonly wasmgputransport_scatterOutput: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number, o: number, p: number, q: number, r: number, s: number) => [number, number, number];
    readonly __wbg_sessionnetworklease_free: (a: number, b: number) => void;
    readonly __wbg_sessionsourceprobe_free: (a: number, b: number) => void;
    readonly sessionsourceprobe_applyRecordedLifecycle: (a: number, b: any, c: number, d: number, e: number, f: number, g: any, h: number, i: number) => [number, number];
    readonly sessionsourceprobe_control: (a: number, b: any) => [number, number];
    readonly sessionsourceprobe_finishReplay: (a: number) => [number, number];
    readonly sessionsourceprobe_frame: (a: number) => [number, number, number];
    readonly sessionsourceprobe_guestBytes: (a: number) => any;
    readonly sessionsourceprobe_hostReads: (a: number) => any;
    readonly sessionsourceprobe_new: (a: any, b: number, c: any) => [number, number, number];
    readonly sessionsourceprobe_observationTape: (a: number) => [number, number, number];
    readonly sessionsourceprobe_policy: (a: number) => any;
    readonly sessionsourceprobe_position: (a: number) => [number, number, number];
    readonly sessionsourceprobe_runUntil: (a: number, b: number, c: number, d: any) => [number, number, number];
    readonly sessionsourceprobe_takeDeliveries: (a: number) => [number, number, number];
    readonly sessionsourceprobe_traceText: (a: number) => [number, number];
    readonly wasmlinux_applyRecordedInput: (a: number, b: any, c: number, d: number, e: number, f: number, g: any, h: number, i: number, j: any, k: any) => [number, number];
    readonly wasmlinux_applySoftwareRamDeltaChunk: (a: number, b: number, c: number) => [number, number, number];
    readonly wasmlinux_captureInputWitness: (a: number) => [number, number, number];
    readonly wasmlinux_captureSoftwareBaseKeyframe: (a: number, b: number, c: number) => any;
    readonly wasmlinux_captureSoftwareCheckpoint: (a: number, b: number, c: number) => any;
    readonly wasmlinux_captureSoftwareDeltaKeyframe: (a: number, b: number, c: number) => any;
    readonly wasmlinux_exactCompleteNetworkEvent: (a: number, b: number, c: any) => [number, number];
    readonly wasmlinux_exactLeaseNetworkRequest: (a: number, b: number, c: number) => [number, number, number];
    readonly wasmlinux_exactNetworkRequests: (a: number) => [number, number, number];
    readonly wasmlinux_finishSoftwareRamEpoch: (a: number, b: number) => [number, number];
    readonly wasmlinux_inputLifecycle: (a: number, b: any) => [number, number];
    readonly wasmlinux_inputPosition: (a: number) => [number, number, number];
    readonly wasmlinux_nextSoftwareRamDeltaChunk: (a: number, b: number) => [number, number, number];
    readonly wasmlinux_pendingSoftwareRamPages: (a: number) => [number, number, number];
    readonly wasmlinux_prepareSoftwareKeyframeCandidate: (a: number) => [number, number];
    readonly wasmlinux_restoreSoftwareCheckpoint: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly wasmlinux_restoreSoftwareDeltaKeyframe: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number];
    readonly wasmlinux_seedSoftwareRamFromCheckpoint: (a: number, b: number, c: number) => [number, number];
    readonly wasmlinux_seedSoftwareRamFromExactStart: (a: number, b: number, c: number) => [number, number];
    readonly wasmlinux_sessionSourcePolicy: (a: number) => [number, number, number];
    readonly wasmlinux_setInputPointerMode: (a: number, b: number) => [number, number];
    readonly wasmlinux_softwareCheckpointTopology: (a: number) => [number, number];
    readonly wasmlinux_softwareRamDigest: (a: number) => [number, number, number, number];
    readonly wasmlinux_startInputCapture: (a: number, b: number) => [number, number];
    readonly wasmlinux_startInputSourceCapture: (a: number) => [number, number];
    readonly wasmlinux_takeInputDeliveries: (a: number) => [number, number, number];
    readonly wasmmachine_completeNetworkEvent: (a: number, b: number, c: any) => [number, number];
    readonly wasmmachine_finishNetworkReplay: (a: number, b: number, c: number) => [number, number];
    readonly wasmmachine_installNetworkSession: (a: number, b: any) => [number, number];
    readonly wasmmachine_leaseNetworkRequest: (a: number, b: number, c: number) => [number, number, number];
    readonly wasmmachine_networkCursor: (a: number) => [number, number, number, number];
    readonly wasmmachine_networkRequests: (a: number) => [number, number, number];
    readonly wasmmachine_networkSessionReplay: (a: number) => [number, number, number];
    readonly wasmmachine_replayNetworkEvent: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: any, i: any) => [number, number];
    readonly __wbg_sessiondevicelease_free: (a: number, b: number) => void;
    readonly wasmlinux_cancelOwnedLocalHttp: (a: number) => [number, number, number];
    readonly wasmlinux_exactCompleteDeviceRequest: (a: number, b: number, c: any, d: any, e: any) => [number, number];
    readonly wasmlinux_exactDeviceRequests: (a: number) => [number, number, number];
    readonly wasmlinux_exactLeaseDeviceRequest: (a: number, b: number, c: number) => [number, number, number];
    readonly wasmlinux_openOwnedLocalHttp: (a: number) => [number, number];
    readonly wasmlinux_ownedLocalHttpFactoryEntries: () => [number, number];
    readonly wasmlinux_ownedLocalHttpState: (a: number) => [number, number, number];
    readonly wasmlinux_pumpOwnedLocalHttp: (a: number) => [number, number, number];
    readonly wasmmachine_completeDeviceRequest: (a: number, b: number, c: any, d: any, e: any) => [number, number];
    readonly wasmmachine_deliverEventBoundary: (a: number) => [number, number];
    readonly wasmmachine_deviceRequests: (a: number) => [number, number, number];
    readonly wasmmachine_eventPosition: (a: number) => [number, number, number];
    readonly wasmmachine_installDeviceSession: (a: number, b: number, c: number, d: any) => [number, number];
    readonly wasmmachine_jitDirectStoreMarks: (a: number) => [number, number, number];
    readonly wasmmachine_leaseDeviceRequest: (a: number, b: number, c: number) => [number, number, number];
    readonly wasmmachine_readDeviceMemory: (a: number, b: number, c: number, d: any) => [number, number, number, number];
    readonly wasmmachine_replayDeviceCompletion: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: any, i: any) => [number, number];
    readonly wasmmachine_restoreEventCheckpoint: (a: number, b: number, c: number) => [number, number];
    readonly wasmmachine_runEventUntil: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly wasmmachine_saveEventCheckpoint: (a: number) => [number, number, number, number];
    readonly wasmmachine_stageEventPending: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly wasmmachine_stageEventWrite: (a: number, b: number, c: number, d: number, e: number, f: any) => [number, number, number, number];
    readonly wasmmachine_startEventClock: (a: number, b: any, c: any) => [number, number];
    readonly wasmmachine_takeDeviceDeliveries: (a: number) => [number, number, number];
    readonly wasmmachine_takeEventDeliveries: (a: number) => [number, number, number];
    readonly __jit_amo: (a: bigint, b: bigint, c: number, d: number) => bigint;
    readonly __jit_fp_arith_s: (a: number, b: number, c: number, d: number) => bigint;
    readonly __jit_fp_div_s: (a: number, b: number, c: number) => bigint;
    readonly __jit_fp_flags: () => number;
    readonly __jit_fp_fmadd_s: (a: number, b: number, c: number, d: number) => bigint;
    readonly __jit_fp_from_int_s: (a: bigint, b: number, c: number) => bigint;
    readonly __jit_fp_op32: (a: number, b: bigint, c: bigint, d: bigint, e: number) => bigint;
    readonly __jit_fp_op64: (a: number, b: bigint, c: bigint, d: bigint, e: number) => bigint;
    readonly __jit_fp_to_word_s: (a: number, b: number, c: number) => bigint;
    readonly __jit_load: (a: bigint, b: number) => bigint;
    readonly __jit_lr: (a: bigint, b: number) => bigint;
    readonly __jit_sc: (a: bigint, b: bigint, c: number) => bigint;
    readonly __jit_store: (a: bigint, b: bigint, c: number) => void;
    readonly wasmlinux_captureDiskDelta: (a: number) => any;
    readonly setSlirpDhcpLeaseSeconds: (a: number) => void;
    readonly setSlirpDohEndpoint: (a: number, b: number) => void;
    readonly setSlirpMtu: (a: number) => void;
    readonly setSlirpNet: (a: number) => void;
    readonly setSlirpRelay: (a: number, b: number) => void;
    readonly setSlirpRelayToken: (a: number, b: number) => void;
    readonly setSlirpTailscaleWorker: (a: number, b: number, c: any) => void;
    readonly slirpDhcpStats: () => [number, number];
    readonly slirpTailscaleCommand: (a: number, b: number) => number;
    readonly sessionExactGpuIdentity: () => [number, number, number, number];
    readonly sessionGpuResultInfo: (a: number, b: number) => [number, number, number];
    readonly wasmlinux_attachVirgl: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: any) => [number, number];
    readonly wasmlinux_captureExactGpuKeyframe: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly wasmlinux_captureGpuDiskDelta: (a: number) => [number, number, number];
    readonly wasmlinux_complete: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number) => [number, number];
    readonly wasmlinux_drainGpuCheckpointBoundary: (a: number) => [number, number, number];
    readonly wasmlinux_enableGpuCommandTrace: (a: number) => [number, number];
    readonly wasmlinux_exactGpuSessionEpoch: (a: number) => [number, number, number, number];
    readonly wasmlinux_exactGpuSessionState: (a: number) => [number, number, number];
    readonly wasmlinux_exactGpuSessionTopology: (a: number) => [number, number, number, number];
    readonly wasmlinux_exactGpuSessionWitness: (a: number) => [number, number, number];
    readonly wasmlinux_gatherInput: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number, o: number, p: number, q: number) => [number, number, number];
    readonly wasmlinux_gatherLayeredInput: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number, o: number, p: number, q: number, r: number, s: number) => [number, number, number];
    readonly wasmlinux_gpuCommandTrace: (a: number) => [number, number, number, number];
    readonly wasmlinux_invalidateVirgl: (a: number) => [number, number];
    readonly wasmlinux_loadAcceleratedSnapshotBlob: (a: number, b: number, c: number, d: number, e: number) => [number, number, number];
    readonly wasmlinux_newExactGpuSession: (a: number, b: number, c: number, d: number, e: number, f: number, g: any, h: number) => [number, number, number];
    readonly wasmlinux_newUnrecordedGpuSession: (a: number, b: number, c: number, d: number, e: number, f: number, g: any) => [number, number, number];
    readonly wasmlinux_saveAcceleratedSnapshot: (a: number, b: number, c: number) => [number, number, number];
    readonly wasmlinux_scatterLayeredOutput: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number, o: number, p: number, q: number, r: number, s: number, t: number, u: number) => [number, number];
    readonly wasmlinux_scatterOutput: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number, o: number, p: number, q: number, r: number, s: number) => [number, number];
    readonly wasmlinux_seedExactGpuRam: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly wasmlinux_takeExactGpuBatch: (a: number) => [number, number, number];
    readonly wasmmachine_takeNetworkDeliveries: (a: number) => [number, number, number];
    readonly wasm_bindgen__convert__closures_____invoke__h53288473eff8cf56: (a: number, b: number, c: any) => [number, number];
    readonly wasm_bindgen__convert__closures_____invoke__h0b706747458e1fca: (a: number, b: number, c: any, d: any) => void;
    readonly wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714: (a: number, b: number, c: any) => void;
    readonly wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714_2: (a: number, b: number, c: any) => void;
    readonly wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714_3: (a: number, b: number, c: any) => void;
    readonly wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714_4: (a: number, b: number, c: any) => void;
    readonly wasm_bindgen__convert__closures_____invoke__h4eecf702a8348cd1: (a: number, b: number) => void;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_export: WebAssembly.Table;
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_destroy_closure: (a: number, b: number) => void;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
