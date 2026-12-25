import { type ComponentType, type FunctionComponent, type LazyExoticComponent, lazy } from "react";

/**
 * The one way to load a part of the window on demand: `load` fetches its code and picks the
 * component out of it, and its caller puts it in a `Suspense` whose fallback holds its room. A
 * part that cannot be loaded, as once Swarmed was updated under an open page and the file is no
 * longer served, is `Missing` instead: the same room, saying so and offering Reload
 * (`ReloadOffer`). The rest of the window goes on: nothing here catches an error, so a failed
 * load handed to React would take the whole window down. An error in a part that did load is
 * still an error.
 */
export function lazyPart<Props extends object>(
    load: () => Promise<ComponentType<Props>>,
    Missing: FunctionComponent,
): LazyExoticComponent<ComponentType<Props>> {
    return lazy(async (): Promise<{ default: ComponentType<Props> }> => {
        try {
            return { default: await load() };
        } catch {
            return { default: Missing };
        }
    });
}
