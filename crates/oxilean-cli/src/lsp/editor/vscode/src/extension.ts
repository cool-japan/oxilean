import {
    workspace,
    ExtensionContext,
    window,
    commands,
    StatusBarAlignment,
    StatusBarItem,
    TextEditor,
} from 'vscode';
import {
    LanguageClient,
    LanguageClientOptions,
    ServerOptions,
    TransportKind,
    RevealOutputChannelOn,
    State,
} from 'vscode-languageclient/node';
import { CursorDebouncer, CURSOR_MOVED } from './cursor';

let client: LanguageClient | undefined;
let statusBar: StatusBarItem | undefined;
let cursor: CursorDebouncer | undefined;

export function activate(context: ExtensionContext): void {
    statusBar = window.createStatusBarItem(StatusBarAlignment.Left, 10);
    statusBar.text = '$(sync~spin) OxiLean';
    statusBar.tooltip = 'OxiLean Language Server starting…';
    statusBar.show();
    context.subscriptions.push(statusBar);

    cursor = new CursorDebouncer((params) => {
        if (client !== undefined && client.state === State.Running) {
            client.sendNotification(CURSOR_MOVED, params).catch(() => undefined);
        }
    }, infoviewDebounce());
    context.subscriptions.push({ dispose: () => cursor?.dispose() });

    startLanguageServer(context);

    context.subscriptions.push(
        commands.registerCommand('oxilean.restartServer', async () => {
            await stopLanguageServer();
            startLanguageServer(context);
        }),
        window.onDidChangeTextEditorSelection((event) => trackCursor(event.textEditor)),
        window.onDidChangeActiveTextEditor((editor) => {
            if (editor !== undefined) {
                trackCursor(editor);
            }
        }),
        workspace.onDidChangeConfiguration((event) => {
            if (event.affectsConfiguration('oxilean.infoview.debounceMs')) {
                cursor?.setDelay(infoviewDebounce());
            }
        })
    );
}

function infoviewDebounce(): number {
    return workspace.getConfiguration('oxilean').get<number>('infoview.debounceMs', 100);
}

/** Queues the cursor of `editor` for `oxilean/cursorMoved` when it shows an OxiLean file. */
function trackCursor(editor: TextEditor): void {
    const enabled = workspace
        .getConfiguration('oxilean')
        .get<boolean>('infoview.cursorEvents', true);
    if (!enabled || cursor === undefined || editor.document.languageId !== 'oxilean') {
        return;
    }
    const active = editor.selection.active;
    cursor.push(editor.document.uri.toString(), active.line, active.character);
}

function startLanguageServer(context: ExtensionContext): void {
    const config = workspace.getConfiguration('oxilean');
    const serverPath: string = config.get('serverPath', 'oxilean');
    const serverArgs: string[] = config.get('serverArgs', ['lsp']);

    const serverOptions: ServerOptions = {
        run: {
            command: serverPath,
            args: serverArgs,
            transport: TransportKind.stdio,
        },
        debug: {
            command: serverPath,
            args: [...serverArgs, '--verbose'],
            transport: TransportKind.stdio,
        },
    };

    const clientOptions: LanguageClientOptions = {
        documentSelector: [{ scheme: 'file', language: 'oxilean' }],
        synchronize: {
            configurationSection: 'oxilean',
            fileEvents: workspace.createFileSystemWatcher('**/*.{oxilean,lean}'),
        },
        outputChannelName: 'OxiLean Language Server',
        revealOutputChannelOn: RevealOutputChannelOn.Error,
    };

    client = new LanguageClient(
        'oxilean',
        'OxiLean Language Server',
        serverOptions,
        clientOptions
    );

    client.onDidChangeState((event) => {
        if (!statusBar) return;
        if (event.newState === State.Running) {
            statusBar.text = '$(check) OxiLean';
            statusBar.tooltip = 'OxiLean Language Server running';
            // The new server knows no cursor yet: send the current one.
            cursor?.reset();
            if (window.activeTextEditor !== undefined) {
                trackCursor(window.activeTextEditor);
            }
        } else if (event.newState === State.Starting) {
            statusBar.text = '$(sync~spin) OxiLean';
            statusBar.tooltip = 'OxiLean Language Server starting…';
        } else {
            statusBar.text = '$(error) OxiLean';
            statusBar.tooltip = 'OxiLean Language Server stopped';
        }
    });

    context.subscriptions.push(client);
    client.start().catch((err: Error) => {
        window.showErrorMessage(`OxiLean: Failed to start language server: ${err.message}`);
    });
}

async function stopLanguageServer(): Promise<void> {
    if (client) {
        await client.stop();
        client = undefined;
    }
}

export async function deactivate(): Promise<void> {
    cursor?.dispose();
    await stopLanguageServer();
}
