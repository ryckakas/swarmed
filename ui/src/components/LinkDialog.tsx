import { linkAskSaid } from "../links";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { goTo } from "./CommandPaletteDialog";
import { Dialog } from "./Dialog";

/**
 * Asks about a place a `swarmed://` link named before anything changes: a closed session, a
 * task put away or with no open session (`linkStep`). It names the place and offers the one
 * step the palette's Go to would take there, done as Go to does it; closing it changes nothing.
 * A link is anyone's, so nothing is reopened, brought back or made until the button is pressed.
 */
export function LinkDialog() {
    const ask = useStore((state) => state.linkAsk);
    const askAboutLink = useStore((state) => state.askAboutLink);
    const words = useWords();
    if (ask === null) {
        return null;
    }
    const said = linkAskSaid(ask, words);
    const withdraw = () => askAboutLink(null);
    return (
        <Dialog
            title={said.title}
            size="small"
            closeOnBackdrop
            onClose={withdraw}
            dismiss="Not now"
            actions={
                <button
                    type="button"
                    className="button button-primary"
                    onClick={() => {
                        withdraw();
                        goTo(ask.step);
                    }}
                >
                    {said.go}
                </button>
            }
        >
            <p>{said.body}</p>
        </Dialog>
    );
}
