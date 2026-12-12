import fs from "node:fs"
import path from "node:path"
import { expect, type Page, test } from "@playwright/test"
import { fakeClaude, inWindow, profile, removed } from "./mozaic.ts"

const SHOTS = process.env.SKILL_GROUPS_SHOTS

const PLUGINS: Readonly<Record<string, readonly string[]>> = {
  "ao-sdlc": ["plan", "check", "effort"],
  "mattpocock-skills": ["tdd", "prototype"],
  "anthropic-skills": ["docx", "pdf"],
  cmux: ["workspace"],
}

const shot = async (page: Page, name: string) => {
  if (!SHOTS) return
  fs.mkdirSync(SHOTS, { recursive: true })
  await page.screenshot({ path: `${SHOTS}/${name}.png` })
}

const installPlugins = (claudeConfig: string) => {
  const marketplace = path.join(claudeConfig, "plugins", "marketplaces", "fake")
  const plugins = Object.entries(PLUGINS)
  fs.mkdirSync(path.join(marketplace, ".claude-plugin"), { recursive: true })
  fs.writeFileSync(
    path.join(marketplace, ".claude-plugin", "marketplace.json"),
    JSON.stringify({
      name: "fake",
      owner: { name: "e2e" },
      plugins: plugins.map(([name]) => ({ name, source: `./${name}`, description: name })),
    }),
  )
  const installed: Record<string, unknown> = {}
  for (const [name, skills] of plugins) {
    const root = path.join(marketplace, name)
    fs.mkdirSync(path.join(root, ".claude-plugin"), { recursive: true })
    fs.writeFileSync(
      path.join(root, ".claude-plugin", "plugin.json"),
      JSON.stringify({ name, version: "1.0.0", description: name }),
    )
    for (const skill of skills) {
      fs.mkdirSync(path.join(root, "skills", skill), { recursive: true })
      fs.writeFileSync(
        path.join(root, "skills", skill, "SKILL.md"),
        `---\nname: ${skill}\ndescription: The ${skill} skill of ${name}\n---\nDo ${skill}.\n`,
      )
    }
    installed[`${name}@fake`] = [{ scope: "user", installPath: root, version: "1.0.0" }]
  }
  fs.writeFileSync(
    path.join(claudeConfig, "plugins", "installed_plugins.json"),
    JSON.stringify({ version: 2, plugins: installed }),
  )
  fs.writeFileSync(
    path.join(claudeConfig, "plugins", "known_marketplaces.json"),
    JSON.stringify({ fake: { source: { source: "directory", path: marketplace }, installLocation: marketplace } }),
  )
  fs.writeFileSync(
    path.join(claudeConfig, "settings.json"),
    JSON.stringify({
      permissions: { defaultMode: "default" },
      enabledPlugins: Object.fromEntries(plugins.map(([name]) => [`${name}@fake`, true])),
    }),
  )
}

test("Skills: each plugin is its own group, folded to start, remembered, opened by a search, and walked by arrows", async () => {
  const claude = await fakeClaude(() => ({ text: "ok" }))
  const you = profile("skill-groups", { api: claude.url })
  installPlugins(path.join(you.env.HOME as string, ".claude-test"))
  try {
    await inWindow(you, async (page) => {
      const field = page.getByRole("textbox", { name: "Terminal input" })
      await field.click()
      await page.keyboard.type("@")
      const claudeField = page.getByRole("textbox", { name: "Claude" })
      await claudeField.fill("hello")
      await page.keyboard.press("Enter")
      await expect(page.getByText("ok", { exact: true }).first()).toBeVisible({ timeout: 120_000 })
      await claudeField.fill("/")
      const menu = page.getByRole("listbox", { name: /skills/ })
      await expect(menu).toBeVisible({ timeout: 60_000 })
      await expect(menu.getByRole("option", { name: /^ao-sdlc, 3 skills, folded/ })).toBeVisible()
      await expect(menu.getByRole("option", { name: /^\/plan/ })).toHaveCount(0)
      await shot(page, "folded")

      await menu.getByRole("option", { name: /^ao-sdlc, 3 skills/ }).click()
      await expect(menu.getByText("/plan", { exact: true })).toBeVisible()
      await shot(page, "one-open")

      await claudeField.fill("/tdd")
      await expect(menu.getByText("/tdd", { exact: true })).toBeVisible()
      await expect(menu.locator(".skill-group-head", { hasText: "mattpocock-skills" })).toBeVisible()
      await shot(page, "search")

      await claudeField.fill("/")
      await expect(menu.getByText("/plan", { exact: true })).toBeVisible()
      await expect(menu.getByText("/tdd", { exact: true })).toHaveCount(0)
      await page.keyboard.press("ArrowDown")
      await page.keyboard.press("ArrowLeft")
      await expect(menu.getByText("/plan", { exact: true })).toHaveCount(0)
      await page.keyboard.press("ArrowRight")
      await expect(menu.getByText("/plan", { exact: true })).toBeVisible()
      await page.keyboard.press("Enter")
      await expect(claudeField).toHaveValue(/^\/ao-sdlc:\w+ $/)
    })
  } finally {
    removed(you)
    await claude.close()
  }
})
