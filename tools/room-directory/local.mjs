// Node 24 test adapter for the SQL subset used by the Worker.
import { DatabaseSync } from "node:sqlite";
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import worker from "./worker.mjs";

export function fixture() {
  const db = new DatabaseSync(":memory:");
  db.exec(readFileSync(new URL("./schema.sql", import.meta.url), "utf8"));
  const DB = {
    prepare(sql) {
      const stmt = db.prepare(sql);
      return {
        bind(...args) {
          return {
            run: () => ({ meta: stmt.run(...args) }),
            first: () => stmt.get(...args),
            all: () => ({ results: stmt.all(...args) })
          };
        }
      };
    }
  };
  return { db, DB };
}

if (import.meta.main) {
  const env = fixture();
  createServer(async (req, res) => {
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const result = await worker.fetch(new Request("http://127.0.0.1" + req.url, {
      method: req.method,
      headers: req.headers,
      body: chunks.length ? Buffer.concat(chunks) : undefined
    }), env);
    res.writeHead(result.status, Object.fromEntries(result.headers));
    res.end(await result.text());
  }).listen(8787, "127.0.0.1");
}
