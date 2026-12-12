import { spawn } from "node:child_process"
import type { Page } from "@playwright/test"
import type { Profile } from "./mozaic.ts"
import { MOZAIC } from "./mozaic.ts"

type Reply = {
  readonly result?: { readonly content?: readonly { readonly text: string }[]; readonly isError?: boolean }
}

export const tool = (profile: Profile, server: "reads" | "acts", name: string, args: object) =>
  new Promise<string>((resolve, reject) => {
    const child = spawn(MOZAIC, ["mcp", server === "reads" ? "reads" : "acts"], { env: profile.env })
    const timer = setTimeout(() => {
      child.kill()
      reject(new Error(`${name} timed out`))
    }, 30_000)
    let buffer = ""
    child.stdout.on("data", (chunk) => {
      buffer += chunk
      for (const line of buffer.split("\n")) {
        if (!line.includes('"id":2')) continue
        const reply = JSON.parse(line) as Reply
        clearTimeout(timer)
        child.kill()
        const text = reply.result?.content?.map(({ text }) => text).join("") ?? ""
        return reply.result?.isError ? reject(new Error(text)) : resolve(text)
      }
    })
    const send = (message: object) => child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`)
    send({
      id: 1,
      method: "initialize",
      params: { protocolVersion: "2024-11-05", capabilities: {}, clientInfo: { name: "e2e", version: "1" } },
    })
    send({ method: "notifications/initialized" })
    send({ id: 2, method: "tools/call", params: { name, arguments: args } })
  })

export const showSketch = async (page: Page, profile: Profile, path: string) => {
  const panel = await page.locator("section[data-panel]").first().getAttribute("data-panel")
  return tool(profile, "acts", "sketch_show", { path, terminal: panel?.replace(/^panel:/, "") })
}
