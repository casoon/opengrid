// One session per grid the model opened (#140). The server keeps each
// session's view as the truth: the model writes it with opengrid_set_view, the
// reader's changes arrive through opengrid_sync, and a rendered view picks up
// the model's when it next syncs (E40).
import { randomUUID } from "node:crypto";

/** How many sessions the server keeps; the least recently used goes first (#242). */
export const MAX_SESSIONS = 100;

export class Sessions {
  constructor(max = MAX_SESSIONS) {
    this.max = max;
    // A Map iterates in insertion order: the first key is the least recently used.
    this.sessions = new Map();
  }

  open(source, view, query, total) {
    const session = {
      id: randomUUID(),
      source,
      view,
      query,
      total,
      // Positions under `query`, as `opengrid-selection-change` names them.
      selected: [],
      // Bumped by every change; `origin` says whose it was.
      revision: 1,
      origin: "model",
      // The revision of the model's last view: a reader's change made on an
      // older one was made on a view the reader no longer has.
      modelRevision: 1,
      // The change being made now, which the next one waits for (`inTurn`).
      changing: Promise.resolve(),
    };
    this.sessions.set(session.id, session);
    while (this.sessions.size > this.max) {
      this.sessions.delete(this.sessions.keys().next().value);
    }
    return session;
  }

  get(id) {
    const session = this.sessions.get(id);
    if (session) {
      this.sessions.delete(id);
      this.sessions.set(id, session);
    }
    return session;
  }

  /**
   * Runs a change of the session after those before it (#706). A change counts
   * its rows before it is applied; without the turns, a view the model sets
   * during a slow count would be overwritten by the older change.
   */
  inTurn(session, change) {
    const run = session.changing.then(change);
    session.changing = run.catch(() => {});
    return run;
  }

  /** The model's view: the selection goes with the old one, as in the grid. */
  setView(session, view, query, total) {
    Object.assign(session, { view, query, total, selected: [], origin: "model" });
    session.revision += 1;
    session.modelRevision = session.revision;
  }

  /** Whether a change made at `revision` was made before the model's last view. */
  isStale(session, revision) {
    return revision < session.modelRevision;
  }

  /** What the reader did, as the rendered grid reports it. */
  readerChanged(session, change) {
    Object.assign(session, {
      view: change.view ?? session.view,
      query: change.query ?? session.query,
      total: change.total ?? session.total,
      selected: change.selected ?? session.selected,
      origin: "reader",
    });
    session.revision += 1;
  }
}
