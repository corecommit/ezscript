'use strict';
/**
 * EzScript VS Code extension entry point.
 *
 * Runs the active .ez file through the native `ez` interpreter
 * (the Rust binary in this repository):
 *   - "EzScript: Run EzScript File"  (ezscript.run)          -> output panel
 *   - "EzScript: Run in Terminal"     (ezscript.runInTerminal) -> integrated
 *     terminal, for programs that use input()
 *
 * The binary is looked for in this order:
 *   1. the "ezscript.interpreterPath" setting
 *   2. target/release/ez[.exe] next to this repository (cargo build --release)
 *   3. target/debug/ez[.exe]
 *   4. an `ez` on PATH
 */

const fs = require('fs');
const path = require('path');
const vscode = require('vscode');

function binaryName() {
    return process.platform === 'win32' ? 'ez.exe' : 'ez';
}

/** Locate the `ez` interpreter binary: a known path, or bare "ez". */
function findInterpreter(context) {
    const configured = vscode.workspace
        .getConfiguration('ezscript')
        .get('interpreterPath');
    if (configured) {
        return configured;
    }
    const repo = path.join(context.extensionPath, '..');
    const candidates = [
        path.join(repo, 'target', 'release', binaryName()),
        path.join(repo, 'target', 'debug', binaryName()),
    ];
    for (const candidate of candidates) {
        if (fs.existsSync(candidate)) {
            return candidate;
        }
    }
    return binaryName(); // hope it is on PATH
}

function noBinaryMessage() {
    return (
        'EzScript: the `ez` interpreter binary was not found.\n' +
        'Build it once with:  cargo build --release\n' +
        'or set "ezscript.interpreterPath" to the binary.\n' +
        'See docs/USAGE.md for the full guide.'
    );
}

function activate(context) {
    let outputChannel = null;

    function getOutputChannel() {
        if (!outputChannel) {
            outputChannel = vscode.window.createOutputChannel('EzScript');
            context.subscriptions.push(outputChannel);
        }
        return outputChannel;
    }

    context.subscriptions.push(
        vscode.commands.registerCommand('ezscript.run', async () => {
            const editor = vscode.window.activeTextEditor;
            if (!editor || editor.document.languageId !== 'ezscript') {
                vscode.window.showErrorMessage(
                    'EzScript: open a .ez file to run it.');
                return;
            }
            const file = editor.document.uri.fsPath;
            await editor.document.save();

            const interpreter = findInterpreter(context);
            const channel = getOutputChannel();
            if (vscode.workspace.getConfiguration('ezscript')
                    .get('clearTerminalBeforeRun')) {
                channel.clear();
            }
            channel.show(true);
            channel.appendLine(`Running ${path.basename(file)} ...`);

            const { execFile } = require('child_process');
            execFile(interpreter, ['--color=never', file], (error, stdout, stderr) => {
                if (error && error.code === 'ENOENT') {
                    channel.appendLine(noBinaryMessage());
                    return;
                }
                if (stdout) channel.append(stdout.trimEnd());
                if (stderr) channel.append(stderr.trimEnd());
                if (error && typeof error.code === 'number') {
                    channel.appendLine(
                        `\nEzScript exited with code ${error.code}.`);
                }
            });
        }),

        vscode.commands.registerCommand('ezscript.runInTerminal', () => {
            const editor = vscode.window.activeTextEditor;
            if (!editor || editor.document.languageId !== 'ezscript') {
                vscode.window.showErrorMessage(
                    'EzScript: open a .ez file to run it.');
                return;
            }
            const file = editor.document.uri.fsPath;
            const interpreter = findInterpreter(context);
            const terminal = vscode.window.createTerminal('EzScript');
            if (vscode.workspace.getConfiguration('ezscript')
                    .get('clearTerminalBeforeRun')) {
                terminal.sendText('clear', true);
            }
            terminal.sendText(`"${interpreter}" "${file}"`, true);
            terminal.show();
        })
    );
}

function deactivate() {}

module.exports = { activate, deactivate };
