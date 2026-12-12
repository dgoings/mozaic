import { execFileSync } from "node:child_process"
import fs from "node:fs"
import path from "node:path"
import { expect, type Page, test } from "@playwright/test"
import { inWindow, type Profile, profile, removed } from "./mozaic.ts"

const SHOTS = process.env.TUNE_SHOTS
const DAY = 86_400_000
const NOW = Date.now()
const CONTENT = { hash: "aa", bytes: "1" }
const SCHEMA = [
  `CREATE TABLE events (seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, ts INTEGER NOT NULL, stream TEXT NOT NULL, source TEXT NOT NULL, caused_by TEXT REFERENCES events (id), type TEXT NOT NULL, version TEXT NOT NULL, payload TEXT NOT NULL);`,
  `CREATE INDEX events_by_stream ON events (stream, seq);`,
  `CREATE TABLE snapshots (stream TEXT NOT NULL, fold TEXT NOT NULL, fold_hash TEXT NOT NULL, seq INTEGER NOT NULL, state BLOB NOT NULL, PRIMARY KEY (stream, fold));`,
  `CREATE INDEX events_by_type ON events (type, seq);`,
  `CREATE INDEX events_by_cause ON events (caused_by) WHERE caused_by IS NOT NULL;`,
  `PRAGMA user_version = 4;`,
]

const shot = async (page: Page, name: string) => {
  if (!SHOTS) return
  fs.mkdirSync(SHOTS, { recursive: true })
  await page.screenshot({ path: `${SHOTS}/${name}.png` })
}

const quote = (words: string) => ({
  moment: 0,
  words,
  verified: true,
  terminal: "terminal:a",
  folder: "/work/jis",
  at: String(NOW - DAY),
})

const proposal = (id: string, title: string, why: string, extra: object) => ({
  id,
  review: 1,
  title,
  why,
  scope: "~/.claude/CLAUDE.md",
  quotes: [quote("don't restart the stack")],
  days: 2,
  targetHash: "",
  size: 120,
  budget: 6000,
  evidence: null,
  ...extra,
})

const evidence = {
  id: "c1",
  kind: "pair",
  what: ["scripts/heavy scripts/build-wasm", "cargo test -p agent-extension"],
  folder: "/work/mozaic",
  runs: 9,
  days: 5,
  last: [String(NOW - 3_600_000), String(NOW - DAY)],
}

const facts = (home: string) => [
  [
    "mozaic:tune",
    "moment-noted",
    {
      moment: {
        kind: "prompt",
        terminal: "terminal:a",
        folder: "/work/jis",
        turn: 1,
        at: String(NOW - DAY),
        words: "no, stop, don't restart the stack without asking me first",
        before: null,
        marks: ["starts with a negation"],
      },
    },
  ],
  [
    "mozaic:tune",
    "moment-noted",
    {
      moment: {
        kind: "prompt",
        terminal: "terminal:b",
        folder: "/work/mozaic",
        turn: 1,
        at: String(NOW - 3_600_000),
        words: "run the wasm build and then the agent tests",
        before: null,
        marks: [],
      },
    },
  ],
  [
    "mozaic:tune",
    "review-finished",
    {
      review: 1,
      read: 1,
      note: "",
      dropped: [],
      prompt: CONTENT,
      answer: CONTENT,
      proposals: [
        proposal("r1-1", "Ask before restarting", "You stopped it and said so on 2 days.", {
          kind: "rule",
          change: {
            _tag: "edit",
            path: path.join(home, ".claude", "CLAUDE.md"),
            old: "",
            new: "- Ask before restarting the stack.\n- Tell me which service you'll restart.",
          },
        }),
        proposal("r1-2", "Use bun, not npm", "You corrected the package manager twice.", {
          kind: "rule",
          change: { _tag: "edit", path: path.join(home, ".claude", "CLAUDE.md"), old: "", new: "- Use bun, not npm." },
        }),
        proposal(
          "r1-3",
          "Make a skill for build then test",
          "You typed these two commands one after the other, again and again.",
          {
            kind: "skill",
            scope: "~/.claude/skills/wasm-build-then-test/SKILL.md",
            quotes: [],
            days: 5,
            size: null,
            budget: null,
            evidence,
            change: {
              _tag: "skill",
              name: "wasm-build-then-test",
              description: "Build the wasm extensions, then run one extension's tests.",
              body: "Run `scripts/heavy scripts/build-wasm`, then `cargo test -p <name>-extension`.",
            },
          },
        ),
        proposal(
          "r1-4",
          "Make a command for build then test",
          "You typed these two commands one after the other, again and again.",
          {
            kind: "task",
            scope: "Your agent",
            quotes: [],
            days: 5,
            size: null,
            budget: null,
            evidence,
            change: {
              _tag: "task",
              fix: "command",
              prompt:
                "Make a ⌘P command in my own extension that runs scripts/heavy scripts/build-wasm and then cargo test -p <name>-extension.",
            },
          },
        ),
      ],
    },
  ],
]

const sql = (value: unknown) => `'${JSON.stringify(value).replaceAll("'", "''")}'`

const seed = (you: Profile) => {
  const rows = facts(path.join(you.env.HOME as string)).map(([stream, type, payload], at) => {
    const id = String(at + 1).padStart(26, "0")
    return `INSERT INTO events (id, ts, stream, source, type, version, payload) VALUES ('${id}', ${NOW - 60_000 + at}, '${stream}', '${stream}', '${stream}/${type}', '0.1.0', ${sql(payload)});`
  })
  const signal = {
    source: "mozaic:tune",
    key: "review-1",
    severity: "info",
    title: "4 tune-ups from today's review",
    panel: null,
    workspace: null,
    actions: [],
  }
  rows.push(
    `INSERT INTO events (id, ts, stream, source, type, version, payload) VALUES ('${"9".padStart(26, "0")}', ${NOW - 30_000}, 'mozaic:attention', 'mozaic:attention', 'mozaic:attention/signal-raised', '0.1.0', ${sql(signal)});`,
  )
  execFileSync("/usr/bin/sqlite3", [path.join(you.env.MOZAIC_DATA_DIR as string, "log.sqlite")], {
    input: [...SCHEMA, ...rows].join("\n"),
  })
}

const revision = {
  proposals: [
    {
      title: "Ask before restarting",
      why: "You stopped it and said so on 2 days.",
      kind: "rule",
      project: "",
      quotes: [{ moment: 0, words: "don't restart the stack" }],
      old: "",
      new: "- For sketches only: ask before restarting the stack.",
      name: "",
      description: "",
      body: "",
      extension: "",
      key: [],
      value: "",
      counter: "",
      fix: "",
      prompt: "",
    },
  ],
  note: "Limited the rule to sketches.",
}

const fakeClaude = (you: Profile) => {
  const bin = path.join(you.env.HOME as string, "..", "bin", "claude")
  fs.rmSync(bin, { force: true })
  fs.writeFileSync(
    bin,
    `#!/bin/sh\ncat > /dev/null\ncat <<'EOF'\n${JSON.stringify({ is_error: false, result: "", structured_output: revision })}\nEOF\n`,
    { mode: 0o755 },
  )
}

test("Tune-ups: a card accepted with a comment shows what changed, not yet keeps a tune-up under watch, and an automation shows its counts", async () => {
  const you = profile("tune")
  seed(you)
  try {
    await inWindow(you, async (page) => {
      fakeClaude(you)
      await page
        .getByRole("button", { name: /Tune-ups/ })
        .first()
        .click()
      await expect(page.getByText("Ask before restarting").first()).toBeVisible({ timeout: 60_000 })
      await shot(page, "1-open-cards")
      await page.getByRole("button", { name: "⋯" }).nth(2).click()
      await shot(page, "2-more-menu")
      await page.keyboard.press("Escape")
      await page.getByRole("button", { name: "Accept with comments…" }).nth(2).click()
      await shot(page, "3-comment-box")
      await page.getByRole("textbox").last().fill("only for sketches")
      await shot(page, "3b-comment-typed")
      await page.keyboard.press("Meta+Enter")
      await expect(page.getByText("Revised").first()).toBeVisible({ timeout: 120_000 })
      await shot(page, "4-applied-revised")
      await page.getByRole("button", { name: "⋯" }).nth(2).click()
      await page.getByText("Not yet", { exact: true }).click()
      await expect(page.getByText("Watching").first()).toBeVisible({ timeout: 30_000 })
      await shot(page, "5-watching")
      await page.getByText("Make a skill for build then test").first().scrollIntoViewIfNeeded()
      await shot(page, "6-automation-skill")
      await page.getByText("Make a command for build then test").first().scrollIntoViewIfNeeded()
      await shot(page, "7-automation-task")
      await expect(page.getByText("Claude in").first()).toBeVisible()
      await page.getByText("Claude in jis", { exact: true }).first().click()
      await page.getByText("Ask your agent to make it").first().scrollIntoViewIfNeeded()
      await shot(page, "7b-task-claude-in")
      await page.getByRole("button", { name: /Inbox/ }).first().click()
      await expect(page.getByText("tune-ups from today's review").first()).toBeVisible({ timeout: 30_000 })
      await shot(page, "8-inbox")
    })
  } finally {
    removed(you)
  }
})
