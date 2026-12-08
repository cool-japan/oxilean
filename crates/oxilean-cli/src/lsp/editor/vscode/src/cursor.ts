// The cursor source of the language server's infoview side channel: the editor's selection,
// sent as `oxilean/cursorMoved` once it has been still for the debounce time.

/** The parameters of `oxilean/cursorMoved`. */
export interface CursorMovedParams {
    textDocument: { uri: string };
    position: { line: number; character: number };
}

/** The name of the notification. */
export const CURSOR_MOVED = 'oxilean/cursorMoved';

/**
 * Collects cursor positions and hands the last one to `send` once no new position has arrived
 * for `delayMs` milliseconds; a position equal to the last one sent is not sent again.
 */
export class CursorDebouncer {
    private timer: ReturnType<typeof setTimeout> | undefined;
    private pending: CursorMovedParams | undefined;
    private lastSent: string | undefined;

    constructor(
        private readonly send: (params: CursorMovedParams) => void,
        private delayMs: number,
    ) {}

    /** Changes the debounce time (for later positions). */
    setDelay(delayMs: number): void {
        this.delayMs = Math.max(0, delayMs);
    }

    /** A new cursor position. */
    push(uri: string, line: number, character: number): void {
        this.pending = { textDocument: { uri }, position: { line, character } };
        if (this.timer !== undefined) {
            clearTimeout(this.timer);
        }
        this.timer = setTimeout(() => this.flush(), this.delayMs);
    }

    /** Sends the pending position now (if any and if it differs from the last one sent). */
    flush(): void {
        if (this.timer !== undefined) {
            clearTimeout(this.timer);
            this.timer = undefined;
        }
        const p = this.pending;
        this.pending = undefined;
        if (p === undefined) {
            return;
        }
        const key = `${p.textDocument.uri}\u0000${p.position.line}:${p.position.character}`;
        if (key === this.lastSent) {
            return;
        }
        this.lastSent = key;
        this.send(p);
    }

    /** Forgets the last position sent (after a server restart, so it is sent again). */
    reset(): void {
        this.lastSent = undefined;
    }

    /** Drops the pending position and stops the timer. */
    dispose(): void {
        if (this.timer !== undefined) {
            clearTimeout(this.timer);
            this.timer = undefined;
        }
        this.pending = undefined;
    }
}
