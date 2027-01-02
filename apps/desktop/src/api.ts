// SPDX-License-Identifier: GPL-3.0-or-later
import { invoke, listen } from "./transport";
import { platform } from "./platform";
import type { MagazineAction, PenBook, PenChange, PressIssue, PressScreen, Desk, PaperDesign, NewspaperProof, EditionChange, Capabilities, PressSetupStatus, ExportConfig, CookbookBook, CookbookConfig, CookbookDelivery, CookbookIllustrated, CookbookIllustrateEvent, CookbookPatch, CookbookPicture, CookbookSaved, CookbookSend, RecipePreview, BookSearchReport, BackupReport, BookDetails, CatalogView, CoverChoice, CoverOffer, PreflightView, RestoreReport, Watched, BookRow, DailyConfig, DailyState, DayConfig, DayPreview, DeviceRow, DeviceShelf, PaperFormat, BookEdit, EditSource, ReaderEdited, ReaderBackup, ReaderLibrary, ReaderRemoved, ReaderRow, EditionPreview, EmailStatus, KoreaderPreview, KoreaderView, LlmCheck, LlmPullEvent, LlmRecommendation, MadePuzzleBook, PuzzleBookRequest, PuzzleBundleTarget, PuzzleKind, PuzzlePreview, PuzzleProgress, PuzzleSources, PuzzlesConfig, StoreFound, StorePick, StoreUpdate, ReaderServerStatus, SessionState, SiteStatus, HighlightsReport, HighlightsStatus, LibraryStatus, NextPaper, PapersView, PlaceRow, PlanRow, PreviewerStatus, ProgressEvent, MorgueDetail, MorgueHit, MorgueMonth, PutBack, ReadershipView, Rebuild, ReadingEntry, RunResult, DailyFinished, RunTarget, ScheduleStatus, SentKindle, Settings, Suggestions, ShelfStatus, SourcesStatus, UpgradeOf, UpgradesView, WritebackPatch, WritebackStatus, ShelvesConfig, ShelvesView, WirelessView } from "./types";

export interface RunRequest {
  id: string;
  path: string;
  cde: string | null;
  asin: string | null;
  upgrade_of?: UpgradeOf | null;
  cover?: CoverRequest;
  /** Its title, authors and series changed for this send. */
  details?: BookEdit | null;
}

export type CoverRequest = { kind: "generated" } | { kind: "image"; path: string } | null;

/** The cover a send asks for: the picked image's path, without the thumbnail the app shows. */
export function coverRequest(c: CoverChoice | null): CoverRequest {
  if (!c || c.kind === "own") return null;
  return c.kind === "image" ? { kind: "image", path: c.path } : { kind: c.kind };
}

export const api = {
  workshopPreview: (design: import("./Workshop").Design, paths: string[]) =>
    invoke<import("./Workshop").Proof>("workshop_preview", { design, paths }),
  workshopSave: (id: string, to: string) => invoke<void>("workshop_save", { id, to }),
  directorsCut: (path: string, design: import("./cutDesign").Design, to: string | null = null, fingerprint: string | null = null) =>
    invoke<import("./cutDesign").Proof>("directors_cut", { path, design, to, fingerprint }),
  appVersion: () => invoke<string>("app_version"),
  capabilities: () => invoke<Capabilities>("capabilities"),
  takePreloadedBooks: () => invoke<string[]>("take_preloaded_books"),
  takePreloadedTarget: () => invoke<string | null>("take_preloaded_target"),
  // `--daily` and `--kindle` start on their tabs; the Cookbook tab is never a start tab.
  startTab: () => invoke<"books" | "daily" | "kindle">("start_tab"),
  inspectBooks: (paths: string[]) => invoke<BookRow[]>("inspect_books", { paths }),
  /** The Books tab's library; `device` is the footer's Kindle, for "on this Kindle". */
  librarySearch: (query: string) => invoke<BookSearchReport>("library_search", { query }),
  libraryCatalog: (device: string | null) => invoke<CatalogView>("library_catalog", { device }),
  /** Small covers, as `[path, data URL]`. */
  libraryCovers: (paths: string[]) => invoke<[string, string | null][]>("library_covers", { paths }),
  /** What Deckle will do to a book, with the cover picked for it (Before you send). */
  bookPreflight: (path: string, cover: CoverChoice | null) => invoke<PreflightView>("book_preflight", { path, cover: coverRequest(cover) }),
  coverCandidates: (title: string, author: string, isbn: string | null) => invoke<CoverOffer[]>("cover_candidates", { title, author, isbn }),
  /** Fetches a picked Open Library cover; resolves to its path on this computer. */
  coverFetch: (large: string) => invoke<string>("cover_fetch", { large }),
  libraryFixDetails: (dir: string, details: BookDetails) => invoke<void>("library_fix_details", { dir, details }),
  libraryReadDetails: (dir: string) => invoke<BookDetails>("library_read_details", { dir }),
  librarySentKindles: () => invoke<SentKindle[]>("library_sent_kindles"),
  /** Online: only with Fill missing details on, or when the person `asked`. `null`: no record. */
  librarySuggestDetails: (dir: string, asked: boolean) => invoke<Suggestions | null>("library_suggest_details", { dir, asked }),
  libraryWatchSet: (dir: string | null) => invoke<string | null>("library_watch_set", { dir }),
  libraryWatchScan: () => invoke<Watched>("library_watch_scan"),
  /** The files bound, in order, into one book; resolves to its row (#22). */
  bindBooks: (paths: string[], title: string, author: string | null) => invoke<BookRow>("bind_books", { paths, title, author }),
  /** Web addresses, .webloc/.url link files or saved pages, each built into a book (slow: fetches). */
  importArticles: (targets: string[]) => invoke<BookRow[]>("import_articles", { targets }),
  listDevices: () => invoke<DeviceRow[]>("list_devices"),
  nameKindle: (syncId: string, name: string) => invoke<void>("name_kindle", { syncId, name }),
  /** How the paper goes to this Kindle, from the next edition on. */
  setKindlePaper: (syncId: string, paper: PaperFormat) => invoke<void>("set_kindle_paper", { syncId, paper }),
  previewerStatus: () => invoke<PreviewerStatus>("previewer_status"),
  getSettings: () => invoke<Settings>("get_settings"),
  setSettings: (settings: Settings) => invoke<void>("set_settings", { settings }),
  /** Changes only the cookbook's image key in the settings file. */
  setIllustrationsKey: (key: string) => invoke<void>("set_illustrations_key", { key }),
  runBooks: (books: RunRequest[], target: RunTarget) =>
    invoke<void>("run_books", { books, target }),
  /** Books Deckle didn't send, sorted, with their originals; reads every book once (slow over MTP the first time). */
  deviceUpgrades: (target: RunTarget) => invoke<UpgradesView>("device_upgrades", { target }),
  /** Rebuilds the Kindle's own DRM-free copies of these books as EPUBs, for books with no original here. */
  deviceRebuild: (target: RunTarget, files: string[]) => invoke<Rebuild[]>("device_rebuild", { target, files }),
  /** Undoes an upgrade: the kept copy goes back, Deckle's goes. */
  devicePutBack: (target: RunTarget, file: string) => invoke<PutBack>("device_put_back", { target, file }),
  librarySources: () => invoke<SourcesStatus>("library_sources"),
  librarySourcesSet: (findInCalibre: boolean, calibre: string | null, folders: string[]) =>
    invoke<SourcesStatus>("library_sources_set", { findInCalibre, calibre, folders }),
  planBooks: (books: RunRequest[], target: RunTarget) =>
    invoke<PlanRow[]>("plan_books", { books, target }),
  setDeviceOptions: (key: string, cdeOverride: "pdoc" | "ebok" | null, verifiedRealAsin: boolean) =>
    invoke<void>("set_device_options", { key, cdeOverride, verifiedRealAsin }),
  reveal: (path: string) => invoke<void>("reveal", { path }),
  /** Connected Kobos, PocketBooks and the reMarkable (the Devices tab). */
  readersList: () => invoke<ReaderRow[]>("readers_list"),
  readersLibrary: (key: string) => invoke<ReaderLibrary>("readers_library", { key }),
  readersRemove: (key: string, ids: string[]) => invoke<ReaderRemoved>("readers_remove", { key, ids }),
  /** Everything on the reader, into `into` or its folder under reader-backups/. */
  readersBackup: (key: string, into: string | null) => invoke<ReaderBackup>("readers_backup", { key, into }),
  readersLastBackup: (key: string) => invoke<string | null>("readers_last_backup", { key }),
  /** Changes a book's title, authors and series on the reader (a reMarkable: its name). */
  readersEdit: (key: string, id: string, edit: BookEdit) => invoke<ReaderEdited>("readers_edit", { key, id, edit }),
  /** Where a book on the Kindle can be rebuilt from with new details (reads the Kindle). */
  deviceEditSource: (target: RunTarget, file: string) => invoke<EditSource>("device_edit_source", { target, file }),

  // The library and the Kindle tab
  libraryStatus: () => invoke<LibraryStatus>("library_status"),
  librarySet: (root: string | null, autoAdd: boolean) => invoke<LibraryStatus>("library_set", { root, autoAdd }),
  /** Slow over MTP (a few seconds). */
  deviceBooks: (target: RunTarget) => invoke<DeviceShelf>("device_books", { target }),
  deviceRemove: (target: RunTarget, file: string) => invoke<string[]>("device_remove", { target, file }),
  /** Removes each file over one session; `[file, error]` for each that couldn't go. */
  deviceRemoveMany: (target: RunTarget, files: string[]) => invoke<[string, string][]>("device_remove_many", { target, files }),
  /** Every DRM-free book and its .sdr into a new folder under `into` (default: kindle-backups/). */
  deviceBackup: (target: RunTarget, into: string | null) => invoke<BackupReport>("device_backup", { target, into }),
  deviceRestore: (target: RunTarget, dir: string) => invoke<RestoreReport>("device_restore", { target, dir }),
  highlightsStatus: () => invoke<HighlightsStatus>("highlights_status"),
  highlightsSet: (folder: string | null, clippings: boolean) => invoke<HighlightsStatus>("highlights_set", { folder, clippings }),
  /** Reads the Kindle again (its own session) and writes what's new into the folder. */
  highlightsWrite: (target: RunTarget) => invoke<HighlightsReport>("highlights_write", { target }),
  /** Every looked-up word as an Anki CSV at `to`; resolves to how many words. */
  wordsAnki: (target: RunTarget, to: string) => invoke<number>("words_anki", { target, to }),
  readershipReport: (paper: string | null = null) => invoke<ReadershipView>("readership_report", { paper }),
  readershipApply: (id: string, paper: string | null = null) => invoke<ReadershipView>("readership_apply", { id, paper }),
  readershipDismiss: (id: string, paper: string | null = null) => invoke<ReadershipView>("readership_dismiss", { id, paper }),
  readershipSet: (on: boolean) => invoke<ReadershipView>("readership_set", { on }),
  interestsAccept: (key: string, paper: string | null = null) => invoke<ReadershipView>("interests_accept", { key, paper }),
  interestsDismiss: (key: string, paper: string | null = null) => invoke<ReadershipView>("interests_dismiss", { key, paper }),
  morgueMonth: (year: number, month: number) => invoke<MorgueMonth>("morgue_month", { year, month }),
  morgueSearch: (query: string) => invoke<MorgueHit[]>("morgue_search", { query }),
  morgueShow: (date: string) => invoke<MorgueDetail | null>("morgue_show", { date }),
  /** Queues the edition for the Kindle again; resolves to the queued file name. */
  morgueSend: (date: string) => invoke<string>("morgue_send", { date }),
  morgueOpen: (date: string) => invoke<void>("morgue_open", { date }),
  shelfStatus: () => invoke<ShelfStatus>("shelf_status"),
  shelfForget: () => invoke<ShelfStatus>("shelf_forget"),
  shelfSet: (on: boolean) => invoke<ShelfStatus>("shelf_set", { on }),
  /** Opens an https link in the default browser (webview links do not). */
  openLink: (url: string) => platform.openUrl(url),
  // The AI page's "On this computer" (local-model design §3)
  llmRecommended: () => invoke<LlmRecommendation>("llm_recommended"),
  llmCheck: (endpoint: string, model: string) => invoke<LlmCheck>("llm_check", { endpoint, model }),
  /** Downloads the model into Ollama; progress comes as `llm-pull` events. Resolves when it's over. */
  llmPull: (endpoint: string, model: string) => invoke<void>("llm_pull", { endpoint, model }),
  llmPullStop: () => invoke<void>("llm_pull_stop"),
  onLlmPull: (cb: (e: LlmPullEvent) => void): Promise<() => void> => listen<LlmPullEvent>("llm-pull", cb),
  // The Puzzles tab (Puzzles tab design §3)
  puzzlesKinds: () => invoke<PuzzleKind[]>("puzzles_kinds"),
  puzzlesSources: () => invoke<PuzzleSources>("puzzles_sources"),
  puzzlesPreview: (request: PuzzleBookRequest) => invoke<PuzzlePreview>("puzzles_preview", { request }),
  /** Makes the book into ~/Deckle/Puzzles; progress comes as `puzzles-progress` events. */
  puzzlesMake: (request: PuzzleBookRequest) => invoke<MadePuzzleBook>("puzzles_make", { request }),
  puzzlesList: () => invoke<MadePuzzleBook[]>("puzzles_list"),
  /** With `asBundle`, the target is an iPad's folder and the book goes as a `.decklepuzzles` bundle. */
  puzzlesSend: (path: string, target: RunTarget, replace: boolean, asBundle = false) => invoke<string>("puzzles_send", { path, target, replace, asBundle }),
  puzzlesBundleTargets: () => invoke<PuzzleBundleTarget[]>("puzzles_bundle_targets"),
  puzzlesSundayGet: (paper: string | null = null) => invoke<PuzzlesConfig>("puzzles_sunday_get", { paper }),
  puzzlesSundaySet: (config: PuzzlesConfig, paper: string | null = null) => invoke<PuzzlesConfig>("puzzles_sunday_set", { paper, config }),
  onPuzzlesProgress: (cb: (e: PuzzleProgress) => void): Promise<() => void> => listen<PuzzleProgress>("puzzles-progress", cb),
  onProgress: (cb: (e: ProgressEvent) => void): Promise<() => void> =>
    listen<ProgressEvent>("book-progress", cb),
  onRunFinished: (cb: () => void): Promise<() => void> => listen("run-finished", () => cb()),

  // The Daily tab
  dailyState: (paper: string | null = null) => invoke<DailyState>("daily_state", { paper }),
  /** Your papers: every paper's card, main first, and the household's named Kindles. */
  papersList: () => invoke<PapersView>("papers_list"),
  /** The bundled masthead faces that can't draw `title`, by key. */
  mastheadMissing: (title: string) => invoke<string[]>("masthead_missing", { title }),
  /** Writes papers/<slug>.toml; resolves to the slug. */
  paperCreate: (title: string, reader: string) => invoke<string>("paper_create", { title, reader }),
  dailySetup: () => invoke<DailyState>("daily_setup"),
  pressSetup: (paper: string | null, exportIndex: number, enabled: boolean, expected?: Pick<ExportConfig, "dir" | "format">) =>
    invoke<PressSetupStatus>("press_setup", { paper, exportIndex, enabled, expected: expected ?? null }),
  dailySave: (config: DailyConfig, paper: string | null = null) => invoke<DailyState>("daily_save", { config, paper }),
  dailyDayPreview: (day: DayConfig) => invoke<DayPreview>("daily_day_preview", { day }),
  geocode: (query: string) => invoke<PlaceRow[]>("geocode", { query }),
  readingList: () => invoke<ReadingEntry[]>("reading_list"),
  readingSave: (url: string) => invoke<string>("reading_save", { url }),
  readingRemove: (id: string) => invoke<boolean>("reading_remove", { id }),
  bookmarklet: () => invoke<string>("bookmarklet"),
  /** Desktop: writes the install page and opens it in the default browser (welcome design §4.2). */
  bookmarkletPageOpen: () => invoke<void>("bookmarklet_page_open"),
  recipeBookmarklet: () => invoke<string>("recipe_bookmarklet"),
  editionPreview: (paper: string | null = null) => invoke<EditionPreview | null>("edition_preview", { paper }),
  dailyRun: (send: boolean, paper: string | null, date: string | null) => invoke<void>("daily_run", { send, paper, date }),
  onDailyFinished: (cb: (r: DailyFinished) => void): Promise<() => void> =>
    listen<DailyFinished>("daily-finished", cb),
  scheduleGet: () => invoke<ScheduleStatus>("schedule_get"),
  scheduleSet: (at: string | null, paper: string | null = null) => invoke<ScheduleStatus>("schedule_set", { at, paper }),
  serialEvidence: (paper: string | null, revision: number, through: string, action: import("./evidence").Action) =>
    invoke<import("./evidence").Board>("serial_evidence", { paper, revision, through, action }),
  serialAtlas: (paper: string | null, revision: number, through: string) =>
    invoke<import("./serialMap").Event[]>("serial_atlas", { paper, revision, through }),
  serialProfiles: (paper: string | null, revision: number, through: string) =>
    invoke<import("./SerialProfiles").Profile[]>("serial_profiles", { paper, revision, through }),
  serialCollect: (paper: string | null, revision: number, to: string, range?: import("./serialPlan").CatchRange) =>
    invoke<void>("serial_collect", { paper, revision, to, range: range ?? null }),
  dailySerial: (paper: string | null, change: import("./serialPlan").SerialAction) =>
    invoke<import("./serialPlan").Run>("daily_serial", { paper, change }),
  dailyMagazine: (paper: string | null, change: MagazineAction & { revision: number; date: string }) =>
    invoke<PenBook>("daily_magazine", { paper, change }),
  dailyPen: (paper: string | null, change: PenChange | null = null) => invoke<PenBook>("daily_pen", { paper, change }),
  dailyPenPreview: (body: string) => invoke<string>("daily_pen_preview", { body }),
  dailyPress: (paper: string | null, date: string, snapshot: number | null, screen: PressScreen) =>
    invoke<PressIssue | null>("daily_press", { paper, date, snapshot, screen }),
  dailyPressPage: (paper: string | null, date: string, snapshot: number, id: number, index: number, large: boolean) =>
    invoke<string | null>("daily_press_page", { paper, date, snapshot, id, index, large }),
  dailyProof: (paper: string | null, date: string, snapshot: number | null, section: string | null, studio: PaperDesign | null = null, desk: Desk | null = null) =>
    invoke<NewspaperProof | null>("daily_proof", { paper, date, snapshot, section, studio, desk }),
  dailyEdit: (paper: string | null, date: string, change: EditionChange) => invoke<NextPaper>("daily_edit", { paper, date, change }),
  archivePage: (paper: string, date: string, page: number) =>
    invoke<import("./archivePage").ArchivePage>("time_machine", { paper, date, page }),
  archiveExport: (ids: string[], to: string) => invoke<void>("time_machine_export", { ids, to }),
  dailyNext: (paper: string | null = null) => invoke<NextPaper>("daily_next", { paper }),
  dailyNextRefresh: (paper: string | null = null) => invoke<NextPaper>("daily_next_refresh", { paper }),
  pressStop: (on: boolean, paper: string | null = null) => invoke<NextPaper>("press_stop", { on, paper }),
  emailStatus: (paper: string | null = null) => invoke<EmailStatus>("email_status", { paper }),
  /** Write-only: the keychain keeps it, nothing reads it back. */
  emailSetPassword: (password: string) => invoke<EmailStatus>("email_set_password", { password }),
  emailTest: (paper: string | null = null) => invoke<string>("email_test", { paper }),
  readerServerStatus: () => invoke<ReaderServerStatus>("reader_server_status"),
  shelvesStatus: () => invoke<ShelvesView>("shelves_status"),
  shelvesSet: (config: ShelvesConfig) => invoke<ShelvesView>("shelves_set", { config }),
  shelvesKoboOk: (key: string) => invoke<ShelvesView>("shelves_kobo_ok", { key }),
  shelvesApply: () => invoke<ShelvesView>("shelves_apply"),
  calibreWritebackStatus: () => invoke<WritebackStatus>("calibre_writeback_status"),
  calibreWritebackSet: (patch: WritebackPatch) => invoke<WritebackStatus>("calibre_writeback_set", { patch }),
  calibreWritebackConfirm: (keys: string[]) => invoke<WritebackStatus>("calibre_writeback_confirm", { keys }),
  calibreWritebackWrite: () => invoke<WritebackStatus>("calibre_writeback_write"),
  calibreCreateColumns: () => invoke<WritebackStatus>("calibre_create_columns"),
  /** Write-only: the keychain keeps it. */
  calibreSetPassword: (password: string) => invoke<WritebackStatus>("calibre_set_password", { password }),
  wirelessStatus: () => invoke<WirelessView>("wireless_status"),
  /** Write-only: `null` clears it. */
  wirelessSetPassword: (password: string | null) => invoke<WirelessView>("wireless_set_password", { password }),
  wirelessQueue: (reader: string, paths: string[]) => invoke<WirelessView>("wireless_queue", { reader, paths }),
  wirelessRemove: (reader: string, lpaths: string[]) => invoke<WirelessView>("wireless_remove", { reader, lpaths }),
  wirelessCancel: (id: string) => invoke<WirelessView>("wireless_cancel", { id }),
  koreaderStatus: (folder: string | null = null) => invoke<KoreaderView>("koreader_status", { folder }),
  koreaderPreview: (folder: string | null, source: string) => invoke<KoreaderPreview>("koreader_preview", { folder, source }),
  koreaderInstall: (folder: string | null, source: string) => invoke<KoreaderView>("koreader_install", { folder, source }),
  koreaderUpdate: (folder: string | null, name: string) => invoke<KoreaderView>("koreader_update", { folder, name }),
  koreaderRemove: (folder: string | null, name: string) => invoke<KoreaderView>("koreader_remove", { folder, name }),
  koreaderRollback: (folder: string | null, name: string) => invoke<KoreaderView>("koreader_rollback", { folder, name }),
  koreaderSetEnabled: (folder: string | null, name: string, on: boolean) => invoke<KoreaderView>("koreader_set_enabled", { folder, name, on }),
  koreaderSetPatches: (folder: string | null, on: boolean) => invoke<KoreaderView>("koreader_set_patches", { folder, on }),
  storeList: () => invoke<{ live: boolean; plugins: StorePick[] }>("koreader_store_list"),
  storeSearch: (text: string, updated: boolean) => invoke<StoreFound[]>("koreader_store_search", { text, updated }),
  storeReadme: (repo: string) => invoke<{ readme: string; latest: string | null }>("koreader_store_readme", { repo }),
  storeUpdates: (folder: string | null) => invoke<StoreUpdate[]>("koreader_store_updates", { folder }),
  /** Write-only: its MD5 is kept, nothing reads it back. */
  readerServerSetPassword: (password: string) => invoke<ReaderServerStatus>("reader_server_set_password", { password }),
  subscriptionsStatus: () => invoke<SiteStatus[]>("subscriptions_status"),
  /** Write-only: the keychain keeps it, nothing reads it back. */
  subscriptionSetPassword: (site: string, password: string) => invoke<SiteStatus[]>("subscription_set_password", { site, password }),
  subscriptionTest: (site: string) => invoke<SessionState>("subscription_test", { site }),
  subscriptionForget: (site: string) => invoke<SiteStatus[]>("subscription_forget", { site }),

  // The Cookbook tab. Preview reads a page and writes nothing; add is the one call that commits.
  cookbookPreview: (target: string) => invoke<RecipePreview>("cookbook_preview", { target }),
  cookbookAdd: (target: string, chapter: string | null, note: string | null, picture: CookbookPicture | null) =>
    invoke<CookbookSaved>("cookbook_add", { target, chapter, note, picture }),
  cookbookBook: () => invoke<CookbookBook>("cookbook_book"),
  cookbookUpdate: (id: string, patch: CookbookPatch) => invoke<CookbookSaved>("cookbook_update", { id, patch }),
  cookbookRemove: (id: string) => invoke<void>("cookbook_remove", { id }),
  cookbookSaveConfig: (cfg: CookbookConfig) => invoke<void>("cookbook_save_config", { cfg }),
  cookbookSendNow: () => invoke<CookbookSend>("cookbook_send_now"),
  /** Builds the book; resolves to the EPUB's path. */
  cookbookPreviewBook: () => invoke<string>("cookbook_preview_book"),
  cookbookDelivery: () => invoke<CookbookDelivery>("cookbook_delivery"),
  cookbookSetKindle: (id: string, on: boolean) => invoke<void>("cookbook_set_kindle", { id, on }),
  /** Draws one recipe's picture (`id`) or every recipe's (`all`); progress comes as `cookbook-illustrate` events. */
  cookbookIllustrate: (id: string | null, all: boolean, redraw: boolean) => invoke<CookbookIllustrated>("cookbook_illustrate", { id, all, redraw }),
  cookbookIllustrateStop: () => invoke<void>("cookbook_illustrate_stop"),
  onCookbookIllustrate: (cb: (e: CookbookIllustrateEvent) => void): Promise<() => void> =>
    listen<CookbookIllustrateEvent>("cookbook-illustrate", cb),
};
