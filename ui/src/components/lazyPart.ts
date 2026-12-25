import {
    type ComponentType,
    createElement,
    type FunctionComponent,
    type LazyExoticComponent,
    lazy,
} from "react";
import { OnDemand, useOnDemand } from "./onDemand";

/** What stands in for a part that could not be loaded is given to try again (`ReloadOffer`). */
export interface MissingPart {
    /** Whether the part is being loaded once more. */
    trying: boolean;
    onTry(): void;
}

/**
 * The one way to load a part of the window on demand: `load` fetches its code and picks the
 * component out of it, and its caller puts it in a `Suspense` whose fallback holds its room. A
 * part that cannot be loaded is `Missing` instead: the same room, saying so and offering to try
 * again and to load the page again (`ReloadOffer`). It is the part as soon as a later try loaded it
 * (`onDemand.ts`). The rest of the window goes on: nothing here catches an error, so a failed load
 * handed to React would take the whole window down. An error in a part that did load is still an
 * error.
 */
export function lazyPart<Props extends object>(
    load: () => Promise<ComponentType<Props>>,
    Missing: FunctionComponent<MissingPart>,
): LazyExoticComponent<ComponentType<Props>> {
    const part = new OnDemand(load);
    const Shown = (props: Props) => {
        const { code: Part, trying } = useOnDemand(part);
        return Part === null
            ? createElement(Missing, { trying, onTry: part.tryNow })
            : createElement(Part, props);
    };
    return lazy(async (): Promise<{ default: ComponentType<Props> }> => {
        await part.tryNow();
        return { default: Shown };
    });
}
