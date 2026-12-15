import * as bindings from "@blockstream/anyswap-wasm";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { beforeAll, describe, expect, it, vi } from "vitest";
import * as sdk from "./index";
import {
  AnySwapClient,
  BitcoinEsplora,
  Driver,
  MemoryStore,
  SwapContext,
  Wallet,
  WebSocketSignals,
  generateMnemonic,
  initializeWasm,
  isAnySwapError,
  isDriverError,
  type ChainClient,
  type ChainConfig,
  type ServerClient,
  type Signals,
  type SwapRecord,
  type SwapStore,
} from "./index";

let wallet: Wallet;

beforeAll(async () => {
  await initializeWasm();
  wallet = Wallet.fromMnemonic(generateMnemonic(12), "regtest");
});

async function waitFor(predicate: () => boolean): Promise<void> {
  for (let i = 0; i < 100 && !predicate(); i++) {
    await new Promise((resolve) => setTimeout(resolve, 5));
  }
  expect(predicate()).toBe(true);
}

describe("the package", () => {
  it("exports every runtime value of the bindings but their loader's", () => {
    const loader = ["default", "initSync", "start"];
    const glue = /^(IntoUnderlying|__)/;
    const missing = Object.keys(bindings).filter(
      (name) => !loader.includes(name) && !glue.test(name) && !(name in sdk),
    );
    expect(missing).toEqual([]);
  });
});

describe("the SDK's own clients", () => {
  it("are the driver's interfaces as they are", () => {
    const server: ServerClient = new AnySwapClient(
      "http://server.test",
    ).withWallet(wallet);
    const chain: ChainClient = new BitcoinEsplora("http://esplora.test");
    const store: SwapStore = new MemoryStore();
    const signals: (s: WebSocketSignals) => Signals = (s) => s;
    expect([server, chain, store, signals]).toHaveLength(4);
  });

  it("fail a server request unanswered past the client's timeout", async () => {
    const silent = createServer(() => {});
    await new Promise<void>((resolve) =>
      silent.listen(0, "127.0.0.1", resolve),
    );
    const { port } = silent.address() as AddressInfo;
    try {
      const client = new AnySwapClient(`http://127.0.0.1:${port}`, 0.2);
      await expect(client.getInfo()).rejects.toSatisfy(isAnySwapError);
    } finally {
      silent.closeAllConnections();
      silent.close();
    }
  });

  it("send the integrator JWT with a create", async () => {
    let jwt: string | string[] | undefined;
    const server = createServer((req, res) => {
      jwt = req.headers["x-anyswap-integrator-jwt"];
      res.writeHead(201).end();
    });
    await new Promise<void>((resolve) =>
      server.listen(0, "127.0.0.1", resolve),
    );
    const { port } = server.address() as AddressInfo;
    try {
      const client = new AnySwapClient(`http://127.0.0.1:${port}`).withWallet(
        wallet,
      );
      await client.createSwap(
        {
          protocol_version: "3.0.0",
          swap_id: "11111111-1111-4111-8111-111111111111",
          user_id: wallet.userId,
          source_chain: null,
          source_asset_id: null,
          dest_chain: "bitcoin",
          dest_asset_id: "btc",
          receive_amount: "900",
          send_amount: "1000",
        },
        "signed",
      );
      expect(jwt).toBe("signed");
    } finally {
      server.close();
    }
  });
});

describe("WebSocketSignals", () => {
  it("queues every pushed swap id until next takes it", async () => {
    let socket: FakeWebSocket | undefined;
    let url: string | undefined;
    class FakeWebSocket {
      onopen: (() => void) | null = null;
      onmessage: ((event: { data: unknown }) => void) | null = null;
      onclose: (() => void) | null = null;

      constructor(opened: string) {
        socket = this;
        url = opened;
      }

      close() {}
    }
    vi.stubGlobal("WebSocket", FakeWebSocket);
    const client = new AnySwapClient("http://server.test").withWallet(wallet);
    const push = (swap_id: string) =>
      socket?.onmessage?.({ data: JSON.stringify({ swap_id, status: "x" }) });

    const signals = new WebSocketSignals(client);
    await waitFor(() => socket !== undefined);
    expect(url).toMatch(`ws://server.test/v1/subscribe/${wallet.userId}?`);
    socket?.onopen?.();
    push("a");
    socket?.onmessage?.({ data: "not json" });
    push("b");
    expect(await signals.next()).toBe("a");
    expect(await signals.next()).toBe("b");

    const pending = signals.next();
    push("c");
    expect(await pending).toBe("c");

    signals.stop();
    expect(await signals.next()).toBeUndefined();
    vi.unstubAllGlobals();
  });

  it("throws for a client without a wallet", () => {
    expect(
      () => new WebSocketSignals(new AnySwapClient("http://server.test")),
    ).toThrow();
  });
});

describe("Driver", () => {
  const chain: ChainClient = {
    getHeight: async () => 0,
    getFeeRate: async () => 1,
    addressHistory: async () => ({ confirmed: [], pending: [] }),
    outspend: async () => undefined,
    broadcast: async () => "",
  };
  const driver = (server: Partial<ServerClient>) =>
    new Driver(
      new SwapContext(wallet),
      server as ServerClient,
      new MemoryStore(),
    ).withChain("bitcoin", chain);
  const answering = (status: number) =>
    driver({
      getInfo: async () => {
        throw Object.assign(new Error("no"), { status });
      },
    });
  const quote = (d: Driver) => d.quote(null, "bitcoin", { receive: 1n });

  it("get resolves undefined for a swap the store lacks", async () => {
    const swap = await driver({}).get("11111111-1111-4111-8111-111111111111");
    expect(swap).toBeUndefined();
  });

  it("refuses to start outside a secure context", () => {
    vi.stubGlobal("isSecureContext", false);
    let error: unknown;
    try {
      driver({});
    } catch (e) {
      error = e;
    } finally {
      vi.unstubAllGlobals();
    }
    expect(isDriverError(error)).toBe(true);
    expect(error).toMatchObject({ code: "Invalid", retryable: false });
  });

  it("throws DriverErrors that are Errors", async () => {
    const error = await driver({})
      .get("nope")
      .catch((e: unknown) => e);
    expect(isDriverError(error)).toBe(true);
    expect(error).toBeInstanceOf(Error);
    expect(error).toMatchObject({
      name: "DriverError",
      code: "Invalid",
      retryable: false,
      httpStatus: undefined,
    });
  });

  it("tells a DriverError from any other throw", () => {
    expect(isDriverError(new Error("no"))).toBe(false);
    expect(isDriverError("DriverError")).toBe(false);
    expect(isDriverError(undefined)).toBe(false);
  });

  it("reads a thrown status as the server's answer and any other throw as transport", async () => {
    await expect(quote(answering(503))).rejects.toMatchObject({
      code: "Internal",
      retryable: true,
      httpStatus: 503,
    });
    await expect(quote(answering(400))).rejects.toMatchObject({
      code: "BadRequest",
      retryable: false,
      httpStatus: 400,
    });
    const down = driver({
      getInfo: async () => {
        throw new Error("fetch failed");
      },
    });
    await expect(quote(down)).rejects.toMatchObject({
      code: "Transport",
      retryable: true,
      httpStatus: undefined,
    });
  });

  it("keeps the server's error code beside its status", async () => {
    const expired = driver({
      getInfo: async () => {
        throw Object.assign(new Error("stale"), {
          status: 410,
          code: "QuoteExpired",
        });
      },
    });
    await expect(quote(expired)).rejects.toMatchObject({
      code: "QuoteExpired",
      httpStatus: 410,
    });
  });

  it("takes a config and per-chain overrides", () => {
    const configured = driver({})
      .withConfig({ pollInterval: 5, feeRateCacheTtl: 0 })
      .withChain("liquid", chain, { minConfs: 1, blockTime: 1 });
    expect(configured.state).toBe("Idle");
  });

  it("reads each chain knob by its camelCase name", () => {
    const refused = (config: ChainConfig) => {
      try {
        driver({}).withChain("bitcoin", chain, config);
      } catch (e) {
        return e;
      }
    };
    expect(refused({ minConfs: 0 })).toMatchObject({ code: "Invalid" });
    expect(refused({ maxFeeRate: 0 })).toMatchObject({ code: "Invalid" });
  });

  it("loads a record saved with snake_case keys and gives it camelCase", async () => {
    const swapId = "11111111-1111-4111-8111-111111111111";
    const end = { server_pubkey: null, server_blinding_pubkey: null };
    const saved = {
      version: 1,
      swap_id: swapId,
      payment_hash: Array(32).fill(0),
      source: { ...end, invoice: "lnbcrt1" },
      dest: { ...end, chain: "bitcoin", destination: "bcrt1q" },
      send_amount: "1000",
      receive_amount: "900",
      base_fee: "60",
      service_fee: "40",
      started_at: 0,
      status: { status: "Funding", expires_at: 10, cancel_sent: false },
      funds: [],
      preimage: null,
      sent: { cancel: false, refund_key: false, preimage: false },
    };
    const store: SwapStore = {
      save: async () => {},
      load: async () => saved as unknown as SwapRecord,
      list: async () => [swapId],
    };
    const loaded = new Driver(
      new SwapContext(wallet),
      {} as ServerClient,
      store,
    ).withChain("bitcoin", chain);

    const record = await (await loaded.get(swapId))?.record();
    expect(record).toMatchObject({
      swapId,
      sendAmount: "1000",
      dest: { chain: "bitcoin", serverPubkey: null },
      status: { status: "Funding", expiresAt: 10, cancelSent: false },
      sent: { refundKey: false },
    });
  });

  it("stops for good, before or after run", async () => {
    const idle = driver({});
    idle.stop();
    expect(idle.state).toBe("Stopped");
    await idle.waitStopped();

    const running = driver({});
    running.run();
    running.stop();
    await running.waitStopped();
    expect(running.state).toBe("Stopped");
    running.run();
    expect(running.state).toBe("Stopped");
  });

  it("ends a for await over its updates once stopped", async () => {
    const stopped = driver({});
    stopped.stop();
    const seen = [];
    for await (const swap of stopped.subscribe()) seen.push(swap);
    expect(seen).toEqual([]);
  });
});
