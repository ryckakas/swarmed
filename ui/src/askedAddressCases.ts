// For tests alone: how an address that a view or an app asks for is read, by the app
// (`askedAddress.ts`) and by the page round a view opened in the browser (`openedView.test.ts`).

/** What is asked about: what it is a case of, how it is written, its host, and the whole as read. */
export const ASKED: [string, string, string, string][] = [
    ["a plain one", "https://example.test/a?b=1#c", "example.test", "https://example.test/a?b=1#c"],
    [
        "a long name before it",
        `https://known.example.${"a".repeat(3000)}@other.example/`,
        "other.example",
        `https://known.example.${"a".repeat(3000)}@other.example/`,
    ],
    [
        "a name and a port before it",
        "https://known.example:443@other.example:8443/",
        "other.example:8443",
        "https://known.example:443@other.example:8443/",
    ],
    [
        "a long way after it",
        `https://other.example/${"known.example/".repeat(300)}`,
        "other.example",
        `https://other.example/${"known.example/".repeat(300)}`,
    ],
    // As the browser reads it, and not as it was written.
    ["no path", "HTTP://example.test", "example.test", "http://example.test/"],
    [
        "a slash the wrong way round",
        "HTTPS://Known.Example\\@other.example/",
        "known.example",
        "https://known.example/@other.example/",
    ],
    [
        "a letter that looks like another",
        "https://kn\u043ewn.example/",
        "xn--knwn-65d.example",
        "https://xn--knwn-65d.example/",
    ],
    [
        "a mark that turns the words after it round",
        "https://example.test/\u202egnp.exe",
        "example.test",
        "https://example.test/%E2%80%AEgnp.exe",
    ],
    ["a number in its own way", "http://0x7f.1/", "127.0.0.1", "http://127.0.0.1/"],
    [
        "mail, which goes to no host",
        "mailto:nobody@example.test?subject=hi",
        "",
        "mailto:nobody@example.test?subject=hi",
    ],
    ["mail that is written like a site", "mailto://some.example/x", "", "mailto://some.example/x"],
];

/** What nobody is asked about. */
export const NOT_ASKED: unknown[] = [
    "javascript:alert(1)",
    "data:text/html,hi",
    "file:///etc/hosts",
    "blob:https://example.test/1",
    "swarmed://session/1",
    "//example.test/",
    "example.test",
    " https://example.test/",
    "",
    // These begin as one, and cannot be read as one.
    "https://",
    "http:// example.test/",
    "https://exa mple.test/",
    "https://example.test:99999/",
    "https://[::1/",
    "mailto:",
    `https://${"a.".repeat(200)}example.test/`,
    // And these are no text at all.
    7,
    null,
    undefined,
    { href: "https://example.test/" },
    ["https://example.test/"],
];
