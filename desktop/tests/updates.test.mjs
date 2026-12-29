import assert from "node:assert/strict";
import test from "node:test";
import { config, signedComment } from "../scripts/signature.mjs";

// The same samples as in src-tauri/src/catalog.rs, signed with a key made for the tests only
const KEY = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDEzNkM3MjZGMDY0RTAyMkIKUldRckFrNEdiM0pzRXkxZ040MjVEWmlnTXVhMHpvZFpYRU5BWE5mMVFSZE9DL0pNQlBFcnYwM3oK";
const LIST = Buffer.from('{"format":1,"revision":7,"packs":[]}');
const SIGNATURE = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRckFrNEdiM0pzRTlINFYvT09KYXBjMXFKd2VzS2grcDUzWjJnZlRGTFAyUVJPbTdRb0xUeXZZTVFiR3NjbEJmaXVkeGVKdGtyOUVvK3RVRFRiL1FScDh2enN5WnZnVUFRPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NTY3MDA2CWZpbGU6cjcuanNvbgpSWkRQanp5QU80Z3FTcXJEVGd4emIwaWpCcnFuT2FIaXIrYWo5cGxUKzBKVGpOSlQxWUcvRk1KZWRTcEYyL1ZqSEk0VktFN0loSWc4dy9tREQ4TDdCdz09Cg==";

test("a signature of the Tauri command line is checked", () => {
  assert.match(signedComment(LIST, SIGNATURE, KEY), /file:r7\.json/);
  assert.throws(() => signedComment(Buffer.from("other"), SIGNATURE, KEY), /does not match/);
  assert.throws(() => signedComment(LIST, SIGNATURE), /another key/);
});

test("the application has the key and the address of its updates", () => {
  const { pubkey, endpoints, requireSignedVersion } = config.plugins.updater;
  assert.match(Buffer.from(pubkey, "base64").toString(), /^untrusted comment: minisign public key/);
  assert.deepEqual(endpoints, ["https://github.com/outsourcestudio/likardesk/releases/latest/download/latest.json"]);
  assert.equal(requireSignedVersion, true);
});
