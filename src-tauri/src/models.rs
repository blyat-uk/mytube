use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Channel {
    pub id: String,
    pub title: String,
    pub handle: Option<String>,
    pub url: String,
    pub thumb_path: Option<String>,
    pub subscribed: bool,
    /// Whether you have joined this channel's membership. Only
    /// `Db::set_channel_member` moves it: an upsert carries no such intent,
    /// and a membership, unlike a subscription, can end.
    pub member: bool,
    pub added_at: i64,
    pub last_polled_at: Option<i64>,
    /// YouTube has terminated this channel's account, so it is no longer
    /// polled. Only `Db::set_channel_terminated` sets it; any upsert clears it.
    #[serde(default)]
    pub terminated: bool,
    /// New uploads from this channel are queued for download after each poll
    /// (`channels.auto_download_since IS NOT NULL`). Like `member`, only
    /// `Db::set_channel_auto_download` moves it: an upsert never touches it,
    /// and an archive import neither writes it nor clears it.
    #[serde(default)]
    pub auto_download: bool,
}

/// What a channel listing says about the channel itself, beside its entries
/// (see `ytdlp::parse_listing`). Each part is absent when the listing did not
/// carry it, and an absent part never clears what is stored -- see
/// `Db::set_channel_meta`. Never crosses the IPC boundary.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelMeta {
    /// The `avatar_uncropped` thumbnail, as yt-dlp lists it (`…=s0`, full
    /// size). `avatar::sized_url` turns it into the small picture actually
    /// fetched.
    pub avatar_url: Option<String>,
    /// `channel_follower_count`: YouTube's rounded subscriber count (83500).
    pub follower_count: Option<i64>,
    /// `uploader_id` when it is an `@handle`; a channel without one lists its
    /// `UC…` id there, which is no handle at all.
    pub handle: Option<String>,
}

/// One subscription's numbers for the Add dialog's channel panel, from
/// `Db::subscription_stats`. A dialog payload, so camelCase. Every count is
/// over the channel's `ready` rows only -- what its feed can show.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChannelStats {
    pub channel_id: String,
    pub videos: i64,
    pub downloaded: i64,
    pub watched: i64,
    pub hidden: i64,
    /// Every ready row's `duration_secs` added up, an unknown one as 0.
    pub runtime_secs: i64,
    /// The newest `published_at` among them; `None` with no ready rows.
    pub latest_upload: Option<i64>,
    pub follower_count: Option<i64>,
}

/// Which videos the stats above the feed count: the channel pick and the
/// search box, and nothing else. There is deliberately no Show toggle here --
/// the numbers describe the library the pick narrows to, not the slice of it
/// the grid happens to be wearing, so hiding watched videos must not make the
/// watched count drop to zero. A payload carrying the toggles anyway is read
/// without them. A dialog-style payload, so camelCase.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsFilter {
    /// The channels to count, any of them; empty is every channel.
    #[serde(default)]
    pub channel_ids: Vec<String>,
    /// `channel_ids` are the channels to leave out rather than the ones to
    /// count, as on [`VideoFilter`].
    #[serde(default)]
    pub channels_except: bool,
    pub search: Option<String>,
}

/// The stats above the feed, from `Db::feed_stats`, over `ready` rows only --
/// what the feed can show. camelCase like every payload the frontend reads.
///
/// `to_watch`, `watched` and `hidden` split the videos three ways with no
/// overlap, so they always add up to `videos`; `downloaded` cuts across them,
/// since a file on disk says nothing about whether it was watched.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedStats {
    pub videos: i64,
    /// Cards of two or more parts the grouped feed would show for the same
    /// pick, each sized by its whole group -- the grouped feed's own rule.
    pub series: i64,
    /// Neither watched nor hidden, downloaded or not.
    pub to_watch: i64,
    /// Watched and not hidden: a hidden video counts as hidden whatever else
    /// it is, so no video is in two of the three.
    pub watched: i64,
    /// `download_state = 'done'`, watched, hidden or neither.
    pub downloaded: i64,
    pub hidden: i64,
    /// Every duration added up, an unresolved one as 0.
    pub runtime_secs: i64,
    /// Some video's duration is unknown (NULL, or 0 from a listing that had
    /// none), so `runtime_secs` understates the total.
    pub runtime_unknown: bool,
    /// Published in the seven days before the request.
    pub new_this_week: i64,
    /// The local date the stats were counted on (`"2026-10-19"`): where the
    /// waveform's right edge stands, on the same clock that dated `days`.
    pub today: String,
    /// One per local calendar day that had an upload, oldest first. Sparse:
    /// the waveform decides from these how long a bar is (a day, a week, a
    /// month or more), which stretches of nothing to draw as quiet bars and
    /// which to cut out -- choices that need the drawn width, which only the
    /// page knows. A video with no `published_at` is in the totals and on no
    /// day.
    pub days: Vec<StatsDay>,
}

/// One day of [`FeedStats::days`], in four segments that never overlap and
/// add up to the day's videos -- drawn outwards from the waveform's axis in
/// this order.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StatsDay {
    /// `"2024-03-14"`, local time.
    pub day: String,
    /// Watched, not hidden.
    pub watched: i64,
    /// On disk and not watched, not hidden: the ones waiting to be played.
    pub downloaded: i64,
    /// Neither watched nor on disk, not hidden.
    pub unwatched: i64,
    /// Hidden, whatever else is true of it.
    pub hidden: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VideoStatus {
    Pending,
    Ready,
    Upcoming,
    Live,
}

impl VideoStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            VideoStatus::Pending => "pending",
            VideoStatus::Ready => "ready",
            VideoStatus::Upcoming => "upcoming",
            VideoStatus::Live => "live",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "ready" => VideoStatus::Ready,
            "upcoming" => VideoStatus::Upcoming,
            "live" => VideoStatus::Live,
            _ => VideoStatus::Pending,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DownloadState {
    None,
    Queued,
    Downloading,
    Done,
    Failed,
}

impl DownloadState {
    pub fn as_str(self) -> &'static str {
        match self {
            DownloadState::None => "none",
            DownloadState::Queued => "queued",
            DownloadState::Downloading => "downloading",
            DownloadState::Done => "done",
            DownloadState::Failed => "failed",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "queued" => DownloadState::Queued,
            "downloading" => DownloadState::Downloading,
            "done" => DownloadState::Done,
            "failed" => DownloadState::Failed,
            _ => DownloadState::None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Video {
    pub id: String,
    pub channel_id: String,
    pub channel_title: String,
    pub title: String,
    pub description: Option<String>,
    pub thumb_url: Option<String>,
    pub thumb_path: Option<String>,
    /// True upload date, for display. NULL when unknown (backfilled rows).
    pub published_at: Option<i64>,
    /// Feed ordering key. See the spec's ordering table.
    pub sort_at: Option<i64>,
    pub feed_rank: i64,
    pub added_manually: bool,
    pub duration_secs: Option<i64>,
    pub view_count: Option<i64>,
    pub status: VideoStatus,
    pub hidden: bool,
    pub watched: bool,
    pub watched_at: Option<i64>,
    pub download_state: DownloadState,
    pub download_error: Option<String>,
    pub file_path: Option<String>,
    /// When this row last moved through the download pipeline: the moment it
    /// was queued, then overwritten with the moment the file finished. NULL
    /// once nothing is downloaded. Ordering key for the Downloads tab, which
    /// is browsed by when you fetched a video rather than by when it aired.
    pub downloaded_at: Option<i64>,
    pub first_seen_at: i64,
    /// Key shared with every video marked its sibling by hand. `None` -- all
    /// but a handful of rows -- leaves the title matcher to work alone. The
    /// frontend reads it to know whether "Unlink from siblings" applies.
    pub sibling_group: Option<String>,
    /// Hidden with its whole series: a part that joins this video's card later
    /// arrives hidden and marked too. Implies nothing about `hidden` on its
    /// own -- un-hiding one part keeps the mark. See the v11 migration step.
    pub series_hidden: bool,
    /// The user unlinked it from a card (v14): its description's links count
    /// for nothing either way, and no title puts it back. Only a hand mark
    /// places it. See `siblings::Atoms`.
    #[serde(default)]
    pub part_links_refused: bool,
    /// Its series is set to auto-download (v15): a part that joins this
    /// video's card later is queued the poll it arrives. Read from
    /// `series_auto_download_since`; machine-local, so no archive or sync
    /// snapshot carries it. See `Db::set_series_auto_download`.
    #[serde(default)]
    pub series_auto_download: bool,
    /// Saved to watch later (v21). Watching it clears the mark for good; see
    /// `WATCH_LATER_TRIGGERS`. Synced and exported like `series_hidden`.
    #[serde(default)]
    pub watch_later: bool,
    /// Computed, never stored: a description link of its own put it on its
    /// card, so "Unlink from siblings" applies though nothing was marked by
    /// hand. Filled by the feed's readers (`list_videos`,
    /// `list_video_groups`); false everywhere else.
    #[serde(default)]
    pub part_linked: bool,
}

/// A row to insert. Separate from `Video` because inserts have no joined
/// channel title and no user-owned state (watched / download).
#[derive(Debug, Clone, PartialEq)]
pub struct NewVideo {
    pub id: String,
    pub channel_id: String,
    pub title: String,
    pub description: Option<String>,
    pub thumb_url: Option<String>,
    pub published_at: Option<i64>,
    pub sort_at: Option<i64>,
    pub feed_rank: i64,
    pub added_manually: bool,
    pub duration_secs: Option<i64>,
    pub view_count: Option<i64>,
    pub status: VideoStatus,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SortOrder {
    Newest,
    Oldest,
    Channel,
    /// Most recently downloaded first. Only the Downloads tab asks for this;
    /// it is deliberately absent from the Subscriptions sort picker, where
    /// most rows have no `downloaded_at` at all.
    Downloaded,
    /// Longest first. Ungrouped that is simply the video's own runtime, which
    /// SQL can order on; grouped, a card is ranked by its parts added up, since
    /// the card stands for the whole series. A `NULL` duration counts as
    /// nothing, so an unresolved row cannot outrank a real one.
    Length,
    /// Longest series first: the grouped feed's cards ranked by how many parts
    /// they hold. There is no column to sort on -- a group's size is only known
    /// once the walk in [`crate::db::Db::list_video_groups`] has built it -- so
    /// in SQL this is simply `Newest`, and the ranking is applied to the
    /// finished groups. Ungrouped it therefore *is* `Newest`, which is why the
    /// picker only offers it while Group siblings is on.
    Parts,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoFilter {
    /// The channels to show, any of them; empty is every channel.
    #[serde(default)]
    pub channel_ids: Vec<String>,
    /// `channel_ids` are the channels to leave out: every channel but these.
    /// That is what unticking a channel or two from all of them makes, and why
    /// it is not simply the rest listed -- a channel subscribed to later is in.
    #[serde(default)]
    pub channels_except: bool,
    pub hide_watched: bool,
    pub downloaded_only: bool,
    pub show_hidden: bool,
    /// Grouped feed only: keep cards of at least this many parts; 0 is any. A
    /// card's size is its whole group, not the parts that survived the other
    /// filters, so a series with one unwatched part left still counts. 2 is
    /// what "Only groups" was. `list_videos` ignores it -- ungrouped, every
    /// card is one.
    #[serde(default)]
    pub min_parts: u32,
    /// Keep cards at least this long, in seconds; 0 is any. A grouped card is
    /// as long as all its parts added up -- the whole group, as for
    /// `min_parts`, and the same sum "Longest first" ranks by -- and a lone
    /// video as its own length. A duration not known yet counts as 0.
    #[serde(default)]
    pub min_length: u32,
    /// Grouped feed only: keep just the series you are midway through -- at
    /// least one part watched and at least one not, counted over the whole
    /// group like `min_parts`. `list_videos` ignores it, for the same reason.
    #[serde(default)]
    pub in_progress: bool,
    /// Grouped feed only: keep just the cards whose series is set to
    /// auto-download -- any part carrying the mark, counted over the whole
    /// group like `min_parts`. A lone card still carrying one counts too, so
    /// no mark can go on downloading out of sight. `list_videos` ignores it.
    #[serde(default)]
    pub auto_downloading: bool,
    /// Keep just what is saved to watch later. Ungrouped, the marked videos;
    /// grouped, every card with a marked part, counted over the whole group
    /// like `min_parts`, so a series' other parts still ride along.
    #[serde(default)]
    pub watch_later: bool,
    pub search: Option<String>,
    /// Id of the video whose siblings to show. When set it replaces every other
    /// filter above: the point of the view is the whole series, so a watched,
    /// hidden or undownloaded part still belongs in it.
    pub sibling_of: Option<String>,
    pub sort: SortOrder,
    pub limit: i64,
    pub offset: i64,
}

impl Default for VideoFilter {
    fn default() -> Self {
        Self {
            channel_ids: Vec::new(),
            channels_except: false,
            hide_watched: false,
            downloaded_only: false,
            show_hidden: false,
            min_parts: 0,
            min_length: 0,
            in_progress: false,
            auto_downloading: false,
            watch_later: false,
            search: None,
            sibling_of: None,
            sort: SortOrder::Newest,
            limit: 100,
            offset: 0,
        }
    }
}

/// The series a download belongs to, for the Downloads tab's link into it:
/// the card that "Find siblings" on this video opens, counted the way the
/// series view counts it (ready parts only). Only videos on a card of two or
/// more come back. camelCase like every other dialog-style payload.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSeries {
    pub video_id: String,
    /// The series' name, as the card would wear it; None when the parts share
    /// nothing showable.
    pub stem: Option<String>,
    /// Which part this is, counted in the order Download N parts takes them
    /// (by upload date), from 1.
    pub position: u32,
    pub parts: u32,
    /// Parts uploaded after the newest one you have downloaded or queued that
    /// are still not downloaded and not watched: what there is to follow up on.
    pub fresh: u32,
}

/// One card in the grouped feed: either a lone video, or a whole multi-part
/// upload collapsed behind a single entry.
///
/// Both field names are single words, so the camelCase/snake_case split the
/// rest of this IPC boundary lives with cannot bite here -- and the nested
/// `Video` keeps its own snake_case names either way.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VideoGroup {
    /// The parts, leader first. The leader is the row that earned the group its
    /// place in the feed -- the first part to survive the filters, in the
    /// requested sort order -- and is the anchor the series view opens on.
    pub videos: Vec<Video>,
    /// A name for the series: what the parts' titles share once their part
    /// markers are stripped. `None` for a lone video, and for a series whose
    /// titles share nothing showable.
    pub stem: Option<String>,
}

/// One `<entry>` from a channel RSS feed, after Shorts have been rejected.
#[derive(Debug, Clone, PartialEq)]
pub struct FeedEntry {
    pub video_id: String,
    pub title: String,
    pub description: Option<String>,
    pub thumb_url: Option<String>,
    pub published_at: i64,
    pub view_count: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Feed {
    pub channel_id: String,
    pub channel_title: String,
    pub entries: Vec<FeedEntry>,
    pub shorts_rejected: usize,
}

/// One of the `entries` of `yt-dlp --flat-playlist -J`'s document.
#[derive(Debug, Clone, PartialEq)]
pub struct FlatEntry {
    pub id: String,
    pub title: String,
    pub duration_secs: Option<i64>,
    pub live_status: Option<String>,
    pub view_count: Option<i64>,
    /// Approximate upload date, from `youtubetab:approximate_date`. Day-granular,
    /// which is enough to interleave backfilled videos into the feed by date.
    /// RSS later overwrites the recent window with exact timestamps.
    pub published_at: Option<i64>,
    /// yt-dlp's `availability`, which is `subscriber_only` for a members-only
    /// upload and absent for an ordinary one. The listing serves both to
    /// everyone, member or not, so this says what the video is — never what
    /// you may watch.
    pub availability: Option<String>,
}

/// What the Add box was handed.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AddKind {
    Channel,
    Video,
    Short,
    Playlist,
}

/// Result of the phase-1 `--simulate` probe: metadata plus the intended output path.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbeInfo {
    pub id: String,
    pub title: String,
    pub duration_secs: Option<i64>,
    pub published_at: Option<i64>,
    pub channel_title: String,
    pub channel_id: String,
    pub intended_path: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub video_id: String,
    pub percent: f64,
    pub speed: String,
    pub eta: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadStateEvent {
    pub video_id: String,
    pub state: DownloadState,
    pub file_path: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PollSummary {
    pub channels_polled: usize,
    pub new_videos: usize,
    pub shorts_rejected: usize,
    pub errors: Vec<String>,
}

/// One row of a Takeout CSV, for the pre-import checklist.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TakeoutRow {
    pub channel_id: String,
    pub title: String,
    pub already_subscribed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportProgress {
    pub done: usize,
    pub total: usize,
    pub current: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub added: usize,
    pub skipped: usize,
    pub failed: Vec<String>,
}

// ---- config transfer (export / import) ----

/// What an import does to rows the archive does not carry.
///
/// The choice is made in the import dialog rather than being a property of the
/// archive: the same file is both "sync my other machine" and "restore this
/// backup", and only the person importing knows which one this is.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ImportMode {
    /// Nothing local is lost. Missing rows are inserted whole; rows already
    /// here have only their user-owned state lifted -- never their title,
    /// dates, duration or status, because the local poll is the fresher
    /// source for those.
    Merge,
    /// The picked channels' library becomes exactly what the archive holds.
    /// Rows are deleted; **files on disk never are** -- neither downloads nor
    /// cached thumbnails.
    Replace,
}

/// One row of the import checklist.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveChannel {
    pub channel_id: String,
    pub title: String,
    pub video_count: usize,
    /// False for an ad-hoc uploader, which travels only so its manually-added
    /// videos have the parent row the foreign key demands.
    pub subscribed: bool,
    pub member: bool,
    /// Whether this machine already has the channel, so the dialog can say so.
    pub already_here: bool,
}

/// What reading an archive's manifest found, without writing anything.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveSummary {
    pub format: u32,
    pub app_version: String,
    pub exported_at: i64,
    pub exported_from: String,
    pub includes_thumbs: bool,
    pub thumb_count: usize,
    /// The exporting machine's download folder. Recorded even when its
    /// *setting* is not applied, because it is the root every `rel_path` is
    /// resolved against.
    pub download_dir: String,
    /// Whether that path exists here. False means the import keeps this
    /// machine's own download folder and says so.
    pub download_dir_exists: bool,
    pub channels: Vec<ArchiveChannel>,
    pub video_count: usize,
    /// How much of *this* machine's library the archive never mentions, which
    /// is exactly what a Replace would remove. Measured against the whole
    /// archive rather than the ticked subset, so the number does not move as
    /// the checklist is worked through -- which is what makes it safe to state
    /// beside it. Filled in by `commands::read_archive`: only the database
    /// knows this, and `transfer` never opens one.
    pub local_only_channels: usize,
    pub local_only_videos: usize,
}

/// What an import actually did, for the closing toast.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub channels_added: usize,
    pub channels_updated: usize,
    pub videos_added: usize,
    pub videos_updated: usize,
    pub channels_removed: usize,
    pub videos_removed: usize,
    /// Rows whose downloaded file was found on this machine and re-attached.
    pub downloads_relinked: usize,
    pub thumbs_written: usize,
    pub settings_applied: bool,
    /// True when the archive's download folder did not exist here, so this
    /// machine's own was kept.
    pub download_dir_kept: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TransferPhase {
    Export,
    Import,
}

/// Rides `transfer://progress`. Deliberately **not** `import://progress`:
/// `TakeoutDialog` listens for that one globally and would light up in the
/// middle of an unrelated export.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferProgress {
    pub phase: TransferPhase,
    pub done: usize,
    pub total: usize,
    pub current: String,
}

/// What an export would weigh, so the "Include thumbnails" tick can show a
/// real number instead of a guess.
#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TransferEstimate {
    pub channel_count: usize,
    pub video_count: usize,
    pub thumb_count: usize,
    pub thumb_bytes: u64,
}
/// One of the three external programs MyTube runs. Serialised as the IPC
/// spells it: `ytdlp`, `ffmpeg`, `deno`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum ToolKind {
    Ytdlp,
    Ffmpeg,
    Deno,
}

impl ToolKind {
    pub const ALL: [ToolKind; 3] = [ToolKind::Ytdlp, ToolKind::Ffmpeg, ToolKind::Deno];

    /// The name a person reads, and the one in error messages.
    pub fn label(self) -> &'static str {
        match self {
            ToolKind::Ytdlp => "yt-dlp",
            ToolKind::Ffmpeg => "ffmpeg",
            ToolKind::Deno => "deno",
        }
    }
}

/// Where a resolved tool came from.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ToolSource {
    /// Downloaded and kept by MyTube, in `tools::bin_dir()`.
    Managed,
    /// Found on PATH or one of the directories a GUI launch misses.
    System,
    /// `ytdlp_path` / `ffmpeg_path` / `deno_path` in settings.json.
    Override,
    Missing,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ToolState {
    Ready,
    Installing,
    Updating,
    Error,
}

/// One row of the Settings view's Tools section, and the payload of
/// `tools://status` (as a list of three).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    pub kind: ToolKind,
    pub path: Option<String>,
    pub version: Option<String>,
    pub source: ToolSource,
    pub state: ToolState,
    pub error: Option<String>,
    /// Unix seconds of the last update check; managed yt-dlp only.
    pub last_check: Option<i64>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ToolPhase {
    Download,
    Extract,
}

/// `tools://progress`: bytes of one tool's download so far.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToolProgress {
    pub tool: ToolKind,
    pub phase: ToolPhase,
    pub received: u64,
    pub total: Option<u64>,
}

/// A player the Settings view can offer. `command` is exactly what goes into
/// `player_command`; `""` is the OS default app.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlayerOption {
    pub id: String,
    pub label: String,
    pub command: String,
}

/// A browser whose data is on this machine. `id` is the
/// `--cookies-from-browser` name; `supported` is false where choosing it
/// cannot work -- yt-dlp cannot read it on this OS (Chromium-family on
/// Windows), or `blocked`: its data is there but the OS refuses MyTube it
/// (macOS 27, for Firefox, Chrome, Brave and Edge). `note` says why, or what
/// the OS will ask for.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BrowserOption {
    pub id: String,
    pub label: String,
    pub supported: bool,
    pub blocked: bool,
    /// Whether the cookies yt-dlp would read hold a YouTube sign-in; `None`
    /// where MyTube cannot look (Safari, or a browser it cannot use).
    pub signed_in: Option<bool>,
    pub note: Option<String>,
}

/// What the cookies field is drawn from.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BrowserScan {
    pub browsers: Vec<BrowserOption>,
    /// The `id` Automatic resolves to right now, if any browser can be used.
    pub automatic: Option<String>,
    /// How to let MyTube see a browser the OS hides from it; macOS only.
    pub access_hint: Option<String>,
}

/// Cloud sync as the Settings section draws it, and the payload of
/// `sync://status`. A dialog-style payload, so camelCase like the others.
/// Nothing secret beyond `code`, which the section masks until Show.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub enabled: bool,
    /// `MYT1-…`, while sync is on.
    pub code: Option<String>,
    /// This computer's hostname, as the others will see it.
    pub machine_name: String,
    /// The other computers in the group, by name.
    pub peers: Vec<SyncPeer>,
    /// The last successful exchange, Unix seconds.
    pub last_sync_at: Option<i64>,
    /// A local change has not been pushed yet. False whenever sync is off, and
    /// when the library could not be read to tell.
    pub pending: bool,
    /// What went wrong last, in words; `None` once an exchange succeeds.
    pub error: Option<String>,
    /// The group is gone: nothing wrote to it for 90 days. Nothing is sent
    /// until sync is turned on again or off.
    pub expired: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncPeer {
    pub name: String,
    /// When the server last stored a slot from it, Unix seconds.
    pub last_write_at: Option<i64>,
}


/// One of a suggested channel's latest uploads, as the Add dialog shows it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecUpload {
    pub id: String,
    pub title: String,
    pub published_at: Option<i64>,
    pub thumb_path: Option<String>,
}

/// A channel suggested in the Add dialog's Recommendations. `popularity` is
/// how many followed channels point at it; `video_count` its total uploads.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Recommendation {
    pub id: String,
    pub title: String,
    pub handle: Option<String>,
    pub thumb_path: Option<String>,
    pub subscribers: Option<i64>,
    pub video_count: Option<i64>,
    pub popularity: i64,
    pub uploads: Vec<RecUpload>,
}
