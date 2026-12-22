import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { CARD_DEFAULT, clampCardSize, partsPanelOf } from "./format";
import { EVERY_CHANNEL, normalizeIds, pruneIds, type ChannelPick } from "./channelPick";
import {
  DEFAULT_STARRED, normalizeStarred, normalizeViewFilters, normalizeViews,
} from "./filters";
import TopNav, { type Tab } from "./components/TopNav";
import SubscriptionsView, { type SeriesActions, type SeriesTally } from "./components/SubscriptionsView";
import DownloadsView from "./components/DownloadsView";
import SettingsView, { openSettingsSection } from "./components/SettingsView";
import AddChannelDialog from "./components/AddChannelDialog";
import { ToastProvider, useToast } from "./components/Toast";
import { api, errText } from "./api";
import {
  useAppUpdate, useLibraryCleared, useOpenAbout, usePollEvents, useSyncFinished, useToolsStatus,
  useTransferFinished,
} from "./events";
import { toolsReadyMessage } from "./components/settings/tools";
import { useAppVersion } from "./appVersion";
import type {
  Channel, PartsPanel, QuickFilter, RecSort, SavedView, Settings, SortOrder, ToolKind, ToolState,
  ToolStatus, Video, ViewState,
} from "./types";
import "./App.css";

export default function App() {
  return (
    <ToastProvider>
      <Shell />
    </ToastProvider>
  );
}

// The one place a `ViewState` object literal is built, so hydration's seed
// and the writer's comparison always produce identically-ordered JSON
// regardless of the field order `config.rs`'s `ViewState` happens to
// serialise in -- `JSON.stringify` order follows a JS object's own key
// insertion order, and that order now comes from this literal, not from
// whatever order the IPC payload's keys arrived in.
function buildViewState(v: {
  channelPick: ChannelPick; search: string; hideWatched: boolean;
  downloadedOnly: boolean; showHidden: boolean; grouped: boolean;
  inProgress: boolean; autoDownloading: boolean; watchLater: boolean; sort: SortOrder;
  subsFolded: boolean;
  recsFolded: boolean; recsSort: RecSort;
  starred: QuickFilter[]; minLength: number; minParts: number; savedViews: SavedView[];
}): ViewState {
  return {
    channel_ids: v.channelPick.ids, search: v.search,
    hide_watched: v.hideWatched, downloaded_only: v.downloadedOnly, show_hidden: v.showHidden,
    grouped: v.grouped, in_progress: v.inProgress, auto_downloading: v.autoDownloading,
    watch_later: v.watchLater, sort: v.sort, subs_folded: v.subsFolded, recs_folded: v.recsFolded, recs_sort: v.recsSort,
    starred_filters: v.starred,
    min_length: v.minLength, min_parts: v.minParts, channels_except: v.channelPick.except,
    saved_views: v.savedViews,
  };
}

/** A channel pick in its one shape: ids sorted, and nothing left out read as
 *  every channel rather than as an exclusion of nothing. */
function normalizePick(pick: ChannelPick): ChannelPick {
  const ids = normalizeIds(pick.ids);
  return ids.length === 0 ? EVERY_CHANNEL : { ids, except: pick.except };
}

function Shell() {
  const toast = useToast();

  const [tab, setTab] = useState<Tab>("subscriptions");
  const [channels, setChannels] = useState<Channel[]>([]);
  // The channels the feed shows -- or, unticked from all of them, leaves out;
  // empty is every channel. Always held normalised (sorted, no duplicates), so
  // the same pick is the same JSON to the view writer below and the same list
  // to SubscriptionsView's scroll memory, however it was ticked.
  const [channelPick, setChannelPick] = useState<ChannelPick>(EVERY_CHANNEL);
  const pickChannels = useCallback((pick: ChannelPick) => setChannelPick(normalizePick(pick)), []);
  const [search, setSearch] = useState("");
  const [hideWatched, setHideWatched] = useState(false);
  const [downloadedOnly, setDownloadedOnly] = useState(false);
  const [showHidden, setShowHidden] = useState(false);
  // Collapse each channel's multi-part uploads behind one card. On by default,
  // matching the backend's ViewState default: a view that never gets read back
  // (a first run, or a failed get_settings) then shows the same grouped feed a
  // saved one would, and the hydration guard below is seeded from this same
  // value, so the default is not mistaken for a change and written back.
  const [grouped, setGrouped] = useState(true);
  // The Length filter: cards at least this long (seconds), and while grouped
  // of at least this many parts -- 2 is what "Only groups" was. The parts
  // count is a filter over groups, so it lives and dies with the Grouped chip.
  const [minLength, setMinLength] = useState(0);
  const [minParts, setMinParts] = useState(0);
  // Only the series you have started and not finished. A filter over groups
  // too, so it goes wherever the parts count goes.
  const [inProgress, setInProgress] = useState(false);
  // Only the series set to auto-download -- the one place they can all be
  // seen at once. Another filter over groups, gone with the other two.
  const [autoDownloading, setAutoDownloading] = useState(false);
  // Only what is saved to watch later. Not over groups alone: it stays when
  // grouping goes.
  const [watchLater, setWatchLater] = useState(false);
  const [cardSize, setCardSize] = useState(CARD_DEFAULT);
  // Settings → Interface → Show stats. Read with the rest at startup, then
  // followed through every save Settings lands -- never by reading the file
  // again on each visit to the tab.
  const [showStats, setShowStats] = useState(false);
  // Settings → Interface → Parts panel, read and followed the same way.
  const [partsPanel, setPartsPanel] = useState<PartsPanel>("visible");
  // Settings → Interface → Delete the file when marked watched, the same way
  // again: both tabs that can mark a video watched act on it.
  const [deleteWhenWatched, setDeleteWhenWatched] = useState(false);
  const [sort, setSort] = useState<SortOrder>("newest");
  // The video whose series the grid is pinned to, or null for the normal feed.
  const [siblingOf, setSiblingOf] = useState<Video | null>(null);
  // The open series' name, known at the moment it is opened: a group card
  // carries the shared stem, a right-click on a lone card has only its title.
  const [seriesName, setSeriesName] = useState("");
  // What the series turned out to hold. Only the view can count it, so it is
  // reported back up once each page settles.
  const [tally, setTally] = useState<SeriesTally | null>(null);
  // What the series bar can do with the series: its card menu's actions, which only
  // the view can run, reported up whenever what they show changes.
  const [seriesActions, setSeriesActions] = useState<SeriesActions | null>(null);
  const [polling, setPolling] = useState(false);
  const [addOpen, setAddOpen] = useState(false);
  // The Add dialog's subscription list, folded away. Not a filter, but
  // remembered with them: it is how this machine's user left the dialog.
  const [subsFolded, setSubsFolded] = useState(false);
  const [recsFolded, setRecsFolded] = useState(false);
  const [recsSort, setRecsSort] = useState<RecSort>("videos");
  // The filters starred into the top bar; the rest live in the All filters
  // sidebar alone. Always held in `QUICK_ORDER`, like the channel pick is held
  // sorted, so the same stars are the same JSON to the view writer.
  const [starred, setStarred] = useState<QuickFilter[]>(() => [...DEFAULT_STARRED]);
  // Named filter sets, kept with the view and per machine like it.
  const [savedViews, setSavedViews] = useState<SavedView[]>([]);
  // The Downloads tab's search. Not remembered: it is for finding a file now.
  const [downloadSearch, setDownloadSearch] = useState("");
  // Every bump forces the mounted views to refetch.
  const [reloadToken, setReloadToken] = useState(0);

  const reload = useCallback(() => setReloadToken((n) => n + 1), []);

  // "Most parts first", the parts count, "Continue watching" and
  // "Auto-downloading" only exist while the cards are groups, so ungrouping
  // has to take them back with it -- otherwise the nav
  // is left holding a value it no longer offers, and the next time Grouped
  // goes on the feed would come back filtered by a chip nobody just pressed.
  const setGroupedAndSort = useCallback((on: boolean) => {
    setGrouped(on);
    if (!on) {
      setSort((s) => (s === "parts" ? "newest" : s));
      setMinParts(0);
      setInProgress(false);
      setAutoDownloading(false);
    }
  }, []);

  // Opening a series and leaving it both touch three pieces of state, so they
  // are one call each rather than three the callers have to remember.
  const openSeries = useCallback((video: Video, stem?: string | null) => {
    setSiblingOf(video);
    setSeriesName(stem?.trim() || video.title);
    setTally(null);
  }, []);

  const closeSeries = useCallback(() => {
    setSiblingOf(null);
    setTally(null);
  }, []);

  // A card's "See all videos from …": that channel alone, with nothing left
  // narrowing it that would have to be noticed and cleared by hand -- a search,
  // an open series. The toggles, grouping and sort are how this feed is read,
  // not what it is about, so they stay as they are.
  const seeChannel = useCallback((channelId: string) => {
    pickChannels({ ids: [channelId], except: false });
    setSearch("");
    closeSeries();
  }, [pickChannels, closeSeries]);

  // Escape leaves a series. It is bound last on purpose: a dialog or the card
  // menu closes on Escape too, and whichever is on top should get it first --
  // both of those sit above the grid, so they are checked for in the DOM.
  useEffect(() => {
    if (!siblingOf) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      if (document.querySelector(".modal-backdrop, .context-menu")) return;
      closeSeries();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [siblingOf, closeSeries]);

  // Set once the channel list has actually been fetched -- not once it is
  // non-empty, since a user with no subscriptions at all must still have a
  // stale channel filter pruned below. A ref, not state: it only needs to be
  // readable by the time `channels` itself changes, which already re-renders.
  // On a failed fetch it is left false, so a restored channel filter stays
  // unpruned for the rest of the session rather than being cleared on a
  // transient error; the next successful load heals it.
  const channelsFetched = useRef(false);

  const loadChannels = useCallback(async () => {
    try {
      const list = await api.listChannels();
      channelsFetched.current = true;
      setChannels(list);
    } catch (err) {
      toast.error(errText(err));
    }
  }, [toast]);

  useEffect(() => { void loadChannels(); }, [loadChannels]);

  // The channels a card can narrow the feed to. `channels` holds only
  // subscriptions, and the prune below drops any other id from the pick at
  // once, so an ad-hoc uploader's card is not offered it. A set kept with the
  // list, so the feed's menu is rebuilt only when the list changes.
  const pickableChannels = useMemo(() => new Set(channels.map((c) => c.id)), [channels]);

  // An import rewrites channels and videos underneath every view, so the shell
  // refetches exactly as it does after a poll. Deliberately its own event
  // rather than `poll://finished`, which would also fire the "N new videos"
  // toast and the tray badge for videos that are not new to you at all --
  // and the toast for this belongs to the dialog that asked for the import.
  useTransferFinished(() => {
    void loadChannels();
    reload();
  });

  // Another computer's changes landed here: the same refetch, for the same
  // reason as an import, and likewise never `poll://finished` -- a synced
  // video is one you already know about, so it earns no toast and no badge.
  useSyncFinished(() => {
    void loadChannels();
    reload();
  });

  // Auto-clear deleted videos YouTube no longer has: the counts and the feed
  // both shrink.
  useLibraryCleared(() => {
    void loadChannels();
    reload();
  });

  // Sync pulls only when asked, so a hidden, idle machine sends nothing: the
  // moments someone is looking are what ask. Errors are swallowed -- this is a
  // nudge nobody pressed, and sync's own status line reports what went wrong.
  // Redundant nudges are free, since the backend sends at most one a minute.
  // Through `Promise.resolve()` so a missing bridge (`vite dev`) cannot throw
  // synchronously out of an event handler either.
  const nudgeSync = useCallback(() => {
    Promise.resolve().then(() => api.syncNudge()).catch(() => {});
  }, []);
  useEffect(() => {
    window.addEventListener("focus", nudgeSync);
    return () => window.removeEventListener("focus", nudgeSync);
  }, [nudgeSync]);

  // First-run provisioning is silent by design -- no dialog, no banner -- so
  // the one thing said about it is a toast the moment a tool finishes
  // installing. Heard here rather than in SettingsView, which is unmounted
  // whenever another tab is showing, and the install runs regardless.
  const toolStates = useRef(new Map<ToolKind, ToolState>());
  // Provisioning starts before the webview has loaded, so the "installing"
  // event can go out before this listener exists; seeding from the command
  // means a tool that was already installing still gets its toast.
  //
  // Events heard before that answer lands are held and replayed on top of it,
  // in order. Applying them first and the seed after lost the toast outright:
  // a "ready" event met an empty map (no transition), and a seed that had been
  // read while the tool was still installing then arrived too late to count.
  // Replayed, the same pair reads installing -> ready, which is what happened.
  // An ordinary launch seeds "ready" and hears nothing, so it stays quiet.
  const toolsSeeded = useRef(false);
  const heldToolEvents = useRef<ToolStatus[][]>([]);
  const applyToolStatus = useCallback((list: ToolStatus[]) => {
    const message = toolsReadyMessage(toolStates.current, list);
    toolStates.current = new Map(list.map((t) => [t.kind, t.state]));
    if (message) toast.success(message);
  }, [toast]);
  useEffect(() => {
    const settle = (seed: ToolStatus[]) => {
      if (toolsSeeded.current) return;
      toolsSeeded.current = true;
      toolStates.current = new Map(seed.map((t) => [t.kind, t.state]));
      const held = heldToolEvents.current;
      heldToolEvents.current = [];
      for (const list of held) applyToolStatus(list);
    };
    Promise.resolve()
      .then(() => api.toolsStatus())
      .then(settle)
      // No seed to be had: the held events still happened, so play them on an
      // empty map rather than dropping them.
      .catch(() => settle([]));
  }, [applyToolStatus]);
  useToolsStatus((list) => {
    if (toolsSeeded.current) applyToolStatus(list);
    else heldToolEvents.current.push(list);
  });

  // Notify only: MyTube never installs itself, because the way to update
  // depends on how it was installed (deb, rpm, AppImage, NSIS, dmg). So every
  // place that says a release is out -- the nav's chip, the toast, the tray's
  // menu item -- leads to Settings › About, which sets the installed version
  // beside the available one and holds the way to its release page.
  //
  // An open series is left on the way, as any change of tab leaves one: a tab
  // always opens at its top, and the toast and the tray can both arrive while
  // a series is open.
  const openAbout = useCallback(() => {
    openSettingsSection("about");
    closeSeries();
    setTab("settings");
  }, [closeSeries]);

  useAppUpdate((u) => {
    toast.info(`MyTube ${u.version} is available.`, { label: "View", onClick: openAbout });
  });

  // The tray's item, once it has brought the window forward.
  useOpenAbout(openAbout);

  // The toast is once per release; the chip beside Settings is the standing
  // reminder, the in-window twin of the tray's menu item.
  const [version] = useAppVersion();

  // A poll can also start on its own (startup and the interval timer), so the
  // spinner and the refetch are driven by events rather than by the button.
  usePollEvents({
    onStarted: () => setPolling(true),
    onFinished: (summary) => {
      setPolling(false);
      void loadChannels();
      reload();
      // A poll is a moment the library may have moved on elsewhere too -- but
      // only worth a pull while someone can see the result. An interval poll
      // behind a hidden window stays as quiet as the machine it runs on.
      if (document.visibilityState === "visible") nudgeSync();
      if (summary.newVideos > 0) {
        toast.success(
          `${summary.newVideos} new video${summary.newVideos === 1 ? "" : "s"}` +
          ` from ${summary.channelsPolled} channel${summary.channelsPolled === 1 ? "" : "s"}.`,
        );
      }
      if (summary.errors.length > 0) {
        toast.error(`Poll problems: ${summary.errors.slice(0, 3).join("; ")}`);
      }
    },
  });

  // Stable, since the Add dialog recounts its list whenever this changes.
  const onAddChanged = useCallback(() => {
    void loadChannels();
    reload();
  }, [loadChannels, reload]);

  const refresh = useCallback(async () => {
    if (polling) return;
    setPolling(true);
    try {
      const summary = await api.pollAll();
      // Belt and braces: if the backend emitted no event, still settle the UI.
      setPolling(false);
      void loadChannels();
      reload();
      if (summary.newVideos === 0 && summary.errors.length === 0) {
        toast.info("No new videos.");
      }
    } catch (err) {
      setPolling(false);
      toast.error(errText(err));
    }
  }, [polling, loadChannels, reload, toast]);

  // A picked channel that no longer exists narrows the feed to nothing, so it
  // leaves the pick; the others stay. Gated on the list having actually been
  // fetched: hydration can restore `channelIds` from settings.json before
  // `listChannels` resolves, and until then `channels` is its unfetched `[]`
  // default -- indistinguishable from "you have no channels" -- so pruning
  // against it would silently discard a channel filter that the list, once it
  // arrives, would have kept. `pruneIds` hands back the same array when nothing
  // went, so a channel refresh is not a new filter.
  useEffect(() => {
    if (!channelsFetched.current) return;
    const kept = pruneIds(channelPick.ids, channels);
    if (kept !== channelPick.ids) setChannelPick(normalizePick({ ids: kept, except: channelPick.except }));
  }, [channels, channelPick]);

  // A saved view sets every filter at once -- and the search too, if it was
  // saved with one; otherwise the box keeps what is in it.
  const applyView = useCallback((view: SavedView) => {
    const f = normalizeViewFilters(view.filters);
    setHideWatched(f.hide_watched);
    setDownloadedOnly(f.downloaded_only);
    setShowHidden(f.show_hidden);
    setGrouped(f.grouped);
    setInProgress(f.in_progress);
    setAutoDownloading(f.auto_downloading);
    setWatchLater(f.watch_later);
    setMinLength(f.min_length);
    setMinParts(f.min_parts);
    setSort(f.sort);
    setChannelPick(normalizePick({ ids: f.channel_ids, except: f.channels_except }));
    if (view.search !== null) setSearch(view.search);
  }, []);

  // A download's link into its series: the series opens on Subscriptions, led
  // by that download, where its new parts can be fetched or set to arrive.
  const openFromDownloads = useCallback((video: Video, stem: string | null) => {
    openSeries(video, stem);
    setTab("subscriptions");
  }, [openSeries]);

  // Card size and the feed's filters both live in settings.json, so both are
  // read up front and rendering waits for them -- see the early return below.
  const [hydrated, setHydrated] = useState(false);
  // The view last known to be on disk, so hydration flipping this effect's own
  // dependency does not read as a change and write the defaults back over it.
  const persistedView = useRef("");

  useEffect(() => {
    api.getSettings()
      .then((s) => {
        setCardSize(clampCardSize(s.card_size ?? CARD_DEFAULT));
        // `=== true`: a backend older than the switch sends no key at all.
        setShowStats(s.show_stats === true);
        setPartsPanel(partsPanelOf(s));
        setDeleteWhenWatched(s.delete_when_watched === true);
        const v = s.view;
        const restored = normalizePick({ ids: v.channel_ids, except: v.channels_except === true });
        setChannelPick(restored);
        setSearch(v.search);
        setHideWatched(v.hide_watched);
        setDownloadedOnly(v.downloaded_only);
        setShowHidden(v.show_hidden);
        setGrouped(v.grouped);
        // `?? 0`, like the `=== true`s here: a view saved before Length has no key.
        const lengths = normalizeViewFilters({ ...v, min_length: v.min_length ?? 0, min_parts: v.min_parts ?? 0 });
        setMinLength(lengths.min_length);
        setMinParts(lengths.min_parts);
        setInProgress(v.in_progress);
        // `=== true`, like `subs_folded`: a view saved before the chip has no key.
        const autoDl = v.auto_downloading === true;
        setAutoDownloading(autoDl);
        const later = v.watch_later === true;
        setWatchLater(later);
        setSort(v.sort);
        // `=== true`: a view saved by an older build has no key at all.
        const folded = v.subs_folded === true;
        setSubsFolded(folded);
        const recsFold = v.recs_folded === true;
        setRecsFolded(recsFold);
        const recsOrder: RecSort = v.recs_sort === "popular" ? "popular" : "videos";
        setRecsSort(recsOrder);
        // A view with no stars at all (saved before they existed) reads as the
        // default set, which the backend fills in the same way.
        const stars = normalizeStarred(v.starred_filters);
        setStarred(stars);
        const views = normalizeViews(v.saved_views);
        setSavedViews(views);
        persistedView.current = JSON.stringify(buildViewState({
          channelPick: restored, search: v.search, hideWatched: v.hide_watched,
          downloadedOnly: v.downloaded_only, showHidden: v.show_hidden, grouped: v.grouped,
          inProgress: v.in_progress, autoDownloading: autoDl, watchLater: later, sort: v.sort,
          subsFolded: folded,
          recsFolded: recsFold, recsSort: recsOrder,
          starred: stars, minLength: lengths.min_length, minParts: lengths.min_parts,
          savedViews: views,
        }));
      })
      .catch(() => {
        // get_settings failed -- or threw on a malformed `s.view` dereferenced
        // just above -- so none of the setters above ran and every filter is
        // still at its useState default. Seed the guard from that same
        // default state, not from "", so the writer effect below sees
        // nothing has changed and does not write the defaults over a view it
        // never actually managed to read.
        persistedView.current = JSON.stringify(buildViewState({
          channelPick, search, hideWatched, downloadedOnly, showHidden, grouped, inProgress,
          autoDownloading, watchLater, sort, subsFolded, recsFolded, recsSort, starred, minLength,
          minParts, savedViews,
        }));
      })
      .finally(() => setHydrated(true));
  }, []);

  // Settings is unmounted whenever another tab is up, so what it saved is
  // handed over as it lands; the feed shows or drops its stats, and its series
  // cards wear their parts panel, the moment the tab is back. Stable, so the
  // doc's verbs keep their identity.
  const onSettingsSaved = useCallback((s: Settings) => {
    setShowStats(s.show_stats === true);
    setPartsPanel(partsPanelOf(s));
    setDeleteWhenWatched(s.delete_when_watched === true);
  }, []);

  // The feed's scroll container, handed to SubscriptionsView so leaving a series
  // -- or riding out a poll's refetch -- can put the grid back where it was.
  const contentRef = useRef<HTMLElement | null>(null);

  const sizeTimer = useRef<number | undefined>(undefined);
  const saveCardSize = useCallback((px: number) => {
    setCardSize(px);
    window.clearTimeout(sizeTimer.current);
    // Zooming fires many wheel events; only the resting value is worth writing.
    sizeTimer.current = window.setTimeout(() => {
      api.getSettings()
        .then((s) => api.saveSettings({ ...s, card_size: px }))
        .catch(() => {});
    }, 400);
  }, []);

  // Debounced like saveCardSize, but there is no explicit call site for a
  // filter change -- every setter above is reachable straight from TopNav --
  // so this watches every value instead of wrapping each setter.
  useEffect(() => {
    if (!hydrated) return;
    const view = buildViewState({
      channelPick, search, hideWatched, downloadedOnly, showHidden, grouped, inProgress,
      autoDownloading, watchLater, sort, subsFolded, recsFolded, recsSort, starred, minLength,
      minParts, savedViews,
    });
    const serialised = JSON.stringify(view);
    if (serialised === persistedView.current) return;
    const t = window.setTimeout(() => {
      api.saveViewState(view)
        .then(() => { persistedView.current = serialised; })
        .catch(() => {});
    }, 400);
    return () => window.clearTimeout(t);
  }, [hydrated, channelPick, search, hideWatched, downloadedOnly, showHidden, grouped, inProgress,
      autoDownloading, watchLater, sort, subsFolded, recsFolded, recsSort, starred, minLength, minParts,
      savedViews]);

  // SubscriptionsView and TopNav both seed themselves from props at mount, so
  // rendering before the saved view lands would spend a query on the
  // unfiltered feed and leave the search box briefly out of sync with it.
  if (!hydrated) return <div className="app" />;

  return (
    <div className="app">
      <TopNav
        tab={tab}
        onTab={setTab}
        channels={channels}
        channelPick={channelPick}
        onChannelPick={pickChannels}
        search={search}
        onSearch={setSearch}
        hideWatched={hideWatched}
        onHideWatched={setHideWatched}
        downloadedOnly={downloadedOnly}
        onDownloadedOnly={setDownloadedOnly}
        watchLater={watchLater}
        onWatchLater={setWatchLater}
        showHidden={showHidden}
        onShowHidden={setShowHidden}
        grouped={grouped}
        onGrouped={setGroupedAndSort}
        minLength={minLength}
        onMinLength={setMinLength}
        minParts={minParts}
        onMinParts={setMinParts}
        inProgress={inProgress}
        onInProgress={setInProgress}
        autoDownloading={autoDownloading}
        onAutoDownloading={setAutoDownloading}
        sort={sort}
        onSort={setSort}
        starred={starred}
        onStarred={setStarred}
        savedViews={savedViews}
        onSavedViews={setSavedViews}
        onApplyView={applyView}
        downloadSearch={downloadSearch}
        onDownloadSearch={setDownloadSearch}
        series={siblingOf
          ? { name: seriesName, parts: 0, runtime: "", unknown: 0, channel: siblingOf.channel_title, ...tally }
          : null}
        seriesActions={seriesActions}
        onExitSeries={closeSeries}
        polling={polling}
        onRefresh={() => void refresh()}
        onAdd={() => setAddOpen(true)}
        update={version?.update ?? null}
        onOpenAbout={openAbout}
      />

      <main className="content" ref={contentRef}>
        {tab === "subscriptions" && (
          <SubscriptionsView
            channelIds={channelPick.ids}
            channelsExcept={channelPick.except}
            search={search}
            hideWatched={hideWatched}
            downloadedOnly={downloadedOnly}
            showHidden={showHidden}
            grouped={grouped}
            minLength={minLength}
            minParts={minParts}
            inProgress={inProgress}
            autoDownloading={autoDownloading}
            watchLater={watchLater}
            cardSize={cardSize}
            onCardSize={saveCardSize}
            scrollRef={contentRef}
            sort={sort}
            siblingOf={siblingOf}
            onFindSiblings={openSeries}
            onSeriesTally={setTally}
            seriesName={seriesName}
            onSeriesActions={setSeriesActions}
            reloadToken={reloadToken}
            channelCount={channels.length}
            onAdd={() => setAddOpen(true)}
            pickableChannels={pickableChannels}
            onSeeChannel={seeChannel}
            showStats={showStats}
            partsPanel={partsPanel}
            deleteWhenWatched={deleteWhenWatched}
          />
        )}
        {tab === "downloads" && (
          <DownloadsView
            reloadToken={reloadToken}
            cardSize={cardSize}
            scrollRef={contentRef}
            search={downloadSearch}
            onOpenSeries={openFromDownloads}
            deleteWhenWatched={deleteWhenWatched}
          />
        )}
        {tab === "settings" && <SettingsView onSaved={onSettingsSaved} />}
      </main>

      <AddChannelDialog
        open={addOpen}
        onClose={() => setAddOpen(false)}
        channels={channels}
        onChanged={onAddChanged}
        subsFolded={subsFolded}
        onSubsFolded={setSubsFolded}
        recsFolded={recsFolded}
        onRecsFolded={setRecsFolded}
        recsSort={recsSort}
        onRecsSort={setRecsSort}
      />
    </div>
  );
}
