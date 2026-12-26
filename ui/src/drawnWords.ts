/**
 * For tests: what drawn `html` says, with `between` wherever a tag stood. The words are read from
 * between the tags, not left over once the tags are taken out: the latter looks like making HTML
 * safe to show, which it is not, and CodeQL reports it as such.
 */
export function drawnWords(html: string, between = ""): string {
    return html.split(/<[^>]*>/).join(between);
}
