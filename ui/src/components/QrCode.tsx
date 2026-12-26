import { qrModules, qrWidth } from "../remoteAccess";

/** The light modules around a QR code, which the core leaves out and a scanner needs. */
const QUIET_ZONE = 4;

/** A QR code drawn as squares from its rows of `1`s and `0`s, in its quiet zone. */
export function QrCode({ rows, label }: { rows: string[]; label: string }) {
    const margin = QUIET_ZONE;
    const side = qrWidth(rows) + 2 * margin;
    return (
        <svg
            className="pairing-qr"
            viewBox={`${-margin} ${-margin} ${side} ${side}`}
            role="img"
            aria-label={label}
            shapeRendering="crispEdges"
        >
            <rect x={-margin} y={-margin} width={side} height={side} className="pairing-qr-light" />
            {qrModules(rows).map(({ x, y }) => (
                <rect key={`${x},${y}`} x={x} y={y} width={1} height={1} />
            ))}
        </svg>
    );
}
