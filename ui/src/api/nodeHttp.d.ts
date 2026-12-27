// The little of Node's own HTTP server that `link.test.ts` runs its Mac on. The UI is written for a
// browser and has none of Node's types, so that nothing of Node's is used in it by mistake.
declare module "node:http" {
    export interface Asked {
        url?: string;
        headers: Record<string, string | undefined>;
        on(event: "close", listener: () => void): this;
        resume(): this;
        destroy(): this;
    }
    export interface Answer {
        writeHead(status: number, headers: Record<string, string>): this;
        write(text: string): boolean;
        end(text?: string): this;
        destroy(): this;
    }
    export interface Server {
        listen(port: number, host: string, ready: () => void): this;
        close(done: () => void): this;
        closeAllConnections(): void;
        address(): { port: number } | null;
    }
    export function createServer(answer: (asked: Asked, to: Answer) => void): Server;
}
