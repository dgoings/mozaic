import { describe, expect, it } from "vitest"
import { refusesWaiting, waitsInALoop } from "../../scripts/waitingLoops.ts"

describe("which commands wait by looping on sleep", () => {
  it("refuses an until loop", () => {
    expect(waitsInALoop("until [ -f /tmp/done ]; do sleep 5; done")).toBe(true)
  })

  it("refuses a for loop over seq", () => {
    expect(waitsInALoop("for i in $(seq 1 60); do test -f /tmp/done && break; sleep 10; done")).toBe(true)
  })

  it("refuses a while loop on pgrep", () => {
    expect(waitsInALoop("while pgrep -f cargo > /dev/null; do sleep 2; done")).toBe(true)
  })

  it("refuses a while loop on a negated command", () => {
    expect(waitsInALoop("while ! grep -q ready /tmp/log ; do sleep 1; done")).toBe(true)
  })

  it("refuses a loop spread over lines", () => {
    expect(waitsInALoop("until test -f /tmp/x\ndo\n  sleep 3\ndone\necho ready")).toBe(true)
  })

  it("refuses a loop after another command or inside bash -c", () => {
    expect(waitsInALoop("scripts/heavy sleep 1 && while pgrep x; do sleep 1; done")).toBe(true)
    expect(waitsInALoop("bash -c 'until test -f /tmp/x; do sleep 1; done'")).toBe(true)
  })

  it("refuses a sleep in an outer loop after an inner loop closes", () => {
    expect(waitsInALoop("while true; do for f in a b; do echo $f; done; sleep 1; done")).toBe(true)
  })

  it("allows plain commands", () => {
    expect(waitsInALoop("scripts/loop agent --test sections")).toBe(false)
    expect(waitsInALoop("git status && ls")).toBe(false)
  })

  it("allows a single sleep, alone or after another command", () => {
    expect(waitsInALoop("sleep 2")).toBe(false)
    expect(waitsInALoop("scripts/window steps.ts && sleep 5")).toBe(false)
    expect(waitsInALoop("sleep 2; ls")).toBe(false)
  })

  it("allows a loop that doesn't sleep, and a sleep after a loop ends", () => {
    expect(waitsInALoop("for f in a b c; do echo $f; done")).toBe(false)
    expect(waitsInALoop("for f in a b c; do echo $f; done; sleep 2")).toBe(false)
  })

  it("allows sleep inside a quoted string", () => {
    expect(waitsInALoop('echo "sleep 5 then retry"')).toBe(false)
    expect(waitsInALoop("git commit -m 'a test sleeps for a second'")).toBe(false)
  })

  it("allows sleep and loops inside a heredoc", () => {
    const command = "cat > /tmp/wait.sh <<'EOF'\nuntil test -f /tmp/x; do sleep 1; done\nEOF\nchmod +x /tmp/wait.sh"
    expect(waitsInALoop(command)).toBe(false)
  })

  it("allows a file or word that merely contains sleep", () => {
    expect(waitsInALoop("for f in a; do bun sleepy.ts; done")).toBe(false)
  })
})

describe("when the hook refuses a waiting loop", () => {
  const loop = "until [ -f /tmp/done ]; do sleep 5; done"

  it("refuses one that would hold the agent in the foreground", () => {
    expect(refusesWaiting(loop, false)).toBe(true)
  })

  it("lets one run in the background, as its refusal asks", () => {
    expect(refusesWaiting(loop, true)).toBe(false)
  })

  it("never refuses a command that doesn't loop", () => {
    expect(refusesWaiting("sleep 2", false)).toBe(false)
  })
})
