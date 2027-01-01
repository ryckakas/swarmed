// The little of Node's own file reading that `App.test.ts` reads the styles with. The UI has none of
// Node's types, as `api/nodeHttp.d.ts` says.
declare module "node:fs" {
    export function readFileSync(path: URL, encoding: "utf8"): string;
}
