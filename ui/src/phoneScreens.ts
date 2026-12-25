// Which screens a window shows: Swarmed's own, or the ones made for a phone (`phone/`). Pure, so
// it can be tested; `usePhoneScreens.ts` measures the window.
//
// Only a browser elsewhere gets the phone screens, and only on a narrow screen. A phone counts as
// narrow however it is held, and with its keyboard open: turned on its side it is wide enough for
// a window and no higher than a phone. So a touch screen is measured by its shorter side, which
// neither turning it nor the keyboard changes, or the screens would be swapped under the user's
// hand. Any other window is measured by its own width, so that one made narrow on a computer gets
// them too.

/** The widest a window may be and still get the phone screens, in CSS pixels. */
const NARROW_WIDTH = 640;

/**
 * The longest the shorter side of a touch screen may be and still count as a phone's, in CSS
 * pixels: the largest phones have about 480, the smallest tablets 600.
 */
const PHONE_SHORT_SIDE = 500;

/** What of a window decides which screens it can show. */
export interface WindowMeasured {
    /** Whether it is in a browser elsewhere, paired with the Mac (`api.remote`). */
    remote: boolean;
    /** How wide the window is, in CSS pixels. */
    width: number;
    /** The shorter side of the screen it is on, in CSS pixels. */
    shortSide: number;
    /** Whether what it is used with first is a finger. */
    coarse: boolean;
}

/** Whether a window is one the phone screens are made for: a narrow browser elsewhere. */
export function suitsPhoneScreens({ remote, width, shortSide, coarse }: WindowMeasured): boolean {
    return remote && (width <= NARROW_WIDTH || (coarse && shortSide <= PHONE_SHORT_SIDE));
}

/** What decides beside the window's size. */
interface Chosen {
    /**
     * Whether it shows nothing else, as inside the phone app: at any width, an unfolded phone's or
     * a tablet's too, and whatever was chosen in it. No way to the full window is offered then.
     */
    always: boolean;
    /** Whether the user chose the full window in it. */
    full: boolean;
}

/** Whether a window shows the phone screens: where they suit it, unless the user chose otherwise. */
export function showsPhoneScreens({ always, full, ...measured }: WindowMeasured & Chosen) {
    return always || (!full && suitsPhoneScreens(measured));
}
