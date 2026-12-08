import fs from "node:fs"
import path from "node:path"
import type { Page } from "@playwright/test"

const OUT = process.env.SPIKE_OUT ?? "/tmp"
const BOX = process.env.SPIKE_BOX ?? "ds9-mz-spike"
const CLOUD = process.env.SPIKE_CLOUD === "1"
const TOOLS = process.env.SPIKE_TOOLS ?? "mozaic"
const ASK = process.env.SPIKE_ASK ?? "Run `uname -n; pwd` with your shell tool and tell me the output in one line."
const WAIT = Number(process.env.SPIKE_WAIT ?? 90_000)
const HOOK = process.env.SPIKE_HOOK

export const options = { sdk: "/tmp/mozaic-wt-deckard-spike" }

export default async (page: Page, profile: { config: string; root: string }) => {
  fs.writeFileSync(
    path.join(profile.config, "settings.toml"),
    `[extensions."mozaic:agent"]\nprovider = "ds9"\n\n[extensions."mozaic:ds9"]\nsandbox = "${BOX}"\ncloud = ${CLOUD}\ntools = "${TOOLS}"\n`,
  )
  await page.waitForTimeout(2500)
  const input = page.getByRole("textbox", { name: "Terminal input" })
  await input.click()
  await page.keyboard.type("@")
  await page.getByRole("textbox", { name: "Claude" }).fill(ASK)
  await page.screenshot({ path: path.join(OUT, "typed.png") })
  await page.keyboard.press("Enter")
  await page.waitForTimeout(1500)
  await page.screenshot({ path: path.join(OUT, "entered.png") })
  if (HOOK) fs.writeFileSync(HOOK, String(Date.now()))
  if (process.env.SPIKE_ALLOW) {
    const button = page.getByRole("button", { name: /^(Yes|Allow|Allow once)$/ }).first()
    await button.waitFor({ timeout: 90_000 })
    await page.screenshot({ path: path.join(OUT, "asked.png") })
    fs.writeFileSync(path.join(OUT, "asked.txt"), await page.locator("body").innerText())
    await button.click()
  }
  const shots = Math.ceil(WAIT / 15_000)
  for (let shot = 0; shot < shots; shot++) {
    await page.waitForTimeout(15_000)
    await page.screenshot({ path: path.join(OUT, `shot-${shot}.png`) })
    if (fs.existsSync(path.join(OUT, "stop"))) break
  }
  try {
    fs.cpSync(path.join(profile.root, "data/logs"), path.join(OUT, "logs"), { recursive: true })
  } catch (e) {
    console.log(String(e))
  }
  for (const f of ["log.sqlite", "log.sqlite-wal", "log.sqlite-shm"])
    try {
      fs.copyFileSync(path.join(profile.root, "data", f), path.join(OUT, f))
    } catch (e) {
      console.log(String(e))
    }
  const text = await page.locator("body").innerText()
  fs.writeFileSync(path.join(OUT, "page.txt"), text)
}
