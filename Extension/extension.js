'use strict';
/**
 * EzScript VS Code extension entry point.
 *
 * Runs the active .ez file through the Python interpreter in
 * Interpreter/ezscript.py:
 *   - "EzScript: Run EzScript File"  (ezscript.run)        -> output panel
 *   - "EzScript: Run in Terminal"     (ezscript.runInTerminal) -> integrated
 *     terminal, for programs that use input()
 */

const path = require('path');
const vscode = require('vscode');

/** Absolute path to the interpreter shipped with the repository. */
function interpreterPath(context) {
    return path.join(context.extensionPath, '..', 'Interpreter', 'ezscript.py');
}

/** Candidate commands for finding a Python 3 interpreter. */
function pythonCandidates() {
    const configured = vscode.workspace
        .getConfiguration('ezscript')
        .get('pythonPath');
    if (configured) {
        return [configured.split(' ')];
    }
    return process.platform === 'win32'
        ? [['python'], ['py', '-3']]
        : [['python3'], ['python']];
}

function activate(context) {
    const interpreter = interpreterPath(context);
    let outputChannel = null;

    function getOutputChannel() {
        if (!outputChannel) {
            outputChannel = vscode.window.createOutputChannel('EzScript');
            context.subscriptions.push(outputChannel);
        }
        return outputChannel;
    }

    function clearOutputIfConfigured() {
        if (vscode.workspace.getConfiguration('ezscript')
                .get('clearTerminalBeforeRun')) {
            getOutputChannel().clear();
        }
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
            clearOutputIfConfigured();

            const channel = getOutputChannel();
            channel.show(true);
            channel.appendLine(`Running ${path.basename(file)} ...`);
            if (vscode.workspace.getConfiguration('ezscript')
                    .get('showExecutionMessage') === false) {
                channel.clear();
                // message already suppressed: nothing more to do
            }

            const { execFile } = require('child_process');
            const candidates = pythonCandidates();
            const tryNext = (index) => {
                if (index >= candidates.length) {
                    channel.appendLine(
                        'EzScript: no Python 3 interpreter found. ' +
                        'Install Python 3 or set "ezscript.pythonPath".');
                    return;
                }
                const cmd = candidates[index];
                execFile(cmd[0], [...cmd.slice(1), interpreter, file],
                        (error, stdout, stderr) => {
                    if (error && error.code === 'ENOENT') {
                        tryNext(index + 1);
                        return;
                    }
                    if (stdout) channel.append(stdout.trimEnd());
                    if (stderr) channel.append(stderr.trimEnd());
                    if (error && error.code) {
                        channel.appendLine(
                            `\nEzScript exited with code ${error.code}.`);
                    }
                });
            };
            tryNext(0);
        }),

        vscode.commands.registerCommand('ezscript.runInTerminal', () => {
            const editor = vscode.window.activeTextEditor;
            if (!editor || editor.document.languageId !== 'ezscript') {
                vscode.window.showErrorMessage(
                    'EzScript: open a .ez file to run it.');
                return;
            }
            const file = editor.document.uri.fsPath;
            const terminal = vscode.window.createTerminal('EzScript');
            if (vscode.workspace.getConfiguration('ezscript')
                    .get('clearTerminalBeforeRun')) {
                terminal.sendText('clear', true);
            }
            // python3 / python / py -3, quoted for spaces in paths
            const run = pythonCandidates()
                .map((cmd) => cmd.map((part) => `"${part}"`).join(' '))
                .map((py) => `${py} "${interpreter}" "${file}"`)
                .join(' || ');
            terminal.sendText(run, true);
            terminal.show();
        })
    );
}

function deactivate() {}

module.exports = { activate, deactivate };
