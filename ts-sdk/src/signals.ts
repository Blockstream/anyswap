import type {
  AnySwapClient,
  Signals,
  SwapStateUpdate,
} from "@blockstream/anyswap-wasm";

const RECONNECT_MIN_MS = 1_000;
const RECONNECT_MAX_MS = 30_000;

type Socket = {
  close(): void;
  onopen: (() => void) | null;
  onmessage: ((event: { data: unknown }) => void) | null;
  onclose: (() => void) | null;
};

/** Options for {@link WebSocketSignals}. */
export interface WebSocketSignalsOptions {
  /**
   * Called with `false` when the socket drops and `true` when one opens, once
   * per change and never after `stop()`. It starts disconnected, so the first
   * call is `true`.
   */
  onConnectionChange?: (connected: boolean) => void;
}

/**
 * The driver's `Signals` over the server's WebSocket for the client's wallet:
 * pass it to `Driver.withSignals`. Every swap id the server pushes is queued
 * until `next` takes it. A pushed status is a nudge, never trusted: the
 * driver reads the swap again.
 *
 * On a drop it reconnects with a freshly signed URL after a second, doubling
 * to 30 seconds while attempts fail and back to a second once one opens,
 * until `stop`. The server allows 16 subscriptions per wallet; a browser tab
 * holds one.
 *
 * Needs a global `WebSocket`, as browsers and Node 22 or later have. Throws
 * when the client has no wallet.
 */
export class WebSocketSignals implements Signals {
  private readonly queue: string[] = [];
  private waiting: ((swapId: string | undefined) => void) | undefined;
  private socket: Socket | undefined;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private delay = RECONNECT_MIN_MS;
  private connected = false;
  private stopped = false;

  constructor(
    private readonly client: Pick<AnySwapClient, "subscribeUrl">,
    private readonly options: WebSocketSignalsOptions = {},
  ) {
    this.open(client.subscribeUrl());
  }

  /**
   * Resolves with the id of the next swap the server named, waiting for one
   * when none is queued, and with `undefined` once stopped.
   */
  next(): Promise<string | undefined> {
    if (this.stopped) return Promise.resolve(undefined);
    const swapId = this.queue.shift();
    if (swapId !== undefined) return Promise.resolve(swapId);
    return new Promise((resolve) => {
      this.waiting = resolve;
    });
  }

  /** Closes the socket for good. */
  stop(): void {
    this.stopped = true;
    clearTimeout(this.timer);
    this.socket?.close();
    this.waiting?.(undefined);
    this.waiting = undefined;
  }

  private open(url: string): void {
    const WebSocket = (
      globalThis as { WebSocket?: new (url: string) => Socket }
    ).WebSocket;
    if (!WebSocket) {
      throw new Error("no global WebSocket: Node before 22 has none");
    }
    const socket = new WebSocket(url);
    this.socket = socket;
    socket.onopen = () => {
      this.delay = RECONNECT_MIN_MS;
      this.report(true);
    };
    socket.onmessage = ({ data }) => {
      let update: SwapStateUpdate;
      try {
        update = JSON.parse(String(data)) as SwapStateUpdate;
      } catch {
        return;
      }
      if (typeof update?.swap_id === "string") this.push(update.swap_id);
    };
    socket.onclose = () => {
      this.reconnect();
      this.report(false);
    };
  }

  // A wait from the upper half of the delay, so clients dropped together
  // come back apart.
  private reconnect(): void {
    if (this.stopped) return;
    this.timer = setTimeout(
      () => {
        try {
          this.open(this.client.subscribeUrl());
        } catch {
          this.reconnect();
        }
      },
      this.delay * (0.5 + Math.random() / 2),
    );
    this.delay = Math.min(this.delay * 2, RECONNECT_MAX_MS);
  }

  private report(connected: boolean): void {
    if (this.stopped || connected === this.connected) return;
    this.connected = connected;
    this.options.onConnectionChange?.(connected);
  }

  private push(swapId: string): void {
    const waiting = this.waiting;
    if (waiting) {
      this.waiting = undefined;
      waiting(swapId);
    } else {
      this.queue.push(swapId);
    }
  }
}
