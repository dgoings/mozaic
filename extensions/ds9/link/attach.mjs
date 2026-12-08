// packages/ds9-carrier/src/attach.ts
import { connect } from "node:net";
import { homedir } from "node:os";

// packages/ds9-carrier/src/frames.ts
var VERSION = 2;
var MAX_LINE = 8 * 1024 * 1024;
var encoded = (frame) => JSON.stringify({ v: VERSION, ...frame });

// packages/ds9-carrier/src/places.ts
import { join } from "node:path";

// packages/ds9-carrier/src/acp.ts
var SANDBOX_HOME = "/home/agent";
var SANDBOX_WORKSPACE = `${SANDBOX_HOME}/workspace`;
var starts = new Set(["session/new", "session/load", "session/resume"]);

// packages/ds9-carrier/src/places.ts
var KEY = /^[0-9a-f]{16}$/;
var NO_HOLDER = 3;
var sessionsIn = (home) => join(home, ".mozaic", "ds9", "sessions");
var socketName = (key) => `${key}.sock`;

// packages/ds9-carrier/src/attach.ts
var fail = (why) => {
  process.stderr.write(`mozaic attach: ${why}
`);
  process.exit(NO_HOLDER);
};
var [first = "", ...rest] = process.argv.slice(2);
var tool = first === "mcp";
var key = tool ? rest[0] ?? "" : first;
var server = tool ? rest[1] ?? "" : "";
if (!KEY.test(key))
  fail("needs a session key");
if (tool && !server)
  fail("needs a server name");
try {
  process.chdir(sessionsIn(homedir()));
} catch {
  fail(`no holder for ${key}`);
}
var joined = false;
var socket = connect(socketName(key));
socket.on("connect", () => {
  joined = true;
  if (tool)
    socket.write(`${encoded({ ch: "hello", role: "mcp", key, server })}
`);
  process.stdin.pipe(socket);
  socket.pipe(process.stdout);
});
socket.on("error", (error) => {
  if (!joined)
    fail(`no holder for ${key} (${error.message})`);
});
socket.on("close", () => process.exit(0));
process.stdin.on("end", () => socket.end());
process.stdout.on("error", () => process.exit(0));
