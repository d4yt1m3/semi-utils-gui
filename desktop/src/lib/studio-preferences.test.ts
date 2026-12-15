import { expect, it } from "vitest";
import { decodePreference, togglePreference } from "./studio-preferences";

it("recovers from malformed and unsupported preferences", () => {
  for (const raw of [null, "{", '{"version":2,"items":["a"]}', '{"version":1,"items":{}}']) {
    expect(decodePreference(raw)).toEqual([]);
  }
  expect(decodePreference('{"version":1,"items":["a",null,"a","b"]}')).toEqual(["a", "b"]);
});

it("toggles an item without mutating the original list", () => {
  const items = ["a"];
  expect(togglePreference(items, "b")).toEqual(["a", "b"]);
  expect(togglePreference(items, "a")).toEqual([]);
  expect(items).toEqual(["a"]);
});
