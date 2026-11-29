# Mote for VS Code and Cursor

Colours `.mote` files (pages and the runtime dialect alike), and tells the
editor about comments, brackets, pairs and where a block is indented. It is a
grammar and two JSON files: no code runs, nothing is downloaded.

- declarations (`state`, `derive`, `action`, `fn`, `server fn`, `shape`,
  `component`, `resource`, `live`, `task`, `part`), their names
- markup lines: the tag or component at the start of a line, `name=value`
  attributes, the lines of styles for a state (`hover`, `in hover`, `phone`, `dark` …)
- strings, raw strings, templates with their `${…}` holes, colours, numbers with units
- the standard library's namespaces (`net`, `sql`, `img`, `syntax` …) and built-in fns
- ```` ```mote ```` blocks in Markdown

What to change here when the language grows:
[docs/editor-plugin.md](../../docs/editor-plugin.md).

## Installing

Link the folder into the editor's extensions and restart it:

    ln -s "$(pwd)" ~/.vscode/extensions/mote-lang     # VS Code
    ln -s "$(pwd)" ~/.cursor/extensions/mote-lang     # Cursor

(run from this folder). To remove it, delete the link.

## Checking it

`node check.mjs` reads every `.mote` file in the repository through the
grammar's own patterns (each regular expression must compile, each `include`
must name something) and prints how many lines began with a declaration, a
tag, a component or a statement, and the lines it could not place.
