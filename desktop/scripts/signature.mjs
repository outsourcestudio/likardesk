// Checks signatures of the Tauri command line (minisign files in base64) the way the application does.
import { createHash, createPublicKey, verify } from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const lines = (encoded) => Buffer.from(encoded.trim(), "base64").toString("utf8").trimEnd().split("\n");
const ED25519_HEADER = Buffer.from("302a300506032b6570032100", "hex");

export const config = JSON.parse(
  fs.readFileSync(path.join(import.meta.dirname, "..", "src-tauri", "tauri.conf.json"), "utf8"),
);

/** Returns the signed comment ("timestamp:… file:… version:…"), throws when the signature is wrong. */
export function signedComment(bytes, signature, publicKey = config.plugins.updater.pubkey) {
  const key = Buffer.from(lines(publicKey)[1], "base64");
  const [, sign, trusted, commentSign] = lines(signature);
  const packed = Buffer.from(sign, "base64");
  const comment = trusted.replace(/^trusted comment: /, "");

  if (!packed.subarray(2, 10).equals(key.subarray(2, 10))) throw new Error("signed with another key");
  const ed25519 = createPublicKey({ key: Buffer.concat([ED25519_HEADER, key.subarray(10)]), format: "der", type: "spki" });
  const hash = createHash("blake2b512").update(bytes).digest();
  const whole = Buffer.concat([packed.subarray(10), Buffer.from(comment)]);
  if (
    packed.subarray(0, 2).toString() !== "ED" ||
    !verify(null, hash, ed25519, packed.subarray(10)) ||
    !verify(null, whole, ed25519, Buffer.from(commentSign, "base64"))
  ) {
    throw new Error("the signature does not match the file");
  }
  return comment;
}

// node signature.mjs <file>: checks <file>.sig with the key inside the application
if (process.argv[1] === import.meta.filename) {
  const file = process.argv[2];
  console.log(`${file}: ${signedComment(fs.readFileSync(file), fs.readFileSync(`${file}.sig`, "utf8"))}`);
}
