import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { coalesce } from "./refresh";

describe("coalesce", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("runs once after a burst", () => {
    const action = vi.fn();
    const burst = coalesce(action, 100);
    burst.trigger();
    vi.advanceTimersByTime(50);
    burst.trigger();
    vi.advanceTimersByTime(99);
    expect(action).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(action).toHaveBeenCalledTimes(1);
    burst.trigger();
    vi.advanceTimersByTime(100);
    expect(action).toHaveBeenCalledTimes(2);
  });

  it("does nothing after being cancelled", () => {
    const action = vi.fn();
    const burst = coalesce(action, 100);
    burst.trigger();
    burst.cancel();
    vi.advanceTimersByTime(1000);
    expect(action).not.toHaveBeenCalled();
  });
});
