import { appendFileSync, readFileSync } from "node:fs"
import { fileURLToPath } from "node:url"

const logAt = process.argv[process.argv.indexOf("--log") + 1]
const log = (line) => logAt && process.argv.includes("--log") && appendFileSync(logAt, `${line}\n`)

const documents = new Map()
let buffer = Buffer.alloc(0)

let sending = Promise.resolve()

const write = (message) => {
  const body = Buffer.from(JSON.stringify({ jsonrpc: "2.0", ...message }))
  const bytes = Buffer.concat([Buffer.from(`Content-Length: ${body.length}\r\n\r\n`), body])
  const half = Math.floor(bytes.length / 2)
  sending = sending.then(
    () =>
      new Promise((resolve) => {
        process.stdout.write(bytes.subarray(0, half))
        setTimeout(() => {
          process.stdout.write(bytes.subarray(half))
          resolve()
        }, 5)
      }),
  )
}

const diagnosticsOf = (text) =>
  text.split("\n").flatMap((line, at) => {
    const found = []
    for (const [word, severity, code] of [
      ["TODO", 2, "FAKE1"],
      ["BROKEN", 1, "FAKE2"],
    ]) {
      const column = line.indexOf(word)
      if (column >= 0)
        found.push({
          severity,
          code,
          message: `Found ${word}`,
          range: { start: { line: at, character: column }, end: { line: at, character: column + word.length } },
        })
    }
    return found
  })

const publish = (uri) =>
  write({
    method: "textDocument/publishDiagnostics",
    params: { uri, diagnostics: diagnosticsOf(documents.get(uri) ?? "") },
  })

const wordAt = (text, { line, character }) => {
  const row = text.split("\n")[line] ?? ""
  const before = /[A-Za-z0-9_]*$/.exec(row.slice(0, character))?.[0] ?? ""
  const after = /^[A-Za-z0-9_]*/.exec(row.slice(character))?.[0] ?? ""
  return before + after
}

const definitionOf = (uri, position) => {
  const text = documents.get(uri) ?? ""
  const word = wordAt(text, position)
  if (!word) return null
  const rows = text.split("\n")
  const at = rows.findIndex((row) => new RegExp(`^define ${word}\\b`).test(row))
  if (at >= 0)
    return { uri, range: { start: { line: at, character: 7 }, end: { line: at, character: 7 + word.length } } }
  const other = /^use (\S+) /m.exec(text)
  if (!other) return null
  const target = `file://${fileURLToPath(uri).replace(/[^/]*$/, "")}${other[1]}`
  const elsewhere = readFileSync(fileURLToPath(target), "utf8").split("\n")
  const line = elsewhere.findIndex((row) => new RegExp(`^define ${word}\\b`).test(row))
  return line < 0
    ? null
    : { uri: target, range: { start: { line, character: 7 }, end: { line, character: 7 + word.length } } }
}

const handle = (message) => {
  log(message.method ?? `reply ${message.id}`)
  switch (message.method) {
    case "initialize":
      write({
        id: message.id,
        result: {
          capabilities: { textDocumentSync: 1, hoverProvider: true, definitionProvider: true },
          serverInfo: { name: "fake-lsp" },
        },
      })
      write({ id: 900, method: "workspace/configuration", params: { items: [{ section: "fake" }] } })
      write({ id: 901, method: "client/registerCapability", params: { registrations: [] } })
      break
    case "textDocument/didOpen": {
      const { uri, text } = message.params.textDocument
      documents.set(uri, text)
      publish(uri)
      break
    }
    case "textDocument/didChange": {
      const { uri } = message.params.textDocument
      documents.set(uri, message.params.contentChanges.at(-1).text)
      publish(uri)
      break
    }
    case "textDocument/didClose":
      documents.delete(message.params.textDocument.uri)
      break
    case "textDocument/hover": {
      const { textDocument, position } = message.params
      const word = wordAt(documents.get(textDocument.uri) ?? "", position)
      write({
        id: message.id,
        result: word
          ? { contents: { kind: "markdown", value: `\`\`\`fake\n${word}: text\n\`\`\`\n\nDocs for **${word}**.` } }
          : null,
      })
      break
    }
    case "textDocument/definition":
      write({ id: message.id, result: definitionOf(message.params.textDocument.uri, message.params.position) })
      break
    case "shutdown":
      write({ id: message.id, result: null })
      break
    case "exit":
      process.exit(0)
  }
}

process.stdin.on("data", (chunk) => {
  buffer = Buffer.concat([buffer, chunk])
  for (;;) {
    const end = buffer.indexOf("\r\n\r\n")
    if (end < 0) return
    const length = Number(/content-length: *(\d+)/i.exec(buffer.subarray(0, end).toString())?.[1])
    if (buffer.length < end + 4 + length) return
    const body = buffer.subarray(end + 4, end + 4 + length).toString()
    buffer = buffer.subarray(end + 4 + length)
    handle(JSON.parse(body))
  }
})
