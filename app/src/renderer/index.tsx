import { createRoot } from "react-dom/client"
import { App } from "./App.tsx"
import { keepFocusAcrossReload } from "./focus.ts"
import { warmUp } from "./textmate.ts"

const root = document.getElementById("root")
if (!root) throw new Error("index.html has no #root")
keepFocusAcrossReload()
createRoot(root).render(<App />)
warmUp()
