/**
 * Loads the bindings' wasm: browsers fetch the `.wasm` binary over HTTP, Node
 * reads it from `node_modules`. The `#wasm-loader` conditional import picks
 * the source, in `loader-browser.ts` or `loader-node.ts`.
 *
 * @packageDocumentation
 */

import init, { type InitInput } from "@blockstream/anyswap-wasm";

import { resolveWasmSource } from "#wasm-loader";

let initialized = false;
let loading: Promise<void> | undefined;

/**
 * Loads the wasm every class and function of the SDK runs on; await it once
 * before using any. A second call resolves with the first.
 *
 * @param source The wasm binary, in place of the environment's default: a
 *   CDN URL in browsers, the installed package in Node.
 */
export function initializeWasm(
  source?: InitInput | Promise<InitInput>,
): Promise<void> {
  loading ??= (async () => {
    await init({ module_or_path: await (source ?? resolveWasmSource()) });
    initialized = true;
  })().catch((e: unknown) => {
    loading = undefined;
    throw e;
  });
  return loading;
}

/** Whether {@link initializeWasm} has completed. */
export function isWasmInitialized(): boolean {
  return initialized;
}
