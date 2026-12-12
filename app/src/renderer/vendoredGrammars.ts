import type { LanguageRegistration } from "shiki/core"
import type { Grammar } from "./syntaxGrammars.ts"

const registration = async (
  name: string,
  grammar: Promise<{ readonly default: object }>,
): Promise<LanguageRegistration> => ({ ...(await grammar).default, name }) as LanguageRegistration

const yaml = async () => ({
  default: await Promise.all([
    registration("yaml", import("./grammars/yaml.tmLanguage.json")),
    registration("yaml-1.0", import("./grammars/yaml-1.0.tmLanguage.json")),
    registration("yaml-1.1", import("./grammars/yaml-1.1.tmLanguage.json")),
    registration("yaml-1.2", import("./grammars/yaml-1.2.tmLanguage.json")),
    registration("yaml-1.3", import("./grammars/yaml-1.3.tmLanguage.json")),
    registration("yaml-embedded", import("./grammars/yaml-embedded.tmLanguage.json")),
  ]),
})

export const VENDORED: Readonly<Record<string, Grammar>> = {
  toml: {
    aliases: [],
    load: async () => ({ default: [await registration("toml", import("./grammars/toml.tmLanguage.json"))] }),
  },
  yaml: { aliases: ["yml"], load: yaml },
}
