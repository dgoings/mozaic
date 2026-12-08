import net from "node:net"

const [name, role, arg] = process.argv.slice(2)
const socket = net.connect(`${process.env.HOME}/.mozaic/sessions/${name}.sock`)
const hello = role === "mcp" ? { role, server: arg } : { role: "carrier", from: Number(arg ?? 0) }
socket.on("connect", () => {
  socket.write(`${JSON.stringify(hello)}\n`)
  process.stdin.pipe(socket)
  socket.pipe(process.stdout)
})
socket.on("error", (error) => {
  process.stderr.write(`mozaic attach: ${error.message}\n`)
  process.exit(3)
})
socket.on("close", () => process.exit(0))
process.stdin.on("end", () => socket.end())
