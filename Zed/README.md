# EzScript extension for Zed

This directory is a [Zed extension](https://zed.dev/docs/extensions) that
gives EzScript first-class support in the Zed editor: syntax highlighting,
bracket matching and rainbow brackets, auto-indentation, code outline, text
objects and snippets.

## What it provides

| File | Zed feature |
| --- | --- |
| `languages/ezscript/config.toml` | file association, comment toggling, auto-closing brackets, indentation rules |
| `languages/ezscript/highlights.scm` | syntax highlighting |
| `languages/ezscript/brackets.scm` | bracket matching, rainbow brackets |
| `languages/ezscript/indents.scm` | auto-indentation (blocks, multi-line lists/dicts, `elif`/`else`/`catch` alignment) |
| `languages/ezscript/outline.scm` | project panel / outline function entries |
| `languages/ezscript/overrides.scm` | per-scope settings (no auto-closing quotes inside strings) |
| `languages/ezscript/textobjects.scm` | Vim-mode text objects |
| `languages/ezscript/tasks.json` | the "EzScript: Run file" task (`ez --time $ZED_FILE`) |
| `snippets/ezscript.json` | snippet completions (mirrors the VS Code extension) |
| `grammars/ezscript.wasm` | the prebuilt tree-sitter grammar Zed loads |

Syntax highlighting is driven by the tree-sitter grammar in
[`../tree-sitter-ezscript/`](../tree-sitter-ezscript/), which implements the
full EzScript grammar: indentation-based blocks, string interpolation with
`{expr}` placeholders, natural-language operators (`is equal to`,
`greater than`, `not in`, ...) and the interpreter's rule that unmatched
braces inside strings stay literal.

## The prebuilt grammar (grammars/ezscript.wasm)

Zed never compiles grammars for installed extensions — it loads the compiled
grammar from `grammars/<name>.wasm` inside the extension directory (the
extensions registry prebuilds it for published extensions). This directory
therefore ships the grammar prebuilt. Rebuild it after changing the grammar:

```bash
sh scripts/build-grammar-wasm.sh     # downloads wasi-sdk on first use
```

The script compiles with the exact flags Zed itself uses for dev-extension
grammars (wasi-sdk clang, `-Wl,--export=tree_sitter_ezscript`).

## Installing as a dev extension

1. `extension.toml` names the grammar source for dev installs, where Zed
   compiles the grammar itself. It points at this repository by default; for
   a local checkout use the absolute `file://` URL of the repository root:

   ```toml
   [grammars.ezscript]
   repository = "file:///home/you/src/ezscript"
   rev = "v1.0.0"
   path = "tree-sitter-ezscript"
   ```

2. In Zed, open the command palette, run `zed: extensions`, click
   **Install Dev Extension**, and select this directory.

3. Open any `.ez` file. If highlighting does not appear, check
   `zed: open log` for grammar errors.

## Running the current file

The extension ships a task, **EzScript: Run file**, that runs the open file
with `ez --time` (so "Time took to execute" is printed). Zed extensions
cannot ship keybindings, so add the keybind to your own keymap once:

1. Open the command palette and run `zed: open keymap file`.
2. Paste the entry from [`keymap.json`](keymap.json) into the array:

   ```json
   {
     "context": "Editor && extension == ez",
     "bindings": {
       "ctrl-alt-r": ["task::Spawn", { "task_name": "EzScript: Run file" }]
     }
   }
   ```

Now `ctrl-alt-r` in any `.ez` file saves nothing and runs it in the terminal
panel. Change the key to whatever you like. You can also run the task from the
command palette (`task: spawn`) and re-run the last one with `task: rerun`.

`ez` must be on your `PATH` (see `docs/USAGE.md`). Delete `--time` from
`tasks.json` if you do not want the timing line.
