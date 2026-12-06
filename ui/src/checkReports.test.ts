import { describe, expect, it } from "vitest";
import type { Check, Pull } from "./api/types";
import {
    answerBelongs,
    type CheckReports,
    failedAddresses,
    failureReports,
    reportOf,
    reportsAsked,
    reportsRead,
    reportsToAsk,
} from "./checkReports";

const job = (id: number) => `https://github.com/o/r/actions/runs/1/job/${id}`;

const check = (name: string, outcome: Check["outcome"], url: string | null): Check => ({
    name,
    workflow: "CI",
    outcome,
    url,
    required: null,
});

const pull = (checks: Check[], head = "abc"): Pick<Pull, "checks" | "head"> => ({ checks, head });

describe("what failed checks reported", () => {
    it("is known by the address of each failed check that has one", () => {
        const checks = [
            check("Lint", "passed", job(1)),
            check("Test", "failed", job(2)),
            check("coverage", "failed", null),
            check("E2E", "running", job(3)),
        ];
        expect(failedAddresses(pull(checks))).toEqual([job(2)]);
    });

    it("is asked once per head commit and failure, never while it is read", () => {
        const failing = pull([check("Test", "failed", job(2))]);
        expect(reportsToAsk(failing, undefined)).toBe(true);
        // A failure without an address has nothing to read.
        expect(reportsToAsk(pull([check("coverage", "failed", null)]), undefined)).toBe(false);
        expect(reportsToAsk(pull([check("Test", "passed", job(2))]), undefined)).toBe(false);
        const asked = reportsAsked(failing, undefined);
        expect(asked).toEqual({ head: "abc", asked: [job(2)], reading: true, said: {} });
        expect(reportsToAsk(failing, asked)).toBe(false);
        const read = reportsRead(asked, []);
        expect(reportsToAsk(failing, read)).toBe(false);
        // Another check failed at the same commit, once the first was read: asked again.
        const more = pull([check("Test", "failed", job(2)), check("Lint", "failed", job(4))]);
        expect(reportsToAsk(more, asked)).toBe(false);
        expect(reportsToAsk(more, read)).toBe(true);
        // A push: asked again, even while the commit before is read.
        expect(reportsToAsk(pull([check("Test", "failed", job(5))], "def"), asked)).toBe(true);
    });

    it("keeps what was read at the same commit while it is read again, and takes only its own answer", () => {
        const failing = pull([check("Test", "failed", job(2))]);
        const first = reportsAsked(failing, undefined);
        const answer: Check[] = [
            { ...check("Test", "failed", job(2)), summary: "2 of 148 tests failed" },
            check("coverage", "failed", null),
        ];
        const read = reportsRead(first, answer);
        expect(read).toEqual({
            head: "abc",
            asked: [job(2)],
            reading: false,
            said: { [job(2)]: "2 of 148 tests failed" },
        });
        const more = pull([check("Test", "failed", job(2)), check("Lint", "failed", job(4))]);
        const again = reportsAsked(more, read);
        expect(again.said).toEqual(read.said);
        expect(again.reading).toBe(true);
        // Pushed since: what was read of the commit before is not shown.
        expect(reportsAsked(pull([], "def"), read).said).toEqual({});
        expect(answerBelongs(again, again)).toBe(true);
        expect(answerBelongs(again, first)).toBe(false);
        expect(answerBelongs(undefined, first)).toBe(false);
        // No answer: nothing more is said, and these failures are not asked about again.
        const failed: CheckReports = reportsRead(again, null);
        expect(failed.said).toEqual(read.said);
        expect(reportsToAsk(more, failed)).toBe(false);
    });

    it("is a line each under what failed, shared where they said the same", () => {
        const test = check("Test", "failed", job(2));
        const said = {
            [job(2)]: "2 of 148 tests failed in auth/session.test.ts",
            [job(3)]: "Process completed with exit code 101.",
            [job(4)]: "Process completed with exit code 101.",
        };
        expect(failureReports([test], said)).toEqual([
            { names: null, said: "2 of 148 tests failed in auth/session.test.ts" },
        ]);
        const failed = [
            test,
            check("Test on macos", "failed", job(3)),
            check("coverage", "failed", null),
            check("Test on ubuntu", "failed", job(4)),
            check("Docs", "failed", job(9)),
        ];
        expect(failureReports(failed, said)).toEqual([
            { names: "Test", said: "2 of 148 tests failed in auth/session.test.ts" },
            {
                names: "Test on macos, Test on ubuntu",
                said: "Process completed with exit code 101.",
            },
        ]);
        expect(failureReports(failed, {})).toEqual([]);
        expect(reportOf(test, said)).toBe("2 of 148 tests failed in auth/session.test.ts");
        expect(reportOf(check("coverage", "failed", null), said)).toBeNull();
        // Run again and passed at the same address: nothing to report.
        expect(reportOf(check("Test", "passed", job(2)), said)).toBeNull();
    });
});
