// Describes a release for installed applications: checks the signature of every file and writes
// latest.json, the file they look at once a day.
//   node desktop/scripts/make_update.mjs <folder with the files of the release>
import fs from "node:fs";
import path from "node:path";
import { config, signedComment } from "./signature.mjs";

const dir = process.argv[2];
if (!dir) throw new Error("usage: make_update.mjs <folder>");
const { version } = config;
const files = {
  "darwin-aarch64": "LikarDesk_aarch64.app.tar.gz",
  "windows-x86_64": `LikarDesk_${version}_x64-setup.exe`,
  "linux-x86_64-appimage": `LikarDesk_${version}_amd64.AppImage`,
  "linux-x86_64-deb": `LikarDesk_${version}_amd64.deb`,
};

const platforms = {};
for (const [platform, file] of Object.entries(files)) {
  // One missing system must stop the release: its users would never hear of it
  const signature = fs.readFileSync(path.join(dir, `${file}.sig`), "utf8").trim();
  const comment = signedComment(fs.readFileSync(path.join(dir, file)), signature);
  if (!comment.split("\t").includes(`version:${version}`)) throw new Error(`${file} is not signed for ${version}: ${comment}`);
  platforms[platform] = {
    signature,
    url: `https://github.com/outsourcestudio/likardesk/releases/download/v${version}/${file}`,
  };
}

const update = { version, pub_date: new Date().toISOString(), platforms };
fs.writeFileSync(path.join(dir, "latest.json"), JSON.stringify(update, null, 2));
console.log(`latest.json: ${version} for ${Object.keys(platforms).join(", ")}`);
