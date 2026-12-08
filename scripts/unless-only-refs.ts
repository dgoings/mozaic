import { onlyUnder, pushedRefs } from "./pushPlan.ts"

const prefix = process.argv[2] ?? ""
const input = await Bun.stdin.text()

if (!onlyUnder(input, prefix)) process.exit(1)
console.log(`Every ref in this push (${pushedRefs(input).length}) is under ${prefix}.`)
