// Assemble the same offline assets for all three web views. No remote scripts.
import { cpSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
process.chdir(fileURLToPath(new URL(".", import.meta.url)));
const dest = process.argv[2] === "harmony" ? "harmony/entry/src/main/resources/rawfile" : "www";
const bodies = "../desktop/src-tauri/resources/camera_bodies";
const profiles = JSON.parse(readFileSync(bodies + "/catalog.json", "utf8"));
mkdirSync(dest + "/bodies", { recursive: true });
cpSync("web", dest, { recursive: true });
cpSync("node_modules/exifr/dist/lite.umd.js", dest + "/exifr.js");
cpSync("node_modules/exifr/LICENSE", dest + "/exifr-license.txt");
cpSync(bodies + "/LICENSES", dest + "/LICENSES", { recursive: true });
writeFileSync(dest + "/catalog.js", "window.cameras=" + JSON.stringify(profiles) + ";");
// A data URL keeps canvas export available even on file: and resource: origins.
// Load only the selected body instead of decoding the entire catalogue.
for (const p of profiles) {
  const png = readFileSync(bodies + "/" + p.image).toString("base64");
  writeFileSync(dest + "/bodies/" + p.slug + ".js", 'window.bodyData="data:image/png;base64,' + png + '";');
}
if (process.argv[2] === "harmony") {
  mkdirSync("harmony/AppScope/resources/base/media", { recursive: true });
  cpSync("../desktop/src-tauri/icons/icon.png", "harmony/AppScope/resources/base/media/icon.png");
}
