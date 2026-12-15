// @ts-nocheck

// What the page implements for the driver, and the error it throws. Pasted
// verbatim into the generated `.d.ts`: declarations only. The objects that
// cross it, such as `SwapRecord` and `History`, are declared from the Rust
// types beside it.

/**
 * The server API as the driver calls it, over the wire objects as they are:
 * `AnySwapClient`, or one of your own. Amounts in a body are decimal strings,
 * as on the wire; every integer is a number. A throw with a numeric `status`
 * is the server's answer, its `code` the server's error code, as an
 * `AnySwapError` carries them; any other throw is the server being
 * unreachable.
 */
export interface ServerClient {
  getInfo(): Promise<InfoResponse>;
  /**
   * Sends `integratorJwt`, when there is one, in the
   * `X-Anyswap-Integrator-Jwt` header.
   */
  createSwap(body: CreateSwapRequest, integratorJwt?: string): Promise<void>;
  getSwap(swapId: string): Promise<SwapState>;
  listSwaps(filter: SwapFilter): Promise<SwapListResponse>;
  cancel(swapId: string, body: CancelRequest): Promise<void>;
  revealClaim(swapId: string, body: RevealClaimRequest): Promise<void>;
  revealPreimage(swapId: string, body: RevealPreimageRequest): Promise<void>;
}

/**
 * Query and broadcast on one chain. A throw fails the pass, and the next pass
 * asks again. Bound each request you make, such as `fetch` with
 * `AbortSignal.timeout`: the driver waits on a call for as long as it takes,
 * since a history read may need many requests, and it passes swaps one at a
 * time, each under its lock. Keep a body by txid only once it is confirmed: a
 * txid leaves out the witness, so an unconfirmed body can differ from the one
 * a block confirms.
 */
export interface ChainClient {
  getHeight(): Promise<number>;
  /**
   * Estimate for confirmation within `target` blocks, in sat/vB. Throws when
   * the backend has none.
   */
  getFeeRate(target: number): Promise<number>;
  /**
   * Every transaction paying or spending `address`, the mempool's by txid as
   * the listing names them, without a request each.
   */
  addressHistory(address: string): Promise<History>;
  /**
   * The transaction spending output `vout` of `txid`, mempool included, or
   * `undefined` while it is unspent: Esplora's `/tx/:txid/outspend/:vout`
   * with the spending transaction fetched. Read from the output itself, so it
   * is found however many other transactions crowd the address's history.
   */
  outspend(txid: string, vout: number): Promise<HistoryTx | undefined>;
  /** Broadcasts a signed transaction and returns its txid. */
  broadcast(txHex: string): Promise<string>;
}

/**
 * Durable swap records, wanted by id and nothing else. Back it with anything
 * that outlives the page, keeping each record as the object given: a future
 * SDK can upgrade old records only if they kept their self-describing form.
 * Must resolve promptly: the driver waits on each call while it holds the
 * swap's lock.
 */
export interface SwapStore {
  /** Replaces any record already stored under the same `swapId`. */
  save(record: SwapRecord): Promise<void>;
  load(swapId: string): Promise<SwapRecord | undefined>;
  /**
   * Every stored `swapId`, without reading the records, so one that fails
   * to load stops only its own swap.
   */
  list(): Promise<string[]>;
}

/** A push channel naming swaps worth reading sooner; resolves `undefined` while it is down. */
export interface Signals {
  next(): Promise<string | undefined>;
}

/**
 * Where funds land when a swap is created without an address. A throw or a
 * rejection fails whatever asked for one. Must resolve promptly: the loop
 * ticks swaps one at a time and waits on it.
 */
export interface Destinations {
  /** Where a swap-out on `chain` claims to; asked at creation. */
  claimAddress(chain: Chain): string | Promise<string>;
  /**
   * Where a swap-in on `chain` refunds to; asked once it has something
   * spendable under the script, and kept as its refund address once a refund
   * to it is out. An address of another network, or on Liquid one that is not
   * confidential, fails the refund, and the next pass asks again.
   */
  refundAddress(chain: Chain): string | Promise<string>;
}

/**
 * Your server, as the driver asks it to attribute swaps to you. A throw, a
 * rejection, or no answer within `serverTimeout` fails the create or the
 * quote that asked.
 */
export interface Integrator {
  /**
   * A JWT your server signs for `swap`, asked right before each create.
   * Sign `swap` unchanged as the JWT's `swap` claim.
   */
  getJwt(swap: SwapClaim): string | Promise<string>;
  /**
   * The user's terms for a swap from `source` to `dest`, an end being
   * Lightning when its chain is `null`; asked by each quote.
   */
  getTerms(
    source: Chain | null,
    dest: Chain | null,
  ): IntegratorTerms | Promise<IntegratorTerms>;
}

/**
 * What a driver call failed with: an `Error` with a `code` to act on and a
 * `message` to show. `retryable` means the chain or server was unreachable,
 * or the server asked to slow down, and the next call sees the same world;
 * anything else needs attention before acting again. It is no class, so tell
 * one apart with `isDriverError`, not `instanceof`.
 */
export interface DriverError extends Error {
  readonly name: "DriverError";
  readonly code: DriverErrorCode;
  readonly retryable: boolean;
  /** The HTTP status the server answered with, `undefined` when the failure is not an answer from the server. */
  readonly httpStatus: number | undefined;
}
