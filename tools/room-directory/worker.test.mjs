import test from "node:test";
import assert from "node:assert/strict";
import worker from "./worker.mjs";
import { fixture } from "./local.mjs";

const code = "HUB2345678";
const listing = {
  owner: "a".repeat(22), lease: "b".repeat(22), title: "Test", description: "",
  host: "Host", players: 1, capacity: 4, public: true, locked: false, viewers: true,
  protected: false, invite: "example-secret"
};
function setup() {
  const env = fixture();
  const request = (action, data = listing) => {
    const body = JSON.stringify(data);
    return worker.fetch(new Request("https://example.test/v1/rooms/" + code + "/" + action,
      { method: "POST", body, headers: { "content-length": String(Buffer.byteLength(body)) } }), env);
  };
  const rooms = async (q = "") => (await worker.fetch(
    new Request("https://example.test/v1/rooms?q=" + q), env)).json();
  return { request, rooms, env };
}

test("public results omit credentials and track online capacity", async () => {
  const { request, rooms } = setup();
  assert.equal((await request("open")).status, 200);
  const [room] = await rooms("TEST");
  assert.equal(room.code, code);
  assert.equal(room.viewers, 1);
  for (const key of ["invite", "owner", "lease"]) assert.ok(!(key in room));
  assert.deepEqual(await rooms("absent"), []);
  assert.equal((await (await request("join")).json()).invite, listing.invite);
  assert.equal((await request("pulse", { ...listing, players: 4 })).status, 200);
  assert.equal((await request("join")).status, 409);
});

test("hidden rooms, stale leases, spoofed ownership and offline codes", async () => {
  const { request, rooms, env } = setup();
  await request("open", { ...listing, public: false });
  assert.deepEqual(await rooms(), []);
  assert.equal((await request("join")).status, 200);
  const stranger = { ...listing, owner: "z".repeat(22) };
  for (const action of ["open", "pulse", "close"]) {
    assert.equal((await request(action, stranger)).status, 403);
  }
  const next = { ...listing, lease: "x".repeat(22) };
  await request("open", next);
  assert.equal((await request("close")).status, 403);
  assert.equal((await rooms()).length, 1);
  env.db.exec("UPDATE rooms SET expires=0");
  assert.equal((await request("join")).status, 404);
  assert.deepEqual(await rooms(), []);
  await worker.scheduled(null, env);
  assert.equal(env.db.prepare("SELECT invite FROM rooms").get().invite, null);
  assert.equal((await request("open", stranger)).status, 403);
  assert.equal((await request("open", next)).status, 200);
  assert.equal((await request("close", next)).status, 200);
  assert.equal((await request("pulse", next)).status, 403);
  assert.equal((await request("join")).status, 404);
});

test("validation and rate limits", async () => {
  const { request, env } = setup();
  for (const change of [{ capacity: 100 }, { title: " " }, { invite: "" }, { players: 0 }]) {
    assert.equal((await request("open", { ...listing, ...change })).status, 400);
  }
  env.LIMIT = { limit: async () => ({ success: false }) };
  assert.equal((await request("open")).status, 429);
});

test("search includes descriptions and Unicode case folding after reopening", async () => {
  const { request, rooms } = setup();
  await request("open", { ...listing, description: "ÉTAPE" });
  assert.equal((await rooms("étape")).length, 1);
  await request("open", { ...listing, title: "Next", lease: "x".repeat(22) });
  assert.deepEqual(await rooms("étape"), []);
  assert.equal((await rooms("next")).length, 1);
  assert.equal((await request("open", { ...listing, title: "\u0080" })).status, 400);
});
