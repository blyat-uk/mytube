import { memo, useMemo, useState } from "react";
import { thumbSrc } from "../api";
import { channelNames, formatDate, formatRelative, latestPublished, seriesRuntime } from "../format";
import { IconAutoDownload, IconSeries, IconWatchLater } from "./Icons";
import type { CardMark } from "../marking";
import type { Video, VideoGroup } from "../types";

interface Props {
  group: VideoGroup;
  /** Opens the series: the sibling view, anchored on the leader and carrying
   *  the shared stem, which is the name the series bar then wears. */
  onOpen: (leader: Video, stem: string | null) => void;
  /** Right-click. The view answers with a menu of its own for a series, every
   *  item acting on the whole of it -- marking, downloading its parts, hiding
   *  it -- and never the lone-video menu, which would act on the leader alone,
   *  which is what this card exists not to do. */
  onContextMenu: (leader: Video, e: React.MouseEvent) => void;
  /** Selection and drag, when the view offers sibling marking. */
  mark?: CardMark;
}

/**
 * A multi-part upload as one card: the leading part's thumbnail with the part
 * count stacked over it, and sheet edges peeking out behind the top.
 *
 * Deliberately no download or play button. The card is one click target that
 * opens the series, and the parts are acted on inside it — a button here would
 * silently act on one part out of seven. Its right-click menu can download the
 * series, but that takes every part, oldest first.
 *
 * Memoised like VideoCard: the view keeps a group's object as it was unless one
 * of its parts changed, so a state event elsewhere in the grid passes it by.
 */
export default memo(function SeriesCard({ group, onOpen, onContextMenu, mark }: Props) {
  const leader = group.videos[0];
  const parts = group.videos.length;
  const channels = channelNames(group.videos);
  const watched = group.videos.filter((v) => v.watched).length;
  const unwatched = parts - watched;
  // A series you have finished dims exactly as a finished video does. It takes
  // every part, not the leading one: the card stands for the whole series.
  const done = unwatched === 0;
  // Started but not finished: coming back weeks later, these are the shows to
  // spot among the rest, since they have parts left you meant to get to. The
  // look is all CSS, under `.series-card.is-resumable` in App.css.
  const resumable = watched > 0 && unwatched > 0;
  // On screen only with Include hidden on, wearing a hidden video's look
  // (`.card.is-hidden-video`). Every part again: a series with one part back
  // in the feed is not out of it.
  const hidden = group.videos.every((v) => v.hidden);
  // Set to auto-download. Any part, as the menu reads it: the mark is what
  // queues the parts still to come, and Stop is offered wherever it is.
  const auto = group.videos.some((v) => v.series_auto_download);
  // Saved to watch later: any part still marked, as the filter reads it.
  const later = group.videos.some((v) => v.watch_later);

  // The series' runtime, not the leading part's. A part whose duration has not
  // resolved yet contributes nothing, which would silently understate the
  // total -- so the count of those is carried out and marks the number with a
  // "+" rather than letting it read as exact.
  const { runtime, unknown } = useMemo(() => seriesRuntime(group.videos), [group.videos]);
  const runtimeHint = runtime
    ? `${runtime} across ${parts} parts` +
      (unknown > 0 ? ` · ${unknown} ${unknown === 1 ? "has" : "have"} no runtime yet` : "")
    : "";

  // Same fallback chain as VideoCard: cached thumb, remote URL, then a blank.
  const sources = useMemo(() => {
    const list: string[] = [];
    const primary = thumbSrc(leader);
    if (primary) list.push(primary);
    if (leader.thumb_url && leader.thumb_url !== primary) list.push(leader.thumb_url);
    return list;
  }, [leader.thumb_path, leader.thumb_url]);
  const [srcIndex, setSrcIndex] = useState(0);
  const src = sources[srcIndex];

  const title = group.stem ?? leader.title;
  const latest = latestPublished(group.videos);
  const open = () => onOpen(leader, group.stem);

  return (
    <article
      className={`card series-card${done ? " is-watched" : ""}${resumable ? " is-resumable" : ""}${hidden ? " is-hidden-video" : ""}${mark?.selected ? " is-selected" : ""}${mark?.dropTarget ? " is-drop-target" : ""}`}
      role="button"
      tabIndex={0}
      aria-label={
        `${title} — ${parts} parts, ` +
        (runtime ? `${runtime} total, ` : "") +
        `${watched} watched, ${unwatched} unwatched` +
        (resumable ? ", in progress" : "") +
        (auto ? ", new parts download automatically" : "") +
        (later ? ", saved to watch later" : "") +
        (hidden ? ", hidden" : "")
      }
      onClick={(e) => {
        if (mark?.onClick(e)) return;
        open();
      }}
      onContextMenu={(e) => onContextMenu(leader, e)}
      onKeyDown={(e) => {
        if (e.key !== "Enter" && e.key !== " ") return;
        e.preventDefault();
        open();
      }}
      {...mark?.drag}
      data-video-id={leader.id}
    >
      <div className="card-thumb">
        {src ? (
          <img
            className="card-img"
            src={src}
            alt=""
            loading="lazy"
            decoding="async"
            draggable={false}
            onError={() => setSrcIndex((i) => i + 1)}
          />
        ) : (
          <div className="card-img card-img-blank" aria-hidden="true" />
        )}

        {/* Nothing else on the card says a setting is quietly queueing its
            new parts, and the parts panel holds the right-hand side. */}
        {auto && (
          <span className="pill pill-auto" title="New parts download on their own">
            <IconAutoDownload on />
            Auto
          </span>
        )}
        {later && (
          <span className="pill pill-later" title="Saved to watch later">
            <IconWatchLater saved />
            Later
          </span>
        )}

        {/* Read out by the card's own aria-label above, so the panel itself is
            decoration as far as a screen reader is concerned. */}
        <div className="series-count" aria-hidden="true">
          <IconSeries />
          <span className="series-count-n">{parts}</span>
          <span className="series-count-label">parts</span>
          {/* White is what you have watched, blue what is left — the same two
              colours the tally under it uses, so the bar needs no legend. */}
          <span className="series-progress">
            <span
              className="series-progress-fill"
              style={{ width: `${(watched / parts) * 100}%` }}
            />
          </span>
          <span className="series-tally">
            <span className="series-tally-seen">{watched} watched</span>
            {/* Nothing left to watch is not news, so a zero drops back to the
                muted colour rather than sitting there in accent blue. */}
            <span className={`series-tally-left${unwatched > 0 ? " is-due" : ""}`}>
              {unwatched} unwatched
            </span>
            {/* A third line of the tally rather than a block of its own: the
                panel is only 42% of a card wide and is clipped by the thumb, so
                at the smallest zoom another gap is the line that overflows. */}
            {runtime && (
              <span className="series-runtime" data-testid="series-runtime" title={runtimeHint}>
                {runtime}{unknown > 0 ? "+" : ""}
              </span>
            )}
          </span>
        </div>
      </div>

      <div className="card-body">
        <h3 className="card-title" title={title}>{title}</h3>
        <div className="card-meta">
          <span className="card-channel" title={channels}>
            {channels}
          </span>
          <span className="dot" aria-hidden="true">·</span>
          {/* The newest part's date, not the leader's: it is the part that put
              this card where it is in the feed, and the leader is only the
              newest part to survive the filters. */}
          <span className="card-date" title={formatDate(latest)}>
            latest {formatRelative(latest)}
          </span>
        </div>
      </div>
    </article>
  );
});
