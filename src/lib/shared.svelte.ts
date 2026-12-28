/** Something fetched again whenever what it depends on changes, but only
 *  while used, and once however many use it. */
export class Shared<T> {
  value: T | null = $state.raw(null);
  #users = 0;
  #stop: (() => void) | null = null;
  readonly #load: () => Promise<T> | null;

  /** `load` runs in an effect, so what it reads makes it run again; null when
   *  there is nothing to fetch. A failed fetch keeps the last value. */
  constructor(load: () => Promise<T> | null) {
    this.#load = load;
  }

  /** Keeps it current until the returned function is called, so an effect can
   *  return it: `$effect(() => x.use())`. */
  use(): () => void {
    if (this.#users++ === 0) this.#stop = $effect.root(() => this.#keep());
    let done = false;
    return () => {
      if (done) return;
      done = true;
      if (--this.#users === 0) this.#stop?.();
    };
  }

  #keep() {
    $effect(() => {
      const p = this.#load();
      if (!p) {
        this.value = null;
        return;
      }
      let stale = false;
      p.then(
        (v) => {
          if (!stale) this.value = v;
        },
        () => {},
      );
      return () => (stale = true);
    });
  }
}
