/* @ts-self-types="./wasm_vm_wasm.d.ts" */
import { ownedClockOriginBytes } from './snippets/wasm-vm-wasm-0a6604668439f3ad/inline0.js';
import { invokeJitBlock } from './snippets/wasm-vm-wasm-0a6604668439f3ad/inline2.js';
import * as import1 from "./snippets/wasm-vm-wasm-0a6604668439f3ad/inline1.js"
import * as import2 from "./snippets/wasm-vm-wasm-0a6604668439f3ad/inline2.js"


/**
 * Incremental SHA-256 for browser `File.stream()` inputs. The UI hashes in bounded chunks before
 * offering a WVFT upload, avoiding `File.arrayBuffer()` and its whole-file heap spike.
 */
export class FileSha256 {
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        FileSha256Finalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_filesha256_free(ptr, 0);
    }
    /**
     * @returns {string}
     */
    finish() {
        let deferred2_0;
        let deferred2_1;
        try {
            const ret = wasm.filesha256_finish(this.__wbg_ptr);
            var ptr1 = ret[0];
            var len1 = ret[1];
            if (ret[3]) {
                ptr1 = 0; len1 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred2_0 = ptr1;
            deferred2_1 = len1;
            return getStringFromWasm0(ptr1, len1);
        } finally {
            wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
        }
    }
    constructor() {
        const ret = wasm.filesha256_new();
        this.__wbg_ptr = ret;
        FileSha256Finalization.register(this, this.__wbg_ptr, this);
        return this;
    }
    /**
     * @param {Uint8Array} bytes
     */
    update(bytes) {
        const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.filesha256_update(this.__wbg_ptr, ptr0, len0);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
}
if (Symbol.dispose) FileSha256.prototype[Symbol.dispose] = FileSha256.prototype.free;

export class SessionDeviceLease {
    static __wrap(ptr) {
        const obj = Object.create(SessionDeviceLease.prototype);
        obj.__wbg_ptr = ptr;
        SessionDeviceLeaseFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        SessionDeviceLeaseFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_sessiondevicelease_free(ptr, 0);
    }
}
if (Symbol.dispose) SessionDeviceLease.prototype[Symbol.dispose] = SessionDeviceLease.prototype.free;

export class SessionNetworkLease {
    static __wrap(ptr) {
        const obj = Object.create(SessionNetworkLease.prototype);
        obj.__wbg_ptr = ptr;
        SessionNetworkLeaseFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        SessionNetworkLeaseFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_sessionnetworklease_free(ptr, 0);
    }
}
if (Symbol.dispose) SessionNetworkLease.prototype[Symbol.dispose] = SessionNetworkLease.prototype.free;

/**
 * Bounded, fixed real RV64 workload used by the public time/entropy check. This proof board
 * cannot load a Linux session, acquire network/media adapters, or execute past its declared end.
 */
export class SessionSourceProbe {
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        SessionSourceProbeFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_sessionsourceprobe_free(ptr, 0);
    }
    /**
     * @param {any} code
     * @param {string} transition
     * @param {string} sequence
     * @param {any} ordinal
     * @param {string} retired
     */
    applyRecordedLifecycle(code, transition, sequence, ordinal, retired) {
        const ptr0 = passStringToWasm0(transition, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(retired, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.sessionsourceprobe_applyRecordedLifecycle(this.__wbg_ptr, code, ptr0, len0, ptr1, len1, ordinal, ptr2, len2);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {any} code
     */
    control(code) {
        const ret = wasm.sessionsourceprobe_control(this.__wbg_ptr, code);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    finishReplay() {
        const ret = wasm.sessionsourceprobe_finishReplay(this.__wbg_ptr);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @returns {Uint8Array}
     */
    frame() {
        const ret = wasm.sessionsourceprobe_frame(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @returns {Uint8Array}
     */
    guestBytes() {
        const ret = wasm.sessionsourceprobe_guestBytes(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {any}
     */
    hostReads() {
        const ret = wasm.sessionsourceprobe_hostReads(this.__wbg_ptr);
        return ret;
    }
    /**
     * @param {any} divider
     * @param {Uint8Array | null | undefined} tape
     * @param {any} host_mode
     */
    constructor(divider, tape, host_mode) {
        const ret = wasm.sessionsourceprobe_new(divider, isLikeNone(tape) ? 0 : addToExternrefTable0(tape), host_mode);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        this.__wbg_ptr = ret[0];
        SessionSourceProbeFinalization.register(this, this.__wbg_ptr, this);
        return this;
    }
    /**
     * @returns {Uint8Array}
     */
    observationTape() {
        const ret = wasm.sessionsourceprobe_observationTape(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @returns {any}
     */
    policy() {
        const ret = wasm.sessionsourceprobe_policy(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {any}
     */
    position() {
        const ret = wasm.sessionsourceprobe_position(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {string} target
     * @param {any} quantum
     * @returns {any}
     */
    runUntil(target, quantum) {
        const ptr0 = passStringToWasm0(target, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.sessionsourceprobe_runUntil(this.__wbg_ptr, ptr0, len0, quantum);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @returns {any}
     */
    takeDeliveries() {
        const ret = wasm.sessionsourceprobe_takeDeliveries(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @returns {string}
     */
    traceText() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.sessionsourceprobe_traceText(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
}
if (Symbol.dispose) SessionSourceProbe.prototype[Symbol.dispose] = SessionSourceProbe.prototype.free;

/**
 * A single owned Wasm allocation filled by bounded decompressor chunks. It exposes no raw
 * pointer or full-size JS export; ownership is consumed exactly once at restore.
 */
export class SnapshotBuffer {
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        SnapshotBufferFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_snapshotbuffer_free(ptr, 0);
    }
    /**
     * Uint8Array is a JS handle, not Vec<u8>: copy directly into the one staging allocation.
     * @param {Uint8Array} chunk
     */
    append(chunk) {
        const ret = wasm.snapshotbuffer_append(this.__wbg_ptr, chunk);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @returns {number}
     */
    byteLength() {
        const ret = wasm.snapshotbuffer_byteLength(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @param {number} expected
     */
    constructor(expected) {
        const ret = wasm.snapshotbuffer_new(expected);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        this.__wbg_ptr = ret[0];
        SnapshotBufferFinalization.register(this, this.__wbg_ptr, this);
        return this;
    }
    /**
     * @returns {string}
     */
    sha256() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.snapshotbuffer_sha256(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
}
if (Symbol.dispose) SnapshotBuffer.prototype[Symbol.dispose] = SnapshotBuffer.prototype.free;

export class WasmGpuTransport {
    static __wrap(ptr) {
        const obj = Object.create(WasmGpuTransport.prototype);
        obj.__wbg_ptr = ptr;
        WasmGpuTransportFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        WasmGpuTransportFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_wasmgputransport_free(ptr, 0);
    }
    /**
     * Does not borrow Machine: a sink may complete synchronously during dispatch.
     * @param {string} epoch
     * @param {string} sequence
     * @param {string} exchange_sequence
     * @param {number} outcome_code
     * @param {boolean} gpu_complete
     * @param {number} applied_commands
     * @param {number} draws
     */
    complete(epoch, sequence, exchange_sequence, outcome_code, gpu_complete, applied_commands, draws) {
        const ptr0 = passStringToWasm0(epoch, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(exchange_sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.wasmgputransport_complete(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2, outcome_code, gpu_complete, applied_commands, draws);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Exact identities and row arithmetic are validated by core before RAM access.
     * @param {string} epoch
     * @param {string} sequence
     * @param {string} exchange_sequence
     * @param {number} resource_id
     * @param {string} resource_generation
     * @param {string} backing_generation
     * @param {string} offset
     * @param {number} row_bytes
     * @param {number} row_stride
     * @param {number} row_count
     * @returns {any}
     */
    gatherInput(epoch, sequence, exchange_sequence, resource_id, resource_generation, backing_generation, offset, row_bytes, row_stride, row_count) {
        const ptr0 = passStringToWasm0(epoch, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(exchange_sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ptr3 = passStringToWasm0(resource_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len3 = WASM_VECTOR_LEN;
        const ptr4 = passStringToWasm0(backing_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len4 = WASM_VECTOR_LEN;
        const ptr5 = passStringToWasm0(offset, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len5 = WASM_VECTOR_LEN;
        const ret = wasm.wasmgputransport_gatherInput(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2, resource_id, ptr3, len3, ptr4, len4, ptr5, len5, row_bytes, row_stride, row_count);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {string} epoch
     * @param {string} sequence
     * @param {string} exchange_sequence
     * @param {number} resource_id
     * @param {string} resource_generation
     * @param {string} backing_generation
     * @param {string} offset
     * @param {number} row_bytes
     * @param {number} row_stride
     * @param {number} row_count
     * @param {number} layer_stride
     * @param {number} layer_count
     * @returns {any}
     */
    gatherLayeredInput(epoch, sequence, exchange_sequence, resource_id, resource_generation, backing_generation, offset, row_bytes, row_stride, row_count, layer_stride, layer_count) {
        const ptr0 = passStringToWasm0(epoch, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(exchange_sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ptr3 = passStringToWasm0(resource_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len3 = WASM_VECTOR_LEN;
        const ptr4 = passStringToWasm0(backing_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len4 = WASM_VECTOR_LEN;
        const ptr5 = passStringToWasm0(offset, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len5 = WASM_VECTOR_LEN;
        const ret = wasm.wasmgputransport_gatherLayeredInput(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2, resource_id, ptr3, len3, ptr4, len4, ptr5, len5, row_bytes, row_stride, row_count, layer_stride, layer_count);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {string} epoch
     * @param {string} sequence
     * @param {string} exchange_sequence
     * @param {number} resource_id
     * @param {string} resource_generation
     * @param {string} backing_generation
     * @param {string} offset
     * @param {number} row_bytes
     * @param {number} row_stride
     * @param {number} row_count
     * @param {number} layer_stride
     * @param {number} layer_count
     * @param {Uint8Array} bytes
     * @returns {any}
     */
    scatterLayeredOutput(epoch, sequence, exchange_sequence, resource_id, resource_generation, backing_generation, offset, row_bytes, row_stride, row_count, layer_stride, layer_count, bytes) {
        const ptr0 = passStringToWasm0(epoch, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(exchange_sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ptr3 = passStringToWasm0(resource_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len3 = WASM_VECTOR_LEN;
        const ptr4 = passStringToWasm0(backing_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len4 = WASM_VECTOR_LEN;
        const ptr5 = passStringToWasm0(offset, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len5 = WASM_VECTOR_LEN;
        const ptr6 = passArray8ToWasm0(bytes, wasm.__wbindgen_malloc);
        const len6 = WASM_VECTOR_LEN;
        const ret = wasm.wasmgputransport_scatterLayeredOutput(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2, resource_id, ptr3, len3, ptr4, len4, ptr5, len5, row_bytes, row_stride, row_count, layer_stride, layer_count, ptr6, len6);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {string} epoch
     * @param {string} sequence
     * @param {string} exchange_sequence
     * @param {number} resource_id
     * @param {string} resource_generation
     * @param {string} backing_generation
     * @param {string} offset
     * @param {number} row_bytes
     * @param {number} row_stride
     * @param {number} row_count
     * @param {Uint8Array} bytes
     * @returns {any}
     */
    scatterOutput(epoch, sequence, exchange_sequence, resource_id, resource_generation, backing_generation, offset, row_bytes, row_stride, row_count, bytes) {
        const ptr0 = passStringToWasm0(epoch, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(exchange_sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ptr3 = passStringToWasm0(resource_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len3 = WASM_VECTOR_LEN;
        const ptr4 = passStringToWasm0(backing_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len4 = WASM_VECTOR_LEN;
        const ptr5 = passStringToWasm0(offset, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len5 = WASM_VECTOR_LEN;
        const ptr6 = passArray8ToWasm0(bytes, wasm.__wbindgen_malloc);
        const len6 = WASM_VECTOR_LEN;
        const ret = wasm.wasmgputransport_scatterOutput(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2, resource_id, ptr3, len3, ptr4, len4, ptr5, len5, row_bytes, row_stride, row_count, ptr6, len6);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
}
if (Symbol.dispose) WasmGpuTransport.prototype[Symbol.dispose] = WasmGpuTransport.prototype.free;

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
    static __wrap(ptr) {
        const obj = Object.create(WasmLinux.prototype);
        obj.__wbg_ptr = ptr;
        WasmLinuxFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        WasmLinuxFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_wasmlinux_free(ptr, 0);
    }
    /**
     * Advance the overlay commit generation and return the new value. A stored snapshot taken before
     * the advance now fails the coherence guard (`"stale"`) — this is how a durable overlay commit
     * invalidates a now-inconsistent CPU/RAM snapshot.
     * @returns {number}
     */
    advanceOverlayGeneration() {
        const ret = wasm.wasmlinux_advanceOverlayGeneration(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0];
    }
    /**
     * Trusted replay adapter seam. Every supplied key and outcome is checked; ordinary input
     * methods cannot reach it. T14 will own authenticated cursor admission and execution.
     * @param {any} channel
     * @param {string} transition
     * @param {string} sequence
     * @param {any} ordinal
     * @param {string} retired
     * @param {Uint8Array} bytes
     * @param {Array<any>} expected
     */
    applyRecordedInput(channel, transition, sequence, ordinal, retired, bytes, expected) {
        const ptr0 = passStringToWasm0(transition, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(retired, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_applyRecordedInput(this.__wbg_ptr, channel, ptr0, len0, ptr1, len1, ordinal, ptr2, len2, bytes, expected);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {Uint8Array} bytes
     * @returns {number}
     */
    applySoftwareRamDeltaChunk(bytes) {
        const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_applySoftwareRamDeltaChunk(this.__wbg_ptr, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] >>> 0;
    }
    /**
     * E5-T21d: attach the page-owned microphone ring as the guest's capture source. The ring is
     * allocated before boot but contains no host media handle; permission remains lazy until the
     * guest emits its first successful capture PCM_START edge.
     * @param {SharedArrayBuffer} shared_buffer
     * @param {number} capacity_frames
     * @param {number} sample_rate_hz
     */
    attachAudioCapture(shared_buffer, capacity_frames, sample_rate_hz) {
        const ret = wasm.wasmlinux_attachAudioCapture(this.__wbg_ptr, shared_buffer, capacity_frames, sample_rate_hz);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E5-T20e: connect this assembled guest to the page-owned AudioWorklet ring and render clock.
     * The buffers are validated against the T20a header before ownership crosses into the core;
     * an invalid or missing sound device is a hard boot-configuration error rather than silent
     * playback loss.
     * @param {SharedArrayBuffer} shared_buffer
     * @param {SharedArrayBuffer} clock_buffer
     * @param {number} capacity_frames
     * @param {number} sample_rate_hz
     */
    attachAudioOutput(shared_buffer, clock_buffer, capacity_frames, sample_rate_hz) {
        const ret = wasm.wasmlinux_attachAudioOutput(this.__wbg_ptr, shared_buffer, clock_buffer, capacity_frames, sample_rate_hz);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E5-T06d: attach the page-owned presentation callback after the machine has been assembled.
     * The callback receives `{ scanout, rect, resourceWidth, resourceHeight, pixels }`, where
     * `pixels` is a temporary `Uint32Array` view over wasm memory. The browser sink must copy it
     * synchronously before returning so context-loss replay owns its latest frame.
     * @param {Function} callback
     * @returns {boolean}
     */
    attachDisplay(callback) {
        const ret = wasm.wasmlinux_attachDisplay(this.__wbg_ptr, callback);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * @param {Uint32Array} host_words
     * @param {Uint32Array} format_roles
     * @param {string} renderer
     * @param {Function} callback
     */
    attachVirgl(host_words, format_roles, renderer, callback) {
        const ptr0 = passArray32ToWasm0(host_words, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passArray32ToWasm0(format_roles, wasm.__wbindgen_malloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(renderer, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_attachVirgl(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2, callback);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E5-T21d: report whether this guest owns the page-provided capture ring.
     * @returns {boolean}
     */
    audioCaptureReady() {
        const ret = wasm.wasmlinux_audioCaptureReady(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * E5-T20e: report whether this guest owns the page-provided ring sink. Kept separate from
     * `AudioWorkletSink.stats()` so a browser proof can distinguish an attached guest bridge from
     * a standalone synthetic ring producer.
     * @returns {boolean}
     */
    audioOutputReady() {
        const ret = wasm.wasmlinux_audioOutputReady(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * @param {Uint8Array} native
     * @param {any} queues
     * @param {Uint8Array | null} [renderer_digest]
     */
    beginExactBranch(native, queues, renderer_digest) {
        const ret = wasm.wasmlinux_beginExactBranch(this.__wbg_ptr, native, queues, isLikeNone(renderer_digest) ? 0 : addToExternrefTable0(renderer_digest));
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {Uint8Array} initial_resume
     * @param {Array<any>} events
     * @param {Array<any>} witnesses
     * @param {any} end
     * @param {any | null} [initial_queues]
     * @param {any | null} [gpu_options]
     */
    beginExactReplay(initial_resume, events, witnesses, end, initial_queues, gpu_options) {
        const ret = wasm.wasmlinux_beginExactReplay(this.__wbg_ptr, initial_resume, events, witnesses, end, isLikeNone(initial_queues) ? 0 : addToExternrefTable0(initial_queues), isLikeNone(gpu_options) ? 0 : addToExternrefTable0(gpu_options));
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {number} slot
     * @param {string} name
     * @param {number} total
     * @param {string} sha256_hex
     * @returns {number}
     */
    beginFileUpload(slot, name, total, sha256_hex) {
        const ptr0 = passStringToWasm0(name, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(sha256_hex, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_beginFileUpload(this.__wbg_ptr, slot, ptr0, len0, total, ptr1, len1);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] >>> 0;
    }
    /**
     * E3-T03 dev-mode recorder: the ordered first-touch chunk-access list of this boot as a JSON
     * array — write it to `boot-profile.json` next to the manifest to enable boot-profile prefetch.
     * Empty `[]` for a non-chunked boot.
     * @returns {string}
     */
    bootProfile() {
        let deferred2_0;
        let deferred2_1;
        try {
            const ret = wasm.wasmlinux_bootProfile(this.__wbg_ptr);
            var ptr1 = ret[0];
            var len1 = ret[1];
            if (ret[3]) {
                ptr1 = 0; len1 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred2_0 = ptr1;
            deferred2_1 = len1;
            return getStringFromWasm0(ptr1, len1);
        } finally {
            wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
        }
    }
    /**
     * @returns {boolean}
     */
    canContinueExactBranch() {
        const ret = wasm.wasmlinux_canContinueExactBranch(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * @param {number} id
     */
    cancelFileDownload(id) {
        const ret = wasm.wasmlinux_cancelFileDownload(this.__wbg_ptr, id);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {number} stream
     */
    cancelFileUpload(stream) {
        const ret = wasm.wasmlinux_cancelFileUpload(this.__wbg_ptr, stream);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @returns {any}
     */
    cancelOwnedLocalHttp() {
        const ret = wasm.wasmlinux_cancelOwnedLocalHttp(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Own a bounded disk delta after draining original disk work, without retiring instructions.
     * The owner must keep execution paused and join this Promise before releasing storage. Each
     * pass resolves actual pending fetch/durability work before retrying native quiescence.
     * The exact u64 generation is encoded without crossing the legacy f64 generation API.
     * @returns {Promise<Uint8Array>}
     */
    captureDiskDelta() {
        const ret = wasm.wasmlinux_captureDiskDelta(this.__wbg_ptr);
        return ret;
    }
    /**
     * Synchronous owned copy of the selected replay. Callers never receive its mutable VM.
     * @param {Uint8Array | null} [renderer_digest]
     * @returns {any}
     */
    captureExactBranch(renderer_digest) {
        const ret = wasm.wasmlinux_captureExactBranch(this.__wbg_ptr, isLikeNone(renderer_digest) ? 0 : addToExternrefTable0(renderer_digest));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Freeze RAM pages, CPU/devices and the genuine pending result frontier together.
     * The caller owns the paused guest until finishSoftwareRamEpoch acknowledges publication.
     * @param {Uint8Array} renderer_digest
     * @param {boolean} full
     * @returns {any}
     */
    captureExactGpuKeyframe(renderer_digest, full) {
        const ptr0 = passArray8ToWasm0(renderer_digest, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_captureExactGpuKeyframe(this.__wbg_ptr, ptr0, len0, full);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Exact COW bytes from the same ephemeral disk backend used by the guest.
     * Persistent and secondary-drive shapes explicitly remain outside this factory profile.
     * @returns {Uint8Array}
     */
    captureGpuDiskDelta() {
        const ret = wasm.wasmlinux_captureGpuDiskDelta(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Native witness only, deliberately not an admitted full provider checkpoint.
     * @returns {any}
     */
    captureInputWitness() {
        const ret = wasm.wasmlinux_captureInputWitness(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Begin a full keyframe and freeze the dirty set until its store publication resolves.
     * @param {Uint8Array} context_bytes
     * @returns {Promise<Uint8Array>}
     */
    captureSoftwareBaseKeyframe(context_bytes) {
        const ptr0 = passArray8ToWasm0(context_bytes, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_captureSoftwareBaseKeyframe(this.__wbg_ptr, ptr0, len0);
        return ret;
    }
    /**
     * The loader fences all host mutations and execution until this bounded Promise settles.
     * Pending block fetches/durability drain without CPU execution; final serialization has no
     * await, callback or borrow release between architectural state, COW map and UART queues.
     * @param {Uint8Array} context_bytes
     * @returns {Promise<Uint8Array>}
     */
    captureSoftwareCheckpoint(context_bytes) {
        const ptr0 = passArray8ToWasm0(context_bytes, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_captureSoftwareCheckpoint(this.__wbg_ptr, ptr0, len0);
        return ret;
    }
    /**
     * Capture CPU/devices/disk/host queues while RAM is represented by separately streamed
     * dirty-page objects. The caller must hold the guest paused until it acknowledges the epoch.
     * @param {Uint8Array} context_bytes
     * @returns {Promise<Uint8Array>}
     */
    captureSoftwareDeltaKeyframe(context_bytes) {
        const ptr0 = passArray8ToWasm0(context_bytes, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_captureSoftwareDeltaKeyframe(this.__wbg_ptr, ptr0, len0);
        return ret;
    }
    /**
     * E3-T10 (critic BUG-4): close the IndexedDB connection so a `deleteDatabase` (reset-disk)
     * can proceed instead of blocking on our open handle. Call before wiping; the machine must
     * not persist afterward. No-op off the persistent path.
     */
    closeStorage() {
        const ret = wasm.wasmlinux_closeStorage(this.__wbg_ptr);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * This deliberately borrows only the independent mailbox. It can be called
     * synchronously by begin_job while Machine/GpuState are already borrowed.
     * @param {string} epoch
     * @param {string} sequence
     * @param {string} exchange_sequence
     * @param {number} outcome_code
     * @param {boolean} gpu_complete
     * @param {number} applied_commands
     * @param {number} draws
     */
    complete(epoch, sequence, exchange_sequence, outcome_code, gpu_complete, applied_commands, draws) {
        const ptr0 = passStringToWasm0(epoch, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(exchange_sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_complete(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2, outcome_code, gpu_complete, applied_commands, draws);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E5-T26e: acknowledge a fresh application HELLO from the host T23d Channel. The console
     * transport must already be open; a true result is the only value accepted by the browser
     * restore bridge before it asks the core to publish a desktop snapshot.
     * @returns {boolean}
     */
    confirmAgentHello() {
        const ret = wasm.wasmlinux_confirmAgentHello(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * Append exactly one bounded window to the same private VM. The supplied predecessor and
     * expected host queues are owned copies of the authenticated prior endpoint. Every mismatch
     * poisons this candidate before the next tape or guest work is admitted.
     * @param {string} predecessor
     * @param {Array<any>} events
     * @param {Array<any>} witnesses
     * @param {any} end
     * @param {any} expected_queues
     * @param {any | null} [gpu_options]
     */
    continueExactReplay(predecessor, events, witnesses, end, expected_queues, gpu_options) {
        const ptr0 = passStringToWasm0(predecessor, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_continueExactReplay(this.__wbg_ptr, ptr0, len0, events, witnesses, end, expected_queues, isLikeNone(gpu_options) ? 0 : addToExternrefTable0(gpu_options));
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {number} id
     * @returns {boolean}
     */
    dismissFileDownload(id) {
        const ret = wasm.wasmlinux_dismissFileDownload(this.__wbg_ptr, id);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * @param {number} stream
     * @returns {boolean}
     */
    dismissFileUpload(stream) {
        const ret = wasm.wasmlinux_dismissFileUpload(this.__wbg_ptr, stream);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * E5-T06d: report whether a page presentation callback owns the assembled GPU sink.
     * @returns {boolean}
     */
    displayReady() {
        const ret = wasm.wasmlinux_displayReady(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * Inspect actual GPU state. Advertised dimensions and bound resource dimensions are
     * deliberately separate: only guest SET_SCANOUT can change the latter. EDID is a copy.
     * @returns {any}
     */
    displayStats() {
        const ret = wasm.wasmlinux_displayStats(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Drain original queued GPU work while paused, without executing another guest instruction.
     * @returns {boolean}
     */
    drainGpuCheckpointBoundary() {
        const ret = wasm.wasmlinux_drainGpuCheckpointBoundary(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    enableGpuCommandTrace() {
        const ret = wasm.wasmlinux_enableGpuCommandTrace(this.__wbg_ptr);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E4-T29 Phase 2 (browser Linux path): attach the in-wasm JIT executor to THIS Linux guest and
     * arm tier-up. The accelerated interpreter remains the fallback for cold/untranslatable blocks;
     * the caller gates this on `crossOriginIsolated`.
     * @param {number} threshold
     */
    enableJit(threshold) {
        const ret = wasm.wasmlinux_enableJit(this.__wbg_ptr, threshold);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E4-T38: enable the Linux browser JIT under one explicit residency policy. See
     * [`WasmMachine::enable_jit_with_policy`] for the policy labels and cap semantics.
     * @param {number} threshold
     * @param {string} residency_policy
     */
    enableJitWithPolicy(threshold, residency_policy) {
        const ptr0 = passStringToWasm0(residency_policy, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_enableJitWithPolicy(this.__wbg_ptr, threshold, ptr0, len0);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E4-T40c4: run the turbo loop's compiled tier (page units) on THIS Linux guest, compiling a
     * physical code page after `threshold` block entries into it. Guest-visible results are
     * identical with and without it.
     * @param {number} threshold
     */
    enablePageUnits(threshold) {
        const ret = wasm.wasmlinux_enablePageUnits(this.__wbg_ptr, threshold);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @returns {boolean}
     */
    exactBranchNetworkOffline() {
        const ret = wasm.wasmlinux_exactBranchNetworkOffline(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * @param {SessionDeviceLease} lease
     * @param {any} status
     * @param {any} frames
     * @param {Uint8Array} bytes
     */
    exactCompleteDeviceRequest(lease, status, frames, bytes) {
        _assertClass(lease, SessionDeviceLease);
        const ret = wasm.wasmlinux_exactCompleteDeviceRequest(this.__wbg_ptr, lease.__wbg_ptr, status, frames, bytes);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {SessionNetworkLease} lease
     * @param {Uint8Array} input
     */
    exactCompleteNetworkEvent(lease, input) {
        _assertClass(lease, SessionNetworkLease);
        const ret = wasm.wasmlinux_exactCompleteNetworkEvent(this.__wbg_ptr, lease.__wbg_ptr, input);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @returns {any}
     */
    exactDeviceRequests() {
        const ret = wasm.wasmlinux_exactDeviceRequests(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @returns {string}
     */
    exactGpuSessionEpoch() {
        let deferred2_0;
        let deferred2_1;
        try {
            const ret = wasm.wasmlinux_exactGpuSessionEpoch(this.__wbg_ptr);
            var ptr1 = ret[0];
            var len1 = ret[1];
            if (ret[3]) {
                ptr1 = 0; len1 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred2_0 = ptr1;
            deferred2_1 = len1;
            return getStringFromWasm0(ptr1, len1);
        } finally {
            wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
        }
    }
    /**
     * @returns {Uint8Array}
     */
    exactGpuSessionState() {
        const ret = wasm.wasmlinux_exactGpuSessionState(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @returns {string}
     */
    exactGpuSessionTopology() {
        let deferred2_0;
        let deferred2_1;
        try {
            const ret = wasm.wasmlinux_exactGpuSessionTopology(this.__wbg_ptr);
            var ptr1 = ret[0];
            var len1 = ret[1];
            if (ret[3]) {
                ptr1 = 0; len1 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred2_0 = ptr1;
            deferred2_1 = len1;
            return getStringFromWasm0(ptr1, len1);
        } finally {
            wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
        }
    }
    /**
     * @returns {any}
     */
    exactGpuSessionWitness() {
        const ret = wasm.wasmlinux_exactGpuSessionWitness(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {string} id
     * @returns {SessionDeviceLease}
     */
    exactLeaseDeviceRequest(id) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_exactLeaseDeviceRequest(this.__wbg_ptr, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return SessionDeviceLease.__wrap(ret[0]);
    }
    /**
     * @param {string} id
     * @returns {SessionNetworkLease}
     */
    exactLeaseNetworkRequest(id) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_exactLeaseNetworkRequest(this.__wbg_ptr, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return SessionNetworkLease.__wrap(ret[0]);
    }
    /**
     * @returns {any}
     */
    exactNetworkRequests() {
        const ret = wasm.wasmlinux_exactNetworkRequests(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Return the complete native/host predecessor after a bounded replay window. The receipt
     * is observational; continuation recomputes it from the still-private candidate.
     * @returns {string}
     */
    exactReplayFrontier() {
        let deferred2_0;
        let deferred2_1;
        try {
            const ret = wasm.wasmlinux_exactReplayFrontier(this.__wbg_ptr);
            var ptr1 = ret[0];
            var len1 = ret[1];
            if (ret[3]) {
                ptr1 = 0; len1 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred2_0 = ptr1;
            deferred2_1 = len1;
            return getStringFromWasm0(ptr1, len1);
        } finally {
            wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
        }
    }
    /**
     * @returns {any}
     */
    exactSessionHostQueues() {
        const ret = wasm.wasmlinux_exactSessionHostQueues(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {boolean} include_resume
     * @returns {any}
     */
    exactSessionWitness(include_resume) {
        const ret = wasm.wasmlinux_exactSessionWitness(this.__wbg_ptr, include_resume);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * E3-T02: fetch (and hash-verify) every chunk the device is parked on, populating the store so
     * the next `runChunk` completes the parked reads. Resolves to the number of chunks newly made
     * resident. No-op (0) for a non-chunked boot. Must not run concurrently with `runChunk` (both
     * borrow the machine); the JS driver alternates them.
     * @returns {Promise<number>}
     */
    fetchPending() {
        const ret = wasm.wasmlinux_fetchPending(this.__wbg_ptr);
        return ret;
    }
    /**
     * E3-T02/T03 instrumentation: `{ fetches, bytes, error, cache }` — chunk fetches + bytes
     * transferred (pass-4 acceptance), the first fetch error (or null), and the E3-T03 cache metrics
     * `{ hits, misses, evictions, residentBytes, budgetBytes }`. A non-chunked boot reports zeros.
     * @returns {any}
     */
    fetchStats() {
        const ret = wasm.wasmlinux_fetchStats(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {number} slot
     * @returns {boolean}
     */
    fileTransferReady(slot) {
        const ret = wasm.wasmlinux_fileTransferReady(this.__wbg_ptr, slot);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * @returns {string}
     */
    fileTransferStatus() {
        let deferred2_0;
        let deferred2_1;
        try {
            const ret = wasm.wasmlinux_fileTransferStatus(this.__wbg_ptr);
            var ptr1 = ret[0];
            var len1 = ret[1];
            if (ret[3]) {
                ptr1 = 0; len1 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred2_0 = ptr1;
            deferred2_1 = len1;
            return getStringFromWasm0(ptr1, len1);
        } finally {
            wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
        }
    }
    /**
     * @param {number} id
     * @param {boolean} success
     */
    finishFileDownload(id, success) {
        const ret = wasm.wasmlinux_finishFileDownload(this.__wbg_ptr, id, success);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {boolean} committed
     */
    finishSoftwareRamEpoch(committed) {
        const ret = wasm.wasmlinux_finishSoftwareRamEpoch(this.__wbg_ptr, committed);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Exact identities and row arithmetic are validated by core before RAM access.
     * @param {string} epoch
     * @param {string} sequence
     * @param {string} exchange_sequence
     * @param {number} resource_id
     * @param {string} resource_generation
     * @param {string} backing_generation
     * @param {string} offset
     * @param {number} row_bytes
     * @param {number} row_stride
     * @param {number} row_count
     * @returns {Uint8Array}
     */
    gatherInput(epoch, sequence, exchange_sequence, resource_id, resource_generation, backing_generation, offset, row_bytes, row_stride, row_count) {
        const ptr0 = passStringToWasm0(epoch, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(exchange_sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ptr3 = passStringToWasm0(resource_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len3 = WASM_VECTOR_LEN;
        const ptr4 = passStringToWasm0(backing_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len4 = WASM_VECTOR_LEN;
        const ptr5 = passStringToWasm0(offset, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len5 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_gatherInput(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2, resource_id, ptr3, len3, ptr4, len4, ptr5, len5, row_bytes, row_stride, row_count);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {string} epoch
     * @param {string} sequence
     * @param {string} exchange_sequence
     * @param {number} resource_id
     * @param {string} resource_generation
     * @param {string} backing_generation
     * @param {string} offset
     * @param {number} row_bytes
     * @param {number} row_stride
     * @param {number} row_count
     * @param {number} layer_stride
     * @param {number} layer_count
     * @returns {Uint8Array}
     */
    gatherLayeredInput(epoch, sequence, exchange_sequence, resource_id, resource_generation, backing_generation, offset, row_bytes, row_stride, row_count, layer_stride, layer_count) {
        const ptr0 = passStringToWasm0(epoch, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(exchange_sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ptr3 = passStringToWasm0(resource_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len3 = WASM_VECTOR_LEN;
        const ptr4 = passStringToWasm0(backing_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len4 = WASM_VECTOR_LEN;
        const ptr5 = passStringToWasm0(offset, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len5 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_gatherLayeredInput(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2, resource_id, ptr3, len3, ptr4, len4, ptr5, len5, row_bytes, row_stride, row_count, layer_stride, layer_count);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * E4-T01: the accumulated profile as a plain JS object — `{ totalNs, sampleCount, walkCount,
     * collisions, regions: [{ pc, samples, pct }], subsystems: [{ name, ns }] }` — mirroring the
     * `getStats` surface the UI already consumes. `pc` is a hex string (a guest PC exceeds 2^53).
     * `top_k` (E4-T40c1) bounds the regions returned (default 10).
     * @param {number | null} [top_k]
     * @returns {any}
     */
    getProfile(top_k) {
        const ret = wasm.wasmlinux_getProfile(this.__wbg_ptr, isLikeNone(top_k) ? Number.MAX_SAFE_INTEGER : (top_k) >>> 0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @returns {string}
     */
    gpuCommandTrace() {
        let deferred2_0;
        let deferred2_1;
        try {
            const ret = wasm.wasmlinux_gpuCommandTrace(this.__wbg_ptr);
            var ptr1 = ret[0];
            var len1 = ret[1];
            if (ret[3]) {
                ptr1 = 0; len1 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred2_0 = ptr1;
            deferred2_1 = len1;
            return getStringFromWasm0(ptr1, len1);
        } finally {
            wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
        }
    }
    /**
     * Read-only state: does not sample the clock or consume jump notifications. mtime is a decimal
     * string so worker structured cloning cannot round a guest u64 through JavaScript Number.
     * @returns {any}
     */
    guestClockState() {
        const ret = wasm.wasmlinux_guestClockState(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * E3-T10: whether the overlay has unpersisted (dirty) blocks. In persistent writer mode these
     * belong to a virtio WRITE that has not been acknowledged; the quota dialog uses this to say
     * Retry may still complete it, while Continue returns IOERR.
     * @returns {boolean}
     */
    hasUnpersisted() {
        const ret = wasm.wasmlinux_hasUnpersisted(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * Persist an externally supplied snapshot blob (AC3 import) into the snapshot store for THIS boot's
     * base image. The blob is bound to this base's namespace; a foreign blob imported here still fails
     * the coherence guard on restore. Framing-corrupt input is replaced by a corrupt marker, and a
     * same-size payload mutation is checked against the digest of the previously published snapshot;
     * both paths make the next decision typed `"corrupt"` rather than falsely `"resume"`. The live
     * machine and overlay are not mutated. The write counter keeps lease release behind this full
     * namespace mutation. Error `"not_persistent"` off the persistent path.
     * @param {Uint8Array} blob
     * @returns {Promise<void>}
     */
    importStoredSnapshot(blob) {
        const ptr0 = passArray8ToWasm0(blob, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_importStoredSnapshot(this.__wbg_ptr, ptr0, len0);
        return ret;
    }
    /**
     * Inspect the actual host-side keyboard input queue and its bounded-drop counters.
     * A null result means that this machine was assembled without the virtio-input keyboard.
     * This is diagnostic-only: it does not drain, resize, or otherwise mutate the device.
     * @returns {any}
     */
    inputDeviceStats() {
        const ret = wasm.wasmlinux_inputDeviceStats(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Pause=0, resume=1, stop=2. These controls consume the same ordered before-boundary keys.
     * @param {any} control
     */
    inputLifecycle(control) {
        const ret = wasm.wasmlinux_inputLifecycle(this.__wbg_ptr, control);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @returns {any}
     */
    inputPosition() {
        const ret = wasm.wasmlinux_inputPosition(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    invalidateVirgl() {
        const ret = wasm.wasmlinux_invalidateVirgl(this.__wbg_ptr);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E4-T29: the "JIT actually ran" proof for the browser Linux guest. Returns
     * `{hasExecutor, compiledBlocks, executedBlocks, retiredViaJit}` read straight from the installed
     * executor — `executedBlocks > 0` is the definitive evidence translated code executed (not merely
     * that `enableJit` was called). `hasExecutor:false` means no JIT is attached at all.
     * @returns {any}
     */
    jitStats() {
        const ret = wasm.wasmlinux_jitStats(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Return the latest host-owned LED state reported by the guest keyboard driver. A null
     * result means that this machine was assembled without the virtio-input keyboard capability.
     * @returns {any}
     */
    keyboardLedState() {
        const ret = wasm.wasmlinux_keyboardLedState(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {Uint8Array} blob
     * @param {Uint8Array} renderer_digest
     * @returns {any}
     */
    loadAcceleratedSnapshotBlob(blob, renderer_digest) {
        const ptr0 = passArray8ToWasm0(blob, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passArray8ToWasm0(renderer_digest, wasm.__wbindgen_malloc);
        const len1 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_loadAcceleratedSnapshotBlob(this.__wbg_ptr, ptr0, len0, ptr1, len1);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Restore machine state from a resume blob (all-or-nothing; the coherence header is validated
     * FIRST). A rejected blob is mapped through [`resume::ColdBootReason`] so the JS boundary gets the
     * typed reason (`"missing"`/`"corrupt"`/`"foreign_build"`/`"foreign_image"`/`"stale"`) in the error
     * message rather than a device-internal string. NOT async (pure state application).
     * @param {Uint8Array} blob
     */
    loadSnapshotBlob(blob) {
        const ptr0 = passArray8ToWasm0(blob, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_loadSnapshotBlob(this.__wbg_ptr, ptr0, len0);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    markExactBranchReplayOffline() {
        const ret = wasm.wasmlinux_markExactBranchReplayOffline(this.__wbg_ptr);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Assemble the platform and boot. `initrd` empty = none; `bootargs` empty = the default
     * `console=ttyS0 earlycon=sbi`. `output(bytes: Uint8Array)` receives console output.
     * @param {number} ram_mib
     * @param {Uint8Array} kernel
     * @param {Uint8Array} initrd
     * @param {string} bootargs
     * @param {Function} output
     * @param {boolean} enable_mic
     */
    constructor(ram_mib, kernel, initrd, bootargs, output, enable_mic) {
        const ptr0 = passArray8ToWasm0(kernel, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passArray8ToWasm0(initrd, wasm.__wbindgen_malloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(bootargs, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_new(ram_mib, ptr0, len0, ptr1, len1, ptr2, len2, output, enable_mic);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        this.__wbg_ptr = ret[0];
        WasmLinuxFinalization.register(this, this.__wbg_ptr, this);
        return this;
    }
    /**
     * E3-T02: boot from a CHUNKED image fetched lazily over HTTP. Instead of a full disk `Vec`, take
     * the image `manifest` JSON and the `base_url` its chunks live under (must end in `/`). A guest
     * disk read of an absent chunk parks (deferred virtio-blk completion) until `fetchPending`
     * retrieves and hash-verifies that chunk. No full-image download ever happens.
     * @param {number} ram_mib
     * @param {Uint8Array} kernel
     * @param {string} manifest_json
     * @param {string} base_url
     * @param {number} cache_budget_mib
     * @param {Uint32Array} boot_profile
     * @param {string} bootargs
     * @param {Function} output
     * @param {boolean} enable_mic
     * @returns {WasmLinux}
     */
    static newChunkedDisk(ram_mib, kernel, manifest_json, base_url, cache_budget_mib, boot_profile, bootargs, output, enable_mic) {
        const ptr0 = passArray8ToWasm0(kernel, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(manifest_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(base_url, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ptr3 = passArray32ToWasm0(boot_profile, wasm.__wbindgen_malloc);
        const len3 = WASM_VECTOR_LEN;
        const ptr4 = passStringToWasm0(bootargs, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len4 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_newChunkedDisk(ram_mib, ptr0, len0, ptr1, len1, ptr2, len2, cache_budget_mib, ptr3, len3, ptr4, len4, output, enable_mic);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return WasmLinux.__wrap(ret[0]);
    }
    /**
     * E3-T05: like [`Self::new_chunked_disk`], but the copy-on-write overlay is persisted to
     * IndexedDB — guest writes survive a tab reload. Async: opens the image-namespaced DB (checking
     * its recorded base binding against the manifest — a mismatch/older-version is a typed error, not
     * silent reuse), loads any previously persisted blocks, and boots over them. Call `persistPending`
     * to flush new writes durably (its Promise resolves on the IndexedDB transaction `complete`).
     * @param {number} ram_mib
     * @param {Uint8Array} kernel
     * @param {string} manifest_json
     * @param {string} base_url
     * @param {number} cache_budget_mib
     * @param {Uint32Array} boot_profile
     * @param {string} bootargs
     * @param {boolean} read_only
     * @param {Function} output
     * @param {string | null | undefined} seed_identity
     * @param {boolean} enable_mic
     * @returns {Promise<WasmLinux>}
     */
    static newChunkedDiskPersistent(ram_mib, kernel, manifest_json, base_url, cache_budget_mib, boot_profile, bootargs, read_only, output, seed_identity, enable_mic) {
        const ptr0 = passArray8ToWasm0(kernel, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(manifest_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(base_url, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ptr3 = passArray32ToWasm0(boot_profile, wasm.__wbindgen_malloc);
        const len3 = WASM_VECTOR_LEN;
        const ptr4 = passStringToWasm0(bootargs, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len4 = WASM_VECTOR_LEN;
        var ptr5 = isLikeNone(seed_identity) ? 0 : passStringToWasm0(seed_identity, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        var len5 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_newChunkedDiskPersistent(ram_mib, ptr0, len0, ptr1, len1, ptr2, len2, cache_budget_mib, ptr3, len3, ptr4, len4, read_only, output, ptr5, len5, enable_mic);
        return ret;
    }
    /**
     * Boot from a chunked base image plus a validated, in-memory `WVOD1` copy-on-write seed.
     * The delta is bound to the manifest's base hash and image length, and its generation is
     * stamped into the whole-machine resume coherence header. This constructor never opens or
     * writes IndexedDB; `saveSnapshot` remains the raw in-memory resume surface while the
     * persisted snapshot APIs stay `not_persistent`.
     * @param {number} ram_mib
     * @param {Uint8Array} kernel
     * @param {string} manifest_json
     * @param {string} base_url
     * @param {number} cache_budget_mib
     * @param {Uint32Array} boot_profile
     * @param {string} bootargs
     * @param {Function} output
     * @param {boolean} enable_mic
     * @param {Uint8Array} delta_bytes
     * @returns {WasmLinux}
     */
    static newChunkedDiskSeeded(ram_mib, kernel, manifest_json, base_url, cache_budget_mib, boot_profile, bootargs, output, enable_mic, delta_bytes) {
        const ptr0 = passArray8ToWasm0(kernel, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(manifest_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(base_url, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ptr3 = passArray32ToWasm0(boot_profile, wasm.__wbindgen_malloc);
        const len3 = WASM_VECTOR_LEN;
        const ptr4 = passStringToWasm0(bootargs, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len4 = WASM_VECTOR_LEN;
        const ptr5 = passArray8ToWasm0(delta_bytes, wasm.__wbindgen_malloc);
        const len5 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_newChunkedDiskSeeded(ram_mib, ptr0, len0, ptr1, len1, ptr2, len2, cache_budget_mib, ptr3, len3, ptr4, len4, output, enable_mic, ptr5, len5);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return WasmLinux.__wrap(ret[0]);
    }
    /**
     * E4-T28e: boot the normal lazy Alpine root disk with one additional read-only virtio-blk
     * image. The extra image is passed by value so the fetched overlay becomes one resident Rust
     * buffer; it is never compiled or transformed on the host. The first free slot after browser
     * Linux's net/rng/keyboard/tablet/mouse reservation is used, leaving `/dev/vdb` as the second
     * block device.
     * @param {number} ram_mib
     * @param {Uint8Array} kernel
     * @param {string} manifest_json
     * @param {string} base_url
     * @param {number} cache_budget_mib
     * @param {Uint32Array} boot_profile
     * @param {Uint8Array} extra_disk
     * @param {string} bootargs
     * @param {Function} output
     * @param {boolean} enable_mic
     * @returns {WasmLinux}
     */
    static newChunkedDiskWithExtra(ram_mib, kernel, manifest_json, base_url, cache_budget_mib, boot_profile, extra_disk, bootargs, output, enable_mic) {
        const ptr0 = passArray8ToWasm0(kernel, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(manifest_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(base_url, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ptr3 = passArray32ToWasm0(boot_profile, wasm.__wbindgen_malloc);
        const len3 = WASM_VECTOR_LEN;
        const ptr4 = passArray8ToWasm0(extra_disk, wasm.__wbindgen_malloc);
        const len4 = WASM_VECTOR_LEN;
        const ptr5 = passStringToWasm0(bootargs, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len5 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_newChunkedDiskWithExtra(ram_mib, ptr0, len0, ptr1, len1, ptr2, len2, cache_budget_mib, ptr3, len3, ptr4, len4, ptr5, len5, output, enable_mic);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return WasmLinux.__wrap(ret[0]);
    }
    /**
     * E2-T26 capstone: boot from a virtio-blk DISK image (e.g. the Alpine ext4 rootfs) instead of
     * an initramfs. `disk` is MOVED into an in-memory `BlockBackend` (one wasm-side copy — the T21
     * single-copy discipline; a `&[u8]` + `.to_vec()` would double-allocate 512 MB). Default
     * bootargs mount `/dev/vda` as root.
     * @param {number} ram_mib
     * @param {Uint8Array} kernel
     * @param {Uint8Array} disk
     * @param {string} bootargs
     * @param {Function} output
     * @param {boolean} enable_mic
     * @returns {WasmLinux}
     */
    static newDisk(ram_mib, kernel, disk, bootargs, output, enable_mic) {
        const ptr0 = passArray8ToWasm0(kernel, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passArray8ToWasm0(disk, wasm.__wbindgen_malloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(bootargs, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_newDisk(ram_mib, ptr0, len0, ptr1, len1, ptr2, len2, output, enable_mic);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return WasmLinux.__wrap(ret[0]);
    }
    /**
     * Fresh one-GiB, pure ICount/64 GPU session. Historical paced profiles do not enter here.
     * This uses the production Linux platform assembly, including owned I/O providers.
     * @param {Uint8Array} kernel
     * @param {string} manifest_json
     * @param {string} bootargs
     * @param {Function} output
     * @param {boolean} replay
     * @returns {WasmLinux}
     */
    static newExactGpuSession(kernel, manifest_json, bootargs, output, replay) {
        const ptr0 = passArray8ToWasm0(kernel, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(manifest_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(bootargs, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_newExactGpuSession(ptr0, len0, ptr1, len1, ptr2, len2, output, replay);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return WasmLinux.__wrap(ret[0]);
    }
    /**
     * Pinned 256 MiB RV64 Linux software-session images. It installs owned block, network,
     * agent, RTC and entropy boundaries before boot, and never creates a live transport while
     * replaying. The caller supplies the immutable base chunks to the recording broker.
     * @param {Uint8Array} kernel
     * @param {string} manifest_json
     * @param {string} bootargs
     * @param {Function} output
     * @param {boolean} replay
     * @returns {WasmLinux}
     */
    static newExactSession(kernel, manifest_json, bootargs, output, replay) {
        const ptr0 = passArray8ToWasm0(kernel, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(manifest_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(bootargs, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_newExactSession(ptr0, len0, ptr1, len1, ptr2, len2, output, replay);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return WasmLinux.__wrap(ret[0]);
    }
    /**
     * Same one-GiB pure ICount/64 owned-provider profile without a recorder.
     * @param {Uint8Array} kernel
     * @param {string} manifest_json
     * @param {string} bootargs
     * @param {Function} output
     * @returns {WasmLinux}
     */
    static newUnrecordedGpuSession(kernel, manifest_json, bootargs, output) {
        const ptr0 = passArray8ToWasm0(kernel, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(manifest_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(bootargs, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_newUnrecordedGpuSession(ptr0, len0, ptr1, len1, ptr2, len2, output);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return WasmLinux.__wrap(ret[0]);
    }
    /**
     * Same pinned software profile and owned providers, with all capture disabled.
     * This live control cannot create, restore, export or masquerade as recorded history.
     * @param {Uint8Array} kernel
     * @param {string} manifest_json
     * @param {string} bootargs
     * @param {Function} output
     * @returns {WasmLinux}
     */
    static newUnrecordedSession(kernel, manifest_json, bootargs, output) {
        const ptr0 = passArray8ToWasm0(kernel, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(manifest_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(bootargs, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_newUnrecordedSession(ptr0, len0, ptr1, len1, ptr2, len2, output);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return WasmLinux.__wrap(ret[0]);
    }
    /**
     * @param {number} from_page
     * @returns {any}
     */
    nextSoftwareRamDeltaChunk(from_page) {
        const ret = wasm.wasmlinux_nextSoftwareRamDeltaChunk(this.__wbg_ptr, from_page);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * E3-T21d: the persistent driver calls this right after `persistPending` so a durable IndexedDB
     * flush pause — during which the guest is frozen and cannot ACK or heartbeat an in-flight file
     * transfer — does not accrue against the WVFT idle-timeout budget. No-op when nothing is
     * transferring or off the slirp path.
     */
    noteFileTransferPersist() {
        const ret = wasm.wasmlinux_noteFileTransferPersist(this.__wbg_ptr);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E5-T21d: turn a host capture lifecycle failure into the existing bounded virtio-snd input
     * XRUN event. The event is delivered through the guest's eventq at the next run boundary;
     * PCM rxq buffers continue to complete with zero-filled, clock-paced data.
     * @param {string} event
     * @returns {boolean}
     */
    notifyCaptureEvent(event) {
        const ptr0 = passStringToWasm0(event, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_notifyCaptureEvent(this.__wbg_ptr, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * Opt into only 10.0.2.2:9191/e9/1..10, once for this VM's lifetime.
     * The core refuses replay/offline construction before entering the factory.
     */
    openOwnedLocalHttp() {
        const ret = wasm.wasmlinux_openOwnedLocalHttp(this.__wbg_ptr);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * The current overlay commit generation (the snapshot coherence's third binding). `u64` fits
     * exactly in an `f64` for every realistic generation count.
     * @returns {number}
     */
    overlayGeneration() {
        const ret = wasm.wasmlinux_overlayGeneration(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0];
    }
    /**
     * Independent payload-free tripwire. No replay VM or snapshot owns this value.
     * @returns {string}
     */
    static ownedLocalHttpFactoryEntries() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.wasmlinux_ownedLocalHttpFactoryEntries();
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * Aggregate counters only; no additional frame, request or observation history.
     * @returns {any}
     */
    ownedLocalHttpState() {
        const ret = wasm.wasmlinux_ownedLocalHttpState(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * E4-T40c4: the compiled tier's counters, or `null` while it is off.
     * @returns {any}
     */
    pageUnitStats() {
        const ret = wasm.wasmlinux_pageUnitStats(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * E3-T02: the chunk indices the virtio-blk device is currently parked on (guest reads awaiting a
     * lazy fetch). Empty for a non-chunked boot or when nothing is parked. The JS driver calls this
     * after each `runChunk` and, if non-empty, awaits `fetchPending` before the next `runChunk`.
     * @returns {Uint32Array}
     */
    pendingChunks() {
        const ret = wasm.wasmlinux_pendingChunks(this.__wbg_ptr);
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v1 = getArrayU32FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
        return v1;
    }
    /**
     * @returns {number}
     */
    pendingSoftwareRamPages() {
        const ret = wasm.wasmlinux_pendingSoftwareRamPages(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] >>> 0;
    }
    /**
     * E3-T05: durably flush the overlay's pending writes to IndexedDB. Resolves to the number of
     * blocks persisted; its Promise resolves only after the IndexedDB transaction `complete` event
     * (`durability` per the store), so a caller that awaits it knows the writes survive a reload. A
     * block re-written during the flush is NOT marked persisted (generation guard) and is flushed
     * next call — never lost. No-op (0) for a non-persistent boot. Must not run concurrently with
     * `runChunk` (both borrow the machine); the JS driver alternates them.
     * @returns {Promise<number>}
     */
    persistPending() {
        const ret = wasm.wasmlinux_persistPending(this.__wbg_ptr);
        return ret;
    }
    /**
     * Convenience: take a resume snapshot AND durably persist it to the snapshot IndexedDB store in one
     * call. The `RefCell` borrow is scoped to `save_resume` + reading `snapshot_base`; the store I/O
     * runs after it is dropped, never across the borrow. The write counter keeps a lease release
     * from handing the namespace to another tab until this async operation has committed. No-op
     * error `"not_persistent"` off the persistent path (there is no snapshot store to write to).
     * @returns {Promise<void>}
     */
    persistSnapshot() {
        const ret = wasm.wasmlinux_persistSnapshot(this.__wbg_ptr);
        return ret;
    }
    /**
     * E3-T08/E3-T10 persistence pressure —
     * `{ pendingBlocks, pendingBytes, flushWaiting, writeWaiting }`. The JS pump persists
     * immediately when a guest WRITE or FLUSH is parked awaiting durable commit; pending bytes
     * over the configured threshold remain the generic write-back backpressure signal. Zeros for
     * non-persistent boots.
     * @returns {any}
     */
    persistStats() {
        const ret = wasm.wasmlinux_persistStats(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Install the same owned observation adapter that T14's replay driver installs before its
     * initial full restore. This candidate has no live providers and no admitted replay plan.
     */
    prepareSoftwareKeyframeCandidate() {
        const ret = wasm.wasmlinux_prepareSoftwareKeyframeCandidate(this.__wbg_ptr);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Fixed 64-step work budget. Drain `more` before executing another CPU chunk;
     * `blocked` requires capturing observations or letting the guest consume RX.
     * @returns {any}
     */
    pumpOwnedLocalHttp() {
        const ret = wasm.wasmlinux_pumpOwnedLocalHttp(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {number} stream
     * @param {Uint8Array} bytes
     * @param {boolean} finished
     * @returns {number}
     */
    pushFileUpload(stream, bytes, finished) {
        const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_pushFileUpload(this.__wbg_ptr, stream, ptr0, len0, finished);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] >>> 0;
    }
    /**
     * Read the persisted snapshot blob back (reassembled), or `null` if none is stored / not on the
     * persistent path. Async (IndexedDB). This is the export/debug surface; production restore uses
     * [`Self::restore_stored_snapshot`] so the blob never crosses the wasm/JS boundary as a second
     * whole-payload copy.
     * @returns {Promise<any>}
     */
    readStoredSnapshot() {
        const ret = wasm.wasmlinux_readStoredSnapshot(this.__wbg_ptr);
        return ret;
    }
    rebaseGuestClock() {
        const ret = wasm.wasmlinux_rebaseGuestClock(this.__wbg_ptr);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Permanently relinquish this machine's snapshot-writer role. Web Locks releases are dynamic:
     * another tab may acquire the same namespace while this controller is still alive, so the
     * construction-time read-only bit alone is not a sufficient fence for a stale controller. New
     * writes are fenced immediately, while writes that already passed the check are allowed to
     * finish before this method resolves. There is intentionally no inverse operation; a new
     * machine must acquire the writer lock before it can save or import snapshots.
     * @returns {Promise<void>}
     */
    relinquishSnapshotWriter() {
        const ret = wasm.wasmlinux_relinquishSnapshotWriter(this.__wbg_ptr);
        return ret;
    }
    requestExactBranchGoLive() {
        const ret = wasm.wasmlinux_requestExactBranchGoLive(this.__wbg_ptr);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * The header-level resume-vs-cold-boot verdict for `stored` (the reassembled blob, or `None`),
     * against THIS boot's build identity + base binding + `current_generation`. Returns the stable
     * code (`"resume"`/`"missing"`/`"corrupt"`/`"foreign_build"`/`"foreign_image"`/`"stale"`). The
     * raw resume decision uses the in-memory resume identity, independent of IndexedDB.
     * @param {Uint8Array | null | undefined} stored
     * @param {number} current_generation
     * @returns {string}
     */
    restoreDecisionCode(stored, current_generation) {
        let deferred3_0;
        let deferred3_1;
        try {
            var ptr0 = isLikeNone(stored) ? 0 : passArray8ToWasm0(stored, wasm.__wbindgen_malloc);
            var len0 = WASM_VECTOR_LEN;
            const ret = wasm.wasmlinux_restoreDecisionCode(this.__wbg_ptr, ptr0, len0, current_generation);
            var ptr2 = ret[0];
            var len2 = ret[1];
            if (ret[3]) {
                ptr2 = 0; len2 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred3_0 = ptr2;
            deferred3_1 = len2;
            return getStringFromWasm0(ptr2, len2);
        } finally {
            wasm.__wbindgen_free(deferred3_0, deferred3_1, 1);
        }
    }
    /**
     * E5-T26e: restore the versioned desktop envelope after the host Channel has completed its
     * fresh HELLO intersection. The returned JSON-safe report is consumed by the T22 viewport
     * owner; this call never silently attests success when the live console/device composition is
     * unavailable.
     * @param {Uint8Array} blob
     * @param {number} host_width
     * @param {number} host_height
     * @returns {any}
     */
    restoreDesktopSnapshot(blob, host_width, host_height) {
        const ptr0 = passArray8ToWasm0(blob, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_restoreDesktopSnapshot(this.__wbg_ptr, ptr0, len0, host_width, host_height);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Consume one streamed container without another JS-to-Wasm snapshot copy. The same complete
     * framing, identity and transactional component checks run before any guest mutation.
     * @param {SnapshotBuffer} buffer
     * @returns {string}
     */
    restoreSnapshotBuffer(buffer) {
        let deferred3_0;
        let deferred3_1;
        try {
            _assertClass(buffer, SnapshotBuffer);
            var ptr0 = buffer.__destroy_into_raw();
            const ret = wasm.wasmlinux_restoreSnapshotBuffer(this.__wbg_ptr, ptr0);
            var ptr2 = ret[0];
            var len2 = ret[1];
            if (ret[3]) {
                ptr2 = 0; len2 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred3_0 = ptr2;
            deferred3_1 = len2;
            return getStringFromWasm0(ptr2, len2);
        } finally {
            wasm.__wbindgen_free(deferred3_0, deferred3_1, 1);
        }
    }
    /**
     * Only a private seeded candidate is admitted by the loader. Native callers additionally get
     * a complete byte comparison of its COW map, not merely a generation comparison (siblings may
     * share generations). All fallible checks precede the first CPU/device/host-queue mutation.
     * @param {Uint8Array} bytes
     * @param {Uint8Array} expected_context
     */
    restoreSoftwareCheckpoint(bytes, expected_context) {
        const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passArray8ToWasm0(expected_context, wasm.__wbindgen_malloc);
        const len1 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_restoreSoftwareCheckpoint(this.__wbg_ptr, ptr0, len0, ptr1, len1);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {Uint8Array} bytes
     * @param {Uint8Array} expected_context
     * @param {Uint8Array} expected_ram_digest
     */
    restoreSoftwareDeltaKeyframe(bytes, expected_context, expected_ram_digest) {
        const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passArray8ToWasm0(expected_context, wasm.__wbindgen_malloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passArray8ToWasm0(expected_ram_digest, wasm.__wbindgen_malloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_restoreSoftwareDeltaKeyframe(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Load and, only when coherent, apply the persisted snapshot directly inside wasm. The stored
     * blob is held by one Rust allocation while the coherence header is checked and the machine is
     * restored; unlike `readStoredSnapshot` this path does not create a JS `Uint8Array` boundary copy.
     * Returns the same typed decision code as `restoreDecisionCode`, with no machine mutation for a
     * missing, corrupt, foreign, or stale snapshot.
     * @returns {Promise<string>}
     */
    restoreStoredSnapshot() {
        const ret = wasm.wasmlinux_restoreStoredSnapshot(this.__wbg_ptr);
        return ret;
    }
    /**
     * Run up to `max_instrs`, drain console output to the JS callback, feed queued input to the
     * 16550 RX, and return `{ done: bool, state: string|null, retired: number }`. A persistent caller may pass
     * `persist_max_dirty_bytes`; execution then yields as soon as the write-back queue reaches
     * that limit so JS can durably drain it before the guest can race arbitrarily far ahead.
     * `state` is `"poweroff"`, `"reboot"`, `"fail:<code>"`, `"exited:<code>"`, or
     * `"trap:<cause>"` once terminal.
     * @param {number} max_instrs
     * @param {number | null} [persist_max_dirty_bytes]
     * @returns {any}
     */
    runChunk(max_instrs, persist_max_dirty_bytes) {
        const ret = wasm.wasmlinux_runChunk(this.__wbg_ptr, max_instrs, isLikeNone(persist_max_dirty_bytes) ? Number.MAX_SAFE_INTEGER : (persist_max_dirty_bytes) >>> 0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * One cancellable browser replay quantum. The caller owns the candidate until `reached`
     * and can discard it between calls without publishing any partial machine state.
     * @param {any} target
     * @param {number} quantum
     * @returns {any}
     */
    runExactReplayChunkTo(target, quantum) {
        const ret = wasm.wasmlinux_runExactReplayChunkTo(this.__wbg_ptr, target, quantum);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {number} quantum
     * @returns {any}
     */
    runExactReplayToEnd(quantum) {
        const ret = wasm.wasmlinux_runExactReplayToEnd(this.__wbg_ptr, quantum);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {Uint8Array} renderer_digest
     * @returns {Uint8Array}
     */
    saveAcceleratedSnapshot(renderer_digest) {
        const ptr0 = passArray8ToWasm0(renderer_digest, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_saveAcceleratedSnapshot(this.__wbg_ptr, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * E5-T26f: take the live GPU/input/sound/agent component state at one bounded scheduler
     * boundary. The core composes the existing codecs; this boundary only owns the JS byte copy.
     * @returns {any}
     */
    saveDesktopSnapshot() {
        const ret = wasm.wasmlinux_saveDesktopSnapshot(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Take a whole-machine resume snapshot and return its bytes as a `Uint8Array`. NOT async and NOT
     * persisting — kept synchronous so the `RefCell` borrow is never held across an `await` (the JS
     * caller may drive persistence itself, or use [`Self::persist_snapshot`]). `save_resume` quiesces
     * virtio-blk first; if the in-flight set cannot drain, the error message starts with
     * `"not_quiesced"` so the caller can retry rather than treat it as a hard failure; any other error
     * starts with `"save_error"`.
     * @returns {any}
     */
    saveSnapshot() {
        const ret = wasm.wasmlinux_saveSnapshot(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {string} epoch
     * @param {string} sequence
     * @param {string} exchange_sequence
     * @param {number} resource_id
     * @param {string} resource_generation
     * @param {string} backing_generation
     * @param {string} offset
     * @param {number} row_bytes
     * @param {number} row_stride
     * @param {number} row_count
     * @param {number} layer_stride
     * @param {number} layer_count
     * @param {Uint8Array} bytes
     */
    scatterLayeredOutput(epoch, sequence, exchange_sequence, resource_id, resource_generation, backing_generation, offset, row_bytes, row_stride, row_count, layer_stride, layer_count, bytes) {
        const ptr0 = passStringToWasm0(epoch, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(exchange_sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ptr3 = passStringToWasm0(resource_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len3 = WASM_VECTOR_LEN;
        const ptr4 = passStringToWasm0(backing_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len4 = WASM_VECTOR_LEN;
        const ptr5 = passStringToWasm0(offset, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len5 = WASM_VECTOR_LEN;
        const ptr6 = passArray8ToWasm0(bytes, wasm.__wbindgen_malloc);
        const len6 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_scatterLayeredOutput(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2, resource_id, ptr3, len3, ptr4, len4, ptr5, len5, row_bytes, row_stride, row_count, layer_stride, layer_count, ptr6, len6);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {string} epoch
     * @param {string} sequence
     * @param {string} exchange_sequence
     * @param {number} resource_id
     * @param {string} resource_generation
     * @param {string} backing_generation
     * @param {string} offset
     * @param {number} row_bytes
     * @param {number} row_stride
     * @param {number} row_count
     * @param {Uint8Array} bytes
     */
    scatterOutput(epoch, sequence, exchange_sequence, resource_id, resource_generation, backing_generation, offset, row_bytes, row_stride, row_count, bytes) {
        const ptr0 = passStringToWasm0(epoch, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(exchange_sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ptr3 = passStringToWasm0(resource_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len3 = WASM_VECTOR_LEN;
        const ptr4 = passStringToWasm0(backing_generation, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len4 = WASM_VECTOR_LEN;
        const ptr5 = passStringToWasm0(offset, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len5 = WASM_VECTOR_LEN;
        const ptr6 = passArray8ToWasm0(bytes, wasm.__wbindgen_malloc);
        const len6 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_scatterOutput(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2, resource_id, ptr3, len3, ptr4, len4, ptr5, len5, row_bytes, row_stride, row_count, ptr6, len6);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {Uint8Array} native
     * @param {Uint8Array} renderer_digest
     */
    seedExactGpuRam(native, renderer_digest) {
        const ptr0 = passArray8ToWasm0(native, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passArray8ToWasm0(renderer_digest, wasm.__wbindgen_malloc);
        const len1 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_seedExactGpuRam(this.__wbg_ptr, ptr0, len0, ptr1, len1);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Private restore candidate: validate the full ancestor envelope, then seed only RAM.
     * Its disk generation may be older than the target; the final delta envelope is bound to
     * the target candidate's disk generation before CPU/devices are committed.
     * @param {Uint8Array} base_frame
     */
    seedSoftwareRamFromCheckpoint(base_frame) {
        const ptr0 = passArray8ToWasm0(base_frame, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_seedSoftwareRamFromCheckpoint(this.__wbg_ptr, ptr0, len0);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * The exact journal's T14 initial checkpoint is already a full native resume. Admit its
     * strict empty-queue envelope as a RAM ancestor without asking T14 to duplicate 256 MiB.
     * @param {Uint8Array} frame
     */
    seedSoftwareRamFromExactStart(frame) {
        const ptr0 = passArray8ToWasm0(frame, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_seedSoftwareRamFromExactStart(this.__wbg_ptr, ptr0, len0);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E5-T26f: enqueue one owned host-to-guest frame on the named virtio-console agent port.
     * Returning the accepted byte count lets the page Channel fail closed on bounded
     * backpressure instead of silently reporting that a frame was delivered.
     * @param {Uint8Array} bytes
     * @returns {number}
     */
    sendAgentInput(bytes) {
        const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_sendAgentInput(this.__wbg_ptr, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] >>> 0;
    }
    /**
     * Queue host keystrokes for the guest's `ttyS0` (fed to the RX FIFO across `runChunk`s).
     * @param {Uint8Array} bytes
     */
    sendInput(bytes) {
        const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_sendInput(this.__wbg_ptr, ptr0, len0);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Queue one guest-visible evdev keyboard event. Call `syncKeyboard` after the host's
     * keydown/keyup event (or after a batch of related events) to publish the frame with its
     * `SYN_REPORT`; browser repeat events must not call this method as key-downs.
     * @param {number} event_type
     * @param {number} code
     * @param {number} value
     */
    sendKeyboardEvent(event_type, code, value) {
        const ret = wasm.wasmlinux_sendKeyboardEvent(this.__wbg_ptr, event_type, code, value);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Queue one guest-visible relative-mouse event. Call `syncMouse` after the complete DOM
     * pointer frame so the guest receives exactly one `EV_SYN/SYN_REPORT` terminator.
     * @param {number} event_type
     * @param {number} code
     * @param {number} value
     */
    sendMouseEvent(event_type, code, value) {
        const ret = wasm.wasmlinux_sendMouseEvent(this.__wbg_ptr, event_type, code, value);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Queue one guest-visible absolute-tablet event. Call `syncTablet` after the complete DOM
     * pointer frame so the guest receives exactly one `EV_SYN/SYN_REPORT` terminator.
     * @param {number} event_type
     * @param {number} code
     * @param {number} value
     */
    sendTabletEvent(event_type, code, value) {
        const ret = wasm.wasmlinux_sendTabletEvent(this.__wbg_ptr, event_type, code, value);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @returns {any}
     */
    sessionSourcePolicy() {
        const ret = wasm.wasmlinux_sessionSourcePolicy(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Arm after restore, before execution; not exposed as a general Worker mutation RPC.
     * @param {boolean} enabled
     * @returns {boolean}
     */
    setAdmissionProbe(enabled) {
        const ret = wasm.wasmlinux_setAdmissionProbe(this.__wbg_ptr, enabled);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * E4-T39: toggle static region chaining without rebuilding the generated modules.
     * @param {boolean} on
     */
    setChaining(on) {
        const ret = wasm.wasmlinux_setChaining(this.__wbg_ptr, on);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Select after restore, before execution; not a general Worker mutation RPC.
     * @param {boolean} enabled
     * @returns {boolean}
     */
    setColdCounterRecycling(enabled) {
        const ret = wasm.wasmlinux_setColdCounterRecycling(this.__wbg_ptr, enabled);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * E5-T26k: select one bounded decoded-cache capacity, without coercing JavaScript values.
     * E4-T40d: 262144 joins the list for the Replay desktop (see the core setter).
     * @param {any} value
     */
    setDecodedCacheEntries(value) {
        const ret = wasm.wasmlinux_setDecodedCacheEntries(this.__wbg_ptr, value);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E3-T10: flip the disk to read-only at runtime — the "continue read-only" choice after a
     * storage-quota hit. Subsequent guest writes get EIO (VIRTIO_BLK_F_RO / BlockError::ReadOnly)
     * so the guest sees an honest I/O error instead of a silently-undurable write. No-op off the
     * persistent path. Returns true if a disk flag was flipped.
     * @returns {boolean}
     */
    setDiskReadOnly() {
        const ret = wasm.wasmlinux_setDiskReadOnly(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * Request a preferred display mode. This does not resize a guest resource or claim the
     * compositor has adopted the mode. Validate both JS values before borrowing/mutating state.
     * @param {any} width
     * @param {any} height
     * @returns {boolean}
     */
    setDisplay(width, height) {
        const ret = wasm.wasmlinux_setDisplay(this.__wbg_ptr, width, height);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * E4-T39: toggle generated dynamic-return (`jalr`) chaining independently of static regions.
     * @param {boolean} on
     */
    setDynamicChaining(on) {
        const ret = wasm.wasmlinux_setDynamicChaining(this.__wbg_ptr, on);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E4-T30: select the production interpreter fast path for a browser Linux guest. It combines
     * physical-entry predecode reuse with the proven <=128-retire interrupt/device batching. The
     * caller can turn it off for a byte-identical legacy A/B; enabling JIT later turns it back on
     * because the compiled tier consumes the same block-discovery front end.
     * @param {boolean} on
     */
    setFastInterpreter(on) {
        const ret = wasm.wasmlinux_setFastInterpreter(this.__wbg_ptr, on);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {boolean} ready
     */
    setFileDownloadReady(ready) {
        const ret = wasm.wasmlinux_setFileDownloadReady(this.__wbg_ptr, ready);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E5-T26i: opt in to realm-monotonic guest time, or retain the deterministic ICount oracle.
     * Unsupported labels and unavailable performance sources refuse before any clock mutation.
     * @param {string} mode
     */
    setGuestClock(mode) {
        const ptr0 = passStringToWasm0(mode, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_setGuestClock(this.__wbg_ptr, ptr0, len0);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Explicit deterministic retirements-per-tick selection; never silently coerce JS input.
     * @param {any} value
     */
    setICountDivider(value) {
        const ret = wasm.wasmlinux_setICountDivider(this.__wbg_ptr, value);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {boolean} relative
     */
    setInputPointerMode(relative) {
        const ret = wasm.wasmlinux_setInputPointerMode(this.__wbg_ptr, relative);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E5-T34a: install the whole raw base image (already downloaded + SHA-256 checked by the
     * loader) as the chunk source, so every chunk is served from it with no network request. The
     * `Uint8Array` stays in JS memory; each chunk is sliced, hash-verified, and cached on demand.
     * Errors unless this is a chunked boot and `image.length == manifest.image_len`.
     * @param {Uint8Array} image
     */
    setLocalImage(image) {
        const ret = wasm.wasmlinux_setLocalImage(this.__wbg_ptr, image);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Explicit loader pause/resume only. Background gaps keep the core catch-up policy.
     * E5-T37b: host policy for an idle guest under the paced ICount clock (see
     * `Machine::set_paced_idle_policy`). `yield_to_host` must be a boolean; `max_busy_lag_ms`
     * is `undefined`/`null` (unbounded) or a finite number of milliseconds from 0 to one hour.
     * Anything else is refused before the machine is touched. Inert in other clock modes.
     * @param {any} yield_to_host
     * @param {any} max_busy_lag_ms
     */
    setPacedIdlePolicy(yield_to_host, max_busy_lag_ms) {
        const ret = wasm.wasmlinux_setPacedIdlePolicy(this.__wbg_ptr, yield_to_host, max_busy_lag_ms);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E4-T01: arm/disarm the hot-PC + subsystem-time profiler for this boot. Arming injects a
     * `performance.now()`-backed [`JsHostTimer`]; sampling is 1-in-~1024 retires + cold-path-only
     * timing (~0 overhead). Returns `false` if no `performance` object is available to arm it.
     * @param {boolean} on
     * @returns {boolean}
     */
    setProfiling(on) {
        const ret = wasm.wasmlinux_setProfiling(this.__wbg_ptr, on);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * A/B switch for the turbo run loop, which is on by default and engages whenever the fast
     * interpreter runs without the JIT. Guest-visible results are identical either way.
     * @param {boolean} on
     */
    setTurbo(on) {
        const ret = wasm.wasmlinux_setTurbo(this.__wbg_ptr, on);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Device map of the standard Linux constructor, using the authoritative platform constants.
     * @returns {string}
     */
    softwareCheckpointTopology() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.wasmlinux_softwareCheckpointTopology(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * @returns {string}
     */
    softwareRamDigest() {
        let deferred2_0;
        let deferred2_1;
        try {
            const ret = wasm.wasmlinux_softwareRamDigest(this.__wbg_ptr);
            var ptr1 = ret[0];
            var len1 = ret[1];
            if (ret[3]) {
                ptr1 = 0; len1 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred2_0 = ptr1;
            deferred2_1 = len1;
            return getStringFromWasm0(ptr1, len1);
        } finally {
            wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
        }
    }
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
     * @param {Uint8Array} base_id
     */
    stampBootSnapshotIdentity(base_id) {
        const ptr0 = passArray8ToWasm0(base_id, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmlinux_stampBootSnapshotIdentity(this.__wbg_ptr, ptr0, len0);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Begin an input-only prefix at the caller's paused initial checkpoint. Provider completeness
     * is deliberately not asserted here. Replay mode installs an ingress firewall, not a runner.
     * @param {boolean} replay
     */
    startInputCapture(replay) {
        const ret = wasm.wasmlinux_startInputCapture(this.__wbg_ptr, replay);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    startInputSourceCapture() {
        const ret = wasm.wasmlinux_startInputSourceCapture(this.__wbg_ptr);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Final/current guest-RAM SHA-256 for browser evidence. This is the `mem_digest` portion of the
     * native snapshot contract; registers and device state are intentionally not encoded here.
     * @returns {string}
     */
    stateDigest() {
        let deferred2_0;
        let deferred2_1;
        try {
            const ret = wasm.wasmlinux_stateDigest(this.__wbg_ptr);
            var ptr1 = ret[0];
            var len1 = ret[1];
            if (ret[3]) {
                ptr1 = 0; len1 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred2_0 = ptr1;
            deferred2_1 = len1;
            return getStringFromWasm0(ptr1, len1);
        } finally {
            wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
        }
    }
    /**
     * Publish the current host keyboard frame by appending `EV_SYN/SYN_REPORT`.
     */
    syncKeyboard() {
        const ret = wasm.wasmlinux_syncKeyboard(this.__wbg_ptr);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Publish the current host relative-mouse frame with `EV_SYN/SYN_REPORT`.
     */
    syncMouse() {
        const ret = wasm.wasmlinux_syncMouse(this.__wbg_ptr);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Publish the current host absolute-tablet frame with `EV_SYN/SYN_REPORT`.
     */
    syncTablet() {
        const ret = wasm.wasmlinux_syncTablet(this.__wbg_ptr);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E5-T26f: drain complete guest-to-host agent frames after a run slice. The returned copy is
     * transferred through the worker protocol and then decoded by the page-owned T23d Channel.
     * @returns {Uint8Array}
     */
    takeAgentOutput() {
        const ret = wasm.wasmlinux_takeAgentOutput(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Receipts and every owned readback transfer atomically out of the native window.
     * @returns {any}
     */
    takeExactGpuBatch() {
        const ret = wasm.wasmlinux_takeExactGpuBatch(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @returns {any}
     */
    takeExactSessionDeliveries() {
        const ret = wasm.wasmlinux_takeExactSessionDeliveries(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {number} id
     * @returns {Uint8Array}
     */
    takeFileDownloadChunk(id) {
        const ret = wasm.wasmlinux_takeFileDownloadChunk(this.__wbg_ptr, id);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * E5-T37b: milliseconds of host time until the timer the guest went idle waiting for, if
     * the last `runChunk` ended at such a `wfi`; 0 otherwise. Reading it clears it.
     * @returns {number}
     */
    takeIdleWaitMs() {
        const ret = wasm.wasmlinux_takeIdleWaitMs(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0];
    }
    /**
     * @returns {any}
     */
    takeInputDeliveries() {
        const ret = wasm.wasmlinux_takeInputDeliveries(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Actual work and capture-state diagnostics for the explicit OFF control only.
     * @returns {any}
     */
    unrecordedControlState() {
        const ret = wasm.wasmlinux_unrecordedControlState(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * E5-T21d: expose the input PCM lifecycle edge to the page. `startCount` increments only for
     * successful guest PCM_START requests; the page uses it to make getUserMedia lazy and to
     * re-request after a later guest retry without polling host media state speculatively.
     * @returns {any}
     */
    virtioSndCaptureState() {
        const ret = wasm.wasmlinux_virtioSndCaptureState(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * E5-T21b: expose the assembled sound configuration for browser diagnostics. This is a
     * read-only construction proof; the input stream metadata comes from the same core state that
     * answers guest PCM_INFO, and no host capture handle is created by reading it.
     * @returns {any}
     */
    virtioSndConfig() {
        const ret = wasm.wasmlinux_virtioSndConfig(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
}
if (Symbol.dispose) WasmLinux.prototype[Symbol.dispose] = WasmLinux.prototype.free;

/**
 * JS-facing handle over [`wasm_vm_core::Machine`].
 */
export class WasmMachine {
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        WasmMachineFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_wasmmachine_free(ptr, 0);
    }
    /**
     * @param {SessionDeviceLease} lease
     * @param {any} status
     * @param {any} frames
     * @param {Uint8Array} bytes
     */
    completeDeviceRequest(lease, status, frames, bytes) {
        _assertClass(lease, SessionDeviceLease);
        const ret = wasm.wasmmachine_completeDeviceRequest(this.__wbg_ptr, lease.__wbg_ptr, status, frames, bytes);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {SessionNetworkLease} lease
     * @param {Uint8Array} input
     */
    completeNetworkEvent(lease, input) {
        _assertClass(lease, SessionNetworkLease);
        const ret = wasm.wasmmachine_completeNetworkEvent(this.__wbg_ptr, lease.__wbg_ptr, input);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    deliverEventBoundary() {
        const ret = wasm.wasmmachine_deliverEventBoundary(this.__wbg_ptr);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @returns {any}
     */
    deviceRequests() {
        const ret = wasm.wasmmachine_deviceRequests(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * E4-T29 Phase 2: attach the in-wasm (browser) JIT executor to this machine and arm tier-up.
     * Mirrors the native CLI `--jit` wiring (constructs the executor, calls `set_executor`, turns on
     * the block cache + interrupt batching + hotness discovery) so a booted browser guest executes
     * translated blocks. The interpreter stays the oracle: with the JIT off (this never called) the
     * run loop is byte-identical to the pre-T29 path. `threshold` is the hotness count before a block
     * is nominated for compilation (1 = eager, for tests). The caller is responsible for gating this
     * on `crossOriginIsolated` (E4-T22 `selectJitBackend`) — see `web/cpu-isolation.js`.
     * @param {number} threshold
     */
    enableJit(threshold) {
        const ret = wasm.wasmmachine_enableJit(this.__wbg_ptr, threshold);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E4-T38: attach the browser JIT with one explicit residency screen. `repack-off` is the
     * current single-pass batcher with the conservative 24-module browser cap; `cap-256` and
     * `cap-1024` retain the same translator and eviction policy while changing only the live-batch
     * cap. Validate and apply the policy before publishing the executor so a bad benchmark label
     * cannot leave a partially initialized machine.
     * @param {number} threshold
     * @param {string} residency_policy
     */
    enableJitWithPolicy(threshold, residency_policy) {
        const ptr0 = passStringToWasm0(residency_policy, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmmachine_enableJitWithPolicy(this.__wbg_ptr, threshold, ptr0, len0);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @returns {any}
     */
    eventPosition() {
        const ret = wasm.wasmmachine_eventPosition(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {string} cursor
     */
    finishNetworkReplay(cursor) {
        const ptr0 = passStringToWasm0(cursor, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmmachine_finishNetworkReplay(this.__wbg_ptr, ptr0, len0);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E2-T20: the interrupt/trap counters + storm/WFI diagnosis as a JS object
     * `{ retired, wfi, exceptions:[16], interrupts:[16], claims:[32], storm:bool, wfiReport:string|null }`.
     * E2-T26's UI surfaces these so a browser boot that death-spirals shows a diagnosis instead
     * of a silently-pinned tab.
     * @returns {any}
     */
    getStats() {
        const ret = wasm.wasmmachine_getStats(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {string} configuration
     * @param {any} replay
     */
    installDeviceSession(configuration, replay) {
        const ptr0 = passStringToWasm0(configuration, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmmachine_installDeviceSession(this.__wbg_ptr, ptr0, len0, replay);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {any} replay
     */
    installNetworkSession(replay) {
        const ret = wasm.wasmmachine_installNetworkSession(this.__wbg_ptr, replay);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Diagnostic witness for direct Wasm JIT stores that entered RAM's dirty-page path.
     * @returns {number}
     */
    jitDirectStoreMarks() {
        const ret = wasm.wasmmachine_jitDirectStoreMarks(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0];
    }
    /**
     * E4-T31: the bare-metal wrapper's authoritative compiled-tier counters. This mirrors the
     * Linux wrapper and lets hosts distinguish a bounded JIT run from an interpreted trace run.
     * @returns {any}
     */
    jitStats() {
        const ret = wasm.wasmmachine_jitStats(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {string} id
     * @returns {SessionDeviceLease}
     */
    leaseDeviceRequest(id) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmmachine_leaseDeviceRequest(this.__wbg_ptr, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return SessionDeviceLease.__wrap(ret[0]);
    }
    /**
     * @param {string} id
     * @returns {SessionNetworkLease}
     */
    leaseNetworkRequest(id) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmmachine_leaseNetworkRequest(this.__wbg_ptr, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return SessionNetworkLease.__wrap(ret[0]);
    }
    /**
     * Load a bare-metal rv64 ELF. A malformed image throws a `JsError` naming the
     * `ElfError` variant and leaves the machine usable (RAM is validated before it is
     * written).
     * @param {Uint8Array} bytes
     */
    loadElf(bytes) {
        const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmmachine_loadElf(this.__wbg_ptr, ptr0, len0);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @returns {string}
     */
    networkCursor() {
        let deferred2_0;
        let deferred2_1;
        try {
            const ret = wasm.wasmmachine_networkCursor(this.__wbg_ptr);
            var ptr1 = ret[0];
            var len1 = ret[1];
            if (ret[3]) {
                ptr1 = 0; len1 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred2_0 = ptr1;
            deferred2_1 = len1;
            return getStringFromWasm0(ptr1, len1);
        } finally {
            wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
        }
    }
    /**
     * @returns {any}
     */
    networkRequests() {
        const ret = wasm.wasmmachine_networkRequests(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @returns {boolean}
     */
    networkSessionReplay() {
        const ret = wasm.wasmmachine_networkSessionReplay(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * Construct a machine with `ram_mib` MiB of zeroed guest RAM and a UART0 console
     * wired to a (initially unset) JS callback. A `ram_mib` too large to allocate throws
     * a catchable `JsError` — never a wasm `unreachable` abort that would poison the
     * module (the allocation goes through `try_reserve_exact`).
     * @param {number} ram_mib
     */
    constructor(ram_mib) {
        const ret = wasm.wasmmachine_new(ram_mib);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        this.__wbg_ptr = ret[0];
        WasmMachineFinalization.register(this, this.__wbg_ptr, this);
        return this;
    }
    /**
     * Size of guest RAM in bytes.
     * @returns {number}
     */
    ramLen() {
        const ret = wasm.wasmmachine_ramLen(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] >>> 0;
    }
    /**
     * @param {string} address
     * @param {any} length
     * @returns {Uint8Array}
     */
    readDeviceMemory(address, length) {
        const ptr0 = passStringToWasm0(address, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmmachine_readDeviceMemory(this.__wbg_ptr, ptr0, len0, length);
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v2 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v2;
    }
    /**
     * The 33 architectural registers as a `BigUint64Array`: `[pc, x0, x1, …, x31]`.
     * @returns {BigUint64Array}
     */
    registers() {
        const ret = wasm.wasmmachine_registers(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {string} transition
     * @param {string} retired
     * @param {string} sequence
     * @param {any} ordinal
     * @param {Uint8Array} bytes
     */
    replayDeviceCompletion(transition, retired, sequence, ordinal, bytes) {
        const ptr0 = passStringToWasm0(transition, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(retired, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.wasmmachine_replayDeviceCompletion(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2, ordinal, bytes);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {string} transition
     * @param {string} retired
     * @param {string} sequence
     * @param {any} ordinal
     * @param {Uint8Array} input
     */
    replayNetworkEvent(transition, retired, sequence, ordinal, input) {
        const ptr0 = passStringToWasm0(transition, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(retired, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(sequence, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.wasmmachine_replayNetworkEvent(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2, ordinal, input);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {Uint8Array} bytes
     */
    restoreEventCheckpoint(bytes) {
        const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmmachine_restoreEventCheckpoint(this.__wbg_ptr, ptr0, len0);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Run up to `max_instrs` instructions, returning a status object:
     * `{ kind: "exited"|"trapped"|"max", code?, cause?, tval?, retired }`.
     * @param {number} max_instrs
     * @returns {any}
     */
    run(max_instrs) {
        const ret = wasm.wasmmachine_run(this.__wbg_ptr, max_instrs);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @param {string} transition
     * @param {number} max_work
     * @returns {any}
     */
    runEventUntil(transition, max_work) {
        const ptr0 = passStringToWasm0(transition, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmmachine_runEventUntil(this.__wbg_ptr, ptr0, len0, max_work);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @returns {Uint8Array}
     */
    saveEventCheckpoint() {
        const ret = wasm.wasmmachine_saveEventCheckpoint(this.__wbg_ptr);
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v1 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v1;
    }
    /**
     * Explicit boot diagnostic only; does not enable profiling or change JIT policy.
     * @param {boolean} enabled
     * @returns {boolean}
     */
    setAdmissionProbe(enabled) {
        const ret = wasm.wasmmachine_setAdmissionProbe(this.__wbg_ptr, enabled);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * E4-T39: toggle static region chaining without rebuilding the generated modules.
     * @param {boolean} on
     */
    setChaining(on) {
        const ret = wasm.wasmmachine_setChaining(this.__wbg_ptr, on);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Explicit local admission trial selection; no implicit JIT/profiling/timer change.
     * @param {boolean} enabled
     * @returns {boolean}
     */
    setColdCounterRecycling(enabled) {
        const ret = wasm.wasmmachine_setColdCounterRecycling(this.__wbg_ptr, enabled);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * Install (or replace) the per-byte console callback: `fn(byte: number)`.
     * @param {Function} cb
     */
    setConsole(cb) {
        const ret = wasm.wasmmachine_setConsole(this.__wbg_ptr, cb);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * E4-T39: toggle generated dynamic-return (`jalr`) chaining independently of static regions.
     * @param {boolean} on
     */
    setDynamicChaining(on) {
        const ret = wasm.wasmmachine_setDynamicChaining(this.__wbg_ptr, on);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Arm or disarm the same profiler used by the Linux wrapper. Browser-JIT entry clocks follow
     * this state, while their deterministic structural counters remain enabled in both modes.
     * @param {boolean} on
     * @returns {boolean}
     */
    setProfiling(on) {
        const ret = wasm.wasmmachine_setProfiling(this.__wbg_ptr, on);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] !== 0;
    }
    /**
     * Enable or disable canonical instruction tracing (appended to an internal buffer;
     * drain it with `takeTrace`).
     * @param {boolean} on
     */
    setTrace(on) {
        const ret = wasm.wasmmachine_setTrace(this.__wbg_ptr, on);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {string} transition
     * @param {boolean} pending
     * @returns {string}
     */
    stageEventPending(transition, pending) {
        let deferred3_0;
        let deferred3_1;
        try {
            const ptr0 = passStringToWasm0(transition, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len0 = WASM_VECTOR_LEN;
            const ret = wasm.wasmmachine_stageEventPending(this.__wbg_ptr, ptr0, len0, pending);
            var ptr2 = ret[0];
            var len2 = ret[1];
            if (ret[3]) {
                ptr2 = 0; len2 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred3_0 = ptr2;
            deferred3_1 = len2;
            return getStringFromWasm0(ptr2, len2);
        } finally {
            wasm.__wbindgen_free(deferred3_0, deferred3_1, 1);
        }
    }
    /**
     * Own a RAM payload now; apply it only at the named before-transition boundary. This is the
     * common effect path used by forthcoming provider adapters, not a live browser callback.
     * @param {string} transition
     * @param {string} address
     * @param {Uint8Array} bytes
     * @returns {string}
     */
    stageEventWrite(transition, address, bytes) {
        let deferred4_0;
        let deferred4_1;
        try {
            const ptr0 = passStringToWasm0(transition, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passStringToWasm0(address, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len1 = WASM_VECTOR_LEN;
            const ret = wasm.wasmmachine_stageEventWrite(this.__wbg_ptr, ptr0, len0, ptr1, len1, bytes);
            var ptr3 = ret[0];
            var len3 = ret[1];
            if (ret[3]) {
                ptr3 = 0; len3 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred4_0 = ptr3;
            deferred4_1 = len3;
            return getStringFromWasm0(ptr3, len3);
        } finally {
            wasm.__wbindgen_free(deferred4_0, deferred4_1, 1);
        }
    }
    /**
     * Select a single-hart deterministic board and begin a fresh exact coordinate. Validate
     * host numbers before wasm integer coercion; wide event positions always use strings.
     * @param {any} harts
     * @param {any} divider
     */
    startEventClock(harts, divider) {
        const ret = wasm.wasmmachine_startEventClock(this.__wbg_ptr, harts, divider);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * SHA-256 of guest RAM as 64 lowercase hex chars (matches the CLI `--dump-state`).
     * @returns {string}
     */
    stateDigest() {
        let deferred2_0;
        let deferred2_1;
        try {
            const ret = wasm.wasmmachine_stateDigest(this.__wbg_ptr);
            var ptr1 = ret[0];
            var len1 = ret[1];
            if (ret[3]) {
                ptr1 = 0; len1 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred2_0 = ptr1;
            deferred2_1 = len1;
            return getStringFromWasm0(ptr1, len1);
        } finally {
            wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
        }
    }
    /**
     * Step up to `n` instructions, returning how many retired. Same engine as `run`
     * (HTIF is consulted), but the caller reads a plain count instead of a status object.
     * @param {number} n
     * @returns {number}
     */
    step(n) {
        const ret = wasm.wasmmachine_step(this.__wbg_ptr, n);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] >>> 0;
    }
    /**
     * @returns {any}
     */
    takeDeviceDeliveries() {
        const ret = wasm.wasmmachine_takeDeviceDeliveries(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @returns {any}
     */
    takeEventDeliveries() {
        const ret = wasm.wasmmachine_takeEventDeliveries(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * @returns {any}
     */
    takeNetworkDeliveries() {
        const ret = wasm.wasmmachine_takeNetworkDeliveries(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Take and clear the accumulated canonical trace.
     * @returns {string}
     */
    takeTrace() {
        let deferred2_0;
        let deferred2_1;
        try {
            const ret = wasm.wasmmachine_takeTrace(this.__wbg_ptr);
            var ptr1 = ret[0];
            var len1 = ret[1];
            if (ret[3]) {
                ptr1 = 0; len1 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred2_0 = ptr1;
            deferred2_1 = len1;
            return getStringFromWasm0(ptr1, len1);
        } finally {
            wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
        }
    }
}
if (Symbol.dispose) WasmMachine.prototype[Symbol.dispose] = WasmMachine.prototype.free;

/**
 * Instructions-per-second baseline (E0-T24), node + browser side. Runs `loops.elf` on the
 * trace-off (`run`) path repeatedly until at least `target_instrs` instructions have
 * retired (`≥ 10^7` keeps JS↔wasm boundary chatter out of the measurement), and returns a
 * `{ retired, ms }` object timed with `Date.now()`. MIPS = `retired / ms / 1000`. Each run
 * retires exactly the golden count (a reload is a clean reset), so `retired` is exact.
 * @param {number} target_instrs
 * @returns {any}
 */
export function bench(target_instrs) {
    const ret = wasm.bench(target_instrs);
    if (ret[2]) {
        throw takeFromExternrefTable0(ret[1]);
    }
    return takeFromExternrefTable0(ret[0]);
}

export function initLogging() {
    wasm.initLogging();
}

/**
 * E3-T10: the IndexedDB database name that holds a given image's durable overlay — so the
 * "reset disk" flow can `indexedDB.deleteDatabase(name)` for THIS image only (a second image's
 * overlay, in a different DB, survives). Same derivation the durable store uses
 * (`overlay_store_name(base_hash)` for legacy boots, or the exact shipped RAM+delta pair's
 * independent seed namespace), so it always matches. Omitting `seed_identity` preserves the
 * legacy name.
 * @param {string} manifest_json
 * @param {string | null} [seed_identity]
 * @returns {string}
 */
export function overlayDbName(manifest_json, seed_identity) {
    let deferred4_0;
    let deferred4_1;
    try {
        const ptr0 = passStringToWasm0(manifest_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        var ptr1 = isLikeNone(seed_identity) ? 0 : passStringToWasm0(seed_identity, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        var len1 = WASM_VECTOR_LEN;
        const ret = wasm.overlayDbName(ptr0, len0, ptr1, len1);
        var ptr3 = ret[0];
        var len3 = ret[1];
        if (ret[3]) {
            ptr3 = 0; len3 = 0;
            throw takeFromExternrefTable0(ret[2]);
        }
        deferred4_0 = ptr3;
        deferred4_1 = len3;
        return getStringFromWasm0(ptr3, len3);
    } finally {
        wasm.__wbindgen_free(deferred4_0, deferred4_1, 1);
    }
}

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
 * @param {string} manifest_json
 * @param {Uint8Array} delta_bytes
 * @param {string | null} [seed_identity]
 * @returns {Promise<boolean>}
 */
export function seedOverlayDelta(manifest_json, delta_bytes, seed_identity) {
    const ptr0 = passStringToWasm0(manifest_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    const ptr1 = passArray8ToWasm0(delta_bytes, wasm.__wbindgen_malloc);
    const len1 = WASM_VECTOR_LEN;
    var ptr2 = isLikeNone(seed_identity) ? 0 : passStringToWasm0(seed_identity, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    var len2 = WASM_VECTOR_LEN;
    const ret = wasm.seedOverlayDelta(ptr0, len0, ptr1, len1, ptr2, len2);
    return ret;
}

/**
 * Installed exact GPU identity, without constructing or restoring a machine.
 * @returns {string}
 */
export function sessionExactGpuIdentity() {
    let deferred2_0;
    let deferred2_1;
    try {
        const ret = wasm.sessionExactGpuIdentity();
        var ptr1 = ret[0];
        var len1 = ret[1];
        if (ret[3]) {
            ptr1 = 0; len1 = 0;
            throw takeFromExternrefTable0(ret[2]);
        }
        deferred2_0 = ptr1;
        deferred2_1 = len1;
        return getStringFromWasm0(ptr1, len1);
    } finally {
        wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
    }
}

/**
 * Decode the small native envelope before durable publication or replay admission.
 * @param {Uint8Array} bytes
 * @returns {any}
 */
export function sessionGpuResultInfo(bytes) {
    const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_malloc);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.sessionGpuResultInfo(ptr0, len0);
    if (ret[2]) {
        throw takeFromExternrefTable0(ret[1]);
    }
    return takeFromExternrefTable0(ret[0]);
}

/**
 * Inspect only an already authenticated SESSION_CLOCK section. This API creates no VM.
 * @param {any} value
 * @returns {string}
 */
export function sessionInspectClockOrigin(value) {
    let deferred2_0;
    let deferred2_1;
    try {
        const ret = wasm.sessionInspectClockOrigin(value);
        var ptr1 = ret[0];
        var len1 = ret[1];
        if (ret[3]) {
            ptr1 = 0; len1 = 0;
            throw takeFromExternrefTable0(ret[2]);
        }
        deferred2_0 = ptr1;
        deferred2_1 = len1;
        return getStringFromWasm0(ptr1, len1);
    } finally {
        wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
    }
}

/**
 * Configure the DHCP lease duration for subsequent boots (used by the renewal acceptance).
 * @param {number} seconds
 */
export function setSlirpDhcpLeaseSeconds(seconds) {
    wasm.setSlirpDhcpLeaseSeconds(seconds);
}

/**
 * Configure the RFC 8484 wire-format DoH endpoint. Empty restores the production default.
 * @param {string} endpoint
 */
export function setSlirpDohEndpoint(endpoint) {
    const ptr0 = passStringToWasm0(endpoint, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    wasm.setSlirpDohEndpoint(ptr0, len0);
}

/**
 * Configure the DHCP-advertised link MTU for subsequent boots.
 * @param {number} mtu
 */
export function setSlirpMtu(mtu) {
    wasm.setSlirpMtu(mtu);
}

/**
 * Choose the slirp local network stack (vs the default loopback) for subsequent boots.
 * @param {boolean} on
 */
export function setSlirpNet(on) {
    wasm.setSlirpNet(on);
}

/**
 * Configure the WebSocket relay used for outbound TCP on subsequent slirp boots. An empty URL
 * keeps the local-only DHCP/ARP/ICMP stack.
 * @param {string} url
 */
export function setSlirpRelay(url) {
    const ptr0 = passStringToWasm0(url, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    wasm.setSlirpRelay(ptr0, len0);
}

/**
 * Stage a short-lived relay credential for exactly the next boot. It is kept out of URLs and
 * consumed when the connector is constructed, so a later boot cannot silently replay it.
 * @param {string} token
 */
export function setSlirpRelayToken(token) {
    const ptr0 = passStringToWasm0(token, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    wasm.setSlirpRelayToken(ptr0, len0);
}

/**
 * Configure the dedicated Tailscale provider Worker for the next slirp boot. The structured
 * config is consumed when the Worker starts; credentials are never placed in the Worker URL.
 * Empty `url` selects no Tailscale provider and drops any previously staged config.
 * @param {string} url
 * @param {any} config
 */
export function setSlirpTailscaleWorker(url, config) {
    const ptr0 = passStringToWasm0(url, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    wasm.setSlirpTailscaleWorker(ptr0, len0, config);
}

/**
 * Snapshot the current boot's production DHCP exchanges for evidence and diagnostics.
 * @returns {string}
 */
export function slirpDhcpStats() {
    let deferred1_0;
    let deferred1_1;
    try {
        const ret = wasm.slirpDhcpStats();
        deferred1_0 = ret[0];
        deferred1_1 = ret[1];
        return getStringFromWasm0(ret[0], ret[1]);
    } finally {
        wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
    }
}

/**
 * Send a credential-free lifecycle command to the active provider Worker. Returns false when
 * no Tailscale provider owns this boot (relay/offline selection never creates a Worker).
 * @param {string} command
 * @returns {boolean}
 */
export function slirpTailscaleCommand(command) {
    const ptr0 = passStringToWasm0(command, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.slirpTailscaleCommand(ptr0, len0);
    return ret !== 0;
}

/**
 * The core crate version, exposed to JS.
 * @returns {string}
 */
export function version() {
    let deferred1_0;
    let deferred1_1;
    try {
        const ret = wasm.version();
        deferred1_0 = ret[0];
        deferred1_1 = ret[1];
        return getStringFromWasm0(ret[0], ret[1]);
    } finally {
        wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
    }
}
function __wbg_get_imports() {
    const import0 = {
        __proto__: null,
        __wbg_Error_92b29b0548f8b746: function(arg0, arg1) {
            const ret = Error(getStringFromWasm0(arg0, arg1));
            return ret;
        },
        __wbg___wbindgen_boolean_get_fa956cfa2d1bd751: function(arg0) {
            const v = arg0;
            const ret = typeof(v) === 'boolean' ? v : undefined;
            return isLikeNone(ret) ? 0xFFFFFF : ret ? 1 : 0;
        },
        __wbg___wbindgen_debug_string_c25d447a39f5578f: function(arg0, arg1) {
            const ret = debugString(arg1);
            const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len1 = WASM_VECTOR_LEN;
            getDataViewMemory0().setInt32(arg0 + 4 * 1, len1, true);
            getDataViewMemory0().setInt32(arg0 + 4 * 0, ptr1, true);
        },
        __wbg___wbindgen_exports_27710d94a5fc917d: function() {
            const ret = wasm;
            return ret;
        },
        __wbg___wbindgen_function_table_808ea415bac79cd6: function() {
            const ret = wasm.__wbindgen_export;
            return ret;
        },
        __wbg___wbindgen_is_function_1ff95bcc5517c252: function(arg0) {
            const ret = typeof(arg0) === 'function';
            return ret;
        },
        __wbg___wbindgen_is_null_ea9085d691f535d3: function(arg0) {
            const ret = arg0 === null;
            return ret;
        },
        __wbg___wbindgen_is_object_a27215656b807791: function(arg0) {
            const val = arg0;
            const ret = typeof(val) === 'object' && val !== null;
            return ret;
        },
        __wbg___wbindgen_is_string_ea5e6cc2e4141dfe: function(arg0) {
            const ret = typeof(arg0) === 'string';
            return ret;
        },
        __wbg___wbindgen_is_undefined_c05833b95a3cf397: function(arg0) {
            const ret = arg0 === undefined;
            return ret;
        },
        __wbg___wbindgen_memory_de265df8aadd6273: function() {
            const ret = wasm.memory;
            return ret;
        },
        __wbg___wbindgen_number_get_394265ed1e1b84ee: function(arg0, arg1) {
            const obj = arg1;
            const ret = typeof(obj) === 'number' ? obj : undefined;
            getDataViewMemory0().setFloat64(arg0 + 8 * 1, isLikeNone(ret) ? 0 : ret, true);
            getDataViewMemory0().setInt32(arg0 + 4 * 0, !isLikeNone(ret), true);
        },
        __wbg___wbindgen_string_get_b0ca35b86a603356: function(arg0, arg1) {
            const obj = arg1;
            const ret = typeof(obj) === 'string' ? obj : undefined;
            var ptr1 = isLikeNone(ret) ? 0 : passStringToWasm0(ret, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            var len1 = WASM_VECTOR_LEN;
            getDataViewMemory0().setInt32(arg0 + 4 * 1, len1, true);
            getDataViewMemory0().setInt32(arg0 + 4 * 0, ptr1, true);
        },
        __wbg___wbindgen_throw_344f42d3211c4765: function(arg0, arg1) {
            throw new Error(getStringFromWasm0(arg0, arg1));
        },
        __wbg__wbg_cb_unref_fffb441def202758: function(arg0) {
            arg0._wbg_cb_unref();
        },
        __wbg_abort_8bae0f33e7833997: function(arg0) {
            arg0.abort();
        },
        __wbg_add_2bf30d748e613446: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = Atomics.add(arg0, arg1 >>> 0, arg2);
            return ret;
        }, arguments); },
        __wbg_apply_23dd4d2439189415: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = Reflect.apply(arg0, arg1, arg2);
            return ret;
        }, arguments); },
        __wbg_arrayBuffer_3b637f0fa65c5351: function() { return handleError(function (arg0) {
            const ret = arg0.arrayBuffer();
            return ret;
        }, arguments); },
        __wbg_buffer_0f212447ac64c53b: function(arg0) {
            const ret = arg0.buffer;
            return ret;
        },
        __wbg_buffer_54b87055582c8a81: function(arg0) {
            const ret = arg0.buffer;
            return ret;
        },
        __wbg_byteLength_41862ca4020b9c43: function(arg0) {
            const ret = arg0.byteLength;
            return ret;
        },
        __wbg_byteLength_b449ddccf9a5f01d: function(arg0) {
            const ret = arg0.byteLength;
            return ret;
        },
        __wbg_call_8a2dd23819f8a60a: function() { return handleError(function (arg0, arg1) {
            const ret = arg0.call(arg1);
            return ret;
        }, arguments); },
        __wbg_call_a6e5c5dce5018821: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = arg0.call(arg1, arg2);
            return ret;
        }, arguments); },
        __wbg_call_e3b662382210db98: function() { return handleError(function (arg0, arg1, arg2, arg3) {
            const ret = arg0.call(arg1, arg2, arg3);
            return ret;
        }, arguments); },
        __wbg_clear_772d79d5d3e7307a: function() { return handleError(function (arg0) {
            const ret = arg0.clear();
            return ret;
        }, arguments); },
        __wbg_close_4c3686e8e8c6d353: function(arg0) {
            arg0.close();
        },
        __wbg_close_c65ca0257e895318: function() { return handleError(function (arg0) {
            arg0.close();
        }, arguments); },
        __wbg_count_4b5216babe494538: function() { return handleError(function (arg0) {
            const ret = arg0.count();
            return ret;
        }, arguments); },
        __wbg_createObjectStore_ff668af6e79f0433: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = arg0.createObjectStore(getStringFromWasm0(arg1, arg2));
            return ret;
        }, arguments); },
        __wbg_crypto_38df2bab126b63dc: function(arg0) {
            const ret = arg0.crypto;
            return ret;
        },
        __wbg_data_328de4280640da92: function(arg0) {
            const ret = arg0.data;
            return ret;
        },
        __wbg_debug_87fd9b1a625b7efb: function(arg0) {
            console.debug(arg0);
        },
        __wbg_error_5b02424faf301d7c: function(arg0) {
            const ret = arg0.error;
            return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
        },
        __wbg_error_744744ff0c9861e6: function(arg0) {
            console.error(arg0);
        },
        __wbg_error_a6fa202b58aa1cd3: function(arg0, arg1) {
            let deferred0_0;
            let deferred0_1;
            try {
                deferred0_0 = arg0;
                deferred0_1 = arg1;
                console.error(getStringFromWasm0(arg0, arg1));
            } finally {
                wasm.__wbindgen_free(deferred0_0, deferred0_1, 1);
            }
        },
        __wbg_error_becd7e1fe6ce0623: function() { return handleError(function (arg0) {
            const ret = arg0.error;
            return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
        }, arguments); },
        __wbg_exports_085d8a69333b42bc: function(arg0) {
            const ret = arg0.exports;
            return ret;
        },
        __wbg_fetch_6ecc661950e58d49: function(arg0, arg1) {
            const ret = arg0.fetch(arg1);
            return ret;
        },
        __wbg_fetch_b5951fc96f52f786: function(arg0, arg1) {
            const ret = arg0.fetch(arg1);
            return ret;
        },
        __wbg_from_13e323c65fc8f464: function(arg0) {
            const ret = Array.from(arg0);
            return ret;
        },
        __wbg_getAllKeys_600fd10abc7076d8: function() { return handleError(function (arg0) {
            const ret = arg0.getAllKeys();
            return ret;
        }, arguments); },
        __wbg_getAll_b31fdebb43579f13: function() { return handleError(function (arg0) {
            const ret = arg0.getAll();
            return ret;
        }, arguments); },
        __wbg_getRandomValues_c44a50d8cfdaebeb: function() { return handleError(function (arg0, arg1) {
            arg0.getRandomValues(arg1);
        }, arguments); },
        __wbg_get_507a50627bffa49b: function(arg0, arg1) {
            const ret = arg0[arg1 >>> 0];
            return ret;
        },
        __wbg_get_78f252d074a84d0b: function() { return handleError(function (arg0, arg1) {
            const ret = Reflect.get(arg0, arg1);
            return ret;
        }, arguments); },
        __wbg_get_cefddcaffca4fbb7: function() { return handleError(function (arg0, arg1) {
            const ret = arg0.get(arg1);
            return ret;
        }, arguments); },
        __wbg_get_index_f41c626c6a06ea79: function(arg0, arg1) {
            const ret = arg0[arg1 >>> 0];
            return ret;
        },
        __wbg_get_unchecked_6e0ad6d2a41b06f6: function(arg0, arg1) {
            const ret = arg0[arg1 >>> 0];
            return ret;
        },
        __wbg_grow_921bb12f163cfe6c: function() { return handleError(function (arg0, arg1) {
            const ret = arg0.grow(arg1 >>> 0);
            return ret;
        }, arguments); },
        __wbg_headers_7b59c5203c8c475d: function(arg0) {
            const ret = arg0.headers;
            return ret;
        },
        __wbg_indexedDB_594b9e6820e78c00: function() { return handleError(function (arg0) {
            const ret = arg0.indexedDB;
            return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
        }, arguments); },
        __wbg_indexedDB_c7dd741e3b661da5: function() { return handleError(function (arg0) {
            const ret = arg0.indexedDB;
            return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
        }, arguments); },
        __wbg_info_eadbe775a8e2e9eb: function(arg0) {
            console.info(arg0);
        },
        __wbg_instanceof_ArrayBuffer_4480b9e0068a8adb: function(arg0) {
            let result;
            try {
                result = arg0 instanceof ArrayBuffer;
            } catch (_) {
                result = false;
            }
            const ret = result;
            return ret;
        },
        __wbg_instanceof_IdbDatabase_1cc734ba1b040dd7: function(arg0) {
            let result;
            try {
                result = arg0 instanceof IDBDatabase;
            } catch (_) {
                result = false;
            }
            const ret = result;
            return ret;
        },
        __wbg_instanceof_IdbOpenDbRequest_c34a5f3bfadf1d88: function(arg0) {
            let result;
            try {
                result = arg0 instanceof IDBOpenDBRequest;
            } catch (_) {
                result = false;
            }
            const ret = result;
            return ret;
        },
        __wbg_instanceof_IdbTransaction_cd93f627db2edaa5: function(arg0) {
            let result;
            try {
                result = arg0 instanceof IDBTransaction;
            } catch (_) {
                result = false;
            }
            const ret = result;
            return ret;
        },
        __wbg_instanceof_Memory_2550e651acb3f2f1: function(arg0) {
            let result;
            try {
                result = arg0 instanceof WebAssembly.Memory;
            } catch (_) {
                result = false;
            }
            const ret = result;
            return ret;
        },
        __wbg_instanceof_Response_c8b64b2256f01bec: function(arg0) {
            let result;
            try {
                result = arg0 instanceof Response;
            } catch (_) {
                result = false;
            }
            const ret = result;
            return ret;
        },
        __wbg_instanceof_Uint8Array_309b927aaf7a3fc7: function(arg0) {
            let result;
            try {
                result = arg0 instanceof Uint8Array;
            } catch (_) {
                result = false;
            }
            const ret = result;
            return ret;
        },
        __wbg_instanceof_Window_05ba1ee4f6781663: function(arg0) {
            let result;
            try {
                result = arg0 instanceof Window;
            } catch (_) {
                result = false;
            }
            const ret = result;
            return ret;
        },
        __wbg_instanceof_WorkerGlobalScope_8ec07b5e040a41c3: function(arg0) {
            let result;
            try {
                result = arg0 instanceof WorkerGlobalScope;
            } catch (_) {
                result = false;
            }
            const ret = result;
            return ret;
        },
        __wbg_invokeJitBlock_99121dda606f7308: function(arg0, arg1, arg2) {
            const ret = invokeJitBlock(arg0, arg1 >>> 0, arg2 >>> 0);
            return ret;
        },
        __wbg_isArray_0677c962b281d01a: function(arg0) {
            const ret = Array.isArray(arg0);
            return ret;
        },
        __wbg_keys_58421f8f96795607: function(arg0) {
            const ret = Object.keys(arg0);
            return ret;
        },
        __wbg_length_1f0964f4a5e2c6d8: function(arg0) {
            const ret = arg0.length;
            return ret;
        },
        __wbg_length_370319915dc99107: function(arg0) {
            const ret = arg0.length;
            return ret;
        },
        __wbg_length_81804e6c5f144937: function(arg0) {
            const ret = arg0.length;
            return ret;
        },
        __wbg_load_209206003cdf5be2: function() { return handleError(function (arg0, arg1) {
            const ret = Atomics.load(arg0, arg1 >>> 0);
            return ret;
        }, arguments); },
        __wbg_log_d267660666346fb3: function(arg0) {
            console.log(arg0);
        },
        __wbg_msCrypto_bd5a034af96bcba6: function(arg0) {
            const ret = arg0.msCrypto;
            return ret;
        },
        __wbg_name_9d2bcd24d4433cef: function(arg0, arg1) {
            const ret = arg1.name;
            const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len1 = WASM_VECTOR_LEN;
            getDataViewMemory0().setInt32(arg0 + 4 * 1, len1, true);
            getDataViewMemory0().setInt32(arg0 + 4 * 0, ptr1, true);
        },
        __wbg_new_0dc07b435d476dbd: function() { return handleError(function (arg0) {
            const ret = new WebAssembly.Table(arg0);
            return ret;
        }, arguments); },
        __wbg_new_227d7c05414eb861: function() {
            const ret = new Error();
            return ret;
        },
        __wbg_new_32b398fb48b6d94a: function() {
            const ret = new Array();
            return ret;
        },
        __wbg_new_4339b2a2675a03e3: function() { return handleError(function () {
            const ret = new AbortController();
            return ret;
        }, arguments); },
        __wbg_new_711fb31c64c1c363: function() { return handleError(function (arg0) {
            const ret = new WebAssembly.Module(arg0);
            return ret;
        }, arguments); },
        __wbg_new_944c2b5ed6653041: function() { return handleError(function (arg0, arg1) {
            const ret = new WebAssembly.Instance(arg0, arg1);
            return ret;
        }, arguments); },
        __wbg_new_aec3e25493d729fe: function(arg0, arg1) {
            try {
                var state0 = {a: arg0, b: arg1};
                var cb0 = (arg0, arg1) => {
                    const a = state0.a;
                    state0.a = 0;
                    try {
                        return wasm_bindgen__convert__closures_____invoke__h0b706747458e1fca(a, state0.b, arg0, arg1);
                    } finally {
                        state0.a = a;
                    }
                };
                const ret = new Promise(cb0);
                return ret;
            } finally {
                state0.a = 0;
            }
        },
        __wbg_new_bf8729ffe10e9ee7: function() { return handleError(function (arg0, arg1) {
            const ret = new WebSocket(getStringFromWasm0(arg0, arg1));
            return ret;
        }, arguments); },
        __wbg_new_cd45aabdf6073e84: function(arg0) {
            const ret = new Uint8Array(arg0);
            return ret;
        },
        __wbg_new_da52cf8fe3429cb2: function() {
            const ret = new Object();
            return ret;
        },
        __wbg_new_from_slice_77cdfb7977362f3c: function(arg0, arg1) {
            const ret = new Uint8Array(getArrayU8FromWasm0(arg0, arg1));
            return ret;
        },
        __wbg_new_typed_1824d93f294193e5: function(arg0, arg1) {
            try {
                var state0 = {a: arg0, b: arg1};
                var cb0 = (arg0, arg1) => {
                    const a = state0.a;
                    state0.a = 0;
                    try {
                        return wasm_bindgen__convert__closures_____invoke__h0b706747458e1fca(a, state0.b, arg0, arg1);
                    } finally {
                        state0.a = a;
                    }
                };
                const ret = new Promise(cb0);
                return ret;
            } finally {
                state0.a = 0;
            }
        },
        __wbg_new_with_byte_offset_and_length_1715a6d19433f257: function(arg0, arg1, arg2) {
            const ret = new Int32Array(arg0, arg1 >>> 0, arg2 >>> 0);
            return ret;
        },
        __wbg_new_with_byte_offset_and_length_1fdfe3033ce1dccd: function(arg0, arg1, arg2) {
            const ret = new Float32Array(arg0, arg1 >>> 0, arg2 >>> 0);
            return ret;
        },
        __wbg_new_with_byte_offset_and_length_54c7724ee3ec7d82: function(arg0, arg1, arg2) {
            const ret = new Uint8Array(arg0, arg1 >>> 0, arg2 >>> 0);
            return ret;
        },
        __wbg_new_with_length_3709f79f83165acf: function(arg0) {
            const ret = new BigUint64Array(arg0 >>> 0);
            return ret;
        },
        __wbg_new_with_length_e6785c33c8e4cce8: function(arg0) {
            const ret = new Uint8Array(arg0 >>> 0);
            return ret;
        },
        __wbg_new_with_options_6b48999e016c6fc6: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = new Worker(getStringFromWasm0(arg0, arg1), arg2);
            return ret;
        }, arguments); },
        __wbg_new_with_str_and_init_d95cbe11ce28e65e: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = new Request(getStringFromWasm0(arg0, arg1), arg2);
            return ret;
        }, arguments); },
        __wbg_node_84ea875411254db1: function(arg0) {
            const ret = arg0.node;
            return ret;
        },
        __wbg_now_390768da5ee9e776: function(arg0) {
            const ret = arg0.now();
            return ret;
        },
        __wbg_now_86c0d4ba3fa605b8: function() {
            const ret = Date.now();
            return ret;
        },
        __wbg_objectStore_d5f47956b6c741e3: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = arg0.objectStore(getStringFromWasm0(arg1, arg2));
            return ret;
        }, arguments); },
        __wbg_of_5f1b88183ddb5d94: function(arg0, arg1) {
            const ret = Array.of(arg0, arg1);
            return ret;
        },
        __wbg_of_b0cd2e09b31a9684: function(arg0, arg1, arg2) {
            const ret = Array.of(arg0, arg1, arg2);
            return ret;
        },
        __wbg_open_72e5234a49d5f85d: function() { return handleError(function (arg0, arg1, arg2, arg3) {
            const ret = arg0.open(getStringFromWasm0(arg1, arg2), arg3 >>> 0);
            return ret;
        }, arguments); },
        __wbg_ownedClockOriginBytes_2d4d6c614e78e9d9: function() { return handleError(function (arg0, arg1) {
            const ret = ownedClockOriginBytes(arg0, arg1 >>> 0);
            return ret;
        }, arguments); },
        __wbg_parse_1c0d8a8656d7e016: function() { return handleError(function (arg0, arg1) {
            const ret = JSON.parse(getStringFromWasm0(arg0, arg1));
            return ret;
        }, arguments); },
        __wbg_performance_3ef602e13d6c3b56: function(arg0) {
            const ret = arg0.performance;
            return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
        },
        __wbg_performance_4b767c567e1a406b: function(arg0) {
            const ret = arg0.performance;
            return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
        },
        __wbg_postMessage_56396682c54d5757: function() { return handleError(function (arg0, arg1) {
            arg0.postMessage(arg1);
        }, arguments); },
        __wbg_process_44c7a14e11e9f69e: function(arg0) {
            const ret = arg0.process;
            return ret;
        },
        __wbg_prototypesetcall_4770620bbe4688a0: function(arg0, arg1, arg2) {
            Uint8Array.prototype.set.call(getArrayU8FromWasm0(arg0, arg1), arg2);
        },
        __wbg_push_d2ae3af0c1217ae6: function(arg0, arg1) {
            const ret = arg0.push(arg1);
            return ret;
        },
        __wbg_put_a368805e3dcab3a7: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = arg0.put(arg1, arg2);
            return ret;
        }, arguments); },
        __wbg_queueMicrotask_0ab5b2d2393e99b9: function(arg0) {
            const ret = arg0.queueMicrotask;
            return ret;
        },
        __wbg_queueMicrotask_6a09b7bc46549209: function(arg0) {
            queueMicrotask(arg0);
        },
        __wbg_randomFillSync_6c25eac9869eb53c: function() { return handleError(function (arg0, arg1) {
            arg0.randomFillSync(arg1);
        }, arguments); },
        __wbg_readyState_50bc38c2a9e83db6: function(arg0) {
            const ret = arg0.readyState;
            return ret;
        },
        __wbg_require_b4edbdcf3e2a1ef0: function() { return handleError(function () {
            const ret = module.require;
            return ret;
        }, arguments); },
        __wbg_resolve_2191a4dfe481c25b: function(arg0) {
            const ret = Promise.resolve(arg0);
            return ret;
        },
        __wbg_result_2b1294a2bf8dc773: function() { return handleError(function (arg0) {
            const ret = arg0.result;
            return ret;
        }, arguments); },
        __wbg_send_a321b376d40ec867: function() { return handleError(function (arg0, arg1, arg2) {
            arg0.send(getArrayU8FromWasm0(arg1, arg2));
        }, arguments); },
        __wbg_setTimeout_6928223bf8fbd91a: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = arg0.setTimeout(arg1, arg2);
            return ret;
        }, arguments); },
        __wbg_setTimeout_cfa2cf195c3738db: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = arg0.setTimeout(arg1, arg2);
            return ret;
        }, arguments); },
        __wbg_set_0de9c62c23d04ad5: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4) {
            arg0.set(getStringFromWasm0(arg1, arg2), getStringFromWasm0(arg3, arg4));
        }, arguments); },
        __wbg_set_4d7dd76f3dae2926: function(arg0, arg1, arg2) {
            arg0.set(getArrayU8FromWasm0(arg1, arg2));
        },
        __wbg_set_5d8eaa6b2caf4444: function() { return handleError(function (arg0, arg1, arg2) {
            arg0.set(arg1 >>> 0, arg2);
        }, arguments); },
        __wbg_set_61e45ae8061eca11: function(arg0, arg1, arg2) {
            arg0.set(arg1, arg2 >>> 0);
        },
        __wbg_set_8535240470bf2500: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = Reflect.set(arg0, arg1, arg2);
            return ret;
        }, arguments); },
        __wbg_set_binaryType_a37b086c78ca7c29: function(arg0, arg1) {
            arg0.binaryType = __wbindgen_enum_BinaryType[arg1];
        },
        __wbg_set_body_029f2d171e0a005f: function(arg0, arg1) {
            arg0.body = arg1;
        },
        __wbg_set_eeaf6f49bd2bf077: function() { return handleError(function (arg0, arg1, arg2) {
            arg0.set(arg1 >>> 0, arg2);
        }, arguments); },
        __wbg_set_index_c0ab70cbaf022bbb: function(arg0, arg1, arg2) {
            arg0[arg1 >>> 0] = BigInt.asUintN(64, arg2);
        },
        __wbg_set_index_f15f4feb1d940b8c: function(arg0, arg1, arg2) {
            arg0[arg1 >>> 0] = arg2;
        },
        __wbg_set_method_5532d59b92d76467: function(arg0, arg1, arg2) {
            arg0.method = getStringFromWasm0(arg1, arg2);
        },
        __wbg_set_name_9ee85c4227217134: function(arg0, arg1, arg2) {
            arg0.name = getStringFromWasm0(arg1, arg2);
        },
        __wbg_set_onabort_e8ad31807de2db24: function(arg0, arg1) {
            arg0.onabort = arg1;
        },
        __wbg_set_onclose_f706475385ecce07: function(arg0, arg1) {
            arg0.onclose = arg1;
        },
        __wbg_set_oncomplete_e6abb66d0ad42731: function(arg0, arg1) {
            arg0.oncomplete = arg1;
        },
        __wbg_set_onerror_3488a474171ed56d: function(arg0, arg1) {
            arg0.onerror = arg1;
        },
        __wbg_set_onerror_9f5773fd31512333: function(arg0, arg1) {
            arg0.onerror = arg1;
        },
        __wbg_set_onerror_cc3a477eed014488: function(arg0, arg1) {
            arg0.onerror = arg1;
        },
        __wbg_set_onerror_f8d31be44335c633: function(arg0, arg1) {
            arg0.onerror = arg1;
        },
        __wbg_set_onmessage_57d6a01ac0bfd3a3: function(arg0, arg1) {
            arg0.onmessage = arg1;
        },
        __wbg_set_onmessage_836d2f72130b4706: function(arg0, arg1) {
            arg0.onmessage = arg1;
        },
        __wbg_set_onopen_4f65470ae522a61a: function(arg0, arg1) {
            arg0.onopen = arg1;
        },
        __wbg_set_onsuccess_cd0c3642a2873e66: function(arg0, arg1) {
            arg0.onsuccess = arg1;
        },
        __wbg_set_onupgradeneeded_7b2cf4ba1c57e655: function(arg0, arg1) {
            arg0.onupgradeneeded = arg1;
        },
        __wbg_set_onversionchange_c4d25c90ac386854: function(arg0, arg1) {
            arg0.onversionchange = arg1;
        },
        __wbg_set_signal_c4ef8faddb4c1446: function(arg0, arg1) {
            arg0.signal = arg1;
        },
        __wbg_set_type_e30b9a6650be2f07: function(arg0, arg1) {
            arg0.type = __wbindgen_enum_WorkerType[arg1];
        },
        __wbg_signal_dad7cb35193abd31: function(arg0) {
            const ret = arg0.signal;
            return ret;
        },
        __wbg_stack_3b0d974bbf31e44f: function(arg0, arg1) {
            const ret = arg1.stack;
            const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len1 = WASM_VECTOR_LEN;
            getDataViewMemory0().setInt32(arg0 + 4 * 1, len1, true);
            getDataViewMemory0().setInt32(arg0 + 4 * 0, ptr1, true);
        },
        __wbg_static_accessor_GLOBAL_4ef717fb391d88b7: function() {
            const ret = typeof global === 'undefined' ? null : global;
            return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
        },
        __wbg_static_accessor_GLOBAL_THIS_8d1badc68b5a74f4: function() {
            const ret = typeof globalThis === 'undefined' ? null : globalThis;
            return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
        },
        __wbg_static_accessor_SELF_146583524fe1469b: function() {
            const ret = typeof self === 'undefined' ? null : self;
            return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
        },
        __wbg_static_accessor_WINDOW_f2829a2234d7819e: function() {
            const ret = typeof window === 'undefined' ? null : window;
            return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
        },
        __wbg_status_c45b3b9b3033184a: function(arg0) {
            const ret = arg0.status;
            return ret;
        },
        __wbg_store_d936663b08dcfdea: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = Atomics.store(arg0, arg1 >>> 0, arg2);
            return ret;
        }, arguments); },
        __wbg_sub_935ae32d3e4fb0d1: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = Atomics.sub(arg0, arg1 >>> 0, arg2);
            return ret;
        }, arguments); },
        __wbg_subarray_3ed232c8a6baee09: function(arg0, arg1, arg2) {
            const ret = arg0.subarray(arg1 >>> 0, arg2 >>> 0);
            return ret;
        },
        __wbg_target_e759594a8d965ed7: function(arg0) {
            const ret = arg0.target;
            return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
        },
        __wbg_terminate_13d19661bbbf7d2b: function(arg0) {
            arg0.terminate();
        },
        __wbg_then_16d107c451e9905d: function(arg0, arg1, arg2) {
            const ret = arg0.then(arg1, arg2);
            return ret;
        },
        __wbg_then_6ec10ae38b3e92f7: function(arg0, arg1) {
            const ret = arg0.then(arg1);
            return ret;
        },
        __wbg_transaction_a00de84491e23887: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = arg0.transaction(getStringFromWasm0(arg1, arg2));
            return ret;
        }, arguments); },
        __wbg_versions_276b2795b1c6a219: function(arg0) {
            const ret = arg0.versions;
            return ret;
        },
        __wbg_warn_b1370d804fa3e259: function(arg0) {
            console.warn(arg0);
        },
        __wbg_wasmgputransport_new: function(arg0) {
            const ret = WasmGpuTransport.__wrap(arg0);
            return ret;
        },
        __wbg_wasmlinux_new: function(arg0) {
            const ret = WasmLinux.__wrap(arg0);
            return ret;
        },
        __wbindgen_cast_0000000000000001: function(arg0, arg1) {
            // Cast intrinsic for `Closure(Closure { owned: true, function: Function { arguments: [Externref], shim_idx: 40, ret: Result(Unit), inner_ret: Some(Result(Unit)) }, mutable: true }) -> Externref`.
            const ret = makeMutClosure(arg0, arg1, wasm_bindgen__convert__closures_____invoke__h53288473eff8cf56);
            return ret;
        },
        __wbindgen_cast_0000000000000002: function(arg0, arg1) {
            // Cast intrinsic for `Closure(Closure { owned: true, function: Function { arguments: [NamedExternref("ErrorEvent")], shim_idx: 103, ret: Unit, inner_ret: Some(Unit) }, mutable: true }) -> Externref`.
            const ret = makeMutClosure(arg0, arg1, wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714);
            return ret;
        },
        __wbindgen_cast_0000000000000003: function(arg0, arg1) {
            // Cast intrinsic for `Closure(Closure { owned: true, function: Function { arguments: [NamedExternref("Event")], shim_idx: 103, ret: Unit, inner_ret: Some(Unit) }, mutable: true }) -> Externref`.
            const ret = makeMutClosure(arg0, arg1, wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714_2);
            return ret;
        },
        __wbindgen_cast_0000000000000004: function(arg0, arg1) {
            // Cast intrinsic for `Closure(Closure { owned: true, function: Function { arguments: [NamedExternref("IDBVersionChangeEvent")], shim_idx: 103, ret: Unit, inner_ret: Some(Unit) }, mutable: true }) -> Externref`.
            const ret = makeMutClosure(arg0, arg1, wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714_3);
            return ret;
        },
        __wbindgen_cast_0000000000000005: function(arg0, arg1) {
            // Cast intrinsic for `Closure(Closure { owned: true, function: Function { arguments: [NamedExternref("MessageEvent")], shim_idx: 103, ret: Unit, inner_ret: Some(Unit) }, mutable: true }) -> Externref`.
            const ret = makeMutClosure(arg0, arg1, wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714_4);
            return ret;
        },
        __wbindgen_cast_0000000000000006: function(arg0, arg1) {
            // Cast intrinsic for `Closure(Closure { owned: true, function: Function { arguments: [], shim_idx: 124, ret: Unit, inner_ret: Some(Unit) }, mutable: true }) -> Externref`.
            const ret = makeMutClosure(arg0, arg1, wasm_bindgen__convert__closures_____invoke__h4eecf702a8348cd1);
            return ret;
        },
        __wbindgen_cast_0000000000000007: function(arg0) {
            // Cast intrinsic for `F64 -> Externref`.
            const ret = arg0;
            return ret;
        },
        __wbindgen_cast_0000000000000008: function(arg0, arg1) {
            // Cast intrinsic for `Ref(Slice(U32)) -> NamedExternref("Uint32Array")`.
            const ret = getArrayU32FromWasm0(arg0, arg1);
            return ret;
        },
        __wbindgen_cast_0000000000000009: function(arg0, arg1) {
            // Cast intrinsic for `Ref(Slice(U8)) -> NamedExternref("Uint8Array")`.
            const ret = getArrayU8FromWasm0(arg0, arg1);
            return ret;
        },
        __wbindgen_cast_000000000000000a: function(arg0, arg1) {
            // Cast intrinsic for `Ref(String) -> Externref`.
            const ret = getStringFromWasm0(arg0, arg1);
            return ret;
        },
        __wbindgen_init_externref_table: function() {
            const table = wasm.__wbindgen_externrefs;
            const offset = table.grow(4);
            table.set(0, undefined);
            table.set(offset + 0, undefined);
            table.set(offset + 1, null);
            table.set(offset + 2, true);
            table.set(offset + 3, false);
        },
    };
    return {
        __proto__: null,
        "./wasm_vm_wasm_bg.js": import0,
        "./snippets/wasm-vm-wasm-0a6604668439f3ad/inline1.js": import1,
        "./snippets/wasm-vm-wasm-0a6604668439f3ad/inline2.js": import2,
    };
}

function wasm_bindgen__convert__closures_____invoke__h4eecf702a8348cd1(arg0, arg1) {
    wasm.wasm_bindgen__convert__closures_____invoke__h4eecf702a8348cd1(arg0, arg1);
}

function wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714(arg0, arg1, arg2) {
    wasm.wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714(arg0, arg1, arg2);
}

function wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714_2(arg0, arg1, arg2) {
    wasm.wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714_2(arg0, arg1, arg2);
}

function wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714_3(arg0, arg1, arg2) {
    wasm.wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714_3(arg0, arg1, arg2);
}

function wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714_4(arg0, arg1, arg2) {
    wasm.wasm_bindgen__convert__closures_____invoke__h76d79cd2a4d7a714_4(arg0, arg1, arg2);
}

function wasm_bindgen__convert__closures_____invoke__h53288473eff8cf56(arg0, arg1, arg2) {
    const ret = wasm.wasm_bindgen__convert__closures_____invoke__h53288473eff8cf56(arg0, arg1, arg2);
    if (ret[1]) {
        throw takeFromExternrefTable0(ret[0]);
    }
}

function wasm_bindgen__convert__closures_____invoke__h0b706747458e1fca(arg0, arg1, arg2, arg3) {
    wasm.wasm_bindgen__convert__closures_____invoke__h0b706747458e1fca(arg0, arg1, arg2, arg3);
}


const __wbindgen_enum_BinaryType = ["blob", "arraybuffer"];


const __wbindgen_enum_WorkerType = ["classic", "module"];
const FileSha256Finalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_filesha256_free(ptr, 1));
const SessionDeviceLeaseFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_sessiondevicelease_free(ptr, 1));
const SessionNetworkLeaseFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_sessionnetworklease_free(ptr, 1));
const SessionSourceProbeFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_sessionsourceprobe_free(ptr, 1));
const SnapshotBufferFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_snapshotbuffer_free(ptr, 1));
const WasmGpuTransportFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_wasmgputransport_free(ptr, 1));
const WasmLinuxFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_wasmlinux_free(ptr, 1));
const WasmMachineFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_wasmmachine_free(ptr, 1));

function addToExternrefTable0(obj) {
    const idx = wasm.__externref_table_alloc();
    wasm.__wbindgen_externrefs.set(idx, obj);
    return idx;
}

function _assertClass(instance, klass) {
    if (!(instance instanceof klass)) {
        throw new Error(`expected instance of ${klass.name}`);
    }
}

const CLOSURE_DTORS = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(state => wasm.__wbindgen_destroy_closure(state.a, state.b));

function debugString(val) {
    // primitive types
    const type = typeof val;
    if (type == 'number' || type == 'boolean' || val == null) {
        return  `${val}`;
    }
    if (type == 'string') {
        return `"${val}"`;
    }
    if (type == 'symbol') {
        const description = val.description;
        if (description == null) {
            return 'Symbol';
        } else {
            return `Symbol(${description})`;
        }
    }
    if (type == 'function') {
        const name = val.name;
        if (typeof name == 'string' && name.length > 0) {
            return `Function(${name})`;
        } else {
            return 'Function';
        }
    }
    // objects
    if (Array.isArray(val)) {
        const length = val.length;
        let debug = '[';
        if (length > 0) {
            debug += debugString(val[0]);
        }
        for(let i = 1; i < length; i++) {
            debug += ', ' + debugString(val[i]);
        }
        debug += ']';
        return debug;
    }
    // Test for built-in
    const builtInMatches = /\[object ([^\]]+)\]/.exec(toString.call(val));
    let className;
    if (builtInMatches && builtInMatches.length > 1) {
        className = builtInMatches[1];
    } else {
        // Failed to match the standard '[object ClassName]'
        return toString.call(val);
    }
    if (className == 'Object') {
        // we're a user defined class or Object
        // JSON.stringify avoids problems with cycles, and is generally much
        // easier than looping through ownProperties of `val`.
        try {
            return 'Object(' + JSON.stringify(val) + ')';
        } catch (_) {
            return 'Object';
        }
    }
    // errors
    if (val instanceof Error) {
        return `${val.name}: ${val.message}\n${val.stack}`;
    }
    // TODO we could test for more things here, like `Set`s and `Map`s.
    return className;
}

function getArrayU32FromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    return getUint32ArrayMemory0().subarray(ptr / 4, ptr / 4 + len);
}

function getArrayU8FromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    return getUint8ArrayMemory0().subarray(ptr / 1, ptr / 1 + len);
}

let cachedDataViewMemory0 = null;
function getDataViewMemory0() {
    if (cachedDataViewMemory0 === null || cachedDataViewMemory0.buffer.detached === true || (cachedDataViewMemory0.buffer.detached === undefined && cachedDataViewMemory0.buffer !== wasm.memory.buffer)) {
        cachedDataViewMemory0 = new DataView(wasm.memory.buffer);
    }
    return cachedDataViewMemory0;
}

function getStringFromWasm0(ptr, len) {
    return decodeText(ptr >>> 0, len);
}

let cachedUint32ArrayMemory0 = null;
function getUint32ArrayMemory0() {
    if (cachedUint32ArrayMemory0 === null || cachedUint32ArrayMemory0.byteLength === 0) {
        cachedUint32ArrayMemory0 = new Uint32Array(wasm.memory.buffer);
    }
    return cachedUint32ArrayMemory0;
}

let cachedUint8ArrayMemory0 = null;
function getUint8ArrayMemory0() {
    if (cachedUint8ArrayMemory0 === null || cachedUint8ArrayMemory0.byteLength === 0) {
        cachedUint8ArrayMemory0 = new Uint8Array(wasm.memory.buffer);
    }
    return cachedUint8ArrayMemory0;
}

function handleError(f, args) {
    try {
        return f.apply(this, args);
    } catch (e) {
        const idx = addToExternrefTable0(e);
        wasm.__wbindgen_exn_store(idx);
    }
}

function isLikeNone(x) {
    return x === undefined || x === null;
}

function makeMutClosure(arg0, arg1, f) {
    const state = { a: arg0, b: arg1, cnt: 1 };
    const real = (...args) => {

        // First up with a closure we increment the internal reference
        // count. This ensures that the Rust closure environment won't
        // be deallocated while we're invoking it.
        state.cnt++;
        const a = state.a;
        state.a = 0;
        try {
            return f(a, state.b, ...args);
        } finally {
            state.a = a;
            real._wbg_cb_unref();
        }
    };
    real._wbg_cb_unref = () => {
        if (--state.cnt === 0) {
            wasm.__wbindgen_destroy_closure(state.a, state.b);
            state.a = 0;
            CLOSURE_DTORS.unregister(state);
        }
    };
    CLOSURE_DTORS.register(real, state, state);
    return real;
}

function passArray32ToWasm0(arg, malloc) {
    const ptr = malloc(arg.length * 4, 4) >>> 0;
    getUint32ArrayMemory0().set(arg, ptr / 4);
    WASM_VECTOR_LEN = arg.length;
    return ptr;
}

function passArray8ToWasm0(arg, malloc) {
    const ptr = malloc(arg.length * 1, 1) >>> 0;
    getUint8ArrayMemory0().set(arg, ptr / 1);
    WASM_VECTOR_LEN = arg.length;
    return ptr;
}

function passStringToWasm0(arg, malloc, realloc) {
    if (realloc === undefined) {
        const buf = cachedTextEncoder.encode(arg);
        const ptr = malloc(buf.length, 1) >>> 0;
        getUint8ArrayMemory0().subarray(ptr, ptr + buf.length).set(buf);
        WASM_VECTOR_LEN = buf.length;
        return ptr;
    }

    let len = arg.length;
    let ptr = malloc(len, 1) >>> 0;

    const mem = getUint8ArrayMemory0();

    let offset = 0;

    for (; offset < len; offset++) {
        const code = arg.charCodeAt(offset);
        if (code > 0x7F) break;
        mem[ptr + offset] = code;
    }
    if (offset !== len) {
        if (offset !== 0) {
            arg = arg.slice(offset);
        }
        ptr = realloc(ptr, len, len = offset + arg.length * 3, 1) >>> 0;
        const view = getUint8ArrayMemory0().subarray(ptr + offset, ptr + len);
        const ret = cachedTextEncoder.encodeInto(arg, view);

        offset += ret.written;
        ptr = realloc(ptr, len, offset, 1) >>> 0;
    }

    WASM_VECTOR_LEN = offset;
    return ptr;
}

function takeFromExternrefTable0(idx) {
    const value = wasm.__wbindgen_externrefs.get(idx);
    wasm.__externref_table_dealloc(idx);
    return value;
}

let cachedTextDecoder = new TextDecoder('utf-8', { ignoreBOM: true, fatal: true });
cachedTextDecoder.decode();
const MAX_SAFARI_DECODE_BYTES = 2146435072;
let numBytesDecoded = 0;
function decodeText(ptr, len) {
    numBytesDecoded += len;
    if (numBytesDecoded >= MAX_SAFARI_DECODE_BYTES) {
        cachedTextDecoder = new TextDecoder('utf-8', { ignoreBOM: true, fatal: true });
        cachedTextDecoder.decode();
        numBytesDecoded = len;
    }
    return cachedTextDecoder.decode(getUint8ArrayMemory0().subarray(ptr, ptr + len));
}

const cachedTextEncoder = new TextEncoder();

if (!('encodeInto' in cachedTextEncoder)) {
    cachedTextEncoder.encodeInto = function (arg, view) {
        const buf = cachedTextEncoder.encode(arg);
        view.set(buf);
        return {
            read: arg.length,
            written: buf.length
        };
    };
}

let WASM_VECTOR_LEN = 0;

let wasmModule, wasmInstance, wasm;
function __wbg_finalize_init(instance, module) {
    wasmInstance = instance;
    wasm = instance.exports;
    wasmModule = module;
    cachedDataViewMemory0 = null;
    cachedUint32ArrayMemory0 = null;
    cachedUint8ArrayMemory0 = null;
    wasm.__wbindgen_start();
    return wasm;
}

async function __wbg_load(module, imports) {
    if (typeof Response === 'function' && module instanceof Response) {
        if (typeof WebAssembly.instantiateStreaming === 'function') {
            try {
                return await WebAssembly.instantiateStreaming(module, imports);
            } catch (e) {
                const validResponse = module.ok && expectedResponseType(module.type);

                if (validResponse && module.headers.get('Content-Type') !== 'application/wasm') {
                    console.warn("`WebAssembly.instantiateStreaming` failed because your server does not serve Wasm with `application/wasm` MIME type. Falling back to `WebAssembly.instantiate` which is slower. Original error:\n", e);

                } else { throw e; }
            }
        }

        const bytes = await module.arrayBuffer();
        return await WebAssembly.instantiate(bytes, imports);
    } else {
        const instance = await WebAssembly.instantiate(module, imports);

        if (instance instanceof WebAssembly.Instance) {
            return { instance, module };
        } else {
            return instance;
        }
    }

    function expectedResponseType(type) {
        switch (type) {
            case 'basic': case 'cors': case 'default': return true;
        }
        return false;
    }
}

function initSync(module) {
    if (wasm !== undefined) return wasm;


    if (module !== undefined) {
        if (Object.getPrototypeOf(module) === Object.prototype) {
            ({module} = module)
        } else {
            console.warn('using deprecated parameters for `initSync()`; pass a single object instead')
        }
    }

    const imports = __wbg_get_imports();
    if (!(module instanceof WebAssembly.Module)) {
        module = new WebAssembly.Module(module);
    }
    const instance = new WebAssembly.Instance(module, imports);
    return __wbg_finalize_init(instance, module);
}

async function __wbg_init(module_or_path) {
    if (wasm !== undefined) return wasm;


    if (module_or_path !== undefined) {
        if (Object.getPrototypeOf(module_or_path) === Object.prototype) {
            ({module_or_path} = module_or_path)
        } else {
            console.warn('using deprecated parameters for the initialization function; pass a single object instead')
        }
    }

    if (module_or_path === undefined) {
        module_or_path = new URL('wasm_vm_wasm_bg.wasm', import.meta.url);
    }
    const imports = __wbg_get_imports();

    if (typeof module_or_path === 'string' || (typeof Request === 'function' && module_or_path instanceof Request) || (typeof URL === 'function' && module_or_path instanceof URL)) {
        module_or_path = fetch(module_or_path);
    }

    const { instance, module } = await __wbg_load(await module_or_path, imports);

    return __wbg_finalize_init(instance, module);
}

export { initSync, __wbg_init as default };
