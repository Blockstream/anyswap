// Any number of swaps in both directions and on both chains, driven together
// by one driver: the shape of the Rust SDK's `examples/swaps.rs`.
//
// Usage: npx tsx examples/swaps.ts bcrt1q... 50000 lnbcrt1... liquid:el1qq... liquid:30000
//
// Arguments in any order. A number is a swap-out receiving that many sats, an
// `ln...` string is a swap-in invoice from your node, and anything else is the
// address the swaps of its chain pay out to: swap-out claims and swap-in
// refunds alike. A `liquid:` prefix puts an argument on Liquid instead of
// Bitcoin, with the genesis hash read from esplora and the asset id from the
// server. Pay the deposits and hold invoices by hand, watch the statuses,
// Ctrl-C when done. ANYSWAP_SERVER_URL, ANYSWAP_BITCOIN_ESPLORA_URL and, for
// Liquid swaps, ANYSWAP_LIQUID_ESPLORA_URL name the server and the Esplora
// APIs to run against.

import {
  initializeWasm,
  AnySwapClient,
  BitcoinEsplora,
  LiquidEsplora,
  Wallet,
  WebSocketSignals,
  SwapContext,
  Driver,
  MemoryStore,
  generateMnemonic,
  amountMsatFromInvoice,
  type Chain,
  type Destinations,
} from "../src";

function env(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error(`${name} is not set`);
  return value;
}

interface Spec {
  chain: Chain;
  value: string;
}

const isAmount = (value: string) => /^\d+$/.test(value);
const isInvoice = (value: string) => value.startsWith("ln");

async function main() {
  await initializeWasm();

  const addresses = new Map<Chain, string>();
  const swaps: Spec[] = [];
  for (const arg of process.argv.slice(2)) {
    const [chain, value]: [Chain, string] = arg.startsWith("liquid:")
      ? ["liquid", arg.slice("liquid:".length)]
      : ["bitcoin", arg];
    if (isAmount(value) || isInvoice(value)) swaps.push({ chain, value });
    else addresses.set(chain, value);
  }
  if (swaps.length === 0) {
    console.error("usage: swaps [addresses] [liquid:]<sats or bolt11>...");
    process.exit(1);
  }
  for (const { chain } of swaps) {
    if (!addresses.has(chain)) {
      console.error(`give a ${chain} address for the ${chain} swaps`);
      process.exit(1);
    }
  }
  // The addresses given on the command line, one per chain, for both roles.
  const destinations: Destinations = {
    claimAddress: (chain) => addresses.get(chain) ?? "",
    refundAddress: (chain) => addresses.get(chain) ?? "",
  };

  const server = new AnySwapClient(env("ANYSWAP_SERVER_URL"));
  const info = await server.getInfo();
  // In production, restore from a stored mnemonic instead of generating one.
  const wallet = Wallet.fromMnemonic(generateMnemonic(24), info.policy.network);
  const client = server.withWallet(wallet);
  const onLiquid = swaps.some(({ chain }) => chain === "liquid");
  const liquidEsplora = onLiquid
    ? new LiquidEsplora(env("ANYSWAP_LIQUID_ESPLORA_URL"))
    : undefined;
  let ctx = new SwapContext(wallet);
  if (liquidEsplora) {
    // Taking the asset from the server is a regtest convenience only: a wrong
    // asset id passes every later check, so outside regtest pin the known
    // asset id in configuration instead of asking the counterparty.
    const asset = info.policy.chain.liquid?.asset.native?.asset_id;
    if (!asset) throw new Error("the server offers no Liquid");
    ctx = ctx.withLiquid(await liquidEsplora.getBlockHash(0), asset);
  }

  let driver = new Driver(ctx, client, new MemoryStore())
    .withChain(
      "bitcoin",
      new BitcoinEsplora(env("ANYSWAP_BITCOIN_ESPLORA_URL")),
    )
    .withDestinations(destinations)
    .withSignals(new WebSocketSignals(client));
  if (liquidEsplora) driver = driver.withChain("liquid", liquidEsplora);

  for (const { chain, value } of swaps) {
    if (isAmount(value)) {
      const quote = await driver.quote(null, chain, {
        receive: BigInt(value),
      });
      const swap = await driver.swapOut(quote);
      console.log(`${swap.swapId}: pay ${await swap.claimInvoice()}`);
    } else {
      const receiveAmount = amountMsatFromInvoice(value) / 1000n;
      const quote = await driver.quote(chain, null, {
        receive: receiveAmount,
      });
      const swap = await driver.swapIn(quote, value);
      const { sendAmount } = await swap.record();
      console.log(
        `${swap.swapId}: deposit ${sendAmount} sats to ${await swap.address()}`,
      );
    }
  }

  const updates = driver.subscribe();
  driver.run();
  for await (const swap of updates) {
    const error = swap.error;
    if (error) {
      console.log(`${swap.swapId} error: ${error.message}`);
    } else {
      const record = await swap.record();
      const server = record.serverStatus ?? "unreachable";
      console.log(
        `${swap.swapId} ${JSON.stringify(record.status)} (server: ${server})`,
      );
    }
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
