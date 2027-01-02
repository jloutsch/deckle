// SPDX-License-Identifier: GPL-3.0-or-later
import { createPortal } from "react-dom";
import { Serial } from "./Serial";
import { SundayMagazine } from "./SundayMagazine";
import TimeMachine from "./TimeMachine";
import { EditorsPen } from "./EditorsPen";
// The Daily tab (Daily design §5c, Daily tab redesign §2–3), in tabs: Next edition (the paper so
// far, when it goes to press, a link box and the week), Sections, Reading, Editions and Delivery,
// all backed by digest.toml and the CLI. The paper switcher picks which paper they work on.
import { useCapabilities } from "./capabilities";
import type { SettingsPage } from "./settingsIndex";
import Unavailable from "./web/Unavailable";
import { SMTP_ENV, passwordReason } from "./web/gates";
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { setupSavedExport, setupWithRefresh } from "./pressView";
import { debounce, saveQueue } from "./saveQueue";
import PressRoom from "./PressRoom";
import EditorialDesk from "./EditorialDesk";
import DesignStudio from "./DesignStudio";
import { isSunday, styleFor } from "./design";
import SectionsTab from "./SectionsTab";
import type { Change } from "./SectionsTab";
import { platform } from "./platform";
import { api } from "./api";
import { dailyRuns, resultFor } from "./dailyRun";
import BookmarkletInstall from "./BookmarkletInstall";
import { ROOMS, goesLine, stopLine, toggleDay } from "./dailyRooms";
import PaperSheet from "./PaperSheet";
import type { Room } from "./dailyRooms";
import Icon from "./Icon";
import { reorder, setBudget } from "./pagePlan";
import PressCard from "./PressCard";
import PaperSwitcher from "./PaperSwitcher";
import Readership from "./Readership";
import EveryEdition from "./EveryEdition";
import Shelf from "./Shelf";
import ThisWeek from "./ThisWeek";
import TomorrowsPaper from "./TomorrowsPaper";
import DeliveryTab from "./DeliveryTab";
import { exportParts, remarkablePart } from "./exportsView";
import { anyKindleHint } from "./papersView";
import { keepUnfinished, savable } from "./subscriptions";
import type { EditionChange, ExportConfig, PressSetupStatus, DailyConfig, DailyState, Day, EditionPreview, EmailConfig, EmailStatus, NextPaper, PagePlanRow, PapersView, ReadershipView, ReadingEntry, RunResult } from "./types";
import { DEFAULT_EMAIL } from "./types";
import { useT } from "./i18n";
import { editionMissedOn, notSent, runFailed, summary } from "./runResult";

/** Amazon's Manage Your Content and Devices: the approved-sender list and the emailed Docs. */
const MYCD = "https://www.amazon.com/mycd";

function counts(r: RunResult, send: boolean): { title: string; items: number; unavailable: string | null }[] {
  const build = send ? r.report?.build : r.report;
  return build?.sections ?? [];
}

function host(url: string | null): string {
  if (!url) return "";
  try {
    return new URL(url).host.replace(/^www\./, "");
  } catch {
    return url;
  }
}

export default function DailyView({
  rooms,
  onNotice,
  initialRoom,
  onRoomTaken,
  onOpenSettings,
}: {
  rooms?: HTMLElement | null;
  onNotice: (m: string) => void;
  /** A room to open on (the Cookbook's Delivery note links to Delivery); `onRoomTaken` says it was used. */
  initialRoom?: Room | null;
  onRoomTaken?: () => void;
  /** Opens a Settings page (the paper's AI editor points at Settings → AI). */
  onOpenSettings?: (page: SettingsPage) => void;
}) {
  const caps = useCapabilities();
  const t = useT();
  const labels: Partial<Record<Room, string>> = {
    today: t("edition.next"), press: t("pressRoom.title"), desk: t("desk.title"),
    magazine: t("mag.title"), pen: t("pen.title"), design: t("studio.title"),
  };
  const [state, setState] = useState<DailyState | null>(null);
  const [draft, setDraft] = useState<DailyConfig | null>(null);
  // Saving as you go (Daily tab redesign §4): the newest edit is in draftRef; `seq` counts edits,
  // so a save that lands after newer typing leaves the typing alone.
  const draftRef = useRef<DailyConfig | null>(null);
  const seq = useRef(0);
  const [saving, setSaving] = useState(false);
  const [planStale, setPlanStale] = useState(false);
  const failed = useRef<string | null>(null);
  const [preview, setPreview] = useState<EditionPreview | null>(null);
  // Kept above the tab (#25), so leaving it during a run loses neither the run nor its result.
  const dailyRun = useSyncExternalStore(dailyRuns.subscribe, dailyRuns.get);
  const running = dailyRun.running;
  const [reading, setReading] = useState<ReadingEntry[]>([]);
  const [saveUrl, setSaveUrl] = useState("");
  const [saveMsg, setSaveMsg] = useState<string | null>(null);
  const [next, setNext] = useState<NextPaper | null>(null);
  const [time, setTime] = useState("05:30");
  const [emailStatus, setEmailStatus] = useState<EmailStatus | null>(null);
  const [password, setPassword] = useState("");
  const [emailMsg, setEmailMsg] = useState<{ text: string; ok: boolean } | null>(null);
  const [testing, setTesting] = useState(false);
  const [photoPiece, setPhotoPiece] = useState<{ id: string; index: number }>();
  const [room, setRoom] = useState<Room>(initialRoom ?? "today");
  useEffect(() => {
    if (initialRoom) onRoomTaken?.();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const [readership, setReadership] = useState<ReadershipView | null>(null);
  const [sheetOpen, setSheetOpen] = useState(false);
  const [pressBusy, setPressBusy] = useState(false);
  const pressBusyRef = useRef(false);
  // Your papers (many papers §7): the selected paper is the one every room works on
  const [papers, setPapers] = useState<PapersView | null>(null);
  const [paper, setPaper] = useState("main");
  const arg = paper === "main" ? null : paper;
  const isMain = paper === "main";

  const loadPapers = useCallback(() => {
    api.papersList().then(setPapers).catch(() => setPapers(null));
  }, []);

  const load = useCallback(
    async (s?: DailyState) => {
      const st = s ?? (await api.dailyState(arg));
      setState(st);
      draftRef.current = st.config ? structuredClone(st.config) : null;
      setDraft(draftRef.current);
      api.emailStatus(arg).then(setEmailStatus).catch(() => {});
    },
    [arg],
  );

  // Tomorrow's paper: recomputed from local files often; headlines fetched on open and focus only
  // Ignore a slow refresh from an earlier paper or from before an edit.
  const generation = useRef(0);
  const [editing, setEditing] = useState(false);
  const loadNext = useCallback(() => {
    const token = generation.current;
    api
      .dailyNext(arg)
      .then((n) => {
        if (token !== generation.current) return;
        setNext(n);
        setPlanStale(false);
      })
      .catch(() => {});
  }, [arg]);
  const refreshNext = useCallback(() => {
    const token = generation.current;
    api.dailyNextRefresh(arg).then((n) => {
      if (token === generation.current) setNext(n);
    }).catch(() => {});
  }, [arg]);

  const editEdition = async (change: EditionChange) => {
    if (!next || editing || running) return false;
    const token = ++generation.current;
    setEditing(true);
    try {
      const updated = await api.dailyEdit(arg, next.date, change);
      if (token === generation.current) setNext(updated);
      return token === generation.current;
    } catch (error) {
      onNotice(String(error));
      if (token === generation.current) {
        generation.current++;
        loadNext();
      }
      return false;
    } finally {
      if (token === generation.current) generation.current++;
      setEditing(false);
    }
  };

  const refreshSide = useCallback(() => {
    api.editionPreview(arg).then(setPreview).catch(() => {});
    api.readingList().then(setReading).catch(() => {});
    api.readershipReport(arg).then(setReadership).catch(() => setReadership(null));
    loadNext();
  }, [arg, loadNext]);
  const refreshSideRef = useRef(refreshSide);
  refreshSideRef.current = refreshSide;

  // A run finishing (App hears it, even with the tab closed) refreshes what it changed.
  // A result already there when the tab opens is left to the tab's own first load.
  const finished = dailyRun.result;
  const seen = useRef(finished);
  useEffect(() => {
    if (!finished || finished === seen.current) return;
    seen.current = finished;
    refreshSideRef.current();
  }, [finished]);

  // Everything below follows the selected paper.
  useEffect(() => {
    load();
    loadPapers();
    refreshSide();
    refreshNext();
    const onFocus = () => refreshNext();
    window.addEventListener("focus", onFocus);
    const tick = setInterval(() => {
      if (document.visibilityState === "visible") loadNext();
    }, 60_000);
    return () => {
      window.removeEventListener("focus", onFocus);
      clearInterval(tick);
    };
  }, [load, loadPapers, refreshSide, refreshNext, loadNext]);

  // The press time shown is the selected paper's: its installed job, else its file's
  useEffect(() => {
    const card = papers?.papers.find((p) => p.slug === paper);
    api
      .scheduleGet()
      .then((s) => {
        const job = s.papers?.find((p) => p.slug === paper);
        setTime(job?.at ?? card?.at ?? (isMain && s.at ? s.at : "05:30"));
      })
      .catch(() => {});
  }, [paper, papers, isMain]);

  // What a save needs that changes between renders
  const live = useRef({ paper, papers, next, state, onNotice, loadNext, loadPapers });
  live.current = { paper, papers, next, state, onNotice, loadNext, loadPapers };

  // One save at a time, of the newest config, to the paper it was made on
  const queue = useRef(
    saveQueue<{ c: DailyConfig; slug: string }>(
      async ({ c, slug }) => {
        const at = seq.current;
        const { papers: ps, next: n, state: before } = live.current;
        const daysBefore = (before?.config?.schedule?.days ?? []).join();
        const st = await api.dailySave(savable(c), slug === "main" ? null : slug);
        if (slug !== live.current.paper) return;
        setState(st);
        if (seq.current === at && st.config) {
          draftRef.current = structuredClone(keepUnfinished(st.config, c));
          setDraft(draftRef.current);
        }
        // New days move an installed job: it's reinstalled with them.
        const card = ps?.papers.find((p) => p.slug === slug);
        if (card?.installed && n?.press.at && (c.schedule?.days ?? []).join() !== daysBefore) {
          await api.scheduleSet(n.press.at, slug === "main" ? null : slug);
        }
      },
      (e) => {
        failed.current = String(e);
        live.current.onNotice(String(e));
      },
      () => {
        setSaving(false);
        live.current.loadNext();
        live.current.loadPapers();
      },
    ),
  ).current;

  const push = (c: DailyConfig) => {
    failed.current = null;
    setSaving(true);
    setPlanStale(true);
    return queue.push({ c, slug: live.current.paper });
  };
  const typing = useRef(debounce(() => draftRef.current && push(draftRef.current), 500)).current;
  const closeSheet = useCallback(() => {
    typing.flush();
    setSheetOpen(false);
  }, [typing]);
  useEffect(() => () => typing.flush(), [typing]);

  /** An edit: switches and menus save at once, typing once it pauses (or the field is left). */
  const change: Change = (f, how = "now") => {
    const d = draftRef.current;
    if (!d || pressBusyRef.current) return;
    const c = f(structuredClone(d));
    draftRef.current = c;
    setDraft(c);
    seq.current++;
    if (how === "typing") typing.call();
    else {
      typing.cancel();
      push(c);
    }
  };
  /** The old in-place style: `f` edits a copy. */
  const edit = (f: (c: DailyConfig) => void, how: "now" | "typing" = "typing") =>
    change((c) => {
      f(c);
      return c;
    }, how);
  /** Saves now (a config, or the newest edits) and says whether it worked. */
  const saveNow = async (c?: DailyConfig): Promise<boolean> => {
    typing.cancel();
    if (c) {
      draftRef.current = c;
      setDraft(c);
      seq.current++;
    }
    if (!draftRef.current) return false;
    await push(draftRef.current);
    return failed.current === null;
  };

  const setupPress = async (index: number, folder: ExportConfig, enabled: boolean): Promise<PressSetupStatus> => {
    if (pressBusyRef.current) throw new Error("Setup is already running.");
    pressBusyRef.current = true;
    setPressBusy(true);
    const slug = live.current.paper;
    const paperArg = slug === "main" ? null : slug;
    try {
      return await setupWithRefresh(
        () => setupSavedExport(index, folder, enabled, async () => {
          typing.flush();
          await queue.drain();
          return failed.current === null;
        },
          () => live.current.paper === slug ? draftRef.current?.export ?? [] : [],
          (i, on, expected) => api.pressSetup(paperArg, i, on, expected)),
        async () => {
          const st = await api.dailyState(paperArg);
          if (live.current.paper !== slug) return false;
          setState(st);
          draftRef.current = st.config ? structuredClone(st.config) : null;
          setDraft(draftRef.current);
          return !!st.config && !st.error;
        },
        () => { failed.current = null; },
      );
    } finally {
      pressBusyRef.current = false;
      setPressBusy(false);
    }
  };

  const switchPaper = (slug: string) => {
    generation.current++;
    setNext(null);
    setPaper(slug);
  };

  const choosePaper = (slug: string) => {
    if (slug === paper || pressBusyRef.current) return;
    typing.flush();
    switchPaper(slug);
  };

  const editEmail = (f: (e: EmailConfig) => void, how: "now" | "typing" = "typing") =>
    edit((c) => {
      c.email = c.email ?? { ...DEFAULT_EMAIL };
      f(c.email);
    }, how);

  // The keychain entry is named after the saved username and host, so unsaved edits go first.
  const savePassword = async () => {
    if (!password) return;
    if (!(await saveNow())) return;
    try {
      setEmailStatus(await api.emailSetPassword(password));
      setEmailMsg({ text: "Password saved in the system keychain.", ok: true });
    } catch (e) {
      setEmailMsg({ text: String(e), ok: false });
    }
    setPassword("");
  };

  const sendTest = async () => {
    if (testing) return;
    if (!(await saveNow())) return;
    setTesting(true);
    setEmailMsg(null);
    try {
      setEmailMsg({ text: await api.emailTest(arg), ok: true });
    } catch (e) {
      setEmailMsg({ text: String(e), ok: false });
    }
    setTesting(false);
  };

  const run = async (send: boolean, slug = paper) => {
    if (running || editing || !(await saveNow())) return;
    if (!dailyRuns.start(send ? "send" : "preview", slug)) return;
    api.dailyRun(send, slug === "main" ? null : slug, send ? null : next?.date ?? null).catch((e) => {
      dailyRuns.fail();
      onNotice(String(e));
    });
  };

  const addReading = async () => {
    if (!saveUrl.trim()) return;
    try {
      setSaveMsg(await api.readingSave(saveUrl));
      setSaveUrl("");
      refreshSide();
    } catch (e) {
      setSaveMsg(String(e));
    }
  };

  const setScheduleOn = async (on: boolean, at = time) => {
    try {
      await api.scheduleSet(on ? at : null, arg);
      loadNext();
      loadPapers();
      load();
    } catch (e) {
      onNotice(String(e));
    }
  };

  const createPaper = async (title: string, reader: string): Promise<boolean> => {
    typing.flush();
    try {
      const slug = await api.paperCreate(title, reader);
      switchPaper(slug);
      setRoom("sections");
      return true;
    } catch (e) {
      onNotice(String(e));
      return false;
    }
  };

  const toggleDayOn = (d: Day) => change((c) => ({ ...c, schedule: { ...c.schedule, days: toggleDay(c.schedule?.days ?? [], d) } }));

  const stopPresses = async (on: boolean) => {
    try {
      const token = generation.current;
      const updated = await api.pressStop(on, arg);
      if (token === generation.current) setNext(updated);
    } catch (e) {
      onNotice(String(e));
    }
  };

  if (!state) return <div className="daily" />;

  if (!state.exists) {
    return (
      <div className="daily">
        <section className="card setup">
          <h2>Your morning paper</h2>
          <p>
            Every morning Deckle builds a newspaper for your Kindle: the weather, local news, your feeds and the articles you
            saved, whole and with their photos. Nothing goes through a server.
          </p>
          <button className="primary" onClick={() => api.dailySetup().then((s) => load(s)).catch((e) => onNotice(String(e)))}>
            Set up your paper
          </button>
        </section>
      </div>
    );
  }

  // A run's result shows on the paper it was for.
  const result = resultFor(dailyRun, paper);

  const switcher = papers && (
    <PaperSwitcher view={papers} selected={paper} onSelect={choosePaper} onSettings={() => setSheetOpen(true)} onCreate={createPaper} />
  );
  const paperNotes = papers ? [anyKindleHint(papers.papers), ...papers.notes].filter((n): n is string => !!n) : [];
  const mainTitle = papers?.papers[0]?.title ?? "the main paper";

  if (!draft) {
    return (
      <div className="daily">
        {switcher}
        <section className="card">
          <h2>{isMain ? "digest.toml" : `papers/${paper}.toml`} has a problem</h2>
          <p className="fail">{state.error}</p>
          {caps.reveal && (
            <button className="ghost" onClick={() => api.reveal(state.config_path)}>
              Show the file
            </button>
          )}
        </section>
      </div>
    );
  }

  // Page plan edits save at once, on the newest config. A move or budget waits while a save
  // runs and until the plan is rebuilt from it, so its rows match the file.
  const planLocked = saving || planStale || !next;
  const planSave = (f: (c: DailyConfig) => DailyConfig) => {
    if (planLocked) return;
    change(f);
  };
  const planMove = (from: number, to: number) => planSave((c) => (next ? reorder(c, next.plan, from, to) : c));
  const planBudget = (row: PagePlanRow, n: number) => planSave((c) => setBudget(c, row, n));
  const planToggle = (row: PagePlanRow, on: boolean) =>
    planSave((c) => ({ ...c, sections: on ? [...c.sections, row.kind] : c.sections.filter((x) => x !== row.kind) }));

  const emailBody = (
    <section className="email-card" aria-label="Email to Kindle">
      <p className="muted small">
        The morning paper arrives over Wi-Fi with no cable: Deckle emails it to your Kindle's Send-to-Kindle address from your
        own mail account. If an email fails, the paper waits for USB as before.
      </p>
      {!isMain && <p className="muted small">It goes from the mail account set on {mainTitle}.</p>}
      <div className="grid2">
        <label>
          <span className="label">{isMain ? "Kindle address" : "Send to"}</span>
          <input value={draft.email?.to ?? ""} placeholder="you_ABC123@kindle.com" spellCheck={false} onChange={(e) => editEmail((m) => (m.to = e.target.value))} />
        </label>
        {isMain && (<>
        <label>
          <span className="label">From</span>
          <input value={draft.email?.from ?? ""} placeholder="you@example.com" spellCheck={false} onChange={(e) => editEmail((m) => (m.from = e.target.value))} />
        </label>
        <label>
          <span className="label">SMTP server</span>
          <input value={draft.email?.smtp_host ?? ""} placeholder="smtp.gmail.com" spellCheck={false} onChange={(e) => editEmail((m) => (m.smtp_host = e.target.value))} />
        </label>
        <label>
          <span className="label">Port</span>
          <select value={draft.email?.smtp_port ?? 587} onChange={(e) => editEmail((m) => (m.smtp_port = Number(e.target.value)), "now")}>
            <option value={587}>587 (STARTTLS)</option>
            <option value={465}>465 (TLS)</option>
          </select>
        </label>
        <label>
          <span className="label">Username</span>
          <input value={draft.email?.username ?? ""} placeholder="you@example.com" spellCheck={false} onChange={(e) => editEmail((m) => (m.username = e.target.value))} />
        </label>
        <div>
          <span className="label">Password</span>
          {!caps.keychain ? (
            <Unavailable reason={passwordReason(SMTP_ENV)} />
          ) : (
          <form
            className="save-row"
            onSubmit={(e) => {
              e.preventDefault();
              savePassword();
            }}
          >
            <input
              type="password"
              autoComplete="new-password"
              value={password}
              placeholder={emailStatus?.has_password ? "Saved in the keychain" : "App password"}
              onChange={(e) => setPassword(e.target.value)}
            />
            <button className="ghost" type="submit" disabled={!password}>
              {emailStatus?.has_password ? "Replace" : "Save"}
            </button>
          </form>
          )}
        </div>
        </>)}
      </div>
      <label className="check">
        <input type="checkbox" checked={!!draft.email?.usb_too} onChange={(e) => editEmail((m) => (m.usb_too = e.target.checked), "now")} />
        Also send it over USB when the email goes out (two copies on the Kindle)
      </label>
      <label className="check">
        <input type="checkbox" checked={!!draft.email?.pdf} onChange={(e) => editEmail((m) => (m.pdf = e.target.checked), "now")} />
        Send it as a PDF to write on (a Kindle Scribe's pen writes straight on the pages; no Word Wise, fixed text size)
      </label>
      <div className="paper-actions">
        <button className="ghost" disabled={testing || !emailStatus?.configured || !emailStatus?.has_password} onClick={sendTest}>
          {testing ? "Sending…" : "Send a test"}
        </button>
        {emailStatus && !emailStatus.configured && (
          <span className="muted small">{isMain ? "Fill in the addresses and server first." : `Fill in Send to, and the account on ${mainTitle}.`}</span>
        )}
      </div>
      {emailMsg && <p className={`small ${emailMsg.ok ? "" : "fail"}`}>{emailMsg.text}</p>}
      <p className="muted small">
        Add the From address to Amazon's Approved Personal Document E-mail List (Manage Your Content and Devices → Preferences →
        Personal Document Settings), or Amazon drops the email. Gmail and iCloud need an app password.
        {caps.keychain && " The password is kept in the system keychain, never in digest.toml."}
      </p>
      <p className="muted small">
        Emailed papers collect in your Kindle's Docs: Deckle can't remove them, so the "keep" setting only applies over USB. Clear
        old ones in{" "}
        <button className="link" onClick={() => api.openLink(MYCD).catch(() => {})}>
          Manage Your Content and Devices
        </button>
      </p>
    </section>
  );
  const saveBox = (
    <form
      className="save-row"
      onSubmit={(e) => {
        e.preventDefault();
        addReading();
      }}
    >
      <input type="url" placeholder="Paste a link (https://…)" value={saveUrl} onChange={(e) => setSaveUrl(e.target.value)} spellCheck={false} aria-label="A link to save" />
      <button className="ghost" type="submit" disabled={!saveUrl.trim()}>
        Save
      </button>
    </form>
  );
  const chooseRoom = (key: Room) => { setPhotoPiece(undefined); setRoom(key); };
  const roomLabel = (r: (typeof ROOMS)[number]) => "titleKey" in r ? t(r.titleKey) : labels[r.key] ?? r.title;
  const waiting = reading.filter((e) => e.state === "pending").length;

  return (
    <div className="daily-view">
      <nav className="kindle-tabs daily-tabs" aria-label="Daily">
        {switcher}
        <select className="room-picker" aria-label="Daily section" disabled={pressBusy} value={room} onChange={e=>chooseRoom(e.target.value as Room)}>
          {ROOMS.map(r=><option key={r.key} value={r.key}>{roomLabel(r)}</option>)}
        </select>
        {rooms && createPortal(<nav aria-label="Daily sections">
          <h3>Daily</h3>
          {ROOMS.map(r=><button key={r.key} disabled={pressBusy} className="nav-item" aria-current={room === r.key ? "page" : undefined} onClick={()=>chooseRoom(r.key)}>
            {roomLabel(r)}
          </button>)}
        </nav>, rooms)}
      </nav>

      <div className="daily">
        {paperNotes.map((n) => (
          <p key={n} className="warn small">
            {n}
          </p>
        ))}
        {room === "today" && (
          <TomorrowsPaper
            key={paper + next?.date}
            next={next}
            paper={arg}
            masthead={(next && !next.locked && styleFor(draft, isSunday(next.date)).face) || draft.masthead}
            onSections={() => setRoom("sections")}
            locked={planLocked || editing || !!running || pressBusy}
            onChange={editEdition}
          >
            <PressCard
              editing={editing}
              press={next?.press ?? null}
              time={time}
              days={draft.schedule?.days ?? []}
              goes={goesLine(draft)}
              running={running}
              onTime={setTime}
              onSchedule={setScheduleOn}
              onDay={toggleDayOn}
              onRestart={() => stopPresses(false)}
              onStop={() => stopPresses(true)}
              onRun={run}
              onDelivery={() => setRoom("delivery")}
            >
              {result && (
                <div className={`run-result ${runFailed(result.r) ? "fail" : "ok"}`}>
                  <div>{summary(result.r, result.send)}</div>
                  {result.send &&
                    editionMissedOn(result.r).map((d) => (
                      <p key={d}>{t(d === "kindle" ? "daily.run.missedKindle" : "daily.run.missedReader")}</p>
                    ))}
                  {result.send && notSent(result.r.report).length > 0 && (
                    <div className="not-sent">
                      <ul>
                        {notSent(result.r.report).map((n) => (
                          <li key={n.name}>{t("daily.run.notSent", { name: n.name, why: n.why })}</li>
                        ))}
                      </ul>
                      <p className="muted small">{t("daily.run.notSentNote")}</p>
                    </div>
                  )}
                  <div className="section-counts">
                    {counts(result.r, result.send).map((s) => (
                      <span key={s.title} className={s.unavailable && s.items === 0 ? "warn" : ""} title={s.unavailable ?? ""}>
                        {s.title} {s.items}
                      </span>
                    ))}
                  </div>
                  {result.r.log && <pre className="log">{result.r.log}</pre>}
                </div>
              )}
              <p className="muted small">
                {preview ? `Last built ${preview.title.replace(/^.*— /, "")}` : "No edition built yet."}
                {preview && preview.outbox > 0 && ` · ${preview.outbox} waiting for your Kindle`}
                {preview && caps.reveal && (
                  <>
                    {" · "}
                    <button className="link" onClick={() => api.reveal(preview.file)}>
                      Show file
                    </button>
                  </>
                )}
                {preview && caps.web && (
                  <>
                    {" · "}
                    <button className="link" onClick={() => platform.afterSave(preview.file)}>
                      Download
                    </button>
                  </>
                )}
              </p>
            </PressCard>

            <section className="card" aria-label={t("edition.save")}>
              <h3>{t("edition.save")}</h3>
              {isMain ? (
                <>
                  {saveBox}
                  {saveMsg && <p className="muted small">{saveMsg}</p>}
                  <p className="muted small">
                    {waiting === 0 ? "Nothing saved yet." : t("edition.waiting", { count: waiting })}{" "}
                    <button className="link" onClick={() => setRoom("reading")}>
                      Your Reading
                    </button>
                  </p>
                </>
              ) : (
                <p className="muted small">Saved links go to {mainTitle}.</p>
              )}
            </section>

            {next && <ThisWeek week={next.week} stop={stopLine(readership)} onAllEditions={() => setRoom("editions")} />}
          </TomorrowsPaper>
        )}

        {room === "editions" && (
          <>
            <Readership key={paper} paper={arg} onApplied={() => load().then(loadNext)} />

            {isMain ? (
              <EveryEdition
                disabled={planLocked}
                building={running !== null}
                onFolder={(folder) => planSave((c) => ({ ...c, morgue: { keep_days: c.morgue?.keep_days ?? 365, folder } }))}
              />
            ) : (
              <section className="card">
                <h3>Every edition</h3>
                <p className="muted small">The app shows {mainTitle}'s editions for now. This paper's are kept in its own folder in the Morgue.</p>
              </section>
            )}
          </>
        )}

        {room === "reading" && !isMain && (
          <section className="card">
            <h3>Your Reading</h3>
            <p className="muted small">Saved articles go to {mainTitle}.</p>
          </section>
        )}

        {room === "reading" && isMain && (
          <>
            <section className="card">
              <h3>Your Reading</h3>
              <p className="muted small">Save an article now; it's in tomorrow's paper, whole. Over {draft.reading.long_read_words.toLocaleString()} words, it comes as its own book.</p>
              {saveBox}
              {saveMsg && <p className="muted small">{saveMsg}</p>}
              {reading.length > 0 && (
                <ul className="reading">
                  {reading.map((e) => (
                    <li key={e.id}>
                      <span className={`state ${e.state}`}>{e.state === "book" ? "own book" : e.state}</span>
                      <span className="what" title={e.url ?? e.file ?? ""}>
                        {e.title ?? host(e.url) ?? e.file}
                        {e.title && <span className="muted"> · {host(e.url)}</span>}
                        {e.note && e.state !== "printed" && <span className="muted"> · {e.note}</span>}
                      </span>
                      <button className="icon small" aria-label="Remove" onClick={() => api.readingRemove(e.id).then(refreshSide)}>
                        <Icon name="x" size={14} />
                      </button>
                    </li>
                  ))}
                </ul>
              )}
              <div className="row-pair">
                <div>
                  <div className="label">Inbox folder</div>
                  <div className="mono">{draft.reading.inbox}</div>
                  <p className="muted small">Drop links or saved pages here. Point it at iCloud Drive to save from your phone.</p>
                </div>
                <button
                  className="ghost"
                  onClick={async () => {
                    const dir = await platform.pickFolder({});
                    if (typeof dir === "string") change((c) => ({ ...c, reading: { ...c.reading, inbox: dir } }));
                  }}
                >
                  Change…
                </button>
              </div>
              <BookmarkletInstall which="paper" onNotice={onNotice} />
            </section>

            <Shelf inPaper={draft.sections.includes("shelf")} />
          </>
        )}

        {room === "delivery" && <DeliveryTab key={paper} draft={draft} change={change} emailBody={emailBody} setupPress={setupPress} pressBusy={pressBusy} mainTitle={isMain ? null : mainTitle} />}

        {room === "press" && (next ?
          <PressRoom openPhotos={(id, index) => { const magazine = id.startsWith("magazine:"); setPhotoPiece({ id: id.replace(/^magazine:/, ""), index }); setRoom(magazine ? "magazine" : "pen"); }} key={JSON.stringify([paper, next.date, next.locked, next.edits])} paper={arg} next={next}
            initialScreen={draft.remarkable?.enabled ? draft.remarkable.screen : draft.export?.find(e => e.format === "pdf")?.screen ?? "a5"}
            disabled={planLocked || editing || !!running || pressBusy} edit={() => setRoom("today")} />
          : <p role="status">{t("proof.loading")}</p>)}
        {room === "serial" && (next ? <Serial key={paper} paper={arg} next={next} onSaved={loadNext} disabled={planLocked || editing || !!running || pressBusy} /> : <p role="status">{t("proof.loading")}</p>)}
        {room === "magazine" && (next ? <SundayMagazine photoPiece={photoPiece} config={draft} key={paper} paper={arg} next={next} onSaved={loadNext} disabled={planLocked || editing || !!running || pressBusy} /> : <p role="status">{t("proof.loading")}</p>)}
        {room === "pen" && (next ? <EditorsPen config={draft} photoPiece={photoPiece} key={paper} paper={arg} next={next} onSaved={loadNext} disabled={planLocked || editing || !!running || pressBusy} /> : <p role="status">{t("proof.loading")}</p>)}
        {room === "archive" && <TimeMachine />}
        {room === "desk" && (next ?
          <EditorialDesk key={JSON.stringify([paper, next.date, next.locked])} paper={arg} next={next}
            desk={draft.desk} change={change} saving={saving} disabled={pressBusy || !!running || editing} />
          : <p role="status">{t("proof.loading")}</p>)}

        {room === "design" && <DesignStudio key={paper} paper={arg} draft={draft} next={next}
          change={change} saving={saving} disabled={pressBusy || !!running || editing} />}

        {room === "sections" && (
          <SectionsTab
            next={next}
            draft={draft}
            locked={planLocked}
            saving={saving}
            change={change}
            flush={typing.flush}
            saveNow={saveNow}
            onMove={planMove}
            onBudget={planBudget}
            onToggle={planToggle}
            onReading={() => setRoom("reading")}
            onNotice={onNotice}
            mainTitle={isMain ? null : mainTitle}
          />
        )}
      </div>
      {sheetOpen && (
        <PaperSheet
          draft={draft}
          kindles={papers?.kindles ?? []}
          configPath={state.config_path}
          edit={edit}
          flush={typing.flush}
          onClose={closeSheet}
          onOpenSettings={onOpenSettings}
        />
      )}
    </div>
  );
}
