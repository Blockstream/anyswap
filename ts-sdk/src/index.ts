/**
 * AnySwap SDK for swaps between Lightning and on-chain Bitcoin or Liquid: the
 * Rust SDK compiled to wasm, with its types declared from the Rust ones.
 * `await initializeWasm()` once before using anything else.
 *
 * - {@link Driver} runs every swap: creates it, funds or pays it, claims or
 *   refunds it, and keeps its record in a {@link SwapStore}.
 * - {@link AnySwapClient} is the server client, the driver's
 *   {@link ServerClient}, and {@link WebSocketSignals} its push channel.
 * - {@link BitcoinEsplora} and {@link LiquidEsplora} are the driver's
 *   {@link ChainClient}s.
 * - {@link Wallet} derives every swap's keys from a mnemonic, and
 *   {@link SwapContext} holds it with the Liquid parameters.
 *
 * Each of the driver's clients and its store can be an object of your own
 * with the same methods instead.
 *
 * @packageDocumentation
 */

import {
  Updates,
  isAnySwapError as anySwapErrorIn,
  isDriverError as driverErrorIn,
  type AnySwapError,
  type DriverError,
} from "@blockstream/anyswap-wasm";

import { isWasmInitialized } from "./wasm";

export {
  AnySwapClient,
  BitcoinEsplora,
  Driver,
  LiquidEsplora,
  MemoryStore,
  RestoreFailure,
  RestoreReport,
  SwapContext,
  SwapHandle,
  Updates,
  Wallet,
  amountMsatFromInvoice,
  checkInvoice,
  claimFee,
  expiryAtFromInvoice,
  generateMnemonic,
  networkFromInvoice,
  newSwapId,
  paymentHashFromInvoice,
  protocolVersion,
  quote,
  swapFee,
  validateMnemonic,
} from "@blockstream/anyswap-wasm";
export type {
  AnySwapError,
  AssetPolicyResponse,
  CancelReason,
  CancelRequest,
  Cancellation,
  Chain,
  ChainClient,
  ChainConfig,
  ChainPolicyResponse,
  CreateSwapRequest,
  Destinations,
  DriverConfig,
  DriverError,
  DriverErrorCode,
  Status as DriverStatus,
  Endpoint,
  ErrorCode,
  ErrorResponse,
  FeeEstimate,
  Fund,
  FundState,
  Height,
  History,
  HistoryTx,
  InfoResponse,
  InitInput,
  Integrator,
  IntegratorPolicyResponse,
  IntegratorTerms,
  LightningPolicyResponse,
  Outpoint,
  Pagination,
  Policy,
  PublicKey,
  Quote,
  RevealClaimRequest,
  RevealPreimageRequest,
  RunState,
  SecretKey,
  Sent,
  ServerCancel,
  ServerClient,
  Signals,
  SwapFilter,
  SwapListResponse,
  SwapClaim,
  SwapNetwork,
  SwapRecord,
  SwapState,
  SwapStateUpdate,
  SwapStore,
  SwapType,
  TargetAmount,
  TimeoutResponse,
  Timestamp,
  Uuid,
} from "@blockstream/anyswap-wasm";
export { WebSocketSignals, type WebSocketSignalsOptions } from "./signals";
export { initializeWasm, isWasmInitialized } from "./wasm";

// wasm-bindgen cannot key a method by a symbol; the bindings declare it.
Updates.prototype[Symbol.asyncIterator] = async function* (this: Updates) {
  for (let swap = await this.next(); swap; swap = await this.next()) {
    yield swap;
  }
};

/** Whether `e` is a {@link DriverError}; narrows it in a `catch`. */
export function isDriverError(e: unknown): e is DriverError {
  // Nothing throws one before the wasm is up, and the check runs in it.
  return isWasmInitialized() && driverErrorIn(e);
}

/** Whether `e` is an {@link AnySwapError}; narrows it in a `catch`. */
export function isAnySwapError(e: unknown): e is AnySwapError {
  return isWasmInitialized() && anySwapErrorIn(e);
}
