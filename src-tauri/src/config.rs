use crate::models::SortOrder;
use crate::quality::{self, Quality};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The OS's own videos folder -- `~/Videos` on Linux and Windows, `~/Movies`
/// on macOS -- falling back to `~/Videos` where the desktop names none.
fn d_download_dir() -> String {
    dirs::video_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Videos")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("mytube")
        .to_string_lossy()
        .into_owned()
}
fn d_filename_template() -> String {
    "%(uploader)s/%(title)s [%(id)s].%(ext)s".into()
}
/// Empty means "whatever this OS opens the file with" -- the one default that
/// is right on every machine. The Settings view offers the players it detects.
fn d_player_command() -> String {
    String::new()
}
/// `auto` resolves at call time to the browser signed in to YouTube (else the
/// one used last), and to no cookies when none can be read; see
/// `detect::resolve_cookies`.
fn d_cookies_browser() -> String {
    COOKIES_AUTO.into()
}
fn d_ytdlp_channel() -> String {
    "nightly".into()
}
fn d_true() -> bool {
    true
}

/// The `cookies_browser` value that means "pick for me".
pub const COOKIES_AUTO: &str = "auto";
fn d_max_concurrent() -> usize {
    5
}
fn d_poll_interval() -> u64 {
    30
}
fn d_poll_on_startup() -> bool {
    true
}
fn d_backfill_count() -> u32 {
    30
}
/// Minimum grid card width in px, driven by Ctrl+scroll on the grid.
fn d_card_size() -> u32 {
    260
}
/// Window geometry in logical px. The defaults match `app.windows[0]` in
/// tauri.conf.json, so a first run and a deleted settings.json look alike.
fn d_window_width() -> u32 {
    1280
}
fn d_window_height() -> u32 {
    840
}
/// Text size in percent: 100 is the stylesheet's own sizes.
fn d_text_scale() -> u32 {
    100
}
fn d_parts_panel() -> String {
    "visible".into()
}
fn d_sort() -> SortOrder {
    SortOrder::Newest
}

/// Every filter that can be starred into the top bar, in the order the bar and
/// the All filters sidebar show them. Each id is the `ViewState` key it sets,
/// so a starred list reads as what it pins. Mirrors `QUICK_ORDER` in
/// `src/filters.ts`.
pub const QUICK_FILTERS: [&str; 10] = [
    "hide_watched",
    "downloaded_only",
    "watch_later",
    "show_hidden",
    "grouped",
    "in_progress",
    "auto_downloading",
    "length",
    "sort",
    "channel_ids",
];

/// Ceilings for values only a hand-edited file can push past what the
/// controls offer: 100 hours, 1000 parts, and the saved views' own.
const MAX_MIN_LENGTH: u32 = 100 * 3600;
const MAX_MIN_PARTS: u32 = 1000;
const MAX_VIEW_NAME: usize = 60;
const MAX_SAVED_VIEWS: usize = 100;
const MAX_SEARCH: usize = 200;

/// `s` trimmed and cut to `max` characters.
fn clip(s: &str, max: usize) -> String {
    s.trim().chars().take(max).collect()
}

/// Every filter the All filters sidebar holds -- what a saved view sets. The
/// search is not here (a view carries it only if it was saved with one), and
/// nor is anything about the bar: the stars stay where they are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewFilters {
    #[serde(default)]
    pub hide_watched: bool,
    #[serde(default)]
    pub downloaded_only: bool,
    #[serde(default)]
    pub show_hidden: bool,
    #[serde(default = "d_true")]
    pub grouped: bool,
    #[serde(default)]
    pub in_progress: bool,
    #[serde(default)]
    pub auto_downloading: bool,
    /// Only what is saved to watch later. Not series-only: ungrouped it keeps
    /// the marked videos.
    #[serde(default)]
    pub watch_later: bool,
    /// At least this long, in seconds; 0 is any. A series counts all its parts.
    #[serde(default)]
    pub min_length: u32,
    /// At least this many parts; 0 is any, and 2 is "only series". Grouped only.
    #[serde(default)]
    pub min_parts: u32,
    #[serde(default = "d_sort")]
    pub sort: SortOrder,
    #[serde(default)]
    pub channel_ids: Vec<String>,
    /// `channel_ids` are the channels left out: every channel but these.
    #[serde(default)]
    pub channels_except: bool,
}

impl Default for ViewFilters {
    fn default() -> Self {
        Self {
            hide_watched: false,
            downloaded_only: false,
            show_hidden: false,
            grouped: true,
            in_progress: false,
            auto_downloading: false,
            watch_later: false,
            min_length: 0,
            min_parts: 0,
            sort: SortOrder::Newest,
            channel_ids: Vec::new(),
            channels_except: false,
        }
    }
}

impl ViewFilters {
    /// Repairs what the controls can never produce, so the sidebar always lands
    /// on something it offers. Shared by the live view and every saved one.
    fn sanitize(&mut self) {
        // `Downloaded` belongs to the Downloads tab's own ordering, and
        // `Parts` only exists in the picker while Group siblings is on.
        if self.sort == SortOrder::Downloaded || (self.sort == SortOrder::Parts && !self.grouped) {
            self.sort = SortOrder::Newest;
        }
        // Likewise "Continue watching", "Auto-downloading" and the parts count:
        // none of them is offered while ungrouped.
        if !self.grouped {
            self.in_progress = false;
            self.auto_downloading = false;
            self.min_parts = 0;
        }
        // One part is every card.
        if self.min_parts == 1 { self.min_parts = 0; }
        self.min_parts = self.min_parts.min(MAX_MIN_PARTS);
        self.min_length = self.min_length.min(MAX_MIN_LENGTH);
        self.channel_ids.retain(|id| !id.is_empty());
        self.channel_ids.sort();
        self.channel_ids.dedup();
        // Leaving nothing out is every channel, which has one shape only.
        if self.channel_ids.is_empty() { self.channels_except = false; }
    }
}

/// A named set of filters, picked from the sidebar or starred into the bar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedView {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// In the top bar as a chip, ahead of the starred filters.
    #[serde(default)]
    pub starred: bool,
    #[serde(default)]
    pub filters: ViewFilters,
    /// The search it sets. None -- a view saved without one -- leaves the box
    /// as it is, so applying a view never wipes what was just typed.
    #[serde(default)]
    pub search: Option<String>,
}

/// What a first run pins, and what a view saved before stars existed reads as.
/// Mirrors `DEFAULT_STARRED` in `src/filters.ts`.
fn d_starred_filters() -> Vec<String> {
    ["hide_watched", "grouped", "sort"].map(String::from).to_vec()
}

/// The Subscriptions feed's filters, remembered between runs.
///
/// The active tab is deliberately absent: a launch always lands on
/// Subscriptions.
///
/// Deliberately no `#[serde(flatten)] extra` here, unlike `Settings`: a key
/// this struct doesn't know about would round-trip through `get_settings`
/// but never appear in the frontend's hand-built `ViewState` literal, so the
/// "did anything change" comparison in `App.tsx` would disagree with itself
/// on every single launch -- the exact redundant write that guard exists to
/// prevent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewState {
    /// The channels the feed is narrowed to; empty is every channel. Kept
    /// sorted by `sanitize`, so the same pick always serialises the same way.
    /// A view saved before 3.2 held one channel as `channel_id`: it is read as
    /// a list of one, so an upgrade opens on the filter that was on screen,
    /// and only `channel_ids` is ever written back.
    #[serde(default, alias = "channel_id", deserialize_with = "one_or_many")]
    pub channel_ids: Vec<String>,
    #[serde(default)]
    pub search: String,
    #[serde(default)]
    pub hide_watched: bool,
    #[serde(default)]
    pub downloaded_only: bool,
    #[serde(default)]
    pub show_hidden: bool,
    /// On for a first run: grouped is the view the app is built around (series
    /// cards, Continue watching). A saved view always carries the key, so an
    /// existing user's choice is untouched -- only a file with no view block,
    /// or a view block without the key, picks the default up.
    #[serde(default = "d_true")]
    pub grouped: bool,
    /// "Only groups", which 6.0 folded into the parts count: read so that an
    /// upgrade keeps the feed it had (it becomes `min_parts: 2`), and never
    /// written back.
    #[serde(default, skip_serializing)]
    groups_only: bool,
    #[serde(default)]
    pub in_progress: bool,
    /// "Auto-downloading": only the series set to auto-download. A series-only
    /// chip like the two above it, so it is cleared with them.
    #[serde(default)]
    pub auto_downloading: bool,
    /// "Watch later": only what is saved to watch later.
    #[serde(default)]
    pub watch_later: bool,
    #[serde(default = "d_sort")]
    pub sort: SortOrder,
    /// The Add dialog's subscription list, folded away. Remembered because the
    /// dialog is mostly opened to paste a link, and someone who never reads the
    /// list should not have it laid out under the input every time. Off (the
    /// list shown) for a first run and for a view saved before the key.
    #[serde(default)]
    pub subs_folded: bool,
    /// The Add dialog's Recommendations, folded away; the same reasoning as
    /// `subs_folded`, and shown for a first run.
    #[serde(default)]
    pub recs_folded: bool,
    /// How the Recommendations are ordered.
    #[serde(default)]
    pub recs_sort: RecSort,
    /// The filters starred into the top bar; every other one lives in the All
    /// filters sidebar alone. Ids from `QUICK_FILTERS`, kept in that order by
    /// `sanitize` so the same stars always serialise the same way. An empty
    /// list is a choice (a bar with no filters in it) and is kept; only a view
    /// without the key picks the default up.
    #[serde(default = "d_starred_filters")]
    pub starred_filters: Vec<String>,
    /// The Length filter: at least this long in seconds (0 any), and while
    /// grouped at least this many parts (0 any; 2 is what Only groups was).
    #[serde(default)]
    pub min_length: u32,
    #[serde(default)]
    pub min_parts: u32,
    /// `channel_ids` are the channels left out rather than the ones shown --
    /// what unticking one or two from all of them makes, so a channel
    /// subscribed to later is shown.
    #[serde(default)]
    pub channels_except: bool,
    /// The named filter sets, in the order they were saved. Per machine like
    /// the rest of this block.
    #[serde(default)]
    pub saved_views: Vec<SavedView>,
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            channel_ids: Vec::new(),
            search: String::new(),
            hide_watched: false,
            downloaded_only: false,
            show_hidden: false,
            grouped: true,
            groups_only: false,
            in_progress: false,
            auto_downloading: false,
            watch_later: false,
            sort: SortOrder::Newest,
            subs_folded: false,
            recs_folded: false,
            recs_sort: RecSort::Videos,
            starred_filters: d_starred_filters(),
            min_length: 0,
            min_parts: 0,
            channels_except: false,
            saved_views: Vec::new(),
        }
    }
}

impl ViewState {
    /// Repairs values the UI can never produce but a hand-edited file can, so
    /// the pickers that read this block always land on an option they offer.
    /// `pub(crate)`, not private: `commands::save_view_state` calls this too,
    /// so the 200-character search cap (and the rest) bounds what gets
    /// *stored*, not just what `Settings::from_json_str` later *reads*.
    pub(crate) fn sanitize(&mut self) {
        // Only groups was a card of at least two parts.
        if std::mem::take(&mut self.groups_only) && self.min_parts < 2 {
            self.min_parts = 2;
        }
        let mut filters = self.filters();
        filters.sanitize();
        self.set_filters(filters);
        self.search = clip(&self.search, MAX_SEARCH);
        // A view with no id or no name cannot be picked or told apart; one
        // whose id is taken would act on the other.
        let mut ids = std::collections::HashSet::new();
        self.saved_views.retain_mut(|v| {
            v.id = clip(&v.id, 64);
            v.name = clip(&v.name, MAX_VIEW_NAME);
            if v.id.is_empty() || v.name.is_empty() || !ids.insert(v.id.clone()) {
                return false;
            }
            v.filters.sanitize();
            v.search = v.search.as_deref().map(|q| clip(q, MAX_SEARCH)).filter(|q| !q.is_empty());
            true
        });
        self.saved_views.truncate(MAX_SAVED_VIEWS);
        // Known ids only, each once, in the bar's order: `App.tsx` compares the
        // serialised view to decide whether to write, and an id a later build
        // added would otherwise be carried by this one without meaning anything.
        let starred = std::mem::take(&mut self.starred_filters);
        self.starred_filters = QUICK_FILTERS
            .iter()
            .filter(|id| starred.iter().any(|s| s == *id))
            .map(|id| id.to_string())
            .collect();
    }

    /// The filters on screen, in the shape a saved view holds them.
    pub fn filters(&self) -> ViewFilters {
        ViewFilters {
            hide_watched: self.hide_watched,
            downloaded_only: self.downloaded_only,
            show_hidden: self.show_hidden,
            grouped: self.grouped,
            in_progress: self.in_progress,
            auto_downloading: self.auto_downloading,
            watch_later: self.watch_later,
            min_length: self.min_length,
            min_parts: self.min_parts,
            sort: self.sort,
            channel_ids: self.channel_ids.clone(),
            channels_except: self.channels_except,
        }
    }

    fn set_filters(&mut self, f: ViewFilters) {
        self.hide_watched = f.hide_watched;
        self.downloaded_only = f.downloaded_only;
        self.show_hidden = f.show_hidden;
        self.grouped = f.grouped;
        self.in_progress = f.in_progress;
        self.auto_downloading = f.auto_downloading;
        self.watch_later = f.watch_later;
        self.min_length = f.min_length;
        self.min_parts = f.min_parts;
        self.sort = f.sort;
        self.channel_ids = f.channel_ids;
        self.channels_except = f.channels_except;
    }
}

/// `channel_ids` as written now (a list), or as `channel_id` was (one id, or
/// null for every channel).
fn one_or_many<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    Ok(match Option::<OneOrMany>::deserialize(d)? {
        None => Vec::new(),
        Some(OneOrMany::One(id)) => vec![id],
        Some(OneOrMany::Many(ids)) => ids,
    })
}

/// The Add dialog's Recommendations order: the channel's total uploads
/// (default), or how many followed channels point at it. An unknown value
/// reads as the default rather than costing the whole view (`lenient_view`).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RecSort {
    Popular,
    #[default]
    #[serde(other)]
    Videos,
}

fn lenient_view<'de, D: serde::Deserializer<'de>>(d: D) -> Result<ViewState, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "d_download_dir")]
    pub download_dir: String,
    #[serde(default = "d_filename_template")]
    pub filename_template: String,
    #[serde(default = "d_player_command")]
    pub player_command: String,
    #[serde(default = "d_max_concurrent")]
    pub max_concurrent_downloads: usize,
    #[serde(default = "d_poll_interval")]
    pub poll_interval_minutes: u64,
    #[serde(default = "d_poll_on_startup")]
    pub poll_on_startup: bool,
    #[serde(default = "d_backfill_count")]
    pub backfill_count: u32,
    /// `auto`, `""` for none, or a `--cookies-from-browser` spec verbatim
    /// (`firefox`, `chrome:Profile 1`). Machine-local: never exported.
    #[serde(default = "d_cookies_browser")]
    pub cookies_browser: String,
    /// A cookies file in any shape `cookie_file::parse` reads (Netscape,
    /// JSON, name=value pairs). Non-empty wins over `cookies_browser`. yt-dlp
    /// is given a copy, never this file.
    #[serde(default)]
    pub cookies_file: String,
    /// `nightly` or `stable`; anything else is repaired to nightly on load.
    #[serde(default = "d_ytdlp_channel")]
    pub ytdlp_channel: String,
    #[serde(default = "d_true")]
    pub ytdlp_auto_update: bool,
    /// Whether to ask GitHub once a day for a newer MyTube release (see
    /// `app_update`). Machine-local: `adopt_portable` does not take it, since
    /// whether this machine may phone GitHub is nobody else's decision.
    #[serde(default = "d_true")]
    pub check_app_updates: bool,
    /// Hand-edit-only overrides for the three external tools. Non-empty always
    /// wins over both the managed and the system copy.
    #[serde(default)]
    pub ytdlp_path: String,
    #[serde(default)]
    pub ffmpeg_path: String,
    #[serde(default)]
    pub deno_path: String,
    /// The cloud sync server, hand-edit only: empty is the public one
    /// (`sync::client::DEFAULT_SERVER`), anything else a `wrangler dev` or a
    /// self-hosted Worker. Machine-local, like the tool paths: a named field so
    /// it never rides `extra` into an export, and `adopt_portable` leaves it be.
    #[serde(default)]
    pub sync_server: String,
    #[serde(default = "d_card_size")]
    pub card_size: u32,
    /// Settings -> Interface's text size, in percent, 80 to 200 in steps of
    /// 10. The frontend turns it into `--text-scale`, which scales text only:
    /// icons, thumbnails and spacing stay as they are. Machine-local, like the
    /// window geometry: it makes up for one screen's size and distance, so a
    /// named field that never rides `extra` into an export, and
    /// `adopt_portable` leaves it be.
    #[serde(default = "d_text_scale")]
    pub text_scale: u32,
    /// Settings -> Interface's Show stats: the waveform above the
    /// Subscriptions grid and the bands above a series. Off by default.
    /// Machine-local like `text_scale`: whether there is room for it is this
    /// screen's question, so a named field that never rides `extra` into an
    /// export, and `adopt_portable` leaves it be.
    #[serde(default)]
    pub show_stats: bool,
    /// Settings -> Interface's Parts panel: `visible` (the default) lays a
    /// series card's part count over its thumbnail and slides it away while the
    /// pointer is on the picture; `hidden` is the reverse, the picture whole
    /// until pointed at. Anything else is repaired to `visible` on load.
    /// Machine-local like `show_stats`, its neighbour on that page: a named
    /// field that never rides `extra` into an export, and `adopt_portable`
    /// leaves it be.
    #[serde(default = "d_parts_panel")]
    pub parts_panel: String,
    /// Settings -> Interface's Delete the file when marked watched: marking a
    /// downloaded video watched deletes its file at once instead of asking.
    /// Off by default, since it removes files without a word. Only the click
    /// does it -- the frontend reads this; a watched mark arriving by sync or
    /// import deletes nothing. Machine-local like its neighbours on that page:
    /// a backup restored onto another computer must not start deleting files
    /// there unasked, so a named field that never rides `extra` into an export,
    /// and `adopt_portable` leaves it be.
    #[serde(default)]
    pub delete_when_watched: bool,
    /// Settings -> New videos' Auto-clear: once a day per channel, the videos
    /// YouTube no longer has are deleted unless downloaded (see `removed`). On
    /// by default: a deleted or private video can never be downloaded, so its
    /// row is only clutter. Machine-local, since every machine runs its own
    /// checks; `adopt_portable` leaves it be.
    #[serde(default = "d_true")]
    pub auto_clear_removed: bool,
    #[serde(default = "d_window_width")]
    pub window_width: u32,
    #[serde(default = "d_window_height")]
    pub window_height: u32,
    /// Absent until a position is known. Wayland never reports one, so it stays
    /// null there however long the app is used.
    #[serde(default)]
    pub window_x: Option<i32>,
    #[serde(default)]
    pub window_y: Option<i32>,
    #[serde(default)]
    pub window_maximized: bool,
    /// The feed's filters. Deserialised leniently: settings.json is
    /// hand-editable by design, and a typo in this block should cost the
    /// filters, not the download directory.
    #[serde(default, deserialize_with = "lenient_view")]
    pub view: ViewState,
    /// What every download is fetched at unless the video carries its own
    /// (`videos.download_quality`). Lenient for the same reason as `view`: a
    /// malformed block costs the quality setting, not the download directory.
    /// Portable: it describes the library, so `adopt_portable` takes it.
    #[serde(default, deserialize_with = "quality::lenient")]
    pub quality: Quality,
    /// Preserves keys written by future versions or by hand.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self::from_json_str("{}").expect("empty object is valid")
    }
}

impl Settings {
    pub fn from_json_str(s: &str) -> Result<Self> {
        let mut v: Settings =
            serde_json::from_str(s).context("settings.json is not valid JSON")?;
        v.max_concurrent_downloads = v.max_concurrent_downloads.clamp(1, 16);
        v.poll_interval_minutes = v.poll_interval_minutes.clamp(1, 1440);
        v.backfill_count = v.backfill_count.clamp(1, 500);
        v.card_size = v.card_size.clamp(160, 640);
        // Onto the slider's own stops, so a hand edit lands where the Settings
        // page can show it.
        v.text_scale = (v.text_scale.saturating_add(5) / 10 * 10).clamp(80, 200);
        // Floors match minWidth/minHeight in tauri.conf.json; a hand-edited or
        // corrupt value would otherwise restore a window too small to use.
        v.window_width = v.window_width.clamp(720, 16_384);
        v.window_height = v.window_height.clamp(480, 16_384);
        if v.ytdlp_channel != "stable" {
            v.ytdlp_channel = "nightly".into();
        }
        if v.parts_panel != "hidden" {
            v.parts_panel = "visible".into();
        }
        v.view.sanitize();
        v.quality.sanitize();
        Ok(v)
    }

    pub fn to_json_string(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// The Settings view sends the whole object back, from a snapshot taken
    /// when it mounted -- and the feed's filters move while it is open. The
    /// file's copy of `view` therefore wins over any incoming one; only
    /// `save_view_state` writes that block.
    pub fn keep_view_of(&mut self, disk: &Settings) {
        self.view = disk.view.clone();
    }

    /// The same snapshot problem for the three tool overrides, which have no
    /// UI at all: they are set by editing settings.json by hand. A Settings
    /// view mounted before that edit still holds the old value, and saving
    /// anything from it -- a new download folder, the update channel -- would
    /// silently put the old path back. Nothing in the app ever changes these,
    /// so the file's copy always wins. `sync_server` is the same kind of key.
    pub fn keep_machine_overrides_of(&mut self, disk: &Settings) {
        self.ytdlp_path = disk.ytdlp_path.clone();
        self.ffmpeg_path = disk.ffmpeg_path.clone();
        self.deno_path = disk.deno_path.clone();
        self.sync_server = disk.sync_server.clone();
    }

    /// Takes the portable half of `incoming`, keeping this machine's window
    /// geometry, text size, stats switch, parts panel, delete-when-watched
    /// switch and feed filters. The mirror of
    /// `keep_view_of`.
    ///
    /// The split is between settings that describe *the library* — where
    /// downloads land, how they are named, what plays them, how hard to poll,
    /// how big the cards are — and settings that describe *this screen*. An
    /// archive written on a 4K desktop must not reopen a laptop's window at
    /// 3840x2160, and the filters the feed happened to be wearing when the
    /// archive was made are nobody else's business.
    ///
    /// `extra` is merged rather than replaced. Those keys are hand-written or
    /// from a future version; dropping the ones already here to take an
    /// archive's would lose settings this build cannot even name, and taking
    /// none of the archive's would lose the same on the way in.
    ///
    /// The player is the one portable key that can name something this machine
    /// lacks: an archive written on Windows carries `"C:\Program Files\…\vlc.exe"`.
    /// It is taken only when it would start something here (see
    /// `player::command_resolves`); otherwise the local player stays.
    pub fn adopt_portable(&mut self, incoming: &Settings) {
        self.adopt_portable_with(incoming, crate::player::command_resolves)
    }

    fn adopt_portable_with(&mut self, incoming: &Settings, resolves: impl Fn(&str) -> bool) {
        self.download_dir = incoming.download_dir.clone();
        self.filename_template = incoming.filename_template.clone();
        if resolves(&incoming.player_command) {
            self.player_command = incoming.player_command.clone();
        }
        self.max_concurrent_downloads = incoming.max_concurrent_downloads;
        self.poll_interval_minutes = incoming.poll_interval_minutes;
        self.poll_on_startup = incoming.poll_on_startup;
        self.backfill_count = incoming.backfill_count;
        self.card_size = incoming.card_size;
        self.quality = incoming.quality.clone();
        for (k, v) in &incoming.extra {
            self.extra.insert(k.clone(), v.clone());
        }
    }
}

/// `~/.config/mytube` — deliberately not Tauri's app_config_dir(), which would
/// give `~/.config/uk.blyat.mytube`.
///
/// `MYTUBE_CONFIG_DIR`, when set, replaces the whole path. It exists for tests
/// and throwaway runs: `XDG_CONFIG_HOME` redirects this only on Linux, since
/// macOS derives the folder from `$HOME` and Windows asks the Known Folder API,
/// which reads no environment variable at all. Thumbnails under an overridden
/// directory fall outside the asset-protocol scope, so the grid shows none.
pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(CONFIG_DIR_ENV).filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("mytube")
}

/// See [`config_dir`].
pub const CONFIG_DIR_ENV: &str = "MYTUBE_CONFIG_DIR";
pub fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}
pub fn db_path() -> PathBuf {
    config_dir().join("mytube.db")
}
pub fn thumbs_dir() -> PathBuf {
    config_dir().join("thumbs")
}

pub fn ensure_dirs() -> Result<()> {
    std::fs::create_dir_all(config_dir())?;
    std::fs::create_dir_all(thumbs_dir())?;
    Ok(())
}

pub fn load() -> Result<Settings> {
    load_from(&settings_path())
}

pub fn save(s: &Settings) -> Result<()> {
    ensure_dirs()?;
    save_to(&settings_path(), s)
}

/// `load` against an explicit file. Split out for `transfer`, whose tests point
/// at a temp directory: `config_dir()` is built from `$XDG_CONFIG_HOME`, which
/// is process-wide, so a parameter is the only way two of them can run at once.
pub fn load_from(path: &Path) -> Result<Settings> {
    if !path.exists() {
        return Ok(Settings::default());
    }
    let raw = std::fs::read_to_string(path)?;
    Settings::from_json_str(&raw)
}

/// `save` against an explicit file. Creates the parent directory, since the
/// caller may be writing somewhere `ensure_dirs` knows nothing about.
pub fn save_to(path: &Path, s: &Settings) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    write_atomic(path, s.to_json_string()?.as_bytes())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_apply_when_file_missing() {
        let s = Settings::from_json_str("{}").unwrap();
        assert_eq!(s.max_concurrent_downloads, 5);
        assert_eq!(s.poll_interval_minutes, 30);
        assert_eq!(s.backfill_count, 30);
        assert_eq!(s.card_size, 260);
        assert_eq!(s.player_command, "", "empty = the OS default app");
        assert_eq!(s.cookies_browser, COOKIES_AUTO);
        assert_eq!(s.cookies_file, "");
        assert_eq!(s.ytdlp_channel, "nightly");
        assert!(s.ytdlp_auto_update);
        assert_eq!((s.ytdlp_path.as_str(), s.ffmpeg_path.as_str(), s.deno_path.as_str()), ("", "", ""));
        assert!(s.download_dir.ends_with("mytube"));
        assert!(s.poll_on_startup);
        assert_eq!(s.filename_template, "%(uploader)s/%(title)s [%(id)s].%(ext)s");
    }

    #[test]
    fn an_unknown_update_channel_reads_as_nightly() {
        let s = Settings::from_json_str(r#"{"ytdlp_channel":"master"}"#).unwrap();
        assert_eq!(s.ytdlp_channel, "nightly");
        let s = Settings::from_json_str(r#"{"ytdlp_channel":"stable"}"#).unwrap();
        assert_eq!(s.ytdlp_channel, "stable");
    }

    #[test]
    fn tool_and_cookie_keys_are_named_fields_not_extra() {
        let s = Settings::from_json_str(
            r#"{"cookies_browser":"chrome:Profile 1","cookies_file":"/c.txt","ytdlp_path":"/y","ytdlp_auto_update":false}"#,
        )
        .unwrap();
        assert_eq!(s.cookies_browser, "chrome:Profile 1");
        assert_eq!(s.cookies_file, "/c.txt");
        assert_eq!(s.ytdlp_path, "/y");
        assert!(!s.ytdlp_auto_update);
        assert!(s.extra.is_empty(), "{:?}", s.extra);
    }

    #[test]
    fn partial_file_keeps_defaults_for_missing_keys() {
        let s = Settings::from_json_str(r#"{"player_command":"mpv --fs"}"#).unwrap();
        assert_eq!(s.player_command, "mpv --fs");
        assert_eq!(s.max_concurrent_downloads, 5);
    }

    #[test]
    fn unknown_keys_survive_a_save_round_trip() {
        let s = Settings::from_json_str(r#"{"future_option":true}"#).unwrap();
        let out = s.to_json_string().unwrap();
        assert!(out.contains("future_option"), "unknown key was dropped: {out}");
    }

    #[test]
    fn card_size_is_clamped_to_the_zoom_range() {
        assert_eq!(Settings::from_json_str(r#"{"card_size":10}"#).unwrap().card_size, 160);
        assert_eq!(Settings::from_json_str(r#"{"card_size":9999}"#).unwrap().card_size, 640);
        assert_eq!(Settings::from_json_str(r#"{"card_size":300}"#).unwrap().card_size, 300);
    }

    #[test]
    fn window_geometry_defaults_match_the_tauri_config() {
        let s = Settings::default();
        assert_eq!(s.window_width, 1280);
        assert_eq!(s.window_height, 840);
        assert_eq!(s.window_x, None);
        assert_eq!(s.window_y, None);
        assert!(!s.window_maximized);
    }

    #[test]
    fn window_size_is_clamped_to_something_usable() {
        let tiny = Settings::from_json_str(r#"{"window_width":1,"window_height":1}"#).unwrap();
        assert_eq!((tiny.window_width, tiny.window_height), (720, 480));
        let huge =
            Settings::from_json_str(r#"{"window_width":999999,"window_height":999999}"#).unwrap();
        assert_eq!((huge.window_width, huge.window_height), (16_384, 16_384));
    }

    #[test]
    fn a_negative_window_position_survives_a_round_trip() {
        // A second monitor left of the primary one gives genuine negatives.
        let s = Settings::from_json_str(r#"{"window_x":-1920,"window_y":-40}"#).unwrap();
        assert_eq!((s.window_x, s.window_y), (Some(-1920), Some(-40)));
        let back = Settings::from_json_str(&s.to_json_string().unwrap()).unwrap();
        assert_eq!((back.window_x, back.window_y), (Some(-1920), Some(-40)));
    }

    #[test]
    fn window_keys_are_optional_in_an_existing_settings_file() {
        let s = Settings::from_json_str(r#"{"player_command":"mpv"}"#).unwrap();
        assert_eq!(s.window_width, 1280);
        assert_eq!(s.window_x, None);
    }

    #[test]
    fn concurrency_is_clamped_to_a_sane_range() {
        assert_eq!(
            Settings::from_json_str(r#"{"max_concurrent_downloads":0}"#)
                .unwrap()
                .max_concurrent_downloads,
            1
        );
        assert_eq!(
            Settings::from_json_str(r#"{"max_concurrent_downloads":999}"#)
                .unwrap()
                .max_concurrent_downloads,
            16
        );
    }

    #[test]
    fn view_defaults_when_absent_from_an_existing_settings_file() {
        let s = Settings::from_json_str(r#"{"player_command":"mpv"}"#).unwrap();
        assert_eq!(s.view, ViewState::default());
    }

    #[test]
    fn a_populated_view_round_trips_through_to_json_string_and_from_json_str() {
        let mut s = Settings::default();
        s.view = ViewState {
            channel_ids: vec!["UC123".into(), "UC456".into()],
            search: "cats".into(),
            hide_watched: true,
            downloaded_only: true,
            show_hidden: true,
            grouped: true,
            groups_only: false,
            in_progress: true,
            auto_downloading: true,
            watch_later: true,
            sort: SortOrder::Length,
            subs_folded: true,
            recs_folded: true,
            recs_sort: RecSort::Popular,
            starred_filters: vec!["downloaded_only".into(), "channel_ids".into()],
            min_length: 18000,
            min_parts: 5,
            channels_except: true,
            saved_views: vec![SavedView {
                id: "v1".into(),
                name: "Long shows".into(),
                starred: true,
                filters: ViewFilters { min_length: 18000, min_parts: 5, ..ViewFilters::default() },
                search: Some("tapes".into()),
            }],
        };
        let json = s.to_json_string().unwrap();
        let back = Settings::from_json_str(&json).unwrap();
        assert_eq!(back.view, s.view);
    }

    #[test]
    fn a_single_channel_saved_before_3_2_becomes_a_list_of_one() {
        // An upgrade keeps the filter that was on screen, rather than opening
        // on every channel.
        let s = Settings::from_json_str(r#"{"view":{"channel_id":"UC123","hide_watched":true}}"#)
            .unwrap();
        assert_eq!(s.view.channel_ids, ["UC123"]);
        assert!(s.view.hide_watched);
        let all = Settings::from_json_str(r#"{"view":{"channel_id":null}}"#).unwrap();
        assert!(all.view.channel_ids.is_empty());
        // Written back under the new key only.
        let json = s.to_json_string().unwrap();
        assert!(json.contains(r#""channel_ids": ["#), "{json}");
        assert!(!json.contains(r#""channel_id":"#), "{json}");
    }

    #[test]
    fn channel_ids_are_sorted_deduplicated_and_never_empty_strings() {
        // Sorted so that picking A then B saves what picking B then A does:
        // `App.tsx` compares the serialised view to decide whether to write.
        let s = Settings::from_json_str(
            r#"{"view":{"channel_ids":["UC2","","UC1","UC2"]}}"#,
        )
        .unwrap();
        assert_eq!(s.view.channel_ids, ["UC1", "UC2"]);
    }

    #[test]
    fn a_broken_view_block_falls_back_to_default_and_keeps_other_keys() {
        let s =
            Settings::from_json_str(r#"{"player_command":"mpv","view":{"sort":"sideways"}}"#)
                .unwrap();
        assert_eq!(s.view, ViewState::default());
        assert_eq!(s.player_command, "mpv");
    }

    #[test]
    fn a_view_of_the_wrong_type_falls_back_to_default_and_keeps_other_keys() {
        let s = Settings::from_json_str(r#"{"player_command":"mpv","view":42}"#).unwrap();
        assert_eq!(s.view, ViewState::default());
        assert_eq!(s.player_command, "mpv");
    }

    #[test]
    fn sort_parts_with_grouped_false_sanitises_to_newest() {
        let s = Settings::from_json_str(r#"{"view":{"sort":"parts","grouped":false}}"#).unwrap();
        assert_eq!(s.view.sort, SortOrder::Newest);
    }

    #[test]
    fn sort_parts_with_grouped_true_is_kept() {
        let s = Settings::from_json_str(r#"{"view":{"sort":"parts","grouped":true}}"#).unwrap();
        assert_eq!(s.view.sort, SortOrder::Parts);
    }

    #[test]
    fn only_groups_from_before_6_0_becomes_two_parts_at_least() {
        let on = Settings::from_json_str(r#"{"view":{"groups_only":true,"grouped":true}}"#).unwrap();
        assert_eq!(on.view.min_parts, 2);
        // Never written back under its old name.
        let json = on.to_json_string().unwrap();
        assert!(!json.contains("groups_only"), "{json}");
        // A larger count already set is kept.
        let five = Settings::from_json_str(
            r#"{"view":{"groups_only":true,"grouped":true,"min_parts":5}}"#).unwrap();
        assert_eq!(five.view.min_parts, 5);
        // Ungrouped, it means nothing, as it did.
        let off = Settings::from_json_str(r#"{"view":{"groups_only":true,"grouped":false}}"#).unwrap();
        assert_eq!(off.view.min_parts, 0);
    }

    #[test]
    fn the_length_filter_is_kept_and_bounded() {
        let s = Settings::from_json_str(
            r#"{"view":{"grouped":true,"min_length":18000,"min_parts":10}}"#).unwrap();
        assert_eq!((s.view.min_length, s.view.min_parts), (18000, 10));
        let wild = Settings::from_json_str(
            r#"{"view":{"grouped":true,"min_length":4000000000,"min_parts":1}}"#).unwrap();
        assert_eq!((wild.view.min_length, wild.view.min_parts), (MAX_MIN_LENGTH, 0));
        // The parts count is a series filter, gone with grouping like the others.
        let flat = Settings::from_json_str(
            r#"{"view":{"grouped":false,"min_length":3600,"min_parts":5}}"#).unwrap();
        assert_eq!((flat.view.min_length, flat.view.min_parts), (3600, 0));
    }

    #[test]
    fn leaving_no_channel_out_is_every_channel() {
        let s = Settings::from_json_str(r#"{"view":{"channels_except":true}}"#).unwrap();
        assert!(!s.view.channels_except);
        let some = Settings::from_json_str(
            r#"{"view":{"channels_except":true,"channel_ids":["UC2","UC1"]}}"#).unwrap();
        assert!(some.view.channels_except);
        assert_eq!(some.view.channel_ids, ["UC1", "UC2"]);
    }

    #[test]
    fn saved_views_keep_their_order_and_lose_what_cannot_be_used() {
        let s = Settings::from_json_str(r#"{"view":{"saved_views":[
            {"id":"a","name":"  Long shows  ","starred":true,
             "filters":{"grouped":false,"min_parts":5,"in_progress":true,"sort":"parts",
                        "channel_ids":["UC2","UC1","UC2"]},
             "search":"   "},
            {"id":"","name":"No id"},
            {"id":"b","name":""},
            {"id":"a","name":"Same id"},
            {"id":"c","name":"Ready","search":" tapes "}
        ]}}"#).unwrap();
        let v = &s.view.saved_views;
        assert_eq!(v.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), ["a", "c"]);
        assert_eq!(v[0].name, "Long shows");
        assert!(v[0].starred);
        // Its filters are repaired like the live ones.
        assert_eq!(v[0].filters.min_parts, 0);
        assert!(!v[0].filters.in_progress);
        assert_eq!(v[0].filters.sort, SortOrder::Newest);
        assert_eq!(v[0].filters.channel_ids, ["UC1", "UC2"]);
        // An empty search is no search; a real one is trimmed.
        assert_eq!(v[0].search, None);
        assert_eq!(v[1].search.as_deref(), Some("tapes"));
        // A view saved with defaults it never wrote reads as the defaults.
        assert_eq!(v[1].filters, ViewFilters::default());
    }

    #[test]
    fn in_progress_survives_only_while_grouped() {
        let off = Settings::from_json_str(r#"{"view":{"in_progress":true,"grouped":false}}"#).unwrap();
        assert!(!off.view.in_progress);
        let on = Settings::from_json_str(r#"{"view":{"in_progress":true,"grouped":true}}"#).unwrap();
        assert!(on.view.in_progress);
    }

    #[test]
    fn watch_later_is_a_filter_a_view_keeps_and_a_star_it_takes_in_order() {
        let s = Settings::from_json_str(
            r#"{"view":{"watch_later":true,"grouped":false,
                        "starred_filters":["sort","watch_later","hide_watched"],
                        "saved_views":[{"id":"v","name":"Later","filters":{"watch_later":true}}]}}"#,
        ).unwrap();
        assert!(s.view.watch_later, "not series-only: it stays ungrouped");
        assert_eq!(s.view.starred_filters, ["hide_watched", "watch_later", "sort"]);
        assert!(s.view.saved_views[0].filters.watch_later);
        assert!(!ViewFilters::default().watch_later);
    }

    #[test]
    fn auto_downloading_survives_only_while_grouped() {
        let off = Settings::from_json_str(r#"{"view":{"auto_downloading":true,"grouped":false}}"#)
            .unwrap();
        assert!(!off.view.auto_downloading);
        let on = Settings::from_json_str(r#"{"view":{"auto_downloading":true,"grouped":true}}"#)
            .unwrap();
        assert!(on.view.auto_downloading);
    }

    #[test]
    fn a_first_run_starts_grouped() {
        let s = Settings::from_json_str(r#"{"player_command":"mpv"}"#).unwrap();
        assert!(s.view.grouped);
        let keyless = Settings::from_json_str(r#"{"view":{"hide_watched":true}}"#).unwrap();
        assert!(keyless.view.grouped);
    }

    #[test]
    fn the_subscription_list_starts_unfolded_and_remembers_a_fold() {
        // A view saved before the key existed shows the list, as it always did.
        let old = Settings::from_json_str(r#"{"view":{"hide_watched":true}}"#).unwrap();
        assert!(!old.view.subs_folded);
        let folded = Settings::from_json_str(r#"{"view":{"subs_folded":true}}"#).unwrap();
        assert!(folded.view.subs_folded);
        // Folding is not a filter of the grouped feed: ungrouping, which takes
        // the group-only chips with it, leaves the fold alone.
        let ungrouped =
            Settings::from_json_str(r#"{"view":{"subs_folded":true,"grouped":false}}"#).unwrap();
        assert!(ungrouped.view.subs_folded);
    }

    #[test]
    fn recommendations_start_open_by_most_videos_and_remember_both() {
        let old = Settings::from_json_str(r#"{"view":{"hide_watched":true}}"#).unwrap();
        assert!(!old.view.recs_folded);
        assert_eq!(old.view.recs_sort, RecSort::Videos);
        let set = Settings::from_json_str(
            r#"{"view":{"recs_folded":true,"recs_sort":"popular"}}"#).unwrap();
        assert!(set.view.recs_folded);
        assert_eq!(set.view.recs_sort, RecSort::Popular);
        let odd = Settings::from_json_str(
            r#"{"view":{"hide_watched":true,"recs_sort":"bogus"}}"#).unwrap();
        assert_eq!(odd.view.recs_sort, RecSort::Videos);
        assert!(odd.view.hide_watched, "an unknown sort must not cost the rest of the view");
        let back = serde_json::to_value(&set.view).unwrap();
        assert_eq!(back["recs_sort"], "popular");
    }

    #[test]
    fn a_view_saved_before_stars_pins_the_default_three() {
        let old = Settings::from_json_str(r#"{"view":{"hide_watched":true}}"#).unwrap();
        assert_eq!(old.view.starred_filters, ["hide_watched", "grouped", "sort"]);
        assert_eq!(ViewState::default().starred_filters, old.view.starred_filters);
    }

    #[test]
    fn an_empty_star_list_is_a_choice_and_is_kept() {
        let s = Settings::from_json_str(r#"{"view":{"starred_filters":[]}}"#).unwrap();
        assert!(s.view.starred_filters.is_empty());
    }

    #[test]
    fn stars_are_known_ids_only_once_each_in_the_bars_order() {
        // In the bar's order so that starring A then B saves what B then A
        // does; an unknown id (a later build's, or a typo) is dropped.
        let s = Settings::from_json_str(
            r#"{"view":{"starred_filters":["sort","nonsense","hide_watched","sort","channel_ids"]}}"#,
        )
        .unwrap();
        assert_eq!(s.view.starred_filters, ["hide_watched", "sort", "channel_ids"]);
    }

    #[test]
    fn the_length_star_replaces_only_groups() {
        let s = Settings::from_json_str(
            r#"{"view":{"starred_filters":["groups_only","length","sort"]}}"#).unwrap();
        assert_eq!(s.view.starred_filters, ["length", "sort"]);
    }

    #[test]
    fn stars_on_series_filters_outlive_ungrouping() {
        // Ungrouping clears the series-only filters themselves, but a star is
        // a choice about the bar: the chip comes back with grouping.
        let s = Settings::from_json_str(
            r#"{"view":{"grouped":false,"in_progress":true,"starred_filters":["in_progress"]}}"#,
        )
        .unwrap();
        assert!(!s.view.in_progress);
        assert_eq!(s.view.starred_filters, ["in_progress"]);
    }

    #[test]
    fn a_saved_ungrouped_view_stays_ungrouped() {
        let s = Settings::from_json_str(r#"{"view":{"grouped":false}}"#).unwrap();
        assert!(!s.view.grouped);
    }

    #[test]
    fn sort_downloaded_sanitises_to_newest_regardless_of_grouped() {
        let ungrouped =
            Settings::from_json_str(r#"{"view":{"sort":"downloaded","grouped":false}}"#).unwrap();
        assert_eq!(ungrouped.view.sort, SortOrder::Newest);
        let grouped =
            Settings::from_json_str(r#"{"view":{"sort":"downloaded","grouped":true}}"#).unwrap();
        assert_eq!(grouped.view.sort, SortOrder::Newest);
    }

    #[test]
    fn search_is_trimmed_and_capped_at_200_characters() {
        let s = Settings::from_json_str(r#"{"view":{"search":"  cats  "}}"#).unwrap();
        assert_eq!(s.view.search, "cats");

        let long = "a".repeat(500);
        let s2 =
            Settings::from_json_str(&format!(r#"{{"view":{{"search":"{long}"}}}}"#)).unwrap();
        assert_eq!(s2.view.search.len(), 200);
    }

    #[test]
    fn search_cap_counts_characters_not_bytes() {
        // "é" is two bytes in UTF-8. A byte-oriented cap (`String::truncate(200)`)
        // would keep only 100 of these; the intended behaviour keeps 200.
        let long = "é".repeat(500);
        let s = Settings::from_json_str(&format!(r#"{{"view":{{"search":"{long}"}}}}"#)).unwrap();
        assert_eq!(s.view.search.chars().count(), 200);
    }

    #[test]
    fn keep_view_of_takes_the_files_block_and_discards_the_incoming_one() {
        let mut incoming = Settings::default();
        incoming.view.search = "incoming".into();

        let mut disk = Settings::default();
        disk.view.search = "disk".into();

        incoming.keep_view_of(&disk);
        assert_eq!(incoming.view.search, "disk");
    }

    #[test]
    fn hand_edited_tool_overrides_survive_a_save_from_a_stale_view() {
        // The view mounted with no overrides; since then, settings.json was
        // edited by hand to point at a yt-dlp and an ffmpeg of the user's own,
        // and a deno override was removed.
        let mut incoming = Settings::from_json_str(r#"{"deno_path":"/old/deno"}"#).unwrap();
        incoming.download_dir = "/new/videos".into();
        let disk = Settings::from_json_str(
            r#"{"ytdlp_path":"/opt/yt-dlp","ffmpeg_path":"C:\\ff\\ffmpeg-7.exe"}"#,
        )
        .unwrap();

        incoming.keep_machine_overrides_of(&disk);
        assert_eq!(incoming.ytdlp_path, "/opt/yt-dlp");
        assert_eq!(incoming.ffmpeg_path, r"C:\ff\ffmpeg-7.exe");
        assert_eq!(incoming.deno_path, "", "a removed override stays removed");
        assert_eq!(incoming.download_dir, "/new/videos", "what the view did change is kept");
    }

    #[test]
    fn the_sync_server_is_a_named_hand_edit_that_a_stale_view_cannot_revert() {
        assert_eq!(Settings::default().sync_server, "");
        let disk = Settings::from_json_str(r#"{"sync_server":"http://127.0.0.1:8787"}"#).unwrap();
        assert_eq!(disk.sync_server, "http://127.0.0.1:8787");
        // Named, not `extra`: `extra` is what an export carries off the machine.
        assert!(disk.extra.is_empty(), "{:?}", disk.extra);
        let mut incoming = Settings::default();
        incoming.keep_machine_overrides_of(&disk);
        assert_eq!(incoming.sync_server, "http://127.0.0.1:8787");
    }

    #[test]
    fn adopt_portable_leaves_the_sync_server_alone() {
        let mut local = Settings::from_json_str(r#"{"sync_server":"http://mine.test"}"#).unwrap();
        let mut incoming = an_incoming_file();
        incoming.sync_server = "http://theirs.test".into();
        local.adopt_portable_with(&incoming, |_| true);
        assert_eq!(local.sync_server, "http://mine.test");
    }

    /// A settings file as an archive from another machine would carry it: every
    /// portable field moved off its default, and every this-machine field moved
    /// too, so a test can tell "taken" from "happened to match".
    fn an_incoming_file() -> Settings {
        let mut s = Settings::from_json_str(
            r#"{
                "download_dir": "/mnt/OTHER/Videos",
                "filename_template": "%(title)s.%(ext)s",
                "player_command": "mpv --fs",
                "max_concurrent_downloads": 9,
                "poll_interval_minutes": 90,
                "poll_on_startup": false,
                "backfill_count": 120,
                "card_size": 400,
                "window_width": 3840,
                "window_height": 2160,
                "window_x": 1234,
                "window_y": 56,
                "window_maximized": true,
                "from_the_other_machine": "kept"
            }"#,
        )
        .unwrap();
        s.view.search = "incoming".into();
        s.view.grouped = false;
        s
    }

    #[test]
    fn adopt_portable_takes_everything_that_describes_the_library() {
        let mut local = Settings::default();
        local.adopt_portable_with(&an_incoming_file(), |_| true);
        assert_eq!(local.download_dir, "/mnt/OTHER/Videos");
        assert_eq!(local.filename_template, "%(title)s.%(ext)s");
        assert_eq!(local.player_command, "mpv --fs");
        assert_eq!(local.max_concurrent_downloads, 9);
        assert_eq!(local.poll_interval_minutes, 90);
        assert!(!local.poll_on_startup);
        assert_eq!(local.backfill_count, 120);
        assert_eq!(local.card_size, 400);
    }

    #[test]
    fn adopt_portable_takes_the_download_quality() {
        let mut local = Settings::default();
        let mut incoming = an_incoming_file();
        incoming.quality.max_height = 720;
        incoming.quality.container = "mp4".into();
        local.adopt_portable_with(&incoming, |_| true);
        assert_eq!(local.quality, incoming.quality);
    }

    #[test]
    fn quality_defaults_when_absent_and_round_trips_when_set() {
        assert_eq!(Settings::from_json_str("{}").unwrap().quality, Quality::default());
        let mut s = Settings::default();
        s.quality.mode = "audio".into();
        s.quality.audio_format = "mp3".into();
        s.quality.format = "251".into();
        let back = Settings::from_json_str(&s.to_json_string().unwrap()).unwrap();
        assert_eq!(back.quality, s.quality);
        assert!(back.extra.is_empty(), "quality is a named field, not extra: {:?}", back.extra);
    }

    #[test]
    fn a_broken_quality_block_costs_only_the_quality() {
        let wrong_type =
            Settings::from_json_str(r#"{"player_command":"mpv","quality":"1080p"}"#).unwrap();
        assert_eq!(wrong_type.quality, Quality::default());
        assert_eq!(wrong_type.player_command, "mpv");
        let bad_number =
            Settings::from_json_str(r#"{"quality":{"max_height":"tall"},"card_size":300}"#).unwrap();
        assert_eq!(bad_number.quality, Quality::default());
        assert_eq!(bad_number.card_size, 300);
    }

    #[test]
    fn a_hand_edited_quality_is_sanitised_field_by_field() {
        let s = Settings::from_json_str(
            r#"{"quality":{"mode":"audio","vcodec":"hevc","max_height":1080,"format":"  22 "}}"#,
        )
        .unwrap();
        assert_eq!(s.quality.mode, "audio");
        assert_eq!(s.quality.vcodec, "any");
        assert_eq!(s.quality.max_height, 1080);
        assert_eq!(s.quality.format, "22");
    }

    #[test]
    fn adopt_portable_leaves_the_app_update_check_alone() {
        let mut local = Settings::default();
        let mut incoming = an_incoming_file();
        incoming.check_app_updates = false;
        local.adopt_portable_with(&incoming, |_| true);
        assert!(local.check_app_updates, "another machine turned this one's check off");
    }

    #[test]
    fn text_size_defaults_to_the_stylesheets_own() {
        assert_eq!(Settings::default().text_scale, 100);
        let s = Settings::from_json_str(r#"{"text_scale":150}"#).unwrap();
        assert_eq!(s.text_scale, 150);
        // Named, not `extra`: `extra` is what an export carries off the machine.
        assert!(s.extra.is_empty(), "{:?}", s.extra);
    }

    #[test]
    fn text_size_is_rounded_to_a_slider_step_and_clamped_to_its_ends() {
        let read = |n: u64| {
            Settings::from_json_str(&format!(r#"{{"text_scale":{n}}}"#)).unwrap().text_scale
        };
        assert_eq!(read(84), 80);
        assert_eq!(read(85), 90, "a half step rounds up");
        assert_eq!(read(126), 130);
        assert_eq!(read(79), 80);
        assert_eq!(read(0), 80);
        assert_eq!(read(201), 200);
        assert_eq!(read(u32::MAX as u64), 200, "no overflow on the way to the clamp");
        assert_eq!(read(200), 200);
    }

    #[test]
    fn adopt_portable_leaves_the_text_size_alone() {
        let mut local = Settings::from_json_str(r#"{"text_scale":140}"#).unwrap();
        let mut incoming = an_incoming_file();
        incoming.text_scale = 90;
        local.adopt_portable_with(&incoming, |_| true);
        assert_eq!(local.text_scale, 140, "another machine's screen set this one's text");
    }

    #[test]
    fn stats_default_off_and_round_trip_as_a_named_key() {
        assert!(!Settings::default().show_stats);
        let s = Settings::from_json_str(r#"{"show_stats":true}"#).unwrap();
        assert!(s.show_stats);
        // Named, not `extra`: `extra` is what an export carries off the machine.
        assert!(s.extra.is_empty(), "{:?}", s.extra);
        let written = s.to_json_string().unwrap();
        assert!(written.contains(r#""show_stats": true"#), "{written}");
        assert!(Settings::from_json_str(&written).unwrap().show_stats);
    }

    #[test]
    fn adopt_portable_leaves_the_stats_switch_alone() {
        let mut local = Settings::from_json_str(r#"{"show_stats":true}"#).unwrap();
        let mut incoming = an_incoming_file();
        incoming.show_stats = false;
        local.adopt_portable_with(&incoming, |_| true);
        assert!(local.show_stats, "another machine switched this one's stats off");

        let mut local = Settings::default();
        incoming.show_stats = true;
        local.adopt_portable_with(&incoming, |_| true);
        assert!(!local.show_stats, "another machine switched this one's stats on");
    }

    #[test]
    fn parts_panel_defaults_visible_and_repairs_anything_else() {
        assert_eq!(Settings::default().parts_panel, "visible");
        let s = Settings::from_json_str(r#"{"parts_panel":"hidden"}"#).unwrap();
        assert_eq!(s.parts_panel, "hidden");
        // Named, not `extra`: `extra` is what an export carries off the machine.
        assert!(s.extra.is_empty(), "{:?}", s.extra);
        let written = s.to_json_string().unwrap();
        assert!(written.contains(r#""parts_panel": "hidden""#), "{written}");
        assert_eq!(Settings::from_json_str(&written).unwrap().parts_panel, "hidden");
        // A hand edit the page could not show lands on the default.
        for junk in [r#""Hidden""#, r#""off""#, r#""""#] {
            let s = Settings::from_json_str(&format!(r#"{{"parts_panel":{junk}}}"#)).unwrap();
            assert_eq!(s.parts_panel, "visible", "{junk}");
        }
    }

    #[test]
    fn adopt_portable_leaves_the_parts_panel_alone() {
        let mut local = Settings::from_json_str(r#"{"parts_panel":"hidden"}"#).unwrap();
        let mut incoming = an_incoming_file();
        incoming.parts_panel = "visible".into();
        local.adopt_portable_with(&incoming, |_| true);
        assert_eq!(local.parts_panel, "hidden", "another machine brought this one's panel back");

        let mut local = Settings::default();
        incoming.parts_panel = "hidden".into();
        local.adopt_portable_with(&incoming, |_| true);
        assert_eq!(local.parts_panel, "visible", "another machine hid this one's panel");
    }

    #[test]
    fn delete_when_watched_defaults_off_and_round_trips_as_a_named_key() {
        assert!(!Settings::default().delete_when_watched);
        let s = Settings::from_json_str(r#"{"delete_when_watched":true}"#).unwrap();
        assert!(s.delete_when_watched);
        assert!(s.extra.is_empty(), "{:?}", s.extra);
        let written = s.to_json_string().unwrap();
        assert!(written.contains(r#""delete_when_watched": true"#), "{written}");
        assert!(Settings::from_json_str(&written).unwrap().delete_when_watched);
    }

    #[test]
    fn adopt_portable_leaves_delete_when_watched_alone() {
        let mut local = Settings::default();
        let mut incoming = an_incoming_file();
        incoming.delete_when_watched = true;
        local.adopt_portable_with(&incoming, |_| true);
        assert!(!local.delete_when_watched, "another machine started this one deleting files");
        local.delete_when_watched = true;
        incoming.delete_when_watched = false;
        local.adopt_portable_with(&incoming, |_| true);
        assert!(local.delete_when_watched, "another machine switched this one's deleting off");
    }

    #[test]
    fn interface_picks_saved_from_the_settings_page_are_what_gets_written() {
        // `save_settings` defers to the file for the blocks the page holds a
        // stale copy of; these picks are the page's own, so they must not be.
        let disk = Settings::default();
        let mut sent =
            Settings::from_json_str(r#"{"show_stats":true,"parts_panel":"hidden"}"#).unwrap();
        sent.keep_view_of(&disk);
        sent.keep_machine_overrides_of(&disk);
        assert!(sent.show_stats);
        assert_eq!(sent.parts_panel, "hidden");
    }

    #[test]
    fn auto_clear_defaults_on() {
        assert!(Settings::default().auto_clear_removed);
        assert!(!Settings::from_json_str(r#"{"auto_clear_removed":false}"#).unwrap().auto_clear_removed);
    }

    #[test]
    fn app_update_check_defaults_on() {
        assert!(Settings::default().check_app_updates);
        assert!(!Settings::from_json_str(r#"{"check_app_updates":false}"#).unwrap().check_app_updates);
    }

    #[test]
    fn a_player_that_does_not_exist_here_is_not_adopted() {
        let mut local = Settings::from_json_str(r#"{"player_command":"smplayer"}"#).unwrap();
        local.adopt_portable_with(&an_incoming_file(), |cmd| cmd != "mpv --fs");
        assert_eq!(local.player_command, "smplayer", "the local player stays");
        assert_eq!(local.backfill_count, 120, "the rest of the archive still lands");
    }

    #[test]
    fn adopt_portable_keeps_this_machines_window_geometry() {
        let mut local = Settings::from_json_str(
            r#"{"window_width":1400,"window_height":900,"window_x":-40,"window_y":7}"#,
        )
        .unwrap();
        local.adopt_portable(&an_incoming_file());
        assert_eq!((local.window_width, local.window_height), (1400, 900));
        assert_eq!((local.window_x, local.window_y), (Some(-40), Some(7)));
        assert!(!local.window_maximized);
    }

    #[test]
    fn adopt_portable_keeps_this_machines_view_block() {
        let mut local = Settings::default();
        local.view.search = "local".into();
        local.view.hide_watched = true;
        local.adopt_portable(&an_incoming_file());
        assert_eq!(local.view.search, "local");
        assert!(local.view.hide_watched);
        assert!(local.view.grouped, "the archive's grouping chip came along");
    }

    #[test]
    fn adopt_portable_merges_extra_keys_rather_than_replacing_them() {
        let mut local = Settings::from_json_str(r#"{"only_here":1,"on_both":"local"}"#).unwrap();
        let mut incoming = an_incoming_file();
        incoming.extra.insert("on_both".into(), serde_json::json!("incoming"));

        local.adopt_portable(&incoming);
        assert_eq!(local.extra.get("only_here"), Some(&serde_json::json!(1)));
        assert_eq!(
            local.extra.get("from_the_other_machine"),
            Some(&serde_json::json!("kept")),
            "an unknown key from the archive was dropped"
        );
        assert_eq!(local.extra.get("on_both"), Some(&serde_json::json!("incoming")));
    }

    #[test]
    fn load_from_and_save_to_round_trip_outside_the_config_dir() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("settings.json");

        let mut s = Settings::default();
        s.player_command = "mpv".into();
        save_to(&path, &s).unwrap();

        assert_eq!(load_from(&path).unwrap().player_command, "mpv");
        // A file that is not there is the first-run case, not an error.
        assert_eq!(
            load_from(&dir.path().join("absent.json")).unwrap().player_command,
            ""
        );
    }
}
