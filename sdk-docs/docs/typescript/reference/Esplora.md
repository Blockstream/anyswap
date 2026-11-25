Esplora blockchain clients for fetching on-chain data needed during swap execution.

The driver's `ChainClient` on each chain: it reads address histories and spends,
broadcasts the user's claim or refund, and estimates fee rates.

One client per chain: [BitcoinEsplora](#bitcoinesplora) and [LiquidEsplora](#liquidesplora). The two
chains need separate backends and floor their fee estimates at different relay
minimums.

Optional: both implement the driver's
[ChainClient](Driver.md#chainclient), so any other implementation
replaces them.

A read answered 429, 500 or 503 is asked again up to 6 times, waiting from
256 ms and doubling, and so is a broadcast answered 429, so a rate limit slows
a pass rather than failing it.

## Classes

### BitcoinEsplora

Esplora client for Bitcoin.

#### Extends

- `EsploraBase`

#### Constructors

##### Constructor

```ts
new BitcoinEsplora(
   url: string, 
   fetchFn?: (input: string | URL | Request, init?: RequestInit) => Promise<Response>, 
   options?: EsploraOptions): BitcoinEsplora;
```

###### Parameters

| Parameter | Type | Default value | Description |
| ------ | ------ | ------ | ------ |
| `url` | `string` | `undefined` | Esplora base URL including any path prefix. |
| `fetchFn` | (`input`: `string` \| `URL` \| `Request`, `init?`: `RequestInit`) => `Promise`&lt;`Response`&gt; | `fetch` | Optional `fetch` implementation. Defaults to the global `fetch`. |
| `options` | [`EsploraOptions`](#esploraoptions) | `{}` | Optional request settings, see [EsploraOptions](#esploraoptions). |

###### Returns

[`BitcoinEsplora`](#bitcoinesplora)

###### Inherited from

```ts
EsploraBase.constructor
```

#### Methods

##### addressHistory()

```ts
addressHistory(address: string): Promise<History>;
```

Every confirmed transaction paying or spending `address`, with its raw hex
and confirming height, and the txids of those in the mempool, whose bodies
are never fetched. Pages through the whole history, so a deposit can never
hide behind unrelated transactions. A confirmed transaction the indexer
lists but does not serve fails the read, so no pass decides on a history
with it missing. Confirmed bodies are fetched one at a time and kept as
each arrives, so a later read fetches only new ones, and one that fails
partway leaves the next less to fetch. A read drops the bodies no read used
for an hour.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `address` | `string` |

###### Returns

`Promise`&lt;[`History`](#history)&gt;

###### Inherited from

```ts
EsploraBase.addressHistory
```

##### broadcast()

```ts
broadcast(txHex: string): Promise<string>;
```

Broadcasts a raw transaction (hex). Returns the broadcast txid.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `txHex` | `string` |

###### Returns

`Promise`&lt;`string`&gt;

###### Inherited from

```ts
EsploraBase.broadcast
```

##### getBlockHash()

```ts
getBlockHash(height: number): Promise<string>;
```

Block hash at a given height, hex-encoded.

Height `0` is the genesis hash a
[SwapContext](Context.md#swapcontext) needs for Liquid. Read it from your
own Esplora, never from the swap server: every taproot signature the wallet
produces commits to it.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `height` | `number` |

###### Returns

`Promise`&lt;`string`&gt;

###### Inherited from

```ts
EsploraBase.getBlockHash
```

##### getFeeRate()

```ts
getFeeRate(target: number): Promise<number>;
```

Estimates the fee rate in sat/vB for a given confirmation target (in
blocks), fractional, floored at the chain's relay minimum. The indexer
reports a fixed set of targets, so this takes the cheapest one that still
confirms within `target`. With none, it throws on Bitcoin and takes the
relay minimum on Liquid.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `target` | `number` |

###### Returns

`Promise`&lt;`number`&gt;

###### Inherited from

```ts
EsploraBase.getFeeRate
```

##### getHeight()

```ts
getHeight(): Promise<number>;
```

Current chain tip height.

###### Returns

`Promise`&lt;`number`&gt;

###### Inherited from

```ts
EsploraBase.getHeight
```

##### outspend()

```ts
outspend(txid: string, vout: number): Promise<HistoryTx | undefined>;
```

The transaction spending output `vout` of `txid`, mempool included, with
its raw hex and confirming height, or `undefined` while the output is
unspent. Read from the output itself, so a spend is found however many
other transactions crowd the address's mempool history, which Esplora
caps at 50. A spend the indexer no longer serves counts as none.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `txid` | `string` |
| `vout` | `number` |

###### Returns

`Promise`&lt;[`HistoryTx`](#historytx) \| `undefined`&gt;

###### Inherited from

```ts
EsploraBase.outspend
```

***

### LiquidEsplora

Esplora client for Liquid.

#### Extends

- `EsploraBase`

#### Constructors

##### Constructor

```ts
new LiquidEsplora(
   url: string, 
   fetchFn?: (input: string | URL | Request, init?: RequestInit) => Promise<Response>, 
   options?: EsploraOptions): LiquidEsplora;
```

###### Parameters

| Parameter | Type | Default value | Description |
| ------ | ------ | ------ | ------ |
| `url` | `string` | `undefined` | Esplora base URL including any path prefix. |
| `fetchFn` | (`input`: `string` \| `URL` \| `Request`, `init?`: `RequestInit`) => `Promise`&lt;`Response`&gt; | `fetch` | Optional `fetch` implementation. Defaults to the global `fetch`. |
| `options` | [`EsploraOptions`](#esploraoptions) | `{}` | Optional request settings, see [EsploraOptions](#esploraoptions). |

###### Returns

[`LiquidEsplora`](#liquidesplora)

###### Inherited from

```ts
EsploraBase.constructor
```

#### Methods

##### addressHistory()

```ts
addressHistory(address: string): Promise<History>;
```

Every confirmed transaction paying or spending `address`, with its raw hex
and confirming height, and the txids of those in the mempool, whose bodies
are never fetched. Pages through the whole history, so a deposit can never
hide behind unrelated transactions. A confirmed transaction the indexer
lists but does not serve fails the read, so no pass decides on a history
with it missing. Confirmed bodies are fetched one at a time and kept as
each arrives, so a later read fetches only new ones, and one that fails
partway leaves the next less to fetch. A read drops the bodies no read used
for an hour.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `address` | `string` |

###### Returns

`Promise`&lt;[`History`](#history)&gt;

###### Inherited from

```ts
EsploraBase.addressHistory
```

##### broadcast()

```ts
broadcast(txHex: string): Promise<string>;
```

Broadcasts a raw transaction (hex). Returns the broadcast txid.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `txHex` | `string` |

###### Returns

`Promise`&lt;`string`&gt;

###### Inherited from

```ts
EsploraBase.broadcast
```

##### getBlockHash()

```ts
getBlockHash(height: number): Promise<string>;
```

Block hash at a given height, hex-encoded.

Height `0` is the genesis hash a
[SwapContext](Context.md#swapcontext) needs for Liquid. Read it from your
own Esplora, never from the swap server: every taproot signature the wallet
produces commits to it.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `height` | `number` |

###### Returns

`Promise`&lt;`string`&gt;

###### Inherited from

```ts
EsploraBase.getBlockHash
```

##### getFeeRate()

```ts
getFeeRate(target: number): Promise<number>;
```

Estimates the fee rate in sat/vB for a given confirmation target (in
blocks), fractional, floored at the chain's relay minimum. The indexer
reports a fixed set of targets, so this takes the cheapest one that still
confirms within `target`. With none, it throws on Bitcoin and takes the
relay minimum on Liquid.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `target` | `number` |

###### Returns

`Promise`&lt;`number`&gt;

###### Inherited from

```ts
EsploraBase.getFeeRate
```

##### getHeight()

```ts
getHeight(): Promise<number>;
```

Current chain tip height.

###### Returns

`Promise`&lt;`number`&gt;

###### Inherited from

```ts
EsploraBase.getHeight
```

##### outspend()

```ts
outspend(txid: string, vout: number): Promise<HistoryTx | undefined>;
```

The transaction spending output `vout` of `txid`, mempool included, with
its raw hex and confirming height, or `undefined` while the output is
unspent. Read from the output itself, so a spend is found however many
other transactions crowd the address's mempool history, which Esplora
caps at 50. A spend the indexer no longer serves counts as none.

###### Parameters

| Parameter | Type |
| ------ | ------ |
| `txid` | `string` |
| `vout` | `number` |

###### Returns

`Promise`&lt;[`HistoryTx`](#historytx) \| `undefined`&gt;

###### Inherited from

```ts
EsploraBase.outspend
```

## Interfaces

### EsploraOptions

How an Esplora client makes its requests.

#### Properties

| Property | Type | Description |
| ------ | ------ | ------ |
| <a id="property-signal"></a> `signal?` | `AbortSignal` | Aborts every request of this client, beside the timeout, for good once aborted. Aborting is safe at any time, but a swap-out that is `Claiming` needs passes that finish, or the server's CSV refund can take the opening. |
| <a id="property-timeout"></a> `timeout?` | `number` | Seconds each try of a request may go unanswered before it fails, above zero. Defaults to 30. A `fetch` passed in gets the timeout in `init.signal`, so its own error handling sees the `TimeoutError`. |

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

One transaction: its raw hex and confirming height, `null` in the mempool.
What the WASM driver's `ChainClient` reads.

#### Properties

| Property | Type |
| ------ | ------ |
| <a id="property-height"></a> `height` | `number` \| `null` |
| <a id="property-hex"></a> `hex` | `string` |
