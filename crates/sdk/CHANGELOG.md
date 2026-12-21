# Changelog

## [1.16.1]

### Minor

- The driver reads each chain's tip once per round of checks, not once per
  swap.
- On regtest, the driver keeps the relay minimum it takes for a missing fee
  estimate for `fee_rate_cache_ttl`, as it keeps an estimate.
- Once a SwapOut's preimage may have left, the driver neither sends the
  server a cancel nor ends the swap on the server's cancel, even when a read
  misses the opening. Reported by
  [Drax3041-tech](https://github.com/Drax3041-tech).
- `run` reads a quiet swap from the store once, not on every pass, until the
  driver saves it or the rate makes a `Dust` fund of it worth its refund.

## [1.16.0]

- **Breaking:** `transaction::liquid::output_vout` is removed.

## [1.15.0]

- **Breaking:** `BitcoinEsplora` no longer derefs to esplora-client's
  `AsyncClient`, and `anyswap-core` no longer depends on esplora-client.
  `EsploraError::Client` is gone, and a broadcast the explorer refuses on
  either chain is `EsploraError::BroadcastRefused`, with the explorer's reason.
- **Breaking:** `CreateSwapRequest::webhook`, `WebhookRequest`,
  `InfoResponse::webhook` and `WebhookInfo` are removed, since a swap can no
  longer register a webhook.
- **Breaking:** `CreateSwapRequest` gains `integrator_id`, and `SwapState`
  gains `integrator_id` and `user_id`.
- **Breaking:** `ErrorCode` and `DriverErrorCode` gain
  `InvalidIntegratorJwt`, the server's refusal of an integrator ID without a
  valid integrator JWT, and `DriverErrorCode` gains `Integrator`.
- **Breaking:** `ServerClient::create_swap` and `HttpClient::create_swap`
  take the integrator's JWT for the swap, sent in
  `X-Anyswap-Integrator-Jwt`.
- **Breaking:** `Quote` gains `service_ppm`, the price it used, and
  `DriverError` gains `Integrator`, carrying an `IntegratorError`.
- **Breaking:** A SwapOut's claim pays the rate fixed at the quote,
  `claim_fee_rate`, instead of each pass's fee estimate, so quoting a SwapOut
  fails while the chain backend is unreachable. `Quote` gains `claim_fee_rate`
  and `claim_fee`, `SwapRecord` and `CreateSwapRequest` gain `claim_fee_rate`,
  and `Driver::swap_out` caps it at the chain's `max_fee_rate` and refuses a
  quote without it with the new `DriverError::InvalidQuote`.
- **Breaking:** `Handle::bump` raises the rate of a SwapOut's claim, and a
  refused bump fails with the new `DriverError::NotBumpable`.
  `Status::Claiming` and `Spender` gain `fee_rate`, `Status::Claiming` gains
  `fee_rate_spike`, the rate to offer, and `fee::claim_fee` and
  `fee::min_bump_rate` are new.
- **Breaking:** `HttpClient::list_swaps` and `ServerClient::list_swaps` take a
  `SwapFilter` instead of `SwapListQuery`: the client names the wallet, a page
  holds 20 swaps unless set, and statuses and cancel reasons are lists.
- **Breaking:** `BitcoinEsplora::with_timeout` and `LiquidEsplora::with_timeout`
  take a built client and return it, as in
  `BitcoinEsplora::new(url)?.with_timeout(timeout)`.
- **Breaking:** `Quote` gains `network`, and `Driver::swap_in` and
  `Driver::swap_out` refuse a quote on another network than the wallet's, or
  for another asset than the one the client trades, before creating the swap.
- **Breaking:** `Quote::expires_at` and `DriverError::QuoteExpired` are
  removed: the server refuses a quote older than its `quote_ttl`, as
  `DriverError::Server` with `ErrorCode::QuoteExpired`.
- **Breaking:** A record written by SDK 1.2.0 no longer loads, where it loaded
  but could not be driven since 1.3.0. Finish such swaps with SDK 1.2.0.
- **Breaking:** `Driver::swap_in` refuses an invoice with
  `Refusal::InvoiceUnreadable`, `InvoiceNetwork`, `InvoiceAmount` or
  `InvoiceExpiry` instead of `Refusal::Invoice`, and `DriverError::code`
  gives the code of the same name.
- **Breaking:** `Output` gains `coinbase`, set for an output of a coinbase
  transaction.
- **Breaking:** `ErrorCode`, `DriverErrorCode` and `DriverError` gain
  `UnsupportedVersion`. A server refusing the SDK's version fails with it
  instead of `BadRequest`, and a quote on a server of an earlier minor version
  instead of `Refusal::ProtocolVersion`.
- `BitcoinEsplora` reads transactions of any version.
- `Driver::with_integrator` attributes every swap the driver creates to the
  integrator it names, with a JWT an `Integrator` signs for each
  `SwapClaim`, and `Driver::quote` prices on the terms `Integrator::terms`
  gives. `driver::quote` takes those terms, `None` pricing on `/v1/info`'s.
- `IntegratorTerms` is `Serialize` and `Deserialize`, with its amounts as
  decimal strings.
- `BitcoinEsplora::address_txs` and `LiquidEsplora::address_txs` read the
  mempool apart from the chain, so an explorer that fills its first history
  page with unconfirmed transactions, as mempool's electrs does, no longer
  hides confirmed ones. A transaction both list is kept once, as confirmed.
- `BitcoinEsplora` and `LiquidEsplora` run on wasm32, where every read skips
  the browser's HTTP cache.
- `HttpClient` fails a request that goes unanswered for 30 seconds, its body
  included, and `with_timeout` sets another limit, as on the Esplora clients.
- `driver::quote` gives a quote from an `InfoResponse` read before and a claim
  fee rate, with no driver, wallet or request to the server, and
  `driver::check_invoice` returns every check a SwapIn's invoice fails
  against its quote as `Driver::swap_in` runs them, so an app can price an
  amount and show what is wrong with an invoice as the user types.
- `DriverError::code` gives a `DriverErrorCode` to handle a failure by, the
  codes the TypeScript SDK's `DriverError` carries, and
  `DriverError::http_status` the status the server answered with.
- `Handle::refund` returns the refund's txid once the refund is out, even when
  the pass's message to the server fails. The next pass sends it again.
- `run` keeps watching an ended SwapIn while a payment to it waits in the
  mempool: `SwapRecord::ended_at` is set only once none does, so a deposit
  still unconfirmed when the swap ended is seen confirm.
- A SwapIn fund paid by a coinbase transaction is `Locked` until it is 100
  blocks deep, where it showed `Refundable` as soon as the server's key was
  out.
- The driver quotes on a server of its own minor version or later, instead of
  only its own minor version.
- `anyswap_core::protocol_compatible` accepts a version of its own minor
  version and an earlier one from the new `MIN_SDK_VERSION` on, instead of only
  its own minor version, and the new `server_compatible` accepts a server of
  its own minor version or later.
- `IntegratorPolicyResponse` is the body of `GET /v1/integrator`, an
  integrator's policy.

### Minor

- `BitcoinEsplora::with_timeout` keeps a timeout's fraction of a second.
- `anyswap-sdk` and `anyswap-core` gain an optional `tsify` feature, which
  declares the driver's and the API's types for TypeScript. With it, the
  driver's types serialize with camelCase keys, as TypeScript names them, and
  still read snake_case ones. The driver's `History` and `HistoryTx` implement
  `Serialize` and `Deserialize`.
- `anyswap-sdk` and `anyswap-core` gain an optional `uniffi` feature, which
  declares the driver's and the API's types for the Kotlin and Swift bindings
  in `anyswap-ffi`.
- `LiquidEsplora` keeps a confirmed transaction body per block, so a
  transaction confirmed again in another block is read again.
- The driver no longer takes an output of a coinbase transaction as a
  SwapOut opening.
- A pass fails when it cannot read the spend of a fund in our unconfirmed
  refund, where it showed that fund as `Refundable`.

## [1.14.0]

- `transaction::bitcoin`'s `spend_by_keypath`, `claim_by_preimage` and
  `refund_by_csv` charge the fee rate on the vsize rounded up, as Bitcoin Core
  prices it, so a claim or refund built at the mempool's minimum fee rate is no
  longer refused.

## [1.13.0]

- **Breaking:** `AddressUtxo` is removed, and `BitcoinEsplora` and
  `LiquidEsplora` gain `confirmed_txs`, the raw confirmed transactions touching
  an address.
- **Breaking:** `ChainClient::address_history` returns a `History`: confirmed
  transactions with their bodies, mempool ones by txid only.
- **Breaking:** A payment counts once it confirms. `Status::Funding` gains
  `pending` while one waits, which holds off the cancel, and `Confirming`
  starts at one confirmation.
- **Breaking:** `funds` lists an output once it confirms, where an unconfirmed
  one showed as `Locked` with no `at`.
- **Breaking:** `LiquidEsplora::address_txs` returns the confirmed
  transactions and the txids of the unconfirmed ones apart.
- **Breaking:** `esplora` drops `ChainClient`, `ChainClientError`,
  `BitcoinChainClient`, `LiquidChainClient`, `OutpointSpend`, `SpendingTx` and
  `Utxo`.
- **Breaking:** `BitcoinEsplora::get_tx_state` and `LiquidEsplora::get_tx_state`
  replace `get_tx_confirmations`. They tell a transaction the explorer does not
  know from one in the mempool or confirmed at a height, without reading the
  tip.
- A SwapIn asks the server to cancel past `expires_at` only after two passes
  in a row see nothing under its script.

### Minor

- `LiquidEsplora` drops a kept transaction body after an hour without a read.
- `BitcoinEsplora::get_tip` and `LiquidEsplora::get_tip` return the explorer's
  newest block as a `Tip`, its height and timestamp.
- `LiquidEsplora::address_txs` and `LiquidEsplora::confirmed_txs` fail when the
  explorer lists a confirmed transaction it does not serve, where they left the
  transaction out.

## [1.12.1]

No changes.

## [1.12.0]

- **Breaking:** `with_chain` refuses a `min_confs` of 0.

### Minor

- `SwapNetwork::liquid_genesis_hash` and `SwapNetwork::liquid_policy_asset`
  return Liquid's genesis hash and L-BTC on mainnet and testnet, and `None` on
  regtest.
- `LiquidEsplora` keeps a transaction body only once it is confirmed, and reads
  an unconfirmed one again on every history read.

## [1.11.0]

- **Breaking:** `PROTOCOL_VERSION` is the full version, and the driver accepts
  a server on any patch of its minor version. A server before 1.10.2 refuses
  this driver's swaps, and a driver before 1.10.2 refuses a 1.10.2 server.

## [1.10.1]

No changes.

## [1.10.0]

- `LiquidEsplora` asks again when a read is answered 429, 500 or 503, and both
  `LiquidEsplora` and `BitcoinEsplora` when a broadcast is answered 429: up to 6
  times, waiting from 256 ms and doubling. A driver over a rate limit slows down
  instead of failing its swaps and broadcasts.
- `swap_in` accepts a claim invoice shorter than the chain's `funding_timeout`
  and `min_confs + 1` blocks. It only has to outlast those blocks, and a
  shorter one brings `expires_at` forward.

### Minor

- The `openapi` feature of `anyswap-core` implements `utoipa` 6's traits, where it
  implemented `utoipa` 5's.
- `MAX_AUTH_BODY_BYTES` is 8 KiB, and the new `MAX_CANCEL_MESSAGE_BYTES` says
  how much of a cancel message the server keeps.
- `address_utxos` on `BitcoinEsplora` and `LiquidEsplora` lists each output once,
  including one Esplora reports from both the chain and its mempool.

## [1.9.0]

- **Breaking:** `BitcoinEsplora::get_fee_rate` fails when the indexer has no
  estimate within the target, instead of reading 1 sat/vB, so the driver holds
  a SwapOut's preimage until there is one. On regtest, which has no estimates,
  the driver takes the chain's relay minimum when a fee read fails.
- **Breaking:** `funding_timeout` moves from `Config` to `ChainConfig` and
  defaults to 20 min on Bitcoin and 15 min on Liquid, where it was 24 h, so a
  SwapIn's `expires_at` no longer runs past the server's wait for the deposit.
  A SwapOut's `expires_at` is its hold invoice's expiry alone.
- **Breaking:** `swap_in` refuses a swap whose quoted `await_opening_tx` or
  claim invoice does not last the chain's `funding_timeout` and
  `min_confs + 1` blocks more, the server's half as the new
  `Refusal::FundingTimeout`. `swap_out` refuses, and cancels at the server, a
  swap whose hold invoice outlasts the chain's `funding_timeout`.
- **Breaking:** `decide` no longer takes a `Config`.
- `Driver::with_clock` counts the driver's wall-clock deadlines on a `Clock`
  of the caller's, such as a test's; `SystemClock` is the default.
- A SwapOut holds its preimage while a claim at the fee estimate would cost
  more than the opening can pay, with the estimate as `fee_rate_spike`, and its
  claim never pays a higher rate than the opening can.
- `fee::min_fee_rate` returns a chain's relay minimum in sat/vB.
- A restored SwapOut reprices its claim still in the mempool even when the
  server does not report its key, by the preimage path.
- `run` keeps driving an ended SwapIn while a fund is `Locked`, and takes it up
  again once a `Dust` fund is worth its refund, also with no refund address or
  `Destinations` hook, so the fund is seen turn `Refundable`.
- A SwapIn refund still in the mempool is replaced at the fee estimate, capped
  at `max_fee_rate`, once the estimate is above its rate.
- The `Destinations` hook is asked for a SwapIn's refund address once, and
  every later refund of the swap goes there.
- `run` and `advance` take a pass for a server signal no sooner than 5 s into
  their wait, so a flood of signals costs one pass per 5 s. A swap created or
  restored still gets its first pass at once.
- `Handle::server_error` is the error of the last pass that could not read the
  swap at the server, so a stale `server_status` shows as stale. A read that
  works or the swap's end clears it, and the pass that sets or clears it
  yields the swap.
- `Handle::refund` and the `Destinations` hook's refund address are checked
  as a refund address at creation is: one of another network, or on Liquid one
  that is not confidential, is refused instead of paid.
- `run` takes the pass that claims a SwapOut as soon as its preimage has gone
  out, rather than after `poll_interval`.

### Minor

- Every server response is read up to 4 MiB, and a larger one fails as a
  transport error.

## [1.8.0]

- **Breaking:** `HttpClient::new` takes the `Wallet` that signs protected
  requests instead of its identity `PrivateKey`, and returns a `Result`.
  `set_private_key` is gone.

### Minor

- `Wallet` erases its master key and seeds once its keys are derived, and its
  keys when it drops. A `Mnemonic` erases its words when it drops.

## [1.7.0]

- A SwapIn fund is `Dust` unless it is worth its refund fee plus 546 sat on
  Bitcoin, and `partition_economical` weighs outputs the same way.

## [1.6.0]

- **Breaking:** `Status::Confirming` gains `max_fee_rate`, the chain's, so a
  `fee_rate_spike` can be shown against it.
- **Breaking:** `Quote` gains `await_opening_tx`, how long after creation the
  server waits for a SwapIn deposit to confirm, and so the expiry to give the
  claim invoice.

### Minor

- A SwapIn's `Funding` `expires_at` is `min_confs + 1` blocks before the claim
  invoice expires, so a deposit made by then confirms in time.
  `funding_timeout` only caps it and defaults to 24 h, where it was 20 min. A
  claim invoice needs to outlast `min_confs + 1` blocks, where it needed
  `funding_timeout` more.

## [1.5.0]

- **Breaking:** `Status::Confirming` gains `fee_rate_spike`, the fee estimate
  while it is above `max_fee_rate` and holds a SwapOut's preimage.
- **Breaking:** `with_chain` returns a `Result`, refusing a `max_fee_rate`
  that is not finite and positive with `DriverError::InvalidChainConfig`.

### Minor

- A SwapOut claims its opening by the preimage path only once the preimage
  was sent or seen on chain. With only the server's key it claims by the
  keypath, even to outbid a pending CSV refund, where it used to switch to
  the preimage path.
- A pass whose save fails still refunds what the chain allows and fails
  only at its end, where it used to stop at the save.
- A record keeps at most 64 bytes of the server's status and 256 of its
  cancel message.
- A SwapIn refund spends only confirmed outputs, so a fund is `Locked` until
  its first confirmation even once the server's key is home, where the
  keypath used to refund it from the mempool.

## [1.4.0]

- **Breaking:** the driver reports the miner fee of the user's own spends as
  `fee`, read from the transaction on chain: a SwapOut claim's in
  `Status::Claiming` and `Status::Completed`, a SwapIn refund's in
  `FundState::Refunding` and `FundState::Refunded`, where a batched refund's
  fee is the whole transaction's on every fund it took. `Spender` carries it
  too. A stored swap still loads, with no `fee` until a pass reads it again.
- **Breaking:** `Config` gains `fee_rate_cache_ttl`, how long a chain's fee
  estimate is reused, 30 seconds by default, so a sweep reads it once per
  chain rather than once per swap. Zero reads it on every pass, as before.
- **Breaking:** `Config` gains `server_timeout`, 30 seconds by default. A call
  to the server that goes unanswered that long fails as a transport error,
  where the driver used to wait on it without limit.
- **Breaking:** `max_htlc_hold` moves from `ChainConfig` to `Config` and caps
  a SwapOut hold invoice's `min_final_cltv_expiry_delta` on its own, 1008
  Lightning blocks by default, where it used to be added to the server's
  `dest_csv`.
- **Breaking:** `CancelReason` gains `ClaimWindowClosed { at }`. A SwapOut
  with less than `claim_margin` of the CSV left before its preimage went out
  ends `Canceled` at once, its payment failing back once the server's CSV
  refund takes the opening from block `at`. It used to stay `Confirming`
  until that refund confirmed.
- A SwapOut's `Funding.expires_at` is no later than the expiry of
  `claim_invoice`, so it is the time to pay by, and the driver's cancel goes
  out then.
- A SwapOut holds its preimage while the fee estimate is above
  `max_fee_rate`, so its claim pays the current rate. The swap stays
  `Confirming` meanwhile.
- `cancel` answers `Requested` for a swap already canceled, where it answered
  `TooLate`. Against a 1.4.0 server, a cancel retried after a lost answer
  gets `Requested` too.
- `run` takes a quiet SwapIn up again once the chain's cached fee rate makes
  one of its `Dust` funds worth refunding, where it used to leave the fund
  `Dust` until a manual `step` or `refund`.
- A SwapOut claim that replaces a pending preimage claim or the server's
  refund goes through the preimage path even once the server's key is known,
  so the replacement pays more in all and is accepted.
- A restored swap's `ended_at` is the server's `transitioned_at` only up to
  the time of the restore.
- On wasm32 the driver holds a Web Lock per swap from loading its record to
  saving it, where `navigator.locks` exists, so tabs and workers over one
  store take turns on a swap. Natively a store still belongs to one process.
- `restore_all` stops paging at a page with no swap it has not seen whose
  request the wallet signed, where it used to follow the server's `has_next`
  alone, and reports a swap listed twice once.
- `BitcoinEsplora` and `LiquidEsplora` give up on a request after 30 seconds,
  where they used to wait on it without limit; `with_timeout` sets another
  limit. A `ChainClient` of your own should bound its requests the same way,
  since the driver waits on a chain call for as long as it takes.
- The driver refunds at most 8 of a SwapIn's funds in one transaction, the
  most valuable first, and the rest once that refund is in a block, so funds
  can stay `Refundable` while another refund is `Refunding`. A pass calls
  `outspend` for as many strays, those in the pending refund first, and for
  none still `Locked`.
- `subscribe` yields a swap's handle again when a pass clears its error,
  where a pass that changed nothing else used to stay silent.
- `DriverError::retryable` is true for an HTTP 429 from the server or
  anything in front of it.

## [1.3.0]

- **Breaking:** the wallet derives its keys from a seed of its own, so the same
  mnemonic gives a different `user_id` and different swap keys. Swaps made
  with an earlier SDK are not listed or restored; finish them with the SDK
  that made them.
- **Breaking:** `SwapWallet::pubkey` and `privkey` are split into
  `source_refund_pubkey`/`source_refund_privkey` and
  `dest_claim_pubkey`/`dest_claim_privkey`.
- **Breaking:** the driver's `Config::trust_unsigned` is removed, so `restore`
  refuses a swap the server holds no signed request for.
- **Breaking:** the driver has one swap handle type, `Handle`, in place of
  `Swap`, `SwapInHandle` and `SwapOutHandle`. It keeps no copy of the swap,
  so `record`, `status`, `address` and `claim_invoice` read the store and are
  async, and a call meant for the other swap type fails with `WrongSwapType`.
- **Breaking:** the server's status is kept in the swap record as
  `server_status`, so it survives a restart, and `ServerStatus` is now the
  status name alone. Updates now also fire when only the server's status
  changes.
- **Breaking:** the `Destinations` methods are async and return a `Result`;
  an `Err` fails the call as `DriverError::Destination`.
- **Breaking:** `restore_all` takes no query. It restores every swap the
  server lists for the wallet that the store lacks.
- **Breaking:** `ClientError::Header` and `ClientError::Json` carry a message
  instead of the source error, so every error can be cloned.
- **Breaking:** amounts in sats serialize as decimal strings, in the API
  types and in the driver's `Quote`, `SwapRecord` and `Status`. The Rust
  fields are unchanged, but a store written before this holds numbers and no
  longer loads; finish or drop those swaps first.
- **Breaking:** `SwapScript::spend_path` reads from an input's witness how it
  spent the swap output: `SpendPath::Keypath`, `Preimage` with the verified
  preimage, or `Csv`. The driver's `Spender` carries it as `path` in place of
  `preimage` and `pays_address`, and `Tx::preimage_at`, `Tx::pays` and
  `SwapScript::destination_script` are gone.
- **Breaking:** a SwapOut's claim is a spend of the opening through the
  keypath or the preimage leaf, which the server's key alone cannot open. It
  used to be any spend paying the claim address.
- **Breaking:** the driver's opening, a SwapIn deposit or a SwapOut opening,
  is the oldest output paying exactly the swap's amount, and every other
  output is a stray. Two such outputs used to mean none. `Observed::unique`
  is `Observed::split`, which returns the opening and the strays.
- **Breaking:** a SwapOut sends its preimage once, at the release gate, then
  claims every pass until a claim of the opening is in a block, rebuilt at the
  current fee rate: by keypath when the server answered with its key, by
  preimage once the opening is at `min_confs` when it did not. A spend still in
  the mempool is outbid, the server's CSV refund at `max_fee_rate`, where the
  driver used to wait on it and to resend its own claim unchanged. The
  preimage is marked tried and saved before the request, and any answer
  counts as tried. `CoopKey` and `Spending` are one `Claiming`, `Lost` is a
  `Canceled` with its `opening`, and `Config::coop_timeout`,
  `SwapRecord::committed_at`, `Action::Commit`, `Spend::Rebroadcast` and
  `Spender::tx_hex` are gone. A store holding a SwapOut in `CoopKey`,
  `Spending` or `Lost` no longer loads; finish those swaps first.
- **Breaking:** a restored SwapOut no longer takes the server's `Claimed` as
  its preimage having left. It counts the preimage as out only when the
  server's key verifies or a claim of ours on chain shows it, and otherwise
  sends it through the release gate like any other. `SwapRecord::preimage`
  holds a SwapOut's own preimage once a claim shows it.
- **Breaking:** a SwapIn's status is worked out from the chain and the
  server's key and preimage on every pass, and it ends `Completed` or
  `Canceled`. `Status::Refund` is gone, along with the early returns that
  kept a stored `Completed` or `Refund` forever. What under the script is the
  user's is the record's `funds`, read with `Handle::funds`: one `Fund` per
  output, `Locked`, `Refundable`, `Dust`, `Refunding` or `Refunded`. Every
  pass refunds whatever is `Refundable` in any status, where strays used to
  come back only in `Refund` or by hand. Whose a spend is reads its path, and
  a keypath refund is taken only while our refund key is home.
  `Handle::refund` is a pass with the given destination. `Action::Close` is
  gone, `SwapRecord` gains `funds` and `ended_at`, and `refund_timeout`
  counts from a SwapIn's end. `Confirming` no longer carries `matures_at`,
  which nothing read. A store holding a SwapIn in `Refund` no longer loads;
  finish those swaps first.
- **Breaking:** `ChainClient` has a new required method, `outspend(txid,
  vout)`: the transaction spending an output, mempool included, or `None`
  while it is unspent. Each pass asks it about the opening and, on a SwapIn,
  each output worth its refund fee, when the address history shows them
  unspent. Only a failure on the opening fails the pass. `BitcoinEsplora` and
  `LiquidEsplora` answer it from `/tx/:txid/outspend/:vout`.
- **Breaking:** `SwapRecord` gains `base_fee` and `service_fee`, the server's
  split of `send_amount - receive_amount` as acceptance checked it. A store
  written before this no longer loads.
- **Breaking:** `Status::Canceled` carries a `reason`: `ServerCanceled` with
  the server's `error_type` and `cancel_message`, `CsvMatured` for a SwapIn
  whose deposit's CSV matured with no word from the server, or
  `ServerRefunded` for a SwapOut the server's CSV refund took. The server's
  cancel is kept in the record as `server_cancel` from the first pass that
  reads it, so a SwapOut canceled before any opening stays `Canceled` through
  a pass the server does not answer, where it used to read `Funding` again.
- **Breaking:** a restored swap is `Status::Restoring` until its first pass,
  the loop's or a `step`, where it used to read `Funding` whatever it stood
  at, so a page could show an ended SwapIn's deposit address as open.
  `cancel` takes it as open, and the server refuses what is past.
- **Breaking:** the driver sends the protocol version built into core,
  `PROTOCOL_VERSION`, the release's major and minor version, where it used to
  send back whatever the server's `/v1/info` reported. A quote from a server
  on another version fails with `Refusal::ProtocolVersion`, so the SDK and
  the server have to share a minor version. `Quote` no longer carries
  `protocol_version`.
- **Breaking:** both crates declare `rust-version = "1.91"`, up from 1.85.
- **Breaking:** `SwapStore::list` returns the stored swap ids instead of the
  records. The driver loads each record on its own, so one that fails to load
  stops only its own swap. It used to stop every pass of `run` and fail
  `restore_all`.

### Minor

- A pass whose message or spend fails still saves what it saw and refunds
  what is refundable, then returns the error. A cancel or refund key the
  server could not take used to end the pass before the refund, so with the
  server gone a SwapIn's stray deposit never came back, even past its CSV,
  and `Handle::refund` failed the same way. `Funding`'s `cancel_sent` now
  turns true only once the cancel is delivered.
- A pass whose refund fails after it saved a change still announces that
  change, where the next pass used to see nothing new and never did.
- The driver's `run` loop ends on `stop`, and `wait_stopped` resolves once it
  has exited; `state` says where the loop is. `Updates` end once the driver
  is stopped and drained.
- Creating or restoring a swap wakes the loop, and a second `run` is a no-op.
- `PROTOCOL_VERSION` is re-exported, and the wasm crate returns it from
  `protocolVersion()`, for a request built by hand.

## [1.2.0]

- **Breaking:** `POST /v1/swap` takes `send_amount` instead of `swap_fee_limit`
  and accepts only a `send_amount` that buys exactly `receive_amount`.
  `swap_fee_limit` is gone from the swap state and the SDKs.
- **Breaking:** the SDK driver's `quote` pins either the amount to receive or
  the amount to send. The driver cannot restore swaps created before this
  release.

### Minor

- The driver no longer fails a step when resending an observed, unconfirmed
  spend is refused, as when the chain source lags a block behind the node.
  The status stays `Spending` with the observed txid.
- `LiquidEsplora` keeps the transaction bodies it has fetched, so reading an
  address history costs one request per pass once its transactions are known,
  instead of one more per transaction.

## [1.2.0-rc.2]

- First release on crates.io. Both crates declare `rust-version = "1.85"`,
  checked in CI with every feature on.

## [1.2.0-rc.1]

### Core

- Swap scripts, transactions and MuSig2 signing for Bitcoin and Liquid, fee
  estimation, and the server API types. Esplora chain backends sit behind the
  `esplora` feature, OpenAPI derives behind `openapi`.

### SDK

- `HttpClient` for the server API (`client`), a WebSocket subscription that
  paces the driver (`ws`, native only), and the swap driver (`driver`) that runs
  any number of swaps to completion, verifying statuses against the chain rather
  than the server's reports. `esplora` adds `BitcoinEsplora` and `LiquidEsplora`.
  Builds for wasm32.
