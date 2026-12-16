import { expect, it } from "vitest";
import { filterPhotos, searchTemplates } from "./studio-filters";

it("searches display names across categories while ignoring case and surrounding spaces", () => {
  const names = ["Logo 边框", "参数", "signature:1"];
  expect(searchTemplates(names, " logo ", { "signature:1": "My Logo" })).toEqual(["Logo 边框", "signature:1"]);
  expect(searchTemplates(names, " ")).toEqual(names);
  expect(searchTemplates(names, "none")).toEqual([]);
});

it("filters each photo status independently", () => {
  const photos = [{ path: "a" }, { path: "b" }, { path: "c" }];
  const selected = new Set(["a"]);
  const exported = new Set(["b"]);
  const overridden = new Set(["a", "c"]);
  expect(filterPhotos(photos, "all", selected, exported)).toEqual(photos);
  expect(filterPhotos(photos, "selected", selected, exported)).toEqual([photos[0]]);
  expect(filterPhotos(photos, "unselected", selected, exported)).toEqual(photos.slice(1));
  expect(filterPhotos(photos, "exported", selected, exported)).toEqual([photos[1]]);
  expect(filterPhotos(photos, "overridden", selected, exported, overridden)).toEqual([photos[0], photos[2]]);
  expect(filterPhotos(photos, "overridden", selected, exported)).toEqual([]);
});
