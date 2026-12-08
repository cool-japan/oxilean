// Tests that run without the VS Code runtime (`npm test`): the cursor debouncer and the
// default server arguments. Any failed check exits with status 1.

import * as assert from 'assert';
import * as fs from 'fs';
import * as path from 'path';
import { CursorDebouncer, CursorMovedParams } from '../cursor';

async function sleep(ms: number): Promise<void> {
    return new Promise((resolve) => setTimeout(resolve, ms));
}

async function main(): Promise<void> {
    // The default server arguments start `oxilean lsp`.
    const pkg = JSON.parse(
        fs.readFileSync(path.join(__dirname, '..', '..', 'package.json'), 'utf8')
    );
    const props = pkg.contributes.configuration.properties;
    assert.deepStrictEqual(props['oxilean.serverArgs'].default, ['lsp']);
    for (const key of [
        'oxilean.maxDiagnostics',
        'oxilean.checkOnSave',
        'oxilean.semanticTokens',
        'oxilean.inlayHints',
        'oxilean.infoview.cursorEvents',
        'oxilean.infoview.debounceMs',
    ]) {
        assert.ok(props[key] !== undefined, `setting ${key} is declared`);
    }

    // A burst of positions is sent once, as its last position.
    const sent: CursorMovedParams[] = [];
    const d = new CursorDebouncer((p) => sent.push(p), 30);
    d.push('file:///a.lean', 1, 1);
    d.push('file:///a.lean', 1, 2);
    d.push('file:///a.lean', 2, 5);
    assert.strictEqual(sent.length, 0, 'nothing sent before the debounce time');
    await sleep(80);
    assert.deepStrictEqual(sent, [
        { textDocument: { uri: 'file:///a.lean' }, position: { line: 2, character: 5 } },
    ]);

    // The same position again is not sent; after reset() it is.
    d.push('file:///a.lean', 2, 5);
    await sleep(80);
    assert.strictEqual(sent.length, 1, 'an unchanged position is not sent again');
    d.reset();
    d.push('file:///a.lean', 2, 5);
    d.flush();
    assert.strictEqual(sent.length, 2, 'sent again after reset');

    // dispose() drops a pending position.
    d.push('file:///b.lean', 0, 0);
    d.dispose();
    await sleep(80);
    assert.strictEqual(sent.length, 2, 'nothing sent after dispose');

    console.log('All extension unit tests passed.');
}

main().catch((e) => {
    console.error(e);
    process.exit(1);
});
