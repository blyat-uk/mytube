import { describe, it, expect, vi, afterEach } from "vitest";
import { render, cleanup, act } from "@testing-library/react";
import VideoGrid from "./VideoGrid";
import type { Video, VideoGroup } from "../types";

// Unlike the view's own stub, this one remembers which node each observer
// watches and fires only for one still in the document -- a real observer on a
// detached node never reports an intersection, which is the bug this guards.
const observers: { node: Element | null; fired: (e: { isIntersecting: boolean }[]) => void }[] = [];
class StubObserver {
  private entry: (typeof observers)[number];
  constructor(fired: (e: { isIntersecting: boolean }[]) => void) {
    this.entry = { node: null, fired };
    observers.push(this.entry);
  }
  observe(node: Element) { this.entry.node = node; }
  unobserve() { this.entry.node = null; }
  disconnect() { this.entry.node = null; }
}
vi.stubGlobal("IntersectionObserver", StubObserver);

/** Scroll the sentinel into view. */
function reachBottom() {
  act(() => {
    for (const o of observers) {
      if (o.node?.isConnected) o.fired([{ isIntersecting: true }]);
    }
  });
}

function video(id: string): Video {
  return {
    id, channel_id: "UC1", channel_title: "Veritasium", title: `Video ${id}`,
    description: null, thumb_url: null, thumb_path: null, published_at: 1_700_000_000,
    sort_at: null, feed_rank: 0, added_manually: false, duration_secs: 754,
    view_count: 1500, status: "ready", hidden: false, watched: false, watched_at: null,
    download_state: "none", download_error: null, file_path: null,
    downloaded_at: null, first_seen_at: 0, sibling_group: null, series_hidden: false,
    part_links_refused: false, part_linked: false, series_auto_download: false, watch_later: false,
  };
}

const some: VideoGroup[] = [{ videos: [video("a")], stem: null }];
const none: VideoGroup[] = [];

function grid(groups: VideoGroup[], onLoadMore: () => void) {
  return (
    <VideoGrid
      groups={groups} loading={false} hasMore cardSize={300}
      onCardSize={() => {}} onLoadMore={onLoadMore}
      onAction={() => {}} onContextMenu={() => {}} onOpenSeries={() => {}}
    />
  );
}

afterEach(() => {
  cleanup();
  observers.length = 0;
});

describe("VideoGrid after an empty list", () => {
  // The empty state replaces the grid and its sentinel; the cards coming back
  // bring new nodes, which an observer set up once at mount never saw.
  it("still loads more when the cards come back", () => {
    const onLoadMore = vi.fn();
    const { rerender } = render(grid(some, onLoadMore));
    rerender(grid(none, onLoadMore));
    rerender(grid(some, onLoadMore));
    reachBottom();
    expect(onLoadMore).toHaveBeenCalledTimes(1);
  });
});
