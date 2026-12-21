AnySwap SDK for swaps between Lightning and on-chain Bitcoin or Liquid: the
Rust SDK compiled to wasm, with its types declared from the Rust ones.
`await initializeWasm()` once before using anything else.

- [Driver](#driver) runs every swap: creates it, funds or pays it, claims or
  refunds it, and keeps its record in a [SwapStore](#swapstore).
- [AnySwapClient](#anyswapclient) is the server client, the driver's
  [ServerClient](#serverclient), and [WebSocketSignals](#websocketsignals) its push channel.
- [BitcoinEsplora](#bitcoinesplora) and [LiquidEsplora](#liquidesplora) are the driver's
  [ChainClient](#chainclient)s.
- [Wallet](#wallet) derives every swap's keys from a mnemonic, and
  [SwapContext](#swapcontext) holds it with the Liquid parameters.

Each of the driver's clients and its store can be an object of your own
with the same methods instead.

## Classes

### AnySwapClient

HTTP client for the AnySwap server: the driver's `ServerClient`. Bodies are
the API's JSON objects as they are, amounts as decimal strings. The server
takes a swap's calls only when the wallet's identity key signs them, so
only `getInfo` works before `withWallet`.

#### Constructors

##### Constructor

```ts
new AnySwapClient(url: string, timeout?: number | null): AnySwapClient;
```

A client for the server at `url` that signs nothing. `timeout` is how
long a request may go unanswered, in seconds, 30 without one.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `url` | `string` |
| `timeout?` | `number` \| `null` |

###### Returns

[`AnySwapClient`](#anyswapclient)

#### Methods

##### \[dispose\]()

```ts
dispose: void;
```

###### Returns

`void`

##### cancel()

```ts
cancel(swapId: string, body: CancelRequest): Promise<void>;
```

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swapId` | `string` |
| `body` | [`CancelRequest`](#cancelrequest) |

###### Returns

`Promise`&lt;`void`&gt;

##### createSwap()

```ts
createSwap(body: CreateSwapRequest, integratorJwt?: string | null): Promise<void>;
```

Sends `integratorJwt`, when there is one, in the
`X-Anyswap-Integrator-Jwt` header.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `body` | [`CreateSwapRequest`](#createswaprequest) |
| `integratorJwt?` | `string` \| `null` |

###### Returns

`Promise`&lt;`void`&gt;

##### free()

```ts
free(): void;
```

###### Returns

`void`

##### getInfo()

```ts
getInfo(): Promise<InfoResponse>;
```

The server's terms: its policy, its base fee estimates, and the
`quote_id` that locks them for `quote_ttl` seconds.

###### Returns

`Promise`&lt;[`InfoResponse`](#inforesponse)&gt;

##### getSwap()

```ts
getSwap(swapId: string): Promise<SwapState>;
```

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swapId` | `string` |

###### Returns

`Promise`&lt;[`SwapState`](#swapstate)&gt;

##### listSwaps()

```ts
listSwaps(filter: SwapFilter): Promise<SwapListResponse>;
```

One page of this wallet's swaps, newest first; `{}` is the first 20.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `filter` | [`SwapFilter`](#swapfilter) |

###### Returns

`Promise`&lt;[`SwapListResponse`](#swaplistresponse)&gt;

##### revealClaim()

```ts
revealClaim(swapId: string, body: RevealClaimRequest): Promise<void>;
```

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swapId` | `string` |
| `body` | [`RevealClaimRequest`](#revealclaimrequest) |

###### Returns

`Promise`&lt;`void`&gt;

##### revealPreimage()

```ts
revealPreimage(swapId: string, body: RevealPreimageRequest): Promise<void>;
```

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swapId` | `string` |
| `body` | [`RevealPreimageRequest`](#revealpreimagerequest) |

###### Returns

`Promise`&lt;`void`&gt;

##### subscribeUrl()

```ts
subscribeUrl(): string;
```

The URL of the server's WebSocket for this wallet's swaps, signed now.
The server refuses a signature that has aged, so open a new one with
every connection.

###### Returns

`string`

##### withWallet()

```ts
withWallet(wallet: Wallet): AnySwapClient;
```

A client for the same server and timeout that signs with `wallet`'s
identity key. This one stays as it is.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `wallet` | [`Wallet`](#wallet) |

###### Returns

[`AnySwapClient`](#anyswapclient)

***

### BitcoinEsplora

Esplora client for Bitcoin.

#### Constructors

##### Constructor

```ts
new BitcoinEsplora(url: string, timeout?: number | null): BitcoinEsplora;
```

A client for the Esplora at `url`, path prefix included. `timeout` is
how long each try of a request may go unanswered, in seconds, 30
without one.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `url` | `string` |
| `timeout?` | `number` \| `null` |

###### Returns

[`BitcoinEsplora`](#bitcoinesplora)

#### Methods

##### \[dispose\]()

```ts
dispose: void;
```

###### Returns

`void`

##### addressHistory()

```ts
addressHistory(address: string): Promise<History>;
```

Every transaction paying or spending `address`: each confirmed
one with its body, the mempool's by txid.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `address` | `string` |

###### Returns

`Promise`&lt;[`History`](#history)&gt;

##### broadcast()

```ts
broadcast(txHex: string): Promise<string>;
```

Broadcasts a signed transaction and returns its txid.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `txHex` | `string` |

###### Returns

`Promise`&lt;`string`&gt;

##### free()

```ts
free(): void;
```

###### Returns

`void`

##### getFeeRate()

```ts
getFeeRate(target: number): Promise<number>;
```

The estimate for confirmation within `target` blocks, in
sat/vB, floored at the chain's relay minimum.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `target` | `number` |

###### Returns

`Promise`&lt;`number`&gt;

##### getHeight()

```ts
getHeight(): Promise<number>;
```

###### Returns

`Promise`&lt;`number`&gt;

##### outspend()

```ts
outspend(txid: string, vout: number): Promise<HistoryTx | undefined>;
```

The transaction spending output `vout` of `txid`, mempool
included, or `undefined` while it is unspent.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `txid` | `string` |
| `vout` | `number` |

###### Returns

`Promise`&lt;[`HistoryTx`](#historytx) \| `undefined`&gt;

***

### Driver

Runs swaps to completion: creates each from a quote, funds or pays it,
claims or refunds it, and saves every change to the store, so a restart
resumes where it left off. Build one at startup and register a chain client
per chain, then either call `run` and watch `subscribe`, or drive one swap
at a time through its `SwapHandle`.

The `with` methods take the driver over and return the one to use, so
chain them or assign the result: `driver = driver.withChain(...)`. The
driver they were called on is gone.

#### Constructors

##### Constructor

```ts
new Driver(
   ctx: SwapContext, 
   server: ServerClient, 
   store: SwapStore): Driver;
```

A driver over `server`, typically an `AnySwapClient` with a wallet,
and `store`, where records live between passes and across restarts.
Throws an `Invalid` error outside a secure context: a page served over
plain HTTP has no Web Locks, so tabs over one store could not take
turns on a swap.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `ctx` | [`SwapContext`](#swapcontext) |
| `server` | [`ServerClient`](#serverclient) |
| `store` | [`SwapStore`](#swapstore) |

###### Returns

[`Driver`](#driver)

#### Properties

| Property | Modifier | Type | Description |
| ------ | ------ | ------ | ------ |
| <a id="property-state"></a> `state` | `readonly` | [`RunState`](#runstate) | Where `run` is: `Idle` before it, then `Running`, `Stopping` and `Stopped`. |

#### Methods

##### \[dispose\]()

```ts
dispose: void;
```

###### Returns

`void`

##### free()

```ts
free(): void;
```

###### Returns

`void`

##### get()

```ts
get(swapId: string): Promise<SwapHandle | undefined>;
```

The stored swap as a fresh handle, or `undefined`.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swapId` | `string` |

###### Returns

`Promise`&lt;[`SwapHandle`](#swaphandle) \| `undefined`&gt;

##### quote()

```ts
quote(
   source: Chain | null | undefined, 
   dest: Chain | null | undefined, 
   target: TargetAmount): Promise<Quote>;
```

A quote for a swap from `source` to `dest`, an end being Lightning
when its chain is `null`: one read of the server's terms for one
amount, with the `quoteId` that locks its base fee for the server's
`quote_ttl`.
`target` pins either end, `{ receive }` or `{ send }`. Show it, and
create the swap when the user accepts. A swap-out quote also reads the
chain's fee estimate for its claim, so it fails while Esplora is
unreachable.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `source` | [`Chain`](#chain) \| `null` \| `undefined` |
| `dest` | [`Chain`](#chain) \| `null` \| `undefined` |
| `target` | [`TargetAmount`](#targetamount) |

###### Returns

`Promise`&lt;[`Quote`](#quote-1)&gt;

##### restore()

```ts
restore(swapId: string): Promise<SwapHandle>;
```

Rebuilds one swap from the server's copy of the signed request that
created it, verified against this wallet's identity key, for a store
that lost it. It is `Restoring` until its first pass, which `run`
makes, or `step`. A record already stored is returned as it is.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swapId` | `string` |

###### Returns

`Promise`&lt;[`SwapHandle`](#swaphandle)&gt;

##### restoreAll()

```ts
restoreAll(): Promise<RestoreReport>;
```

Rebuilds every swap the server lists for this wallet that the store
lacks, as `restore` does one. Resolves to the ids restored and, for
each swap that failed a check, which one; a swap the server holds no
signed request for fails as unsigned.

###### Returns

`Promise`&lt;[`RestoreReport`](#restorereport)&gt;

##### run()

```ts
run(): void;
```

Drives every swap in the store that is not quiet, in the background,
until `stop`. Every pass lists the store, so a swap created or
restored is driven from the next pass on; a second call is a no-op. A
swap found quiet is not read again until this driver saves it or the
rate makes a `Dust` fund of it worth its refund.
Watch `subscribe` for what changed.

###### Returns

`void`

##### signal()

```ts
signal(swapId: string): void;
```

Wakes any loop waiting on `swapId`, as a signal from the channel
would.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swapId` | `string` |

###### Returns

`void`

##### stop()

```ts
stop(): void;
```

Ends `run` after the pass in flight. Final: a stopped driver does not
run again, and its `Updates` end once drained. Handles still `step` and
`advance`.

###### Returns

`void`

##### subscribe()

```ts
subscribe(): Updates;
```

Every swap a pass changed, from `run` and from `SwapHandle.step`.

###### Returns

[`Updates`](#updates)

##### swapIn()

```ts
swapIn(
   quote: Quote, 
   claimInvoice: string, 
   refundAddress?: string | null): Promise<SwapHandle>;
```

Creates a swap-in against `quote` with the invoice minted for its
`receiveAmount`. The handle carries where and how much to deposit. A
`refundAddress` is signed with the request and paid by any refund;
without one the `Destinations` hook is asked when there is something to
take, or `SwapHandle.refund` is called with an address. Refused unless
the server waits out the chain's `fundingTimeout` and `minConfs + 1`
blocks more, and the invoice outlasts those blocks.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `quote` | [`Quote`](#quote-1) |
| `claimInvoice` | `string` |
| `refundAddress?` | `string` \| `null` |

###### Returns

`Promise`&lt;[`SwapHandle`](#swaphandle)&gt;

##### swapOut()

```ts
swapOut(quote: Quote, claimAddress?: string | null): Promise<SwapHandle>;
```

Creates a swap-out against `quote` paying `claimAddress`, or the
address the `Destinations` hook gives without one. The handle carries
the hold invoice to pay. The claim pays the quote's `claimFeeRate`, at
most the chain's `maxFeeRate`, and a quote without a valid one fails
with `InvalidQuote`. Refused, and canceled at the server, when the hold
invoice outlasts the chain's `fundingTimeout`.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `quote` | [`Quote`](#quote-1) |
| `claimAddress?` | `string` \| `null` |

###### Returns

`Promise`&lt;[`SwapHandle`](#swaphandle)&gt;

##### waitStopped()

```ts
waitStopped(): Promise<void>;
```

Resolves once `run` has exited and no pass writes to the store.

###### Returns

`Promise`&lt;`void`&gt;

##### withChain()

```ts
withChain(
   chain: Chain, 
   client: ChainClient, 
   config?: ChainConfig | null): Driver;
```

Registers `chain` with its client, under the chain's defaults with
`config` applied over them; a chain without a client cannot be swapped
on. Throws an `Invalid` error for a `minConfs` of 0, or a `maxFeeRate`
that is not finite and positive.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `chain` | [`Chain`](#chain) |
| `client` | [`ChainClient`](#chainclient) |
| `config?` | [`ChainConfig`](#chainconfig) \| `null` |

###### Returns

[`Driver`](#driver)

##### withConfig()

```ts
withConfig(config: DriverConfig): Driver;
```

Sets the driver-wide knobs, each one left out at its default.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `config` | [`DriverConfig`](#driverconfig) |

###### Returns

[`Driver`](#driver)

##### withDestinations()

```ts
withDestinations(destinations: Destinations): Driver;
```

Takes the hook asked for an address when a swap is created without
one: `swapOut` with no `claimAddress`, and a swap-in with no refund
address once there is something to take.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `destinations` | [`Destinations`](#destinations) |

###### Returns

[`Driver`](#driver)

##### withIntegrator()

```ts
withIntegrator(integratorId: string, integrator: Integrator): Driver;
```

Attributes every swap this driver creates to the integrator
`integratorId`, with a JWT `integrator` gets for each, and quotes on
the terms it gives.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `integratorId` | `string` |
| `integrator` | [`Integrator`](#integrator) |

###### Returns

[`Driver`](#driver)

##### withSignals()

```ts
withSignals(signals: Signals): Driver;
```

Takes a push channel to pace the loops by, typically
`WebSocketSignals`; without one they pace on the poll interval alone.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `signals` | [`Signals`](#signals) |

###### Returns

[`Driver`](#driver)

***

### LiquidEsplora

Esplora client for Liquid.

#### Constructors

##### Constructor

```ts
new LiquidEsplora(url: string, timeout?: number | null): LiquidEsplora;
```

A client for the Esplora at `url`, path prefix included. `timeout` is
how long each try of a request may go unanswered, in seconds, 30
without one.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `url` | `string` |
| `timeout?` | `number` \| `null` |

###### Returns

[`LiquidEsplora`](#liquidesplora)

#### Methods

##### \[dispose\]()

```ts
dispose: void;
```

###### Returns

`void`

##### addressHistory()

```ts
addressHistory(address: string): Promise<History>;
```

Every transaction paying or spending `address`: each confirmed
one with its body, the mempool's by txid.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `address` | `string` |

###### Returns

`Promise`&lt;[`History`](#history)&gt;

##### broadcast()

```ts
broadcast(txHex: string): Promise<string>;
```

Broadcasts a signed transaction and returns its txid.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `txHex` | `string` |

###### Returns

`Promise`&lt;`string`&gt;

##### free()

```ts
free(): void;
```

###### Returns

`void`

##### getBlockHash()

```ts
getBlockHash(height: number): Promise<string>;
```

The hash of the block at `height`. Height 0 is the genesis hash a
`SwapContext` needs for Liquid: read it here, from your own Esplora,
never from the swap server, since every signature commits to it.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `height` | `number` |

###### Returns

`Promise`&lt;`string`&gt;

##### getFeeRate()

```ts
getFeeRate(target: number): Promise<number>;
```

The estimate for confirmation within `target` blocks, in
sat/vB, floored at the chain's relay minimum.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `target` | `number` |

###### Returns

`Promise`&lt;`number`&gt;

##### getHeight()

```ts
getHeight(): Promise<number>;
```

###### Returns

`Promise`&lt;`number`&gt;

##### outspend()

```ts
outspend(txid: string, vout: number): Promise<HistoryTx | undefined>;
```

The transaction spending output `vout` of `txid`, mempool
included, or `undefined` while it is unspent.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `txid` | `string` |
| `vout` | `number` |

###### Returns

`Promise`&lt;[`HistoryTx`](#historytx) \| `undefined`&gt;

***

### MemoryStore

Records kept in memory, for tests and short-lived tools: a `SwapStore`.

#### Constructors

##### Constructor

```ts
new MemoryStore(): MemoryStore;
```

###### Returns

[`MemoryStore`](#memorystore)

#### Methods

##### \[dispose\]()

```ts
dispose: void;
```

###### Returns

`void`

##### free()

```ts
free(): void;
```

###### Returns

`void`

##### list()

```ts
list(): Promise<string[]>;
```

###### Returns

`Promise`&lt;`string`[]&gt;

##### load()

```ts
load(swapId: string): Promise<SwapRecord | undefined>;
```

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swapId` | `string` |

###### Returns

`Promise`&lt;[`SwapRecord`](#swaprecord) \| `undefined`&gt;

##### save()

```ts
save(record: SwapRecord): Promise<void>;
```

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `record` | [`SwapRecord`](#swaprecord) |

###### Returns

`Promise`&lt;`void`&gt;

***

### RestoreFailure

One swap `restoreAll` could not restore, with why.

#### Properties

| Property | Modifier | Type |
| ------ | ------ | ------ |
| <a id="property-error"></a> `error` | `readonly` | [`DriverError`](#drivererror) |
| <a id="property-swapid"></a> `swapId` | `readonly` | `string` |

#### Methods

##### \[dispose\]()

```ts
dispose: void;
```

###### Returns

`void`

##### free()

```ts
free(): void;
```

###### Returns

`void`

***

### RestoreReport

What `restoreAll` found among the swaps the server lists and the store
lacks.

#### Properties

| Property | Modifier | Type | Description |
| ------ | ------ | ------ | ------ |
| <a id="property-failed"></a> `failed` | `readonly` | [`RestoreFailure`](#restorefailure)[] | Each swap that failed a check, with the check; unsigned for one the server holds no signed request for. |
| <a id="property-restored"></a> `restored` | `readonly` | `string`[] | The ids of the swaps now in the store. |

#### Methods

##### \[dispose\]()

```ts
dispose: void;
```

###### Returns

`void`

##### free()

```ts
free(): void;
```

###### Returns

`void`

***

### SwapContext

The wallet and chain parameters shared by every swap of one driver. It
serves Bitcoin only until `withLiquid`.

#### Constructors

##### Constructor

```ts
new SwapContext(wallet: Wallet): SwapContext;
```

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `wallet` | [`Wallet`](#wallet) |

###### Returns

[`SwapContext`](#swapcontext)

#### Properties

| Property | Modifier | Type |
| ------ | ------ | ------ |
| <a id="property-network"></a> `network` | `readonly` | [`SwapNetwork`](#swapnetwork) |

#### Methods

##### \[dispose\]()

```ts
dispose: void;
```

###### Returns

`void`

##### free()

```ts
free(): void;
```

###### Returns

`void`

##### withLiquid()

```ts
withLiquid(genesisHash: string, policyAsset: string): SwapContext;
```

Takes the context over and returns it serving Liquid too, with the
network's genesis block hash and policy asset, both hex. Read them from
your own chain source, never from the swap server: a wrong genesis hash
or policy asset gives transactions that never confirm.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `genesisHash` | `string` |
| `policyAsset` | `string` |

###### Returns

[`SwapContext`](#swapcontext)

***

### SwapHandle

A swap bound to its driver: its id and type, and the calls that act on
it. It keeps no copy of the swap, so every read is the store's or the
driver's newest.

#### Properties

| Property | Modifier | Type | Description |
| ------ | ------ | ------ | ------ |
| <a id="property-error-1"></a> `error` | `readonly` | [`DriverError`](#drivererror) \| `undefined` | The error of this swap's last failing pass under `run`, `undefined` after a working one. |
| <a id="property-servererror"></a> `serverError` | `readonly` | [`DriverError`](#drivererror) \| `undefined` | The error of the last pass that could not read this swap at the server, which leaves the record's `serverStatus` as an earlier read left it; `undefined` once a read works or the swap has ended. |
| <a id="property-swapid-1"></a> `swapId` | `readonly` | `string` | - |
| <a id="property-swaptype"></a> `swapType` | `readonly` | [`SwapType`](#swaptype) | `SwapIn` or `SwapOut`. |

#### Methods

##### \[dispose\]()

```ts
dispose: void;
```

###### Returns

`void`

##### address()

```ts
address(): Promise<string>;
```

SwapIn: the deposit address; the record's `sendAmount` goes here.

###### Returns

`Promise`&lt;`string`&gt;

##### advance()

```ts
advance(): Promise<DriverStatus>;
```

Waits for a signal, though at least 5 s, or the poll interval, whichever
comes first, then makes one pass. Resolves to the status it left.

###### Returns

`Promise`&lt;[`DriverStatus`](#driverstatus)&gt;

##### bump()

```ts
bump(feeRate: number): Promise<void>;
```

SwapOut only. Raises the claim's rate to `feeRate` sat/vB, and the next
pass replaces the claim in the mempool. Resolving means the rate is
kept, not that a node took the replacement. Fails with `WrongSwapType`
on a swap-in, and with `NotBumpable` unless `feeRate` is at least 1
sat/vB on Bitcoin, or 0.8 on Liquid, above the claim's rate and within
`maxFeeRate`.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `feeRate` | `number` |

###### Returns

`Promise`&lt;`void`&gt;

##### cancel()

```ts
cancel(): Promise<Cancellation>;
```

Asks the server to cancel: `Requested` means the swap is canceled or
closes when the server confirms it, and `TooLate` means the payment
landed first and the swap continues.

###### Returns

`Promise`&lt;[`Cancellation`](#cancellation)&gt;

##### claimInvoice()

```ts
claimInvoice(): Promise<string>;
```

SwapOut: the hold invoice to pay; the record's `sendAmount` is its
amount.

###### Returns

`Promise`&lt;`string`&gt;

##### free()

```ts
free(): void;
```

###### Returns

`void`

##### funds()

```ts
funds(): Promise<Fund[]>;
```

SwapIn: what under the script is ours, as the last pass left it.

###### Returns

`Promise`&lt;[`Fund`](#fund)[]&gt;

##### isTerminal()

```ts
isTerminal(): Promise<boolean>;
```

`Completed` or `Canceled`: the deal is settled. A swap-in's `funds`
may still be moving.

###### Returns

`Promise`&lt;`boolean`&gt;

##### record()

```ts
record(): Promise<SwapRecord>;
```

The stored record, in the form a `SwapStore` keeps.

###### Returns

`Promise`&lt;[`SwapRecord`](#swaprecord)&gt;

##### refund()

```ts
refund(destination: string): Promise<string | undefined>;
```

SwapIn: one pass that refunds the `Refundable` funds to
`destination`, in any status. An earlier refund still `Refunding` is
replaced once the fee estimate is above its rate. The txid, or
`undefined` with nothing refundable yet or the earlier refund standing.
`destination` must be an address of the swap's network, confidential
on Liquid, or the refund is refused.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `destination` | `string` |

###### Returns

`Promise`&lt;`string` \| `undefined`&gt;

##### status()

```ts
status(): Promise<DriverStatus>;
```

The stored status, as the last pass left it: the variant under
`status`, its fields beside it.

###### Returns

`Promise`&lt;[`DriverStatus`](#driverstatus)&gt;

##### step()

```ts
step(): Promise<DriverStatus>;
```

One pass, now. Resolves to the status it left.

###### Returns

`Promise`&lt;[`DriverStatus`](#driverstatus)&gt;

***

### Updates

Every swap a pass changed, as `run` and `step` produce them, plus a
handle for every failing pass under `run`. Iterate it with `for await`.

#### Extends

- `AsyncIterable`&lt;[`SwapHandle`](#swaphandle)&gt;

#### Methods

##### \[asyncIterator\]()

```ts
asyncIterator: AsyncIterator<SwapHandle, any, any>;
```

###### Returns

`AsyncIterator`&lt;[`SwapHandle`](#swaphandle), `any`, `any`&gt;

###### Inherited from

```ts
AsyncIterable.[asyncIterator]
```

##### \[dispose\]()

```ts
dispose: void;
```

###### Returns

`void`

##### free()

```ts
free(): void;
```

###### Returns

`void`

##### next()

```ts
next(): Promise<SwapHandle | undefined>;
```

The next changed swap, or `undefined` once the driver is stopped and
drained, or gone.

###### Returns

`Promise`&lt;[`SwapHandle`](#swaphandle) \| `undefined`&gt;

***

### Wallet

The HD wallet every swap's keys and preimage come from. The driver signs
with them and `AnySwapClient` signs requests with its identity key, all
inside the SDK, so a caller keeps only the mnemonic. It holds no balance:
deposits go straight to the swap's address.

The BIP39 seed is domain-separated as
`HMAC-SHA512("anyswap/user-wallet/v2", seed)`, so no other BIP32 wallet on
the mnemonic shares a key with it. Every key role has its own hardened
branch `m/84'/COIN'/<branch>'`, and a swap's key is
`SHA-256(branch_secret || swap_id)` on it. `COIN` is 0 on mainnet, 1
otherwise.

#### Properties

| Property | Modifier | Type | Description |
| ------ | ------ | ------ | ------ |
| <a id="property-identitypubkey"></a> `identityPubkey` | `readonly` | `string` | The identity pubkey that signs this wallet's requests, hex-encoded. |
| <a id="property-network-1"></a> `network` | `readonly` | [`SwapNetwork`](#swapnetwork) | - |
| <a id="property-userid"></a> `userId` | `readonly` | `string` | The id the server files this wallet's swaps under: the hex SHA-256 of the identity pubkey, which links to no swap key. |

#### Methods

##### \[dispose\]()

```ts
dispose: void;
```

###### Returns

`void`

##### destClaimPubkey()

```ts
destClaimPubkey(swapId: string): string;
```

Destination claim public key (swap-out), hex-encoded.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swapId` | `string` |

###### Returns

`string`

##### free()

```ts
free(): void;
```

###### Returns

`void`

##### signRequest()

```ts
signRequest(
   method: string, 
   target: string, 
   rawBody: Uint8Array, 
   swapId: string, 
   timestamp: bigint): string;
```

Schnorr-signs the AnySwap auth digest of a request with the identity
key, which never leaves the wallet. Returns the 64-byte signature
hex-encoded. `target` is the request path with its query string, minus
the query when it carries the auth fields.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `method` | `string` |
| `target` | `string` |
| `rawBody` | `Uint8Array` |
| `swapId` | `string` |
| `timestamp` | `bigint` |

###### Returns

`string`

##### sourceRefundPubkey()

```ts
sourceRefundPubkey(swapId: string): string;
```

Source refund public key (swap-in), hex-encoded.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swapId` | `string` |

###### Returns

`string`

##### fromMnemonic()

```ts
static fromMnemonic(mnemonic: string, network: SwapNetwork): Wallet;
```

Restores the wallet of a BIP39 `mnemonic` on `network`. The mnemonic
is all a recovery needs: the server keeps every swap's signed request,
which `Driver.restoreAll` reads back.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `mnemonic` | `string` |
| `network` | [`SwapNetwork`](#swapnetwork) |

###### Returns

[`Wallet`](#wallet)

***

### WebSocketSignals

The driver's `Signals` over the server's WebSocket for the client's wallet:
pass it to `Driver.withSignals`. Every swap id the server pushes is queued
until `next` takes it. A pushed status is a nudge, never trusted: the
driver reads the swap again.

On a drop it reconnects with a freshly signed URL after a second, doubling
to 30 seconds while attempts fail and back to a second once one opens,
until `stop`. The server allows 16 subscriptions per wallet; a browser tab
holds one.

Needs a global `WebSocket`, as browsers and Node 22 or later have. Throws
when the client has no wallet.

#### Implements

- [`Signals`](#signals)

#### Constructors

##### Constructor

```ts
new WebSocketSignals(client: Pick<AnySwapClient, "subscribeUrl">, options?: WebSocketSignalsOptions): WebSocketSignals;
```

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `client` | `Pick`&lt;[`AnySwapClient`](#anyswapclient), `"subscribeUrl"`&gt; |
| `options` | [`WebSocketSignalsOptions`](#websocketsignalsoptions) |

###### Returns

[`WebSocketSignals`](#websocketsignals)

#### Methods

##### next()

```ts
next(): Promise<string | undefined>;
```

Resolves with the id of the next swap the server named, waiting for one
when none is queued, and with `undefined` once stopped.

###### Returns

`Promise`&lt;`string` \| `undefined`&gt;

###### Implementation of

[`Signals`](#signals).[`next`](#next-2)

##### stop()

```ts
stop(): void;
```

Closes the socket for good.

###### Returns

`void`

## Interfaces

### AnySwapError

What an `AnySwapClient` call failed with: an `Error` whose `status` is the
HTTP status the server answered with and `code` its error code, both
`undefined` when the failure is not an answer from the server. A
`ServerClient` of your own throws the same to tell the driver which is
which. It is no class, so tell one apart with `isAnySwapError`, not
`instanceof`.

#### Extends

- `Error`

#### Properties

| Property | Modifier | Type | Overrides | Inherited from |
| ------ | ------ | ------ | ------ | ------ |
| <a id="property-cause"></a> `cause?` | `public` | `unknown` | - | `Error.cause` |
| <a id="property-code"></a> `code` | `readonly` | [`ErrorCode`](#errorcode) \| `undefined` | - | - |
| <a id="property-message"></a> `message` | `public` | `string` | - | `Error.message` |
| <a id="property-name"></a> `name` | `readonly` | `"AnySwapError"` | `Error.name` | - |
| <a id="property-stack"></a> `stack?` | `public` | `string` | - | `Error.stack` |
| <a id="property-status"></a> `status` | `readonly` | `number` \| `undefined` | - | - |

***

### AssetPolicyResponse

#### Properties

| Property | Type |
| ------ | ------ |
| <a id="property-asset_id"></a> `asset_id` | `string` |
| <a id="property-max_amount"></a> `max_amount` | `string` |
| <a id="property-min_amount"></a> `min_amount` | `string` |

***

### CancelRequest

#### Properties

| Property | Type |
| ------ | ------ |
| <a id="property-cancel_message"></a> `cancel_message` | `string` |

***

### ChainClient

Query and broadcast on one chain. A throw fails the pass, and the next pass
asks again. Bound each request you make, such as `fetch` with
`AbortSignal.timeout`: the driver waits on a call for as long as it takes,
since a history read may need many requests, and it passes swaps one at a
time, each under its lock. Keep a body by txid only once it is confirmed: a
txid leaves out the witness, so an unconfirmed body can differ from the one
a block confirms.

#### Methods

##### addressHistory()

```ts
addressHistory(address: string): Promise<History>;
```

Every transaction paying or spending `address`, the mempool's by txid as
the listing names them, without a request each.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `address` | `string` |

###### Returns

`Promise`&lt;[`History`](#history)&gt;

##### broadcast()

```ts
broadcast(txHex: string): Promise<string>;
```

Broadcasts a signed transaction and returns its txid.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `txHex` | `string` |

###### Returns

`Promise`&lt;`string`&gt;

##### getFeeRate()

```ts
getFeeRate(target: number): Promise<number>;
```

Estimate for confirmation within `target` blocks, in sat/vB. Throws when
the backend has none.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `target` | `number` |

###### Returns

`Promise`&lt;`number`&gt;

##### getHeight()

```ts
getHeight(): Promise<number>;
```

###### Returns

`Promise`&lt;`number`&gt;

##### outspend()

```ts
outspend(txid: string, vout: number): Promise<HistoryTx | undefined>;
```

The transaction spending output `vout` of `txid`, mempool included, or
`undefined` while it is unspent: Esplora's `/tx/:txid/outspend/:vout`
with the spending transaction fetched. Read from the output itself, so it
is found however many other transactions crowd the address's history.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `txid` | `string` |
| `vout` | `number` |

###### Returns

`Promise`&lt;[`HistoryTx`](#historytx) \| `undefined`&gt;

***

### ChainConfig

The knobs that mean something per chain, for `Driver.withChain`. Each
field left out keeps the chain's default. Depths are in blocks, counted
from a confirmation, since a timelock on an unconfirmed output has not
started.

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-blocktime"></a> `blockTime?` | `number` | Expected block interval in seconds, to compare a block deadline with a wall-clock one. Defaults to 600 on Bitcoin, 60 on Liquid. |
| <a id="property-claimmargin"></a> `claimMargin?` | `number` | How much CSV must remain when a swap-out's preimage goes out. Once less is left, the claim pays the estimate where it is above the quoted rate. Defaults to 252 on Bitcoin, 2520 on Liquid. |
| <a id="property-fundingtimeout"></a> `fundingTimeout?` | `number` | From creation, the most a swap with nothing on chain is given, in seconds. A swap-in asks the server to cancel at it, or at its claim invoice's expiry if sooner, and is refused unless the server waits this long and `minConfs + 1` blocks more and its claim invoice outlasts those blocks. A swap-out is refused when its hold invoice outlasts it. Defaults to 1200 on Bitcoin, 900 on Liquid. |
| <a id="property-maxfeerate"></a> `maxFeeRate?` | `number` | The rate no spend goes above, in sat/vB, finite and positive. A swap-out holds its preimage while the estimate is above it. Defaults to 100 on Bitcoin, 1 on Liquid. |
| <a id="property-maxrefundcsv"></a> `maxRefundCsv?` | `number` | The longest CSV accepted on a swap-in deposit. Defaults to 1008 on Bitcoin, 10080 on Liquid. |
| <a id="property-minconfs"></a> `minConfs?` | `number` | The depth that releases a swap-out's preimage, and that a spend reaches before it closes a swap, at least 1. Defaults to 3 on Bitcoin, 2 on Liquid. |

***

### ChainPolicyResponse

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-asset"></a> `asset` | `Partial`&lt;`Record`&lt;`string`, [`AssetPolicyResponse`](#assetpolicyresponse)&gt;&gt; | - |
| <a id="property-block_time"></a> `block_time` | `number` | - |
| <a id="property-confs"></a> `confs` | `number` | - |
| <a id="property-dest_csv"></a> `dest_csv` | `number` | CSV timelock on a swap-out opening tx, in this chain's blocks. |
| <a id="property-min_base_fee_multiplier"></a> `min_base_fee_multiplier` | `number` | Dust-guard floor: minimum receive amount as a multiple of this chain's base fee. |
| <a id="property-service_ppm"></a> `service_ppm` | `number` | - |
| <a id="property-source_csv"></a> `source_csv` | `number` | CSV timelock on a swap-in opening tx, in this chain's blocks. |
| <a id="property-timeouts"></a> `timeouts` | [`TimeoutResponse`](#timeoutresponse) | - |

***

### CreateSwapRequest

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-claim_fee_rate"></a> `claim_fee_rate?` | `number` | swap-out only: the claim's quoted rate in sat/vB. The server ignores it and keeps it in the signed body, so a restore gets it back. |
| <a id="property-claim_invoice"></a> `claim_invoice?` | `string` | swap-in only. |
| <a id="property-dest_asset_id"></a> `dest_asset_id` | `string` \| `null` | - |
| <a id="property-dest_blinding_pubkey"></a> `dest_blinding_pubkey?` | `string` | swap-out and swap-chain, Liquid only. |
| <a id="property-dest_chain"></a> `dest_chain` | [`Chain`](#chain) \| `null` | - |
| <a id="property-dest_claim_pubkey"></a> `dest_claim_pubkey?` | `string` | swap-out and swap-chain. |
| <a id="property-integrator_id"></a> `integrator_id?` | `string` | The ID Blockstream issued the integrator whose app creates the swap. Sent exactly when the request carries that integrator's JWT for it. |
| <a id="property-payment_hash"></a> `payment_hash?` | `string` | swap-out and swap-chain: preimage hash for the destination HTLC. |
| <a id="property-protocol_version"></a> `protocol_version` | `string` | - |
| <a id="property-quote_id"></a> `quote_id?` | `string` | Optional `GET /v1/info` quote locking the base fee. |
| <a id="property-receive_amount"></a> `receive_amount` | `string` | - |
| <a id="property-send_amount"></a> `send_amount` | `string` | - |
| <a id="property-source_asset_id"></a> `source_asset_id` | `string` \| `null` | - |
| <a id="property-source_blinding_pubkey"></a> `source_blinding_pubkey?` | `string` | swap-in and swap-chain, Liquid only. |
| <a id="property-source_chain"></a> `source_chain` | [`Chain`](#chain) \| `null` | - |
| <a id="property-source_refund_pubkey"></a> `source_refund_pubkey?` | `string` | swap-in and swap-chain. |
| <a id="property-swap_id"></a> `swap_id` | `string` | - |
| <a id="property-user_claim_address"></a> `user_claim_address?` | `string` | swap-out and swap-chain. |
| <a id="property-user_id"></a> `user_id` | `string` | - |
| <a id="property-user_refund_address"></a> `user_refund_address?` | `string` | swap-in and swap-chain. |

***

### Destinations

Where funds land when a swap is created without an address. A throw or a
rejection fails whatever asked for one. Must resolve promptly: the loop
ticks swaps one at a time and waits on it.

#### Methods

##### claimAddress()

```ts
claimAddress(chain: Chain): string | Promise<string>;
```

Where a swap-out on `chain` claims to; asked at creation.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `chain` | [`Chain`](#chain) |

###### Returns

`string` \| `Promise`&lt;`string`&gt;

##### refundAddress()

```ts
refundAddress(chain: Chain): string | Promise<string>;
```

Where a swap-in on `chain` refunds to; asked once it has something
spendable under the script, and kept as its refund address once a refund
to it is out. An address of another network, or on Liquid one that is not
confidential, fails the refund, and the next pass asks again.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `chain` | [`Chain`](#chain) |

###### Returns

`string` \| `Promise`&lt;`string`&gt;

***

### DriverConfig

The knobs true of the driver whatever it swaps, for `Driver.withConfig`.
Each field left out keeps its default. Times are seconds on the driver's
own clock, never one the server reports.

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-feeconftarget"></a> `feeConfTarget?` | `number` | The target every fee estimate is read at, in blocks. Defaults to 3. |
| <a id="property-feeratecachettl"></a> `feeRateCacheTtl?` | `number` | How long a chain's fee estimate is reused before it is read again; zero reads it every pass. Defaults to 30. |
| <a id="property-maxhtlchold"></a> `maxHtlcHold?` | `number` | The longest a swap-out's hold invoice may hold the payment, in Lightning blocks. Defaults to 1008. |
| <a id="property-pollinterval"></a> `pollInterval?` | `number` | The longest wait between passes without a signal. Defaults to 15. |
| <a id="property-refundtimeout"></a> `refundTimeout?` | `number` | From a swap-in's end, how long it keeps getting passes once nothing of the user's is left to move. Defaults to 3600. |
| <a id="property-servertimeout"></a> `serverTimeout?` | `number` | How long a call to the server may go unanswered before it fails as `Transport`, and a call to the integrator before it fails as `Integrator`. Defaults to 30. |

***

### DriverError

What a driver call failed with: an `Error` with a `code` to act on and a
`message` to show. `retryable` means the chain or server was unreachable,
or the server asked to slow down, and the next call sees the same world;
anything else needs attention before acting again. It is no class, so tell
one apart with `isDriverError`, not `instanceof`.

#### Extends

- `Error`

#### Properties

| Property | Modifier | Type | Description | Overrides | Inherited from |
| ------ | ------ | ------ | ------ | ------ | ------ |
| <a id="property-cause-1"></a> `cause?` | `public` | `unknown` | - | - | `Error.cause` |
| <a id="property-code-1"></a> `code` | `readonly` | [`DriverErrorCode`](#drivererrorcode) | - | - | - |
| <a id="property-httpstatus"></a> `httpStatus` | `readonly` | `number` \| `undefined` | The HTTP status the server answered with, `undefined` when the failure is not an answer from the server. | - | - |
| <a id="property-message-1"></a> `message` | `public` | `string` | - | - | `Error.message` |
| <a id="property-name-1"></a> `name` | `readonly` | `"DriverError"` | - | `Error.name` | - |
| <a id="property-retryable"></a> `retryable` | `readonly` | `boolean` | - | - | - |
| <a id="property-stack-1"></a> `stack?` | `public` | `string` | - | - | `Error.stack` |

***

### Endpoint

One end of a swap: on chain when `chain` is set, Lightning when it is
not. The server holds the opposite role on each end, the claim key of a
source and the refund key of a dest.

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-asset-1"></a> `asset` | `string` \| `null` | - |
| <a id="property-chain"></a> `chain` | [`Chain`](#chain) \| `null` | - |
| <a id="property-csv"></a> `csv` | `number` \| `null` | - |
| <a id="property-destination"></a> `destination` | `string` \| `null` | On chain, where the end pays out: the refund address of a source, the claim address of a dest. |
| <a id="property-invoice"></a> `invoice` | `string` \| `null` | Lightning: the invoice, paid to a SwapIn, paid by a SwapOut. |
| <a id="property-serverblindingpubkey"></a> `serverBlindingPubkey` | `string` \| `null` | - |
| <a id="property-serverprivkey"></a> `serverPrivkey` | `string` \| `null` | The server's key, once it arrived and verified against its public key. |
| <a id="property-serverpubkey"></a> `serverPubkey` | `string` \| `null` | - |

***

### ErrorResponse

The body of every `4xx`/`5xx` response.

#### Properties

| Property | Type |
| ------ | ------ |
| <a id="property-code-2"></a> `code` | [`ErrorCode`](#errorcode) |
| <a id="property-message-2"></a> `message` | `string` |

***

### FeeEstimate

#### Properties

| Property | Type |
| ------ | ------ |
| <a id="property-dest"></a> `dest` | `string` |
| <a id="property-source"></a> `source` | `string` |

***

### Fund

SwapIn: one output under the script that is ours, and where its refund
stands. The deposit the server was paid for is not listed, nor is an
output the server took by its own path.

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-amount"></a> `amount` | `string` | In sats. |
| <a id="property-outpoint"></a> `outpoint` | [`Outpoint`](#outpoint) | - |
| <a id="property-state-1"></a> `state` | [`FundState`](#fundstate) | - |

***

### History

The transactions paying or spending an address. The mempool's come as
txids only: anyone can add to it for free, so its bodies are never read.

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-confirmed"></a> `confirmed` | [`HistoryTx`](#historytx)[] | Every confirmed one, with its body. |
| <a id="property-pending"></a> `pending` | `string`[] | The txids of those in the mempool. |

***

### HistoryTx

One transaction with its body.

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-height"></a> `height?` | `number` \| `null` | The confirming block, unset while in the mempool. |
| <a id="property-hex"></a> `hex` | `string` | - |

***

### InfoResponse

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-fee_estimates"></a> `fee_estimates?` | `Partial`&lt;`Record`&lt;[`Chain`](#chain), [`FeeEstimate`](#feeestimate)&gt;&gt; | - |
| <a id="property-online"></a> `online` | `boolean` | Whether the Lightning node pays and receives; `false` while it runs in offline mode. |
| <a id="property-policy"></a> `policy` | [`Policy`](#policy) | - |
| <a id="property-quote_id-1"></a> `quote_id?` | `string` | - |
| <a id="property-quote_ttl"></a> `quote_ttl` | `number` | Seconds a `quote_id` stays valid once issued. |

***

### Integrator

Your server, as the driver asks it to attribute swaps to you. A throw, a
rejection, or no answer within `serverTimeout` fails the create or the
quote that asked.

#### Methods

##### getJwt()

```ts
getJwt(swap: SwapClaim): string | Promise<string>;
```

A JWT your server signs for `swap`, asked right before each create.
Sign `swap` unchanged as the JWT's `swap` claim.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swap` | [`SwapClaim`](#swapclaim) |

###### Returns

`string` \| `Promise`&lt;`string`&gt;

##### getTerms()

```ts
getTerms(source: Chain | null, dest: Chain | null): 
  | IntegratorTerms
  | Promise<IntegratorTerms>;
```

The user's terms for a swap from `source` to `dest`, an end being
Lightning when its chain is `null`; asked by each quote.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `source` | [`Chain`](#chain) \| `null` |
| `dest` | [`Chain`](#chain) \| `null` |

###### Returns

  \| [`IntegratorTerms`](#integratorterms)
  \| `Promise`&lt;[`IntegratorTerms`](#integratorterms)&gt;

***

### IntegratorPolicyResponse

`GET /v1/integrator`: the policy of the integrator whose API JWT asked.
The operator may change it at any time. A suspended integrator cannot ask.

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-max_amount-1"></a> `max_amount` | `string` | - |
| <a id="property-max_locked_swaps"></a> `max_locked_swaps` | `number` | Its swaps holding user money at which a new swap of its is refused. |
| <a id="property-min_amount-1"></a> `min_amount` | `string` | The smallest and largest `receive_amount` its JWTs may pin, in sats. |
| <a id="property-min_service_ppm"></a> `min_service_ppm` | `number` | The lowest price its JWTs may set, in ppm. |

***

### IntegratorTerms

A user's terms from its integrator, in place of `/v1/info`'s, though a
price above the public one is never used. Its fields are snake_case in
every SDK, as the integrator's server sends them.

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-max_amount-2"></a> `max_amount` | `string` | - |
| <a id="property-min_amount-2"></a> `min_amount` | `string` | The smallest and largest `receive_amount`, in sats. |
| <a id="property-service_ppm-1"></a> `service_ppm` | `number` | The price, in ppm. |

***

### LightningPolicyResponse

#### Properties

| Property | Type |
| ------ | ------ |
| <a id="property-max_amount-3"></a> `max_amount` | `string` |
| <a id="property-min_amount-3"></a> `min_amount` | `string` |
| <a id="property-service_ppm-2"></a> `service_ppm` | `number` |

***

### Outpoint

Chain-neutral reference to a transaction output.

#### Properties

| Property | Type |
| ------ | ------ |
| <a id="property-txid"></a> `txid` | `string` |
| <a id="property-vout"></a> `vout` | `number` |

***

### Pagination

#### Properties

| Property | Type |
| ------ | ------ |
| <a id="property-has_next"></a> `has_next` | `boolean` |
| <a id="property-limit"></a> `limit` | `number` |
| <a id="property-offset"></a> `offset` | `number` |
| <a id="property-total"></a> `total` | `number` |

***

### Policy

#### Properties

| Property | Type |
| ------ | ------ |
| <a id="property-chain-1"></a> `chain` | `Partial`&lt;`Record`&lt;[`Chain`](#chain), [`ChainPolicyResponse`](#chainpolicyresponse)&gt;&gt; |
| <a id="property-invoice_expiry"></a> `invoice_expiry` | `number` |
| <a id="property-lightning"></a> `lightning` | [`LightningPolicyResponse`](#lightningpolicyresponse) |
| <a id="property-network-2"></a> `network` | [`SwapNetwork`](#swapnetwork) |
| <a id="property-protocol_version-1"></a> `protocol_version` | `string` |

***

### Quote

`GET /v1/info` reduced to two ends and one amount, with the quote ID
that locks it. An end is Lightning when it has no chain. Both amounts
are binding: the request carries them as they are here.

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-awaitopeningtx"></a> `awaitOpeningTx` | `number` \| `null` | SwapIn: how long after creation the server waits for the deposit to confirm, in seconds. Creating the swap is refused when the chain's funding timeout and the blocks a deposit takes to confirm outlast it. |
| <a id="property-basefee"></a> `baseFee` | `string` | - |
| <a id="property-claimfee"></a> `claimFee` | `string` \| `null` | SwapOut: the keypath claim's fee at that rate, paid out of the amount received. A claim by the preimage, when the server withholds its key, is larger and pays more at the same rate. |
| <a id="property-claimfeerate"></a> `claimFeeRate` | `number` \| `null` | SwapOut: the rate our claim pays, in sat/vB. |
| <a id="property-destassetid"></a> `destAssetId` | `string` \| `null` | - |
| <a id="property-destchain"></a> `destChain` | [`Chain`](#chain) \| `null` | - |
| <a id="property-fee"></a> `fee` | `string` | The whole spread: what the user sends less what they receive. |
| <a id="property-network-3"></a> `network` | [`SwapNetwork`](#swapnetwork) | The server's network. Creating the swap is refused on another. |
| <a id="property-quoteid"></a> `quoteId` | `string` | - |
| <a id="property-receiveamount"></a> `receiveAmount` | `string` | - |
| <a id="property-sendamount"></a> `sendAmount` | `string` | - |
| <a id="property-servicefee"></a> `serviceFee` | `string` | The spread less the base fee. |
| <a id="property-serviceppm"></a> `servicePpm` | `number` | The price the quote used: the public one, or the integrator's when it is lower. The integrator's JWT for the swap carries it. |
| <a id="property-sourceassetid"></a> `sourceAssetId` | `string` \| `null` | - |
| <a id="property-sourcechain"></a> `sourceChain` | [`Chain`](#chain) \| `null` | - |

***

### RevealClaimRequest

#### Properties

| Property | Type |
| ------ | ------ |
| <a id="property-source_refund_privkey"></a> `source_refund_privkey` | `string` |

***

### RevealPreimageRequest

#### Properties

| Property | Type |
| ------ | ------ |
| <a id="property-preimage"></a> `preimage` | `string` |

***

### Sent

The messages already delivered, since a message leaves no trace on chain.

#### Properties

| Property | Type |
| ------ | ------ |
| <a id="property-cancel"></a> `cancel` | `boolean` |
| <a id="property-preimage-1"></a> `preimage` | `boolean` |
| <a id="property-refundkey"></a> `refundKey` | `boolean` |

***

### ServerCancel

The server's cancel in its words: its `ErrorType` name and the message
the cancel came with. Shown, never verified.

#### Properties

| Property | Type |
| ------ | ------ |
| <a id="property-cancelmessage"></a> `cancelMessage` | `string` \| `null` |
| <a id="property-errortype"></a> `errorType` | `string` \| `null` |

***

### ServerClient

The server API as the driver calls it, over the wire objects as they are:
`AnySwapClient`, or one of your own. Amounts in a body are decimal strings,
as on the wire; every integer is a number. A throw with a numeric `status`
is the server's answer, its `code` the server's error code, as an
`AnySwapError` carries them; any other throw is the server being
unreachable.

#### Methods

##### cancel()

```ts
cancel(swapId: string, body: CancelRequest): Promise<void>;
```

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swapId` | `string` |
| `body` | [`CancelRequest`](#cancelrequest) |

###### Returns

`Promise`&lt;`void`&gt;

##### createSwap()

```ts
createSwap(body: CreateSwapRequest, integratorJwt?: string): Promise<void>;
```

Sends `integratorJwt`, when there is one, in the
`X-Anyswap-Integrator-Jwt` header.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `body` | [`CreateSwapRequest`](#createswaprequest) |
| `integratorJwt?` | `string` |

###### Returns

`Promise`&lt;`void`&gt;

##### getInfo()

```ts
getInfo(): Promise<InfoResponse>;
```

###### Returns

`Promise`&lt;[`InfoResponse`](#inforesponse)&gt;

##### getSwap()

```ts
getSwap(swapId: string): Promise<SwapState>;
```

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swapId` | `string` |

###### Returns

`Promise`&lt;[`SwapState`](#swapstate)&gt;

##### listSwaps()

```ts
listSwaps(filter: SwapFilter): Promise<SwapListResponse>;
```

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `filter` | [`SwapFilter`](#swapfilter) |

###### Returns

`Promise`&lt;[`SwapListResponse`](#swaplistresponse)&gt;

##### revealClaim()

```ts
revealClaim(swapId: string, body: RevealClaimRequest): Promise<void>;
```

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swapId` | `string` |
| `body` | [`RevealClaimRequest`](#revealclaimrequest) |

###### Returns

`Promise`&lt;`void`&gt;

##### revealPreimage()

```ts
revealPreimage(swapId: string, body: RevealPreimageRequest): Promise<void>;
```

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swapId` | `string` |
| `body` | [`RevealPreimageRequest`](#revealpreimagerequest) |

###### Returns

`Promise`&lt;`void`&gt;

***

### Signals

A push channel naming swaps worth reading sooner; resolves `undefined` while it is down.

#### Methods

##### next()

```ts
next(): Promise<string | undefined>;
```

###### Returns

`Promise`&lt;`string` \| `undefined`&gt;

***

### SwapClaim

The swap an integrator JWT is for: the JWT's `swap` claim, named and
encoded as in the `POST /v1/swap` body. An unknown field refuses the JWT.

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-dest_chain-1"></a> `dest_chain` | [`Chain`](#chain) \| `null` | - |
| <a id="property-receive_amount-1"></a> `receive_amount` | `string` | - |
| <a id="property-service_ppm-3"></a> `service_ppm` | `number` | The price the swap was quoted at: the public one, or the integrator's when its terms set one. |
| <a id="property-source_chain-1"></a> `source_chain` | [`Chain`](#chain) \| `null` | `null` for Lightning. Read through `Option` itself, so a missing chain is refused rather than read as Lightning. |
| <a id="property-swap_id-1"></a> `swap_id` | `string` | - |
| <a id="property-user_id-1"></a> `user_id` | `string` | - |

***

### SwapFilter

Which of this wallet's swaps a listing returns, newest first. The filters
intersect and apply before `limit` and `offset`, so the page's `total`
counts what they matched. A filter left out or empty keeps every swap.

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-createdafter"></a> `createdAfter?` | `number` | Keeps swaps created at or after this unix timestamp, in seconds. |
| <a id="property-createdbefore"></a> `createdBefore?` | `number` | Keeps swaps created at or before this unix timestamp, in seconds. |
| <a id="property-errortype-1"></a> `errorType?` | `string`[] | Keeps swaps canceled for any of these reasons, such as `Timeout`. Only a canceled swap has one, so this drops every other swap. |
| <a id="property-isactive"></a> `isActive?` | `boolean` | `true` keeps only active swaps, `false` only finished ones. |
| <a id="property-limit-1"></a> `limit?` | `number` | Page size, at most 100. Defaults to 20. |
| <a id="property-maxamount"></a> `maxAmount?` | `string` | Keeps swaps whose `receive_amount` is at most this many sats. |
| <a id="property-minamount"></a> `minAmount?` | `string` | Keeps swaps whose `receive_amount` is at least this many sats. |
| <a id="property-offset-1"></a> `offset?` | `number` | How many matching swaps to skip. |
| <a id="property-search"></a> `search?` | `string` | Keeps swaps where `swap_id`, `payment_hash`, `claim_invoice`, `source_txid`, `dest_txid` or `user_claim_address` equals this value. The match ignores case but is exact, not a prefix. |
| <a id="property-status-1"></a> `status?` | `string`[] | Keeps swaps in any of these statuses, such as `Claimed` and `Refunded`. |
| <a id="property-swaptype-1"></a> `swapType?` | [`SwapType`](#swaptype) | Keeps only swaps of this type. |
| <a id="property-withcreaterequest"></a> `withCreateRequest?` | `boolean` | `true` carries each swap's `create_request_*` fields, as a read of one swap does. |

***

### SwapListResponse

#### Properties

| Property | Type |
| ------ | ------ |
| <a id="property-pagination"></a> `pagination` | [`Pagination`](#pagination) |
| <a id="property-swaps"></a> `swaps` | [`SwapState`](#swapstate)[] |

***

### SwapRecord

One swap as the driver keeps it: both ends frozen at acceptance, the
status, and what the chain cannot report. Our own keys derive from the
swap ID. Amounts serialize as decimal strings, as the API's do.

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-basefee-1"></a> `baseFee` | `string` | The server's split of what the user sends less what they receive: the base fee for its transactions, the service fee the rest. |
| <a id="property-claimfeerate-1"></a> `claimFeeRate?` | `number` \| `null` | SwapOut: our claim's rate in sat/vB, the quote's claim fee rate raised by bumps. A restore reads the quoted rate back from the signed request, without the bumps. Unset on a SwapIn, or on a SwapOut from before it, whose claim pays the estimate. |
| <a id="property-dest-1"></a> `dest` | [`Endpoint`](#endpoint) | - |
| <a id="property-endedat"></a> `endedAt` | `number` \| `null` | When the status was first seen final with nothing under the script waiting in the mempool: our clock, or the server's on restore. What the driver's refund timeout counts from. |
| <a id="property-funds"></a> `funds` | [`Fund`](#fund)[] | SwapIn: what under the script is ours, as the last pass left it. |
| <a id="property-paymenthash"></a> `paymentHash` | `number`[] | - |
| <a id="property-preimage-2"></a> `preimage` | `number`[] \| `null` | The preimage once seen and hashed to the payment hash: on a SwapIn the server's, from its report or its claim, on a SwapOut ours, from a claim of ours on chain. |
| <a id="property-receiveamount-1"></a> `receiveAmount` | `string` | - |
| <a id="property-sendamount-1"></a> `sendAmount` | `string` | - |
| <a id="property-sent"></a> `sent` | [`Sent`](#sent) | - |
| <a id="property-servercancel"></a> `serverCancel` | [`ServerCancel`](#servercancel) \| `null` | The server's cancel, kept from the first pass that read one. Never cleared, since a cancel is final on the server. |
| <a id="property-serverstatus"></a> `serverStatus` | `string` \| `null` | The server's status as the last pass that reached it read it, unset before one. Shown, never decided on. |
| <a id="property-servicefee-1"></a> `serviceFee` | `string` | - |
| <a id="property-source-1"></a> `source` | [`Endpoint`](#endpoint) | - |
| <a id="property-startedat"></a> `startedAt` | `number` | Our own clock at acceptance. |
| <a id="property-status-2"></a> `status` | [`DriverStatus`](#driverstatus) | - |
| <a id="property-swapid-2"></a> `swapId` | `string` | - |
| <a id="property-version"></a> `version` | `number` | - |

***

### SwapState

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-base_fee"></a> `base_fee` | `string` | - |
| <a id="property-cancel_message-1"></a> `cancel_message?` | `string` | - |
| <a id="property-claim_invoice-1"></a> `claim_invoice?` | `string` | - |
| <a id="property-claim_tx_fee"></a> `claim_tx_fee?` | `undefined` | - |
| <a id="property-create_request_body"></a> `create_request_body?` | `string` | The `POST /v1/swap` body this swap was created from, verbatim. With the two fields below it lets a client verify the swap's terms against its own signature rather than against this response. Returned by `GET /v1/swap/{id}`, and by the listing under `with_create_request`. |
| <a id="property-create_request_signature"></a> `create_request_signature?` | `string` | Hex of the 64-byte Schnorr signature over that request. |
| <a id="property-create_request_timestamp"></a> `create_request_timestamp?` | `number` | - |
| <a id="property-created_at"></a> `created_at` | `number` | - |
| <a id="property-dest_asset"></a> `dest_asset?` | `string` | - |
| <a id="property-dest_chain-2"></a> `dest_chain?` | [`Chain`](#chain) | - |
| <a id="property-dest_claim_pubkey-1"></a> `dest_claim_pubkey?` | `string` | - |
| <a id="property-dest_csv-1"></a> `dest_csv?` | `number` | - |
| <a id="property-dest_refund_privkey"></a> `dest_refund_privkey?` | `string` | - |
| <a id="property-dest_refund_pubkey"></a> `dest_refund_pubkey?` | `string` | - |
| <a id="property-dest_refund_txid"></a> `dest_refund_txid?` | `undefined` | The server's swap-out refund txid. Server-only. |
| <a id="property-dest_service_blinding_pubkey"></a> `dest_service_blinding_pubkey?` | `string` | Liquid: anyswap's blinding pubkey for the destination output. |
| <a id="property-dest_txid"></a> `dest_txid?` | `string` | - |
| <a id="property-dest_user_blinding_pubkey"></a> `dest_user_blinding_pubkey?` | `string` | Liquid: the user's blinding pubkey for the destination output. |
| <a id="property-dest_vout"></a> `dest_vout?` | `number` | - |
| <a id="property-error_type"></a> `error_type?` | `string` | - |
| <a id="property-integrator_id-1"></a> `integrator_id?` | `undefined` | The integrator the swap is attributed to. Server-only. |
| <a id="property-invoice_fee"></a> `invoice_fee?` | `undefined` | Server-only, as are the other fees and the fields marked so below: `into_api_response` leaves them out of every HTTP response. |
| <a id="property-opening_tx_fee"></a> `opening_tx_fee?` | `undefined` | - |
| <a id="property-payment_hash-1"></a> `payment_hash` | `string` | - |
| <a id="property-preimage-3"></a> `preimage?` | `string` | - |
| <a id="property-protocol_version-2"></a> `protocol_version` | `string` | - |
| <a id="property-receive_amount-2"></a> `receive_amount` | `string` | - |
| <a id="property-refund_tx_fee"></a> `refund_tx_fee?` | `undefined` | - |
| <a id="property-send_amount-1"></a> `send_amount` | `string` | - |
| <a id="property-server_claim_address"></a> `server_claim_address?` | `undefined` | Address the server's swap-in claim pays. Server-only, as the fees. |
| <a id="property-server_refund_address"></a> `server_refund_address?` | `undefined` | Address the server's swap-out refund pays. Server-only. |
| <a id="property-service_fee"></a> `service_fee` | `string` | - |
| <a id="property-source_asset"></a> `source_asset?` | `string` | - |
| <a id="property-source_chain-2"></a> `source_chain?` | [`Chain`](#chain) | - |
| <a id="property-source_claim_privkey"></a> `source_claim_privkey?` | `string` | - |
| <a id="property-source_claim_pubkey"></a> `source_claim_pubkey?` | `string` | - |
| <a id="property-source_claim_txid"></a> `source_claim_txid?` | `undefined` | The server's swap-in claim txid. Server-only. |
| <a id="property-source_csv-1"></a> `source_csv?` | `number` | - |
| <a id="property-source_refund_pubkey-1"></a> `source_refund_pubkey?` | `string` | - |
| <a id="property-source_service_blinding_pubkey"></a> `source_service_blinding_pubkey?` | `string` | Liquid: anyswap's blinding pubkey for the source output. |
| <a id="property-source_txid"></a> `source_txid?` | `string` | - |
| <a id="property-source_user_blinding_pubkey"></a> `source_user_blinding_pubkey?` | `string` | Liquid: the user's blinding pubkey for the source output. |
| <a id="property-source_vout"></a> `source_vout?` | `number` | - |
| <a id="property-status-3"></a> `status` | `string` | - |
| <a id="property-swap_id-2"></a> `swap_id` | `string` | - |
| <a id="property-swap_type"></a> `swap_type` | [`SwapType`](#swaptype) | - |
| <a id="property-transitioned_at"></a> `transitioned_at` | `number` | - |
| <a id="property-user_claim_address-1"></a> `user_claim_address?` | `string` | - |
| <a id="property-user_id-2"></a> `user_id?` | `undefined` | The user ID the swap was created with. Server-only. |
| <a id="property-user_refund_address-1"></a> `user_refund_address?` | `string` | - |

***

### SwapStateUpdate

#### Properties

| Property | Type |
| ------ | ------ |
| <a id="property-status-4"></a> `status` | `string` |
| <a id="property-swap_id-3"></a> `swap_id` | `string` |

***

### SwapStore

Durable swap records, wanted by id and nothing else. Back it with anything
that outlives the page, keeping each record as the object given: a future
SDK can upgrade old records only if they kept their self-describing form.
Must resolve promptly: the driver waits on each call while it holds the
swap's lock.

#### Methods

##### list()

```ts
list(): Promise<string[]>;
```

Every stored `swapId`, without reading the records, so one that fails
to load stops only its own swap.

###### Returns

`Promise`&lt;`string`[]&gt;

##### load()

```ts
load(swapId: string): Promise<SwapRecord | undefined>;
```

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `swapId` | `string` |

###### Returns

`Promise`&lt;[`SwapRecord`](#swaprecord) \| `undefined`&gt;

##### save()

```ts
save(record: SwapRecord): Promise<void>;
```

Replaces any record already stored under the same `swapId`.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `record` | [`SwapRecord`](#swaprecord) |

###### Returns

`Promise`&lt;`void`&gt;

***

### TimeoutResponse

Deadlines this chain enforces as a SwapIn source, in seconds. A swap left in
the matching status past its deadline is canceled. SwapOut has no deadline
here: once its opening tx confirms, the bound is the `dest_csv` timelock
in blocks.

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-await_claim_key_reveal_message"></a> `await_claim_key_reveal_message` | `number` | Deadline to reveal the cooperative claim key. |
| <a id="property-await_opening_tx"></a> `await_opening_tx` | `number` | Maximum wait for the opening tx to appear at the swap address and confirm. The claim invoice expiry may end it sooner. |

***

### WebSocketSignalsOptions

Options for [WebSocketSignals](#websocketsignals).

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-onconnectionchange"></a> `onConnectionChange?` | (`connected`: `boolean`) => `void` | Called with `false` when the socket drops and `true` when one opens, once per change and never after `stop()`. It starts disconnected, so the first call is `true`. |

## Type Aliases

### Cancellation

```ts
type Cancellation = "Requested" | "TooLate";
```

The answer to `cancel`: `Requested` means the swap is canceled or closes
when the server confirms it, and `TooLate` means the payment landed first
and the swap continues.

***

### CancelReason

```ts
type CancelReason = 
  | {
  kind: "ServerCanceled";
} & ServerCancel
  | {
  kind: "CsvMatured";
}
  | {
  kind: "ServerRefunded";
}
  | {
  at: Height;
  kind: "ClaimWindowClosed";
};
```

Why a swap ended `Canceled`.

***

### Chain

```ts
type Chain = "bitcoin" | "liquid";
```

***

### DriverErrorCode

```ts
type DriverErrorCode = 
  | "Internal"
  | "BadRequest"
  | "NotImplemented"
  | "QuoteExpired"
  | "SwapNotFound"
  | "SwapAlreadyExists"
  | "TransitionRejected"
  | "PolicyError"
  | "TooManyConnections"
  | "Unavailable"
  | "Forbidden"
  | "PayloadTooLarge"
  | "InsufficientLiquidity"
  | "UnsupportedVersion"
  | "InvalidIntegratorJwt"
  | "Transport"
  | "Chain"
  | "Store"
  | "Wallet"
  | "Destination"
  | "Integrator"
  | "Refused"
  | "InvoiceUnreadable"
  | "InvoiceNetwork"
  | "InvoiceAmount"
  | "InvoiceExpiry"
  | "Unsigned"
  | "BadSignature"
  | "ChainNotConfigured"
  | "UnknownSwap"
  | "Unsupported"
  | "WrongSwapType"
  | "InvalidQuote"
  | "NotQuotable"
  | "AmountOutOfRange"
  | "NotBumpable"
  | "Invalid";
```

The kind of a `DriverError`. The server's codes keep the server's names;
the rest name what failed on this side. `Internal` is a fault on the
server, or on this side what should never happen; `Invalid` a bad argument,
such as a chain config, or one a binding cannot convert.

***

### DriverStatus

```ts
type DriverStatus = 
  | {
  status: "Restoring";
}
  | {
  cancelSent: boolean;
  expiresAt: Timestamp;
  pending?: boolean;
  status: "Funding";
}
  | {
  confs: number;
  feeRateSpike?: number;
  maxFeeRate?: number;
  needed: number;
  status: "Confirming";
  txid: string;
}
  | {
  claim: string | null;
  confs: number;
  fee?: string | null;
  feeRate?: number;
  feeRateSpike?: number;
  opening: string;
  status: "Claiming";
}
  | {
  fee?: string | null;
  opening: string;
  payout: string | null;
  status: "Completed";
}
  | {
  opening: string | null;
  reason: CancelReason;
  status: "Canceled";
};
```

Where a swap stands, resolved from the chain on every pass. Deadlines are
absolute so two quiet passes produce an equal status.

***

### ErrorCode

```ts
type ErrorCode = 
  | "Internal"
  | "BadRequest"
  | "NotImplemented"
  | "QuoteExpired"
  | "SwapNotFound"
  | "SwapAlreadyExists"
  | "TransitionRejected"
  | "PolicyError"
  | "TooManyConnections"
  | "Unavailable"
  | "Forbidden"
  | "PayloadTooLarge"
  | "InsufficientLiquidity"
  | "UnsupportedVersion"
  | "InvalidIntegratorJwt";
```

Machine-readable `code` carried beside `message` in every error response,
so a client never infers semantics from the HTTP status.

***

### FundState

```ts
type FundState = 
  | {
  at: Height | null;
  state: "Locked";
}
  | {
  state: "Refundable";
}
  | {
  state: "Dust";
}
  | {
  fee?: string | null;
  state: "Refunding";
  txid: string;
}
  | {
  fee?: string | null;
  state: "Refunded";
  txid: string;
};
```

Where the refund of one `Fund` stands.

***

### Height

```ts
type Height = number;
```

A block height on the swap's chain.

***

### InitInput

```ts
type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;
```

***

### PublicKey

```ts
type PublicKey = string;
```

***

### RunState

```ts
type RunState = "Idle" | "Running" | "Stopping" | "Stopped";
```

Where `run` is. `Stopped` is final.

***

### SecretKey

```ts
type SecretKey = string;
```

***

### SwapNetwork

```ts
type SwapNetwork = "mainnet" | "testnet" | "signet" | "regtest";
```

On-chain network for swap operations.

***

### SwapType

```ts
type SwapType = "SwapIn" | "SwapOut" | "SwapChain";
```

Swap kind. Directions are relative to Lightning: `SwapIn` is on-chain to
Lightning, `SwapOut` is Lightning to on-chain, `SwapChain` is on-chain to
on-chain across two different chains.

***

### TargetAmount

```ts
type TargetAmount = 
  | {
  receive: bigint;
}
  | {
  send: bigint;
};
```

Which end of a quote the caller pins: the amount they receive, or the
amount they spend.

***

### Timestamp

```ts
type Timestamp = number;
```

Unix seconds.

***

### Uuid

```ts
type Uuid = string;
```

## Functions

### amountMsatFromInvoice()

```ts
function amountMsatFromInvoice(bolt11: string): bigint;
```

#### Parameters

| Parameter | Type |
| ------ | ------ |
| `bolt11` | `string` |

#### Returns

`bigint`

***

### checkInvoice()

```ts
function checkInvoice(
   quote: Quote, 
   claimInvoice: string, 
   config?: ChainConfig | null): DriverError[];
```

Every check `claimInvoice` fails for a swap-in against `quote`, none when
`Driver.swapIn` would take it: it must be on the quote's network, for its
`receiveAmount`, and outlast the `minConfs + 1` blocks a deposit takes to
confirm. Each failure's `code` names the check, and an invoice that does
not parse fails only `InvoiceUnreadable`. `config` is the chain's config as
given to `Driver.withChain`. Lets an app show everything wrong with an
invoice as the user enters it; throws only for an argument it cannot read.

#### Parameters

| Parameter | Type |
| ------ | ------ |
| `quote` | [`Quote`](#quote-1) |
| `claimInvoice` | `string` |
| `config?` | [`ChainConfig`](#chainconfig) \| `null` |

#### Returns

[`DriverError`](#drivererror)[]

***

### claimFee()

```ts
function claimFee(chain: Chain, feeRate: number): bigint;
```

The fee in sats of a SwapOut claim on `chain` at `feeRate` sat/vB, as a
quote's `claimFee`. Throws for an unknown chain or a negative or
non-finite rate.

#### Parameters

| Parameter | Type |
| ------ | ------ |
| `chain` | [`Chain`](#chain) |
| `feeRate` | `number` |

#### Returns

`bigint`

***

### expiryAtFromInvoice()

```ts
function expiryAtFromInvoice(bolt11: string): number;
```

#### Parameters

| Parameter | Type |
| ------ | ------ |
| `bolt11` | `string` |

#### Returns

`number`

***

### generateMnemonic()

```ts
function generateMnemonic(wordCount: number): string;
```

Generates a random mnemonic; `wordCount` must be 12, 15, 18, 21, or 24.

#### Parameters

| Parameter | Type |
| ------ | ------ |
| `wordCount` | `number` |

#### Returns

`string`

***

### initializeWasm()

```ts
function initializeWasm(source?: any): Promise<void>;
```

Loads the wasm every class and function of the SDK runs on; await it once
before using any. A second call resolves with the first.

#### Parameters

| Parameter | Type | Description |
| ------ | ------ | ------ |
| `source?` | `any` | The wasm binary, in place of the environment's default: a CDN URL in browsers, the installed package in Node. |

#### Returns

`Promise`&lt;`void`&gt;

***

### isAnySwapError()

```ts
function isAnySwapError(e: unknown): e is AnySwapError;
```

Whether `e` is an [AnySwapError](#anyswaperror); narrows it in a `catch`.

#### Parameters

| Parameter | Type |
| ------ | ------ |
| `e` | `unknown` |

#### Returns

`e is AnySwapError`

***

### isDriverError()

```ts
function isDriverError(e: unknown): e is DriverError;
```

Whether `e` is a [DriverError](#drivererror); narrows it in a `catch`.

#### Parameters

| Parameter | Type |
| ------ | ------ |
| `e` | `unknown` |

#### Returns

`e is DriverError`

***

### isWasmInitialized()

```ts
function isWasmInitialized(): boolean;
```

Whether [initializeWasm](#initializewasm) has completed.

#### Returns

`boolean`

***

### networkFromInvoice()

```ts
function networkFromInvoice(bolt11: string): string;
```

#### Parameters

| Parameter | Type |
| ------ | ------ |
| `bolt11` | `string` |

#### Returns

`string`

***

### newSwapId()

```ts
function newSwapId(): string;
```

Mints a fresh random swap id (UUID v4) for a new swap.

#### Returns

`string`

***

### paymentHashFromInvoice()

```ts
function paymentHashFromInvoice(bolt11: string): string;
```

#### Parameters

| Parameter | Type |
| ------ | ------ |
| `bolt11` | `string` |

#### Returns

`string`

***

### protocolVersion()

```ts
function protocolVersion(): string;
```

The protocol version this SDK speaks, for a create request's
`protocol_version`.

#### Returns

`string`

***

### quote()

```ts
function quote(
   info: InfoResponse, 
   source: Chain | null | undefined, 
   dest: Chain | null | undefined, 
   target: TargetAmount, 
   claimFeeRate?: number | null, 
   terms?: IntegratorTerms | null): Quote;
```

A quote for a swap from `source` to `dest` from `info`, a `getInfo`
answer, an end being Lightning when its chain is `null`. `target` pins
either end, `{ receive }` or `{ send }`. A swap-out's claim pays
`claimFeeRate`, in sat/vB, which `Driver.swapOut` caps at the chain's
`maxFeeRate`; it refuses a quote without one as `InvalidQuote`.

Needs no wallet and sends no request, so an app can price an amount as the
user types it from the `getInfo` answer it keeps. Create the swap within
the server's `quote_ttl` of that read, which refuses an older quote as
`QuoteExpired`. `terms` are the user's from `Integrator.getTerms`, left out
without an integrator.

#### Parameters

| Parameter | Type |
| ------ | ------ |
| `info` | [`InfoResponse`](#inforesponse) |
| `source` | [`Chain`](#chain) \| `null` \| `undefined` |
| `dest` | [`Chain`](#chain) \| `null` \| `undefined` |
| `target` | [`TargetAmount`](#targetamount) |
| `claimFeeRate?` | `number` \| `null` |
| `terms?` | [`IntegratorTerms`](#integratorterms) \| `null` |

#### Returns

[`Quote`](#quote-1)

***

### swapFee()

```ts
function swapFee(
   receiveAmount: bigint, 
   servicePpm: number, 
   baseFee: bigint): bigint;
```

The total swap fee: `baseFee + receiveAmount * servicePpm / 1_000_000`,
saturating at `2^64 - 1`.

#### Parameters

| Parameter | Type |
| ------ | ------ |
| `receiveAmount` | `bigint` |
| `servicePpm` | `number` |
| `baseFee` | `bigint` |

#### Returns

`bigint`

***

### validateMnemonic()

```ts
function validateMnemonic(mnemonic: string): boolean;
```

#### Parameters

| Parameter | Type |
| ------ | ------ |
| `mnemonic` | `string` |

#### Returns

`boolean`
