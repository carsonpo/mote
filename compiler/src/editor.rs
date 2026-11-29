//! `mote editor <name>`: sets an editor up for Mote in one line. It writes the editor's own
//! files (they are inside this binary: nothing is fetched) and points them at this binary's
//! `mote lsp`. VS Code and its kin get the extension (`tools/vscode-mote`); Vim its colours;
//! Neovim, Helix and Emacs their colours and the language server.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const VSCODE: &[(&str, &str)] = &[
    ("package.json", include_str!("../../tools/vscode-mote/package.json")),
    ("extension.js", include_str!("../../tools/vscode-mote/extension.js")),
    ("language-configuration.json", include_str!("../../tools/vscode-mote/language-configuration.json")),
    ("syntaxes/mote.tmLanguage.json", include_str!("../../tools/vscode-mote/syntaxes/mote.tmLanguage.json")),
    ("syntaxes/mote.markdown.json", include_str!("../../tools/vscode-mote/syntaxes/mote.markdown.json")),
    ("README.md", include_str!("../../tools/vscode-mote/README.md")),
];
const VIM_SYNTAX: &str = include_str!("../../tools/editors/mote.vim");
const VIM_DETECT: &str = include_str!("../../tools/editors/ftdetect.vim");
const NVIM: &str = include_str!("../../tools/editors/mote.lua");
const EMACS: &str = include_str!("../../tools/editors/mote-mode.el");

/// Each editor: its name here, what it is, and the folder (under the home folder) that shows it is there.
const EDITORS: &[(&str, &str, &str)] = &[
    ("vscode", "VS Code", ".vscode"),
    ("cursor", "Cursor", ".cursor"),
    ("windsurf", "Windsurf", ".windsurf"),
    ("vscodium", "VSCodium", ".vscode-oss"),
    ("neovim", "Neovim", ".config/nvim"),
    ("vim", "Vim", ".vim"),
    ("helix", "Helix", ".config/helix"),
    ("emacs", "Emacs", ".emacs.d"),
];

fn write(path: &Path, text: &str, wrote: &mut Vec<PathBuf>) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    wrote.push(path.to_path_buf());
    Ok(())
}

fn set_up(name: &str, home: &Path, bin: &str) -> Result<(Vec<PathBuf>, String), String> {
    let mut wrote = Vec::new();
    let quoted = crate::diag::json_plain(bin);
    let then = match name {
        "vscode" | "cursor" | "windsurf" | "vscodium" => {
            let folder = EDITORS.iter().find(|e| e.0 == name).unwrap().2;
            let dir = home.join(folder).join("extensions").join("mote.mote-lang");
            for (file, text) in VSCODE {
                write(&dir.join(file), text, &mut wrote)?;
            }
            write(&dir.join("server.json"), &format!("{{\"path\":{quoted}}}\n"), &mut wrote)?;
            // (An editor that keeps a list of what is installed reads the folder again when the list is gone.)
            let list = home.join(folder).join("extensions").join("extensions.json");
            if list.exists() {
                let _ = std::fs::remove_file(home.join(folder).join("extensions").join(".obsolete"));
            }
            "Restart the editor (or run \"Developer: Reload Window\"), and open a .mote file.".to_string()
        }
        "vim" => {
            write(&home.join(".vim/syntax/mote.vim"), VIM_SYNTAX, &mut wrote)?;
            write(&home.join(".vim/ftdetect/mote.vim"), VIM_DETECT, &mut wrote)?;
            format!(
                "Colours and indentation are set. For the language server, a plug-in that speaks LSP runs: {bin} lsp"
            )
        }
        "neovim" => {
            write(&home.join(".config/nvim/syntax/mote.vim"), VIM_SYNTAX, &mut wrote)?;
            write(&home.join(".config/nvim/plugin/mote.lua"), &NVIM.replace("\"MOTE_BIN\"", &quoted), &mut wrote)?;
            "Open a .mote file: K hovers, gd goes to the declaration (Neovim 0.10 or later for types beside lets)."
                .to_string()
        }
        "helix" => {
            let file = home.join(".config/helix/languages.toml");
            let was = std::fs::read_to_string(&file).unwrap_or_default();
            if was.contains("name = \"mote\"") {
                return Ok((wrote, format!("{} already has Mote: nothing was changed.", file.display())));
            }
            let add = format!(
                "\n# Mote (written by `mote editor helix`).\n[language-server.mote]\ncommand = {quoted}\nargs = [\"lsp\"]\n\n[[language]]\nname = \"mote\"\nscope = \"source.mote\"\nfile-types = [\"mote\"]\nroots = [\"mote.toml\", \"app.mote\"]\ncomment-token = \"//\"\nindent = {{ tab-width = 2, unit = \"  \" }}\nlanguage-servers = [\"mote\"]\n"
            );
            write(&file, &format!("{was}{add}"), &mut wrote)?;
            "Open a .mote file: space-k hovers, gd goes to the declaration. (Helix colours by a tree-sitter grammar, which Mote has none of yet: the server's colours are not shown there.)".to_string()
        }
        "emacs" => {
            write(&home.join(".emacs.d/lisp/mote-mode.el"), &EMACS.replace("\"MOTE_BIN\"", &quoted), &mut wrote)?;
            "Add to your init file:  (add-to-list 'load-path \"~/.emacs.d/lisp\") (require 'mote-mode)   — eglot (Emacs 29 or later) then starts the language server.".to_string()
        }
        _ => {
            let names: Vec<&str> = EDITORS.iter().map(|e| e.0).collect();
            return Err(format!("no editor called `{name}`: one of {}. Any other editor that speaks the Language Server Protocol runs `mote lsp`", names.join(", ")));
        }
    };
    Ok((wrote, then))
}

pub fn run(args: &[String]) -> ExitCode {
    // (MOTE_EDITOR_HOME: another folder than the home folder, for a test.)
    let home =
        std::env::var("MOTE_EDITOR_HOME").or_else(|_| std::env::var("HOME")).or_else(|_| std::env::var("USERPROFILE"));
    let Ok(home) = home.map(PathBuf::from) else {
        eprintln!("mote: no home folder is known (HOME is not set)");
        return ExitCode::from(2);
    };
    let bin = std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok())
        .map(|p| p.display().to_string())
        .unwrap_or("mote".into());
    let Some(name) = args.first() else {
        println!("mote editor <name>: sets an editor up for Mote (colours, and `mote lsp`: what is wrong as you type, hover, go to definition, rename).\n");
        for (name, shown, folder) in EDITORS {
            let there = if home.join(folder).exists() { "found here" } else { "" };
            println!("  mote editor {name:<10} {shown:<10} {there}");
        }
        println!("\nAny other editor that speaks the Language Server Protocol runs:  {bin} lsp");
        return ExitCode::SUCCESS;
    };
    match set_up(name, &home, &bin) {
        Ok((wrote, then)) => {
            for file in &wrote {
                println!("wrote {}", file.display());
            }
            println!("{then}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("mote: {why}");
            ExitCode::from(2)
        }
    }
}
