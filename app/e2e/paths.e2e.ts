import { execFileSync } from "node:child_process"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { expect, type Locator, type Page, test } from "@playwright/test"
import { allow, fakeClaude, focusedPanel, inWindow, profile, removed } from "./mozaic.ts"

const SHOTS = "/tmp/mozaic-shots-path-links"
const ASK = "Fix the lib in the tune worktree"
const TUNE_LINE = 'pub const BRANCH: &str = "tune";'
const MAIN_LINE = 'pub const BRANCH: &str = "main";'

const git = (cwd: string, ...args: readonly string[]) =>
  execFileSync("git", ["-c", "user.name=Mozaic E2E", "-c", "user.email=e2e@localhost", ...args], {
    cwd,
    stdio: "ignore",
  })

const put = (root: string, file: string, text: string) => {
  fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true })
  fs.writeFileSync(path.join(root, file), `${text}\n`)
}

const repositories = () => {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "mz-paths-")))
  const main = path.join(root, "app")
  const tune = path.join(root, "app-tune")
  fs.mkdirSync(main)
  git(main, "init", "--quiet", "--initial-branch", "main")
  put(main, "src/lib.rs", MAIN_LINE)
  put(main, "docs/notes.md", "# Notes")
  put(main, "web/src/row.component.ts", "export const shallow = 1")
  put(main, "web/src/deep/row.component.ts", "export const deep = 2")
  git(main, "add", ".")
  git(main, "commit", "--quiet", "--message", "Start")
  git(main, "worktree", "add", "--quiet", "-b", "tune", tune)
  put(tune, "src/lib.rs", TUNE_LINE)
  return { root, main, tune }
}

const reply = (tune: string) =>
  [
    `I changed \`src/lib.rs:1\` in ${tune}.`,
    "Also see `notes.md`, `row.component.ts`, `missing.ts`, and `origin/main`.",
  ].join("\n\n")

const shown = (page: Page, text: string): Locator => page.locator(".cm-content:visible").filter({ hasText: text })

const follow = async (path: Locator) => {
  const box = await path.boundingBox()
  if (!box) throw new Error("the path isn't on screen")
  await path.dispatchEvent("click", { clientX: box.x + box.width / 2, clientY: box.y + box.height / 2 })
}

const shot = (page: Page, name: string) => page.screenshot({ path: path.join(SHOTS, `${name}.png`) })

test("Paths: a path in Claude's answer opens the copy Claude worked on, finds a bare name, asks among several, and says when there is none", async () => {
  fs.mkdirSync(SHOTS, { recursive: true })
  const { root, main, tune } = repositories()
  const claude = await fakeClaude(({ prompt, toolResults }) => {
    if (toolResults > 0) return { text: reply(tune) }
    if (prompt.includes(ASK)) return { tool: "Read", input: { file_path: path.join(tune, "src/lib.rs") } }
    return { text: "ok" }
  })
  const you = profile("paths", { api: claude.url })
  fs.writeFileSync(path.join(you.config, "settings.toml"), '[extensions."mozaic:agent"]\nopen-excerpts = false\n')
  try {
    await inWindow(you, async (page) => {
      const input = page.getByRole("textbox", { name: "Terminal input" })
      await input.click()
      await page.keyboard.type(`cd '${main}'`)
      await page.keyboard.press("Enter")
      await expect(page.getByText(path.basename(main)).first()).toBeVisible({ timeout: 30_000 })

      await test.step("Ask Claude to look at the other worktree", async () => {
        await focusedPanel(page, page.locator("[data-panel]").filter({ has: input }))
        await input.click()
        await page.keyboard.type("@")
        await page.getByRole("textbox", { name: "Claude" }).fill(ASK)
        await page.keyboard.press("Enter")
        await allow(page)
        await expect(page.locator("code.path", { hasText: "src/lib.rs:1" })).toBeVisible({ timeout: 120_000 })
      })

      await test.step("A path opens the copy Claude read, not the terminal's", async () => {
        await follow(page.locator("code.path", { hasText: "src/lib.rs:1" }))
        await expect(shown(page, TUNE_LINE)).toBeVisible()
        await expect(shown(page, MAIN_LINE)).toHaveCount(0)
        const chip = page.getByRole("region", { name: "lib.rs" }).getByRole("img", { name: /^On tune in .*app-tune/ })
        await expect(chip).toHaveText("⎇ tune")
        await shot(page, "worktree-copy")
      })

      await test.step("A bare name opens the one file the repository has", async () => {
        await follow(page.locator("code.path", { hasText: "notes.md" }))
        await expect(page.getByRole("region", { name: "notes.md" })).toBeVisible()
        await expect(page.getByRole("region", { name: "notes.md" }).getByRole("img", { name: /^On / })).toHaveCount(0)
        await shot(page, "bare-name")
      })

      await test.step("A name that matches two files asks which", async () => {
        await follow(page.locator("code.path", { hasText: "row.component.ts" }))
        const menu = page.getByRole("menu", { name: "Open which file?" })
        await expect(menu.getByRole("menuitem")).toHaveCount(2)
        await expect(menu.getByText(/web\/src$/)).toBeVisible()
        await expect(menu.getByText(/web\/src\/deep$/)).toBeVisible()
        await shot(page, "two-matches")
        await menu.getByRole("menuitem").filter({ hasText: /deep$/ }).click()
        await expect(shown(page, "deep = 2")).toBeVisible()
      })

      await test.step("A name nothing matches says where it looked", async () => {
        await follow(page.locator("code.path", { hasText: "missing.ts" }))
        await expect(
          page.getByRole("alert").filter({ hasText: `Couldn't find missing.ts in ${path.basename(main)}` }),
        ).toBeVisible()
        await shot(page, "not-found")
      })

      await test.step("A git ref is not a link", async () => {
        await expect(page.locator("code.path", { hasText: "origin/main" })).toHaveCount(0)
        await expect(page.locator("code", { hasText: "origin/main" })).toBeVisible()
      })
    })
  } finally {
    await claude.close()
    removed(you)
    fs.rmSync(root, { recursive: true, force: true })
  }
})
