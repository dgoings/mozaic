# Extension store

Mozaic ships its core extensions in this repository. Everything else lives in its author's own repository, and this page lists them so you can find them.

## Install one

Pick an extension below, then ask your agent to add it, or run:

```
mozaic ext add <its GitHub link>
```

Mozaic builds it, shows you what it can do (run programs, read and write files, notify, open panels) and what it adds, and asks before it goes into your extensions. **Store** in the Show dropdown at the top of Extensions lists this page's extensions, and **Add…** on one does the same; so does **Add from a git URL…** under the list.

## Your own store page

Any Markdown page with an `## Extensions` section of lines like the ones below works as a store. Add its raw address to **Store links** in Extensions' settings, and Store lists its extensions with this page's, saying which page each is from.

## Extensions

No extensions are listed yet. Yours could be the first.

## Get yours listed

1. Put your extension in a public GitHub repository, with a description and a picture or two so people can see what it does (the [extension guide](README.md) says how).
2. Open a pull request that adds one line to the list above, in alphabetical order, its name linked to the repository and what it does in one sentence:

   ```
   - [pr-board](https://github.com/you/pr-board): your open pull requests as a board in a sidebar.
   ```

The review checks that the extension builds, says what it does, and asks only for what it needs.
