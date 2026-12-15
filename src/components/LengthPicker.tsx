import { useCallback, useEffect, useRef, useState, type CSSProperties, type RefObject } from "react";
import { usePopover } from "./usePopover";
import { LENGTH_STEPS, PARTS_STEPS, lengthStepIndex, lengthWord } from "../filters";

interface Rows {
  minLength: number;
  onMinLength: (secs: number) => void;
  minParts: number;
  onMinParts: (parts: number) => void;
  /** The parts count only means anything while cards are groups. */
  grouped: boolean;
  /** A series is open, which shows every part whatever the filters. */
  disabled?: boolean;
  title?: string;
}

function Steps({ label, head, value, steps, step, disabled, title, onPick }: {
  label: string; head: string; value: number; steps: readonly number[];
  step: (n: number) => string; disabled: boolean; title?: string; onPick: (n: number) => void;
}) {
  return (
    <div className="length-row">
      <div className="length-head">
        <span>{label}</span>
        <b>{head}</b>
      </div>
      <div className="length-seg" role="radiogroup" aria-label={label}>
        {steps.map((n) => (
          <button
            key={n}
            type="button"
            role="radio"
            aria-checked={value === n}
            className={value === n ? "is-on" : undefined}
            disabled={disabled}
            title={title}
            onClick={() => onPick(n)}
          >
            {n === 0 ? "Any" : `${step(n)}+`}
          </button>
        ))}
      </div>
    </div>
  );
}

const LAST = LENGTH_STEPS.length - 1;

/**
 * Total length as a slider over `LENGTH_STEPS`: a native range, invisible, over
 * Settings' drawn track, so the browser does the dragging, keys and touch. The
 * head follows the thumb, but the filter is set only on letting go -- each
 * stop is a refetch of the feed and a write of the view, and a drag across
 * the scale would make one per stop.
 */
function TotalLength({ value, disabled, title, onPick }: {
  value: number; disabled: boolean; title?: string; onPick: (secs: number) => void;
}) {
  const label = "Total length, at least";
  const ref = useRef<HTMLInputElement | null>(null);
  /** Where the thumb is mid-drag; null once the filter has caught up. */
  const [draft, setDraft] = useState<number | null>(null);
  useEffect(() => setDraft(null), [value]);
  const pick = useRef(onPick);
  pick.current = onPick;
  // The stop last sent, so one letting-go -- which a browser reports as
  // pointerup, change and perhaps blur, all before the new value is back --
  // sends once. Stops, not seconds: a hand-written 1h 30m (shown at 1h) stays
  // as it is when focus merely passes through.
  const sent = useRef({ value, i: lengthStepIndex(value) });
  if (sent.current.value !== value) sent.current = { value, i: lengthStepIndex(value) };

  // Read from the element, not from `draft`: the release can come in the same
  // event as the last move, before React has rendered it.
  const release = useCallback(() => {
    const el = ref.current;
    if (!el) return;
    const i = Number(el.value);
    if (i === sent.current.i) return;
    sent.current.i = i;
    pick.current(LENGTH_STEPS[i]);
  }, []);

  // React's onChange on a range is the `input` event, every step of a drag; the
  // native `change` fires once, on letting go, wherever the pointer is by then.
  useEffect(() => {
    const el = ref.current;
    el?.addEventListener("change", release);
    return () => el?.removeEventListener("change", release);
  }, [release]);

  const shown = draft ?? value;
  const at = draft === null ? lengthStepIndex(value) : LENGTH_STEPS.indexOf(draft);
  return (
    <div className="length-row">
      <div className="length-head">
        <span>{label}</span>
        <b>{lengthWord(shown)}</b>
      </div>
      <div
        className={`st-nv-slider length-slider${disabled ? " is-off" : ""}`}
        style={{ "--p": at / LAST } as CSSProperties}
      >
        <input
          ref={ref}
          type="range"
          className="st-nv-range"
          min={0}
          max={LAST}
          step={1}
          value={at}
          disabled={disabled}
          title={title}
          aria-label={label}
          aria-valuetext={shown > 0 ? `${lengthWord(shown)} or longer` : "Any length"}
          onChange={(e) => setDraft(LENGTH_STEPS[Number(e.currentTarget.value)])}
          onPointerUp={release}
          onBlur={release}
        />
        <span className="st-nv-track" aria-hidden="true" />
        <span className="st-nv-fill" aria-hidden="true" />
        <span className="st-nv-thumb" aria-hidden="true" />
      </div>
      <div className="length-ends" aria-hidden="true">
        <span>Any</span>
        <span>{lengthWord(LENGTH_STEPS[LAST])}+</span>
      </div>
    </div>
  );
}

/**
 * The Length filter's two rows: total length at least, and parts at least.
 * Never "at most" -- what Length is for is finding the well-developed shows,
 * long and in many parts. A series is measured by all its parts added up, the
 * way Longest first ranks it, and a lone video by its own length.
 */
export function LengthRows(p: Rows) {
  const off = !!p.disabled;
  return (
    <div className="length-rows">
      <TotalLength value={p.minLength} disabled={off} title={p.title} onPick={p.onMinLength} />
      <Steps
        label="Parts, at least"
        head={!p.grouped ? "Needs Group siblings" : p.minParts > 1 ? String(p.minParts) : "Any"}
        value={p.grouped ? p.minParts : 0}
        steps={PARTS_STEPS}
        step={String}
        disabled={off || !p.grouped}
        title={p.title ?? (p.grouped ? undefined : "Turn on Group siblings to use this")}
        onPick={p.onMinParts}
      />
    </div>
  );
}

/** The starred Length chip's popover: the same two rows, hung from the chip. */
export function LengthPopover(p: Rows & {
  anchor: RefObject<HTMLElement | null>;
  onClose: (refocus: boolean) => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const right = usePopover(ref, p.anchor, p.onClose);
  return (
    <div className="topnav-pop length-pop" role="dialog" aria-label="Length" ref={ref} style={{ right }}>
      <LengthRows {...p} />
    </div>
  );
}
