import fs from "node:fs"
import http from "node:http"
import type { AddressInfo } from "node:net"
import { expect, type Locator, type Page, test } from "@playwright/test"
import { inWindow, profile, removed } from "./mozaic.ts"

const SHOTS = process.env.WEB_SHOTS

const PAGES: Readonly<Record<string, string>> = {
  "/one": "<title>One</title><h1>one</h1>",
  "/two": '<title>Two</title><div style="height:4000px">tall</div><h1>two</h1>',
  "/click": '<title>Click</title><a href="/two" style="display:block;height:100vh">go to two</a>',
}

type Kept = { readonly path: string; readonly marker: number | null; readonly scrolled: number }

const guest = (page: Page, code: string) =>
  page.evaluate(
    (run) =>
      (
        document.querySelector("webview") as unknown as { executeJavaScript: (code: string) => Promise<unknown> }
      ).executeJavaScript(run),
    code,
  )

const kept = async (page: Page): Promise<Kept> => {
  const [path, marker, scrolled] = (await guest(
    page,
    "[location.pathname, window.__marker ?? null, Math.round(scrollY)]",
  )) as [string, number | null, number]
  return { path, marker, scrolled }
}

const pathOf = (page: Page) =>
  kept(page)
    .then(({ path }) => path)
    .catch(() => null)

const shot = async (page: Page, name: string) => {
  if (SHOTS) {
    fs.mkdirSync(SHOTS, { recursive: true })
    await page.screenshot({ path: `${SHOTS}/${name}.png` })
  }
}

const served = async () => {
  const server = http.createServer((request, response) => {
    response.setHeader("content-type", "text/html")
    response.end(PAGES[request.url ?? ""] ?? "")
  })
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done))
  return { server, origin: `http://127.0.0.1:${(server.address() as AddressInfo).port}` }
}

test("Web: a page keeps its place when you look at another panel, dock it, or reload the window", async () => {
  const { server, origin } = await served()
  const you = profile("web-keep")
  try {
    await inWindow(you, async (page) => {
      const terminal = page
        .locator("section[data-panel]")
        .filter({ has: page.getByRole("textbox", { name: "Terminal input" }) })
      await expect(terminal).toBeVisible()
      const terminalName = (await terminal.getAttribute("aria-label")) ?? ""

      await page.getByRole("button", { name: "New panel" }).click()
      await page.getByRole("menuitem", { name: /Open a web page/ }).click()
      await page.getByPlaceholder(/A page to open/).fill(`${origin.replace("http://", "")}/one`)
      await page.keyboard.press("Enter")
      await expect.poll(() => pathOf(page)).toBe("/one")
      await page.evaluate(
        (url) => (document.querySelector("webview") as unknown as { loadURL: (url: string) => void }).loadURL(url),
        `${origin}/two`,
      )
      await expect.poll(() => pathOf(page)).toBe("/two")
      await guest(page, "window.__marker = 7; scrollTo(0, 600); 1")
      await expect.poll(() => kept(page)).toMatchObject({ marker: 7, scrolled: 600 })
      await shot(page, "1-on-the-canvas")

      await page.getByRole("button", { name: "Fit all panels" }).click()
      await terminal.getByRole("button", { name: `Open ${terminalName} as a tab` }).click()
      await expect(page.getByRole("tab", { name: terminalName, exact: true })).toBeVisible()
      await shot(page, "2-another-panel-as-a-tab")
      await page.getByRole("tab", { name: "Overview" }).click()
      await expect.poll(() => kept(page)).toEqual({ path: "/two", marker: 7, scrolled: 600 })
      await shot(page, "3-back-on-the-canvas")

      const web = page.locator("section[data-panel]").filter({ has: page.locator(".web-frame") })
      const name = (await web.getAttribute("aria-label")) ?? ""
      await page.getByRole("button", { name: "Fit all panels" }).click()
      await web.getByRole("button", { name: `Actions for ${name}` }).click()
      await page.getByRole("menuitem", { name: "Dock in" }).click()
      await page.getByRole("menuitem", { name: "Right sidebar" }).click()
      const sidebar = page.getByRole("complementary", { name: "Right sidebar" })
      await expect(sidebar.locator(".web-frame")).toBeVisible()
      await expect.poll(() => kept(page)).toEqual({ path: "/two", marker: 7, scrolled: 600 })
      await expect(sidebar.getByRole("button", { name: "Back", exact: true })).toBeEnabled()
      await shot(page, "4-docked")

      await sidebar.locator("header.app-head").hover()
      await sidebar.getByRole("button", { name: `Put ${name} back on the canvas` }).click()
      await expect(web).toBeVisible()
      await expect.poll(() => kept(page)).toEqual({ path: "/two", marker: 7, scrolled: 600 })
      await shot(page, "5-undocked")

      await page.waitForTimeout(2_000)
      await page.reload()
      await page.getByRole("button", { name: "Fit all panels" }).click()
      await expect.poll(() => pathOf(page), { timeout: 30_000 }).toBe("/two")
      await expect.poll(() => kept(page).then(({ scrolled }) => scrolled)).toBe(600)
      await expect(web.getByRole("button", { name: "Back", exact: true })).toBeEnabled()
      await shot(page, "6-after-the-window-reloaded")
    })
  } finally {
    server.close()
    removed(you)
  }
})

test("Web: a click inside a page reaches the page", async () => {
  const { server, origin } = await served()
  const you = profile("web-click")
  try {
    await inWindow(you, async (page) => {
      await page.getByRole("button", { name: "New panel" }).click()
      await page.getByRole("menuitem", { name: /Open a web page/ }).click()
      await page.getByPlaceholder(/A page to open/).fill(`${origin.replace("http://", "")}/click`)
      await page.keyboard.press("Enter")
      await expect.poll(() => pathOf(page)).toBe("/click")
      await page.getByRole("button", { name: "Fit all panels" }).click()
      await page.waitForTimeout(500)
      const box = await page.locator(".web-layer > .web-view").first().boundingBox()
      expect(box).not.toBeNull()
      if (!box) return
      await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2)
      await expect.poll(() => pathOf(page), { timeout: 10_000 }).toBe("/two")
    })
  } finally {
    server.close()
    removed(you)
  }
})

type Sampled = {
  readonly frames: number
  readonly visible: number
  readonly off: number
  readonly worst: number
  readonly first: number
}

const SAMPLER = `(() => {
  const view = document.querySelector(".web-layer > .web-view")
  const slot = document.querySelector(".web-frame")
  const seen = { frames: 0, visible: 0, off: 0, worst: 0, first: 0 }
  window.__sampled = seen
  const sample = () => {
    seen.frames += 1
    if (view.style.visibility === "visible") seen.visible += 1
    const rect = slot.getBoundingClientRect()
    if (seen.frames > 1 && view.style.visibility === "visible") {
      const apart = Math.max(Math.abs(parseFloat(view.style.left) - rect.left), Math.abs(parseFloat(view.style.top) - rect.top))
      if (apart > 0.5) {
        seen.off += 1
        if (seen.first === 0) seen.first = seen.frames
      }
      seen.worst = Math.max(seen.worst, apart)
    }
    window.__sampling = requestAnimationFrame(sample)
  }
  window.__sampling = requestAnimationFrame(sample)
})()`

const sampled = (page: Page) =>
  page.evaluate(() => {
    cancelAnimationFrame((window as unknown as { __sampling: number }).__sampling)
    return (window as unknown as { __sampled: Sampled }).__sampled
  })

const middleOf = async (over: Locator) => {
  const box = await over.boundingBox()
  if (!box) throw new Error("it isn't on screen")
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 }
}

const openedPage = async (page: Page, origin: string) => {
  await page.getByRole("button", { name: "New panel" }).click()
  await page.getByRole("menuitem", { name: /Open a web page/ }).click()
  await page.getByPlaceholder(/A page to open/).fill(`${origin.replace("http://", "")}/one`)
  await page.keyboard.press("Enter")
  await expect.poll(() => pathOf(page)).toBe("/one")
  await page.getByRole("button", { name: "Fit all panels" }).click()
  return page.locator("section[data-panel]").filter({ has: page.locator(".web-frame") })
}

test("Web: a page under another panel stays hidden on every frame", async () => {
  const { server, origin } = await served()
  const you = profile("web-covered")
  try {
    await inWindow(you, async (page) => {
      const web = await openedPage(page, origin)
      const terminal = page
        .locator("section[data-panel]")
        .filter({ has: page.getByRole("textbox", { name: "Terminal input" }) })
      await expect(web).toBeVisible()
      await page.waitForTimeout(500)
      await terminal.evaluate(
        (el, under) => {
          const [moved, beneath] = [el as HTMLElement, under as HTMLElement]
          moved.style.left = `${parseFloat(beneath.style.left) + 20}px`
          moved.style.top = `${parseFloat(beneath.style.top) + 20}px`
          moved.style.zIndex = "9999"
        },
        await web.elementHandle(),
      )
      await expect(page.locator(".web-layer > .web-view")).toHaveCSS("visibility", "hidden")
      await shot(page, "covered")
      await page.evaluate(SAMPLER)
      await expect
        .poll(() => page.evaluate(() => (window as unknown as { __sampled: Sampled }).__sampled.frames), {
          timeout: 30_000,
        })
        .toBeGreaterThan(40)
      const seen = await sampled(page)
      expect(seen.frames).toBeGreaterThan(20)
      expect(seen.visible).toBe(0)
    })
  } finally {
    server.close()
    removed(you)
  }
})

test("Web: a page being dragged stays on its panel on every frame", async () => {
  const { server, origin } = await served()
  const you = profile("web-moved")
  try {
    await inWindow(you, async (page) => {
      const web = await openedPage(page, origin)
      await expect(web).toBeVisible()
      await expect(page.locator(".web-layer > .web-view")).toHaveCSS("visibility", "visible")
      const from = await middleOf(web.locator("header .grow"))
      await page.evaluate(SAMPLER)
      await page.mouse.move(from.x, from.y)
      await page.mouse.down()
      await page.mouse.move(from.x + 150, from.y + 120, { steps: 60 })
      await page.mouse.up()
      await page.waitForTimeout(300)
      const seen = await sampled(page)
      expect(seen.frames).toBeGreaterThan(20)
      expect(seen.visible).toBeGreaterThan(20)
      expect(seen.off, JSON.stringify(seen)).toBe(0)
    })
  } finally {
    server.close()
    removed(you)
  }
})
