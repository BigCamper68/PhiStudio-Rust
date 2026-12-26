// Directory only. The editor hosting the room owns admission and the chart.
const ttl = 150;
const now = () => Math.floor(Date.now() / 1000);
const json = (body, status = 200) =>
  Response.json(body, { status, headers: { "cache-control": "no-store" } });
const fail = status => json({ error: status }, status);
const token = s => typeof s === "string" && /^[A-Za-z0-9_-]{22}$/.test(s);
const field = (s, length) =>
  typeof s === "string" && s.length <= length && !/[\p{Cc}\p{Cs}]/u.test(s);
const summary = "code,title,description,host,players,capacity,viewers,locked,protected";
const count = n => Number.isInteger(n) && n >= 1 && n <= 6;

async function digest(secret) {
  const bytes = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(secret));
  return btoa(String.fromCharCode(...new Uint8Array(bytes)));
}

async function handle(request, env) {
  const url = new URL(request.url);
  const db = env.DB;
  const ip = request.headers.get("cf-connecting-ip") || "local";
  if (env.LIMIT && !(await env.LIMIT.limit({ key: ip })).success) return fail(429);
  const time = now();
  if (request.method === "GET" && url.pathname === "/v1/rooms") {
    const q = url.searchParams.get("q") || "";
    if (!field(q, 80)) return fail(400);
    const { results } = await db.prepare(
      `SELECT ${summary} FROM rooms WHERE public=1 AND expires>?
       AND instr(search_text,?)>0
       ORDER BY expires DESC, code LIMIT 100`
    ).bind(time, q.toLowerCase()).all();
    return json(results);
  }
  const route = /^\/v1\/rooms\/([A-Z2-9]{10})\/(open|pulse|close|join)$/.exec(url.pathname);
  if (!route || request.method !== "POST") return fail(404);
  const [, code, action] = route;
  if (action === "join") {
    const room = await db.prepare(
      `SELECT ${summary}, invite FROM rooms WHERE code=? AND expires>? AND invite IS NOT NULL`
    ).bind(code, time).first();
    if (!room) return fail(404);
    // A returning member may be admitted even while locked. The host checks it.
    if (room.players >= room.capacity) return fail(409);
    return json(room);
  }
  const size = Number(request.headers.get("content-length"));
  if (!size || size > 8192) return fail(413);
  const data = await request.json().catch(() => null);
  if (!data || !token(data.owner) || !token(data.lease)) return fail(400);
  const owner = await digest(data.owner);
  const lease = await digest(data.lease);
  let result;
  if (action === "close") {
    result = await db.prepare(
      "UPDATE rooms SET invite=NULL,expires=? WHERE code=? AND owner=? AND lease=?"
    ).bind(time, code, owner, lease).run();
  } else {
    if (!count(data.players) || typeof data.viewers !== "boolean" ||
        typeof data.locked !== "boolean") return fail(400);
    if (action === "open") {
      if (!field(data.title, 80) || !data.title.trim() ||
          !field(data.host, 64) || !data.host.trim() || !field(data.description, 240) ||
          !count(data.capacity) || data.capacity < 2 || data.players > data.capacity ||
          typeof data.public !== "boolean" || typeof data.protected !== "boolean" ||
          !field(data.invite, 4096) || !data.invite) return fail(400);
      // D1's built-in lower() only handles ASCII.
      const search = [data.title, data.host, data.description, code].join(" ").toLowerCase();
      result = await db.prepare(
        `INSERT INTO rooms(code,owner,lease,public,title,description,host,capacity,
          players,viewers,locked,protected,invite,expires,search_text) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)
         ON CONFLICT(code) DO UPDATE SET lease=excluded.lease,public=excluded.public,
          title=excluded.title,description=excluded.description,host=excluded.host,
          capacity=excluded.capacity,players=excluded.players,viewers=excluded.viewers,
          locked=excluded.locked,protected=excluded.protected,invite=excluded.invite,
          expires=excluded.expires,search_text=excluded.search_text WHERE rooms.owner=excluded.owner`
      ).bind(code, owner, lease, +data.public, data.title, data.description, data.host,
        data.capacity, data.players, +data.viewers, +data.locked, +data.protected,
        data.invite, time + ttl, search).run();
    } else {
      result = await db.prepare(
        `UPDATE rooms SET players=?,viewers=?,locked=?,expires=?
         WHERE code=? AND owner=? AND lease=? AND invite IS NOT NULL AND capacity>=?`
      ).bind(data.players, +data.viewers, +data.locked, time + ttl, code, owner, lease, data.players).run();
    }
  }
  return result.meta.changes ? json({ ok: true }) : fail(403);
}

export default {
  async fetch(request, env) {
    try { return await handle(request, env); }
    catch { return fail(503); }
  },
  async scheduled(_event, env) {
    // Keep ownership of offline codes while dropping stale connection data.
    await env.DB.prepare("UPDATE rooms SET invite=NULL WHERE expires<=? AND invite IS NOT NULL")
      .bind(now()).run();
  }
};
