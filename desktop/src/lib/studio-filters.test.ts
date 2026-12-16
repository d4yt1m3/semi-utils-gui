import { expect, it } from "vitest";
import { adjacentPhotoIndex, filterPhotos, searchTemplates, updateVisibleSelection } from "./studio-filters";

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

it("preserves hidden selections when acting on search results", () => {
  const selected = new Set(["a", "hidden"]);
  const visible = [{ path: "a" }, { path: "b" }];
  expect(updateVisibleSelection(selected, visible, "all")).toEqual(new Set(["a", "b", "hidden"]));
  expect(updateVisibleSelection(selected, visible, "invert")).toEqual(new Set(["b", "hidden"]));
  expect(updateVisibleSelection(selected, visible, "clear")).toEqual(new Set(["hidden"]));
  expect(selected).toEqual(new Set(["a", "hidden"]));
});

it("navigates visible photos and wraps without entering hidden results", () => {
  const photos = [{ path: "a" }, { path: "hidden" }, { path: "b" }];
  const visible = [photos[0], photos[2]];
  expect(adjacentPhotoIndex(photos, visible, 0, 1)).toBe(2);
  expect(adjacentPhotoIndex(photos, visible, 2, 1)).toBe(0);
  expect(adjacentPhotoIndex(photos, visible, 1, -1)).toBe(2);
  expect(adjacentPhotoIndex(photos, [], 1, -1)).toBe(1);
});
