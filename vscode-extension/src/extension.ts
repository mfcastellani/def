import * as vscode from 'vscode';
import {
  LanguageClient,
  LanguageClientOptions,
  ServerOptions,
} from 'vscode-languageclient/node';

let client: LanguageClient | undefined;

export function activate(context: vscode.ExtensionContext): void {
  const config = vscode.workspace.getConfiguration('def');
  const serverPath = config.get<string>('serverPath', 'def');

  const serverOptions: ServerOptions = {
    command: serverPath,
    args: ['lsp'],
  };

  const clientOptions: LanguageClientOptions = {
    documentSelector: [{ scheme: 'file', language: 'def' }],
  };

  client = new LanguageClient(
    'defLanguageServer',
    'DefLang Language Server',
    serverOptions,
    clientOptions,
  );

  context.subscriptions.push(client);
  client.start();
}

export function deactivate(): Thenable<void> | undefined {
  return client?.stop();
}
