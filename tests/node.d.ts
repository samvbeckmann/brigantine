// What the tests use of Node, to do without all of its types.
declare module "node:test" {
  export function test(name: string, f: () => void | Promise<void>): void;
  export function after(f: () => void): void;
  export function beforeEach(f: () => void): void;
}
declare module "node:assert/strict" {
  const assert: {
    equal(actual: unknown, expected: unknown, message?: string): void;
    deepEqual(actual: unknown, expected: unknown, message?: string): void;
    ok(value: unknown, message?: string): void;
    rejects(p: Promise<unknown>, match?: RegExp): Promise<void>;
  };
  export default assert;
}
