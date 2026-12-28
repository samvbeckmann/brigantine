// The bits of a browser the stores need. Import this before them.

const kept = new Map<string, string>();
const storage = {
  getItem: (k: string) => kept.get(k) ?? null,
  setItem: (k: string, v: string) => void kept.set(k, String(v)),
  removeItem: (k: string) => void kept.delete(k),
  clear: () => kept.clear(),
};

/** A socket the test plays the server of. */
export class FakeSocket {
  static last: FakeSocket;
  sent: any[] = [];
  onopen?: () => void;
  onmessage?: (e: { data: string }) => void;
  onclose?: () => void;
  constructor(readonly url: string) {
    FakeSocket.last = this;
  }
  send(text: string) {
    this.sent.push(JSON.parse(text));
  }
  close() {}
  /** Something the server says. */
  says(message: object) {
    this.onmessage?.({ data: JSON.stringify(message) });
  }
}

const g = globalThis as any;
g.window ??= globalThis;
Object.defineProperty(globalThis, "localStorage", { value: storage, configurable: true });
g.WebSocket = FakeSocket;
