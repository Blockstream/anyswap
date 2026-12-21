# Changelog

## [1.16.1]

No changes.

## [1.16.0]

No changes.

## [1.15.0]

- **Breaking:** `CreateSwapRequest.webhook`, `SwapWebhook`, `SwapInWebhook`,
  `SwapOutWebhook`, `InfoResponse.webhook` and `WebhookInfo` are removed, since
  a swap can no longer register a webhook.
- **Breaking:** A SwapOut's claim pays the quote's new `claimFeeRate`
  instead of following the fee estimate, and `claimFee` is its usual cost.
  Quoting a SwapOut fails while the chain backend is unreachable, and
  `swapOut` caps `claimFeeRate` at the chain's `maxFeeRate` and refuses a
  quote without it with the new `InvalidQuote` code.
- **Breaking:** The driver's data is camelCase, such as `quote.sendAmount`,
  `record.serverStatus` and a `Funding` status's `expiresAt`, while what the
  server sends and takes, such as an `InfoResponse`, keeps the server's names.
  A store gets records with camelCase keys and still loads one saved with
  snake_case keys.
- **Breaking:** `DriverError` is an `Error` with `code`, `retryable` and
  `httpStatus`, and no longer a class, so `instanceof DriverError` does not
  compile: `isDriverError(e)` tells one apart and narrows it. An uncaught one
  prints its message and stack.
- **Breaking:** The driver's types, such as `SwapRecord`, `DriverStatus`,
  `Quote` and `Fund`, are declared from the Rust SDK's. A field an older
  record may lack is optional, such as `SwapRecord.funds` and the `fee` of a
  status; `Endpoint.chain`, `Quote.sourceChain` and `Quote.destChain` are
  `"bitcoin" | "liquid"`; and `ServerCancel.errorType` is a `string`.
- **Breaking:** The SDK is the Rust SDK compiled to wasm: `AnySwapClient`,
  `BitcoinEsplora`, `LiquidEsplora`, `Wallet`, `SwapContext` and `Driver` are
  its classes, and every type is declared from its Rust one. The
  `@blockstream/anyswap-sdk/esplora` entry point is gone, since the package
  exports the Esplora clients.
- **Breaking:** `Chain`, `SwapNetwork`, `SwapType` and `ErrorCode` are string
  unions instead of enums, so `Chain.Bitcoin` is `"bitcoin"` and
  `SwapNetwork.Regtest` is `"regtest"`.
- **Breaking:** `new AnySwapClient(url, timeout)` signs nothing, and
  `withWallet(wallet)` returns a client that does. The `fetchFn` option is
  gone: a request times out after `timeout` seconds, 30 without one.
  `getSwaps` gives way to `listSwaps`, and `subscribe` and `signals` to
  `new WebSocketSignals(client, { onConnectionChange })`.
- **Breaking:** `AnySwapError` is an `Error` with `status` and `code`, no
  longer a class with `detail`: `isAnySwapError(e)` tells one apart.
- **Breaking:** `BitcoinEsplora` and `LiquidEsplora` take a URL and a timeout
  in seconds, with no `fetch` or abort signal.
- **Breaking:** `withChain`, `withConfig` and the other `with` methods take the
  driver over and return the one to use, so chain them or assign the result.
- **Breaking:** `Driver.quote` takes each end's chain, `null` for Lightning,
  as in `quote(null, "bitcoin", target)`.
- **Breaking:** `new SwapContext(wallet).withLiquid(genesisHash, policyAsset)`
  replaces `new SwapContext(wallet, { genesisHash, policyAsset })`, and
  `LiquidParams` is gone.
- **Breaking:** `swapAmounts`, `validateInvoice`, `destAsset`, `NATIVE_ASSET`,
  `SwapEndpoint`, `SwapInStatus`, `SwapOutStatus`, `SwapStatus`,
  `SwapErrorCode`, `OutPoint` and `ApiError` are removed: a quote carries the
  fees, the function `quote` quotes from a `getInfo` answer you keep, as
  `swapAmounts` priced one, the function `checkInvoice` replaces
  `validateInvoice` and returns every check the invoice fails, each a
  `DriverError` whose code names it, and `DriverStatus` and `SwapState` type a
  swap's status.
- **Breaking:** A `ServerClient` of your own is typed by the API's types, such
  as `getInfo(): Promise<InfoResponse>`.
- **Breaking:** `AnySwapClient.listSwaps` takes a `SwapFilter`, without
  `user_id` and with arrays of statuses and cancel reasons, and the driver
  calls a `ServerClient`'s `listSwaps` with one.
- **Breaking:** `Quote.expiresAt` is removed: the server refuses a quote older
  than its `quote_ttl`, as a `DriverError` with code `QuoteExpired`.
- **Breaking:** A record written by SDK 1.2.0 no longer loads, where it loaded
  but could not be driven since 1.3.0. Finish such swaps with SDK 1.2.0.
- **Breaking:** `Driver.swapIn` throws a `DriverError` with code
  `InvoiceUnreadable`, `InvoiceNetwork`, `InvoiceAmount` or `InvoiceExpiry`
  for an invoice it refuses, instead of `Refused`.
- `CreateSwapRequest` gains an optional `integrator_id`.
- `ErrorCode` and `DriverErrorCode` gain `InvalidIntegratorJwt`, the
  server's refusal of an integrator ID without a valid integrator JWT, and
  `DriverErrorCode` gains `Integrator`, a failure of `Integrator.getJwt` or
  `Integrator.getTerms`.
- `Quote` gains `servicePpm`, the price it used.
- `Driver.withIntegrator` attributes every swap the driver creates to the
  integrator it names, with a JWT an `Integrator` signs for each
  `SwapClaim`, and `Driver.quote` prices on the terms
  `Integrator.getTerms` gives. `quote` takes those terms too. `IntegratorTerms`
  keeps the snake_case names its server sends, as `SwapClaim` does.
- `ServerClient.createSwap` and `AnySwapClient.createSwap` take the
  integrator's JWT. A `ServerClient` of your own sends it in the
  `X-Anyswap-Integrator-Jwt` header, or the server refuses attributed swaps.
- `addressHistory` on `BitcoinEsplora` and `LiquidEsplora` reads the mempool
  apart from the chain, so an Esplora that fills its first history page with
  unconfirmed transactions, as mempool's electrs does, no longer hides
  confirmed ones.
- `SwapHandle.bump` raises the rate of a SwapOut's claim, and a refused bump
  fails with the new `NotBumpable` code. `Claiming` carries `feeRate` and
  `feeRateSpike`, the rate to offer, and the new function `claimFee` prices a
  claim at a rate.
- `swapFee` gives a swap's fee, and `Wallet.signRequest` signs a request with
  the wallet's identity key.
- `@blockstream/anyswap-wasm` exports the Rust SDK's server client, Esplora
  clients and memory store as `AnySwapClient`, `BitcoinEsplora`,
  `LiquidEsplora` and `MemoryStore`, with `isAnySwapError`, and declares the
  API's types.
- A record's `funds`, `endedAt`, `serverStatus` and `serverCancel`, and a
  quote's `awaitOpeningTx`, are always set, so their types are no longer
  optional.
- `BitcoinEsplora` and `LiquidEsplora` skip the browser's HTTP cache, which
  could hide a SwapOut's claim from the driver's next pass and fail it with
  the rebuilt claim refused.
- `refund` returns the refund's txid once the refund is out, even when the
  pass's message to the server fails.
- `run` keeps watching an ended SwapIn while a payment to it waits in the
  mempool: `endedAt` is set only once none does, so a deposit still
  unconfirmed when the swap ended is seen confirm.
- A SwapIn fund paid by a coinbase transaction is `Locked` until it is 100
  blocks deep, where it showed `Refundable` as soon as the server's key was
  out.
- A pass fails when it cannot read the spend of a fund in our unconfirmed
  refund, where it showed that fund as `Refundable`.
- Quoting works on a server of the SDK's minor version or later, instead of
  only the SDK's own minor version.
- A server refusing the SDK's version, and a quote on a server of an earlier
  minor version, fail with the new code `UnsupportedVersion`, instead of
  `BadRequest` and `Refused`.
- `IntegratorPolicyResponse` types the body of `GET /v1/integrator`, an
  integrator's policy, for its server.

## [1.14.0]

No changes.

## [1.13.0]

- **Breaking:** `addressHistory` resolves to a `History`: confirmed
  transactions with their bodies, mempool ones by txid only.
- **Breaking:** A payment counts once it confirms. The `Funding` status gains
  `pending` while one waits, which holds off the cancel, and `Confirming`
  starts at one confirmation.
- **Breaking:** `funds()` lists an output once it confirms, where an
  unconfirmed one showed as `Locked` with a null `at`.
- **Breaking:** `BitcoinEsplora` and `LiquidEsplora` keep only the driver's
  `ChainClient` methods and `getBlockHash`. `getTx`, `getTxFee`, `getTxStatus`,
  `getOutspend`, `getTxConfirmations`, `scripthashTxs` and `addressTxs` are
  removed, and so are the `Esplora`, `EsploraTx`, `TxStatus` and `Outspend`
  types. Another client implements `ChainClient` instead of `Esplora`.
- `addressHistory` on `BitcoinEsplora` and `LiquidEsplora` throws when Esplora
  lists a confirmed transaction it does not serve, where it left the
  transaction out.
- A SwapIn asks the server to cancel past `expires_at` only after two passes
  in a row see nothing under its script.

## [1.12.1]

No changes.

## [1.12.0]

- **Breaking:** `withChain` throws for a `minConfs` of 0.

## [1.11.0]

- **Breaking:** `protocolVersion()` returns the full version, and the driver
  accepts a server on any patch of its minor version. A server before 1.10.2
  refuses this SDK's swaps, and an SDK before 1.10.2 refuses a 1.10.2 server.

## [1.10.1]

No changes.

## [1.10.0]

- `BitcoinEsplora` and `LiquidEsplora` ask again when a read is answered 429, 500
  or 503, or a broadcast 429: up to 6 times, waiting from 256 ms and doubling. A
  driver over a rate limit slows down instead of failing the swaps at the end of
  its list.
- `swapIn` accepts a claim invoice shorter than the chain's `fundingTimeout`
  and `minConfs + 1` blocks. It only has to outlast those blocks, and a
  shorter one brings `expires_at` forward.

## [1.9.0]

- **Breaking:** `BitcoinEsplora.getFeeRate` throws when the indexer has no
  estimate within the target, instead of returning 1 sat/vB, so a SwapOut
  holds its preimage until there is one. On regtest, which has no estimates,
  the driver takes the chain's relay minimum when a fee read fails.
- **Breaking:** `fundingTimeout` moves from `DriverConfig` to the chain options
  of `withChain` and defaults to 1200 s on Bitcoin and 900 s on Liquid, where
  it was 86400 s, so a swap-in's `expires_at` no longer runs past the server's
  wait for the deposit. A swap-out's `expires_at` is its hold invoice's expiry
  alone.
- **Breaking:** `swapIn` throws `Refused` when the quote's `await_opening_tx`
  or the claim invoice does not last the chain's `fundingTimeout` and
  `minConfs + 1` blocks more. `swapOut` throws `Refused`, and cancels the swap
  at the server, when the hold invoice outlasts the chain's `fundingTimeout`.
- **Breaking:** `new Driver` throws an `Invalid` `DriverError` outside a secure
  context, HTTPS or localhost. A page served over plain HTTP has no Web Locks,
  so tabs over one store could not take turns on a swap.
- A SwapOut holds its preimage while a claim at the fee estimate would cost
  more than its funds can pay, with the estimate as `fee_rate_spike`, and its
  claim never pays a higher rate than the funds can.
- A restored SwapOut reprices its claim still in the mempool even when the
  server does not report its key.
- `run` keeps driving an ended SwapIn while a fund is `Locked`, and takes it up
  again once a `Dust` fund is worth its refund, also with no refund address or
  `Destinations` hook, so the fund is seen turn `Refundable`.
- A SwapIn refund still in the mempool is replaced at the fee estimate, capped
  at `maxFeeRate`, once the estimate is above its rate.
- The `Destinations` hook is asked for a SwapIn's refund address once, and
  every later refund of the swap goes there.
- `run` and `advance` take a pass for a server signal no sooner than 5 s into
  their wait, so a flood of signals costs one pass per 5 s. A swap created or
  restored still gets its first pass at once.
- `SwapHandle.serverError` is the error of the last pass that could not read
  the swap at the server, so a stale `server_status` shows as stale. A read
  that works or the swap's end clears it, and the pass that sets or clears it
  yields the swap.
- The Esplora clients fetch a transaction's hex for the driver once and keep
  it, one request at a time, so a pass no longer fetches the hex of every
  transaction at a SwapIn's address and stays under an explorer's rate limit.
- `SwapHandle.refund` and the `Destinations` hook's refund address are checked
  as a refund address at creation is: one of another network, or on Liquid one
  that is not confidential, is refused instead of paid.
- `run` takes the pass that claims a swap-out as soon as its preimage has gone
  out, rather than after `pollInterval`.

## [1.8.0]

- **Breaking:** `AnySwapClient` takes the `wallet` that signs protected
  requests instead of `auth.identityPrivkey`. `AnySwapAuth` is gone.
- **Breaking:** `signals` and `subscribe` take no `userId`; they use the
  client's wallet.
- **Breaking:** `Wallet.identityPrivkey` is gone, and so are the bindings'
  `signRequest` and `getPubkey`: the client signs inside the wasm module, so
  the identity key never leaves it.

## [1.7.0]

- **Breaking:** the SDK exports what an app driving swaps uses. `SwapIn`,
  `SwapOut`, `SwapUtxo`, `EconomicalSplit`, `DepositClassification`,
  `validateSwap`, `sourceAsset`, `AnySwapClient.watchChanges` and
  `SwapChanges`, the Esplora clients' `addressUtxos` and `addressUtxoListing`
  with `EsploraUtxo`, and `signRequest` with its header constants,
  `AuthHeaders` and `RawBody` are gone. The claim and refund builders under the
  driver stay public in the Rust `anyswap-sdk` crate.
- **Breaking:** `Wallet` keeps `userId`, `network`, the identity keys,
  `sourceRefundPubkey` and `destClaimPubkey`. Its private swap keys, its
  blinding keys, `preimage` and `paymentHash` are gone; the driver derives them
  itself.
- **Breaking:** `@blockstream/anyswap-wasm` keeps the driver and what this SDK
  calls. `SwapIn`, `SwapOut`, `SwapUtxo`, `EconomicalSplit`, `serviceFee`,
  `minSendForReceive`, `maxReceiveForSend`, and `Wallet`'s private swap keys,
  blinding keys, `preimage` and `paymentHash` are gone.
- A swap-in fund is `Dust` unless it is worth its refund fee plus 546 sat on
  Bitcoin.
