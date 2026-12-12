import fs from "node:fs"
import os from "node:os"
import path from "node:path"

const WORD = "Supercalifragilisticexpialidocious".repeat(3)
const PATH =
  "/tmp/mozaic-wt-overflow-target/debug/build/some-very-long-folder-name/out/generated/deeply/nested/file-name.rs"
const SENTENCE = `A long sentence that keeps going past anything a narrow panel can hold on one line, with ${WORD} inside it and ${PATH} after it.`
const CODE = `const ${"veryLongName".repeat(12)} = someFunction(${'"a long string argument that goes on and on", '.repeat(6)})`

const badges = Array.from({ length: 8 }, (_, at) => ({
  text: `Badge number ${at} with a long label ${WORD}`,
  tone: "info",
}))

const action = (label: string) => ({ label, request: "mozaic:sketch/noop", payload: {} })

const PICTURE = `<svg xmlns="http://www.w3.org/2000/svg" width="2400" height="900" viewBox="0 0 2400 900"><rect width="2400" height="900" fill="#789"/><text x="40" y="450" font-size="80">A very wide picture</text></svg>`

const PATCH = [`@@ -1,3 +1,3 @@`, ` context ${PATH} ${CODE}`, `-removed ${CODE}`, `+added ${CODE}`].join("\n")

const card = (fields: object, ...held: object[]) => [{ card: { ...fields, holds: held.length } }, ...held]

export const longBlocks = () => [
  { heading: `A heading with ${WORD} ${PATH}` },
  { text: SENTENCE },
  {
    markdown: `${SENTENCE}\n\n- ${SENTENCE}\n- \`${PATH}\`\n\n[${PATH}](https://example.com/${WORD})\n\n\`\`\`\n${CODE}\n\`\`\`\n\n> ${SENTENCE}`,
  },
  { code: { text: `${CODE}\n${CODE}`, language: "typescript" } },
  { row: { label: `Row label ${SENTENCE}`, detail: `Row detail ${SENTENCE}`, tone: "warn" } },
  {
    header: {
      title: `Header ${WORD} ${PATH}`,
      subtitle: SENTENCE,
      description: SENTENCE,
      glyph: "AB",
      badges,
      primary: action(`Primary ${WORD}`),
      actions: [action(`Another action ${WORD}`), action("Second")],
    },
  },
  {
    banner: {
      tone: "warn",
      title: `Banner ${SENTENCE}`,
      detail: SENTENCE,
      output: `${CODE}\n${CODE}`,
      primary: action(`Fix ${WORD}`),
      actions: [action(`Other ${WORD}`)],
    },
  },
  {
    facts: {
      title: `Facts ${WORD}`,
      facts: [
        { label: `Label ${WORD}`, value: SENTENCE, tone: "ok" },
        { label: "Path", value: PATH, quoted: true },
        { label: "Changed", value: PATH, was: PATH, detail: { label: "Why", text: SENTENCE } },
      ],
    },
  },
  {
    facts: {
      title: `Facts as rows`,
      rows: true,
      facts: [
        { label: `Label ${WORD}`, value: SENTENCE },
        { label: "Path", value: PATH },
      ],
    },
  },
  {
    listing: {
      entries: [
        {
          row: { label: PATH, detail: SENTENCE, tone: "ok" },
          badges,
          actions: [action(`Row action ${WORD}`), action("Two")],
          mark: "working",
        },
        { row: { label: WORD, detail: SENTENCE }, badges: badges.slice(0, 2), actions: [] },
      ],
    },
  },
  {
    headline: {
      title: `Headline ${WORD} ${PATH}`,
      number: "#12345678901234",
      crumb: PATH,
      state: { text: `State ${WORD}`, tone: "ok" },
      byline: [
        { text: SENTENCE },
        { person: `Someone With A Long Name ${WORD}` },
        { code: PATH },
        { badge: { text: WORD, tone: "info" } },
      ],
      primary: action(`Primary ${WORD}`),
      actions: [action(`Second ${WORD}`)],
    },
  },
  ...card(
    {
      title: `Card ${WORD}`,
      person: `Person ${WORD}`,
      said: SENTENCE,
      badges,
      label: WORD,
      actions: [action(`Card action ${WORD}`)],
    },
    { text: SENTENCE },
    { code: { text: CODE } },
  ),
  ...card({ path: PATH, badges }, { diff: { path: PATH, patch: PATCH, added: 1, removed: 1, exact: true } }),
  { diff: { path: PATH, patch: PATCH, added: 1, removed: 1, exact: true } },
  { bar: { label: `Bar ${SENTENCE}`, percent: 80, detail: SENTENCE } },
  {
    checklist: {
      checks: [
        { tone: "ok", label: SENTENCE, detail: SENTENCE, chips: [WORD, PATH, "short"] },
        { tone: "warn", label: PATH },
      ],
    },
  },
  { section: { title: `Section ${SENTENCE}`, count: "12345", actions: [action(`Section action ${WORD}`)] } },
  { empty: { title: `Empty ${SENTENCE}`, detail: SENTENCE, action: action(`Empty action ${WORD}`) } },
  {
    table: {
      columns: [`Column ${WORD}`, "Two", "Three", "Four"],
      rows: [
        [PATH, SENTENCE, WORD, CODE],
        [PATH, SENTENCE, WORD, CODE],
      ],
    },
  },
  { image: { path: "wide.svg", alt: "A wide picture", caption: `Caption ${SENTENCE}`, width: 2400 } },
  { image: { path: "wide.svg", alt: "A wide picture" } },
  {
    graph: {
      label: `Graph ${SENTENCE}`,
      nodes: [
        { id: "a", label: `Node ${WORD}`, detail: SENTENCE, tone: "ok" },
        { id: "b", label: PATH, detail: PATH },
        { id: "c", label: "Short" },
        { id: "d", label: `Another ${WORD}`, detail: SENTENCE },
      ],
      edges: [
        { from: "a", to: "b" },
        { from: "a", to: "c" },
        { from: "b", to: "d" },
      ],
    },
  },
  {
    board: {
      label: `Board ${SENTENCE}`,
      columns: [
        {
          key: "one",
          title: `Column ${WORD}`,
          total: 5,
          cards: [
            {
              key: "x",
              title: `Card ${SENTENCE}`,
              kind: `Kind ${WORD}`,
              people: ["Someone Long Name"],
              badges,
              links: [],
              actions: [action(`Do ${WORD}`)],
            },
            { key: "y", title: PATH, badges: [], links: [] },
          ],
        },
        { key: "two", title: "Two", cards: [] },
        { key: "three", title: "Three", cards: [{ key: "z", title: WORD, badges: [], links: [] }] },
      ],
    },
  },
  {
    form: {
      fields: [
        { name: "line", label: `Line label ${SENTENCE}`, input: { line: "" }, value: PATH },
        { name: "lines", label: `Lines ${WORD}`, input: { lines: "" }, value: `${SENTENCE}\n${PATH}` },
        {
          name: "pick",
          label: `Choice ${WORD}`,
          input: {
            choice: [
              { value: "a", label: `Option ${SENTENCE}` },
              { value: "b", label: PATH },
            ],
          },
          value: "a",
        },
        {
          name: "picks",
          label: `Picks ${WORD}`,
          input: {
            picks: {
              options: [
                { value: "a", label: `Pick ${SENTENCE}`, description: SENTENCE },
                { value: "b", label: PATH, description: PATH },
              ],
              many: true,
            },
          },
          value: "",
        },
      ],
      buttons: [action(`Send ${WORD}`), action(`Cancel ${WORD}`)],
    },
  },
  {
    toggle: {
      label: `Toggle ${SENTENCE}`,
      on: true,
      description: SENTENCE,
      sent: { request: "mozaic:sketch/noop", payload: {} },
    },
  },
  { progress: { state: "working", label: `Progress ${SENTENCE}`, doing: SENTENCE, step: `Step 3 of 7: ${SENTENCE}` } },
  {
    ask: {
      label: "Say why",
      asked: { request: "mozaic:sketch/noop", payload: {}, field: "reason", placeholder: "Why" },
    },
  },
  {
    ask: {
      label: "Name it",
      asked: { request: "mozaic:sketch/noop", payload: {}, field: "name", placeholder: "A name" },
    },
  },
  { action: action(`An action ${SENTENCE}`) },
  { action: action(`Another action ${WORD}`) },
]

export const askedBlocks = () => [
  { heading: `A question ${SENTENCE}` },
  { text: SENTENCE },
  {
    tabs: {
      label: "Tabs",
      state: "tabs",
      options: [
        { value: "a", label: `A · ${SENTENCE}`, blocks: [{ text: SENTENCE }] },
        { value: "b", label: `B · ${PATH}`, blocks: [{ code: { text: CODE } }] },
        { value: "c", label: "C", blocks: [] },
        { value: "d", label: `D · ${WORD}`, blocks: [] },
      ],
    },
  },
  {
    choice: {
      label: `Dropdown ${SENTENCE}`,
      state: "dropdown",
      options: [
        { value: "a", label: `A · ${SENTENCE}`, blocks: [{ text: SENTENCE }] },
        { value: "b", label: `B · ${PATH}`, blocks: [] },
      ],
    },
  },
  {
    picks: {
      label: `Picks ${SENTENCE}`,
      state: "picks",
      many: true,
      options: [
        { value: "a", label: `A · ${SENTENCE}`, description: SENTENCE },
        { value: "b", label: PATH, description: PATH },
      ],
    },
  },
]

export const STATE = { tabs: "a", dropdown: "a", picks: ["a"] }

export const longSketch = () => {
  const folder = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "mz-overflow-")))
  fs.writeFileSync(path.join(folder, "wide.svg"), PICTURE)
  const file = path.join(folder, "long.sketch.json")
  fs.writeFileSync(file, JSON.stringify({ sketch: 1, title: `Long ${WORD}`, blocks: longBlocks() }, null, 2))
  const asked = path.join(folder, "asked.sketch.json")
  fs.writeFileSync(
    asked,
    JSON.stringify({ sketch: 1, title: `Asked ${WORD}`, state: STATE, blocks: askedBlocks() }, null, 2),
  )
  return { folder, file, asked }
}
