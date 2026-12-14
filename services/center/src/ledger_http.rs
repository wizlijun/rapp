//! What the builtins kept in a [`Ledger`] share over HTTP (`inputs`, `gather`, `pos`): the four
//! paths `add`, `since`, `drop` and `months`, their limits, pushes, log lines and errors. A block
//! gives only what is its own: how an `add`'s records become entries, how `since` reads its own
//! query parameters, and (by its constants) its limits and whether it answers `drop`.

use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};
use serde_json::{json, Value};

use crate::entry::{reply, Body, Ctx};
use crate::ledger::{is_month, Entry, Ledger};
use crate::web::{bad, not_allowed, not_found, param_u64, read_object, reply_raw, save_failed, too_large, MAX_BODY};

pub(crate) use rapp_gather::{MAX_ADD_BODY, MAX_RECORDS};
/// `since` without a `limit`, and the most it gives at once.
pub(crate) const LIMIT_DEFAULT: u64 = 1000;
pub(crate) const LIMIT_MAX: u64 = 5000;

pub(crate) trait LedgerBlock: Sync {
    /// Its name: its pushes are `<NAME>.added` and `<NAME>.dropped`, its log event `<NAME>`,
    /// and `save_failed` names it as the block.
    const NAME: &'static str;
    /// The most records one `add` may carry, and the most bytes its body may take.
    const MAX_RECORDS: usize = MAX_RECORDS;
    const MAX_ADD_BODY: usize = MAX_ADD_BODY;
    /// More records than [`Self::MAX_RECORDS`] are a 400 (true) or a 413 (false).
    const TOO_MANY_IS_BAD: bool = false;
    /// It answers `POST drop`; without, `drop` is 404 like any path it does not know.
    const DROP: bool = true;
    /// Runs `f` on its ledger, locked.
    fn with_ledger<R>(&self, f: impl FnOnce(&mut Ledger) -> R) -> R;
    /// The records of an `add` body as entries. Err: the `error` of the 400 that refuses the batch.
    fn entries(&self, list: Vec<Value>) -> Result<Vec<Entry>, String>;
    /// A `since` reply, serialized, for `after` and `limit` (already checked and capped), reading
    /// its own parameters from `query`. None: they are bad (400).
    fn since(&self, query: Option<&str>, after: u64, limit: u64) -> Option<String>;
}

/// A ledger block's request: `rest` is the path after its prefix (`/v1/…`).
pub(crate) async fn route<B: LedgerBlock>(b: &B, cx: &Ctx, req: Request<Incoming>, rest: &str) -> Response<Body> {
    let Some(path) = rest.strip_prefix("/v1/") else { return not_found() };
    let want = match path {
        "drop" if !B::DROP => return not_found(),
        "add" | "drop" => Method::POST,
        "since" | "months" => Method::GET,
        _ => return not_found(),
    };
    if *req.method() != want {
        return not_allowed();
    }
    match path {
        "add" => add(b, cx, req).await,
        "drop" => drop_months(b, cx, req).await,
        "since" => since(b, &req),
        _ => reply(StatusCode::OK, b.with_ledger(|l| l.months())),
    }
}

fn save_failed_of<B: LedgerBlock>(cx: &Ctx, e: &std::io::Error) -> Response<Body> {
    cx.log.emit("save_failed", json!({"block": B::NAME, "kind": format!("{:?}", e.kind())}));
    save_failed()
}

async fn add<B: LedgerBlock>(b: &B, cx: &Ctx, req: Request<Incoming>) -> Response<Body> {
    let mut body = match read_object(req, B::MAX_ADD_BODY).await {
        Ok(b) => b,
        Err(r) => return r.reply(),
    };
    let Some(Value::Array(list)) = body.remove("records") else { return bad() };
    if list.len() > B::MAX_RECORDS {
        return if B::TOO_MANY_IS_BAD { bad() } else { too_large() };
    }
    let recs = match b.entries(list) {
        Ok(r) => r,
        Err(why) => return reply(StatusCode::BAD_REQUEST, json!({ "error": why })),
    };
    // A ledger that keeps the first skips known ids: what it took is how far its seq went.
    let (added, keeps_first) = b.with_ledger(|l| {
        let before = l.last();
        let r = l.add(recs).map(|seq| (seq, seq - before));
        if let Ok((seq, n)) = &r {
            if *n > 0 {
                cx.publish([json!({"what": format!("{}.added", B::NAME), "seq": seq})]);
            }
        }
        (r, l.keeps_first())
    });
    match added {
        Ok((seq, n)) => {
            cx.log.emit(B::NAME, json!({ "added": n }));
            if keeps_first {
                reply(StatusCode::OK, json!({"seq": seq, "added": n}))
            } else {
                reply(StatusCode::OK, json!({ "seq": seq }))
            }
        }
        Err(e) => save_failed_of::<B>(cx, &e),
    }
}

fn since<B: LedgerBlock>(b: &B, req: &Request<Incoming>) -> Response<Body> {
    let q = req.uri().query();
    let (Ok(after), Ok(limit)) = (param_u64(q, "seq"), param_u64(q, "limit")) else { return bad() };
    let limit = limit.unwrap_or(LIMIT_DEFAULT);
    if limit == 0 {
        return bad();
    }
    match b.since(q, after.unwrap_or(0), limit.min(LIMIT_MAX)) {
        Some(s) => reply_raw(StatusCode::OK, s),
        None => bad(),
    }
}

async fn drop_months<B: LedgerBlock>(b: &B, cx: &Ctx, req: Request<Incoming>) -> Response<Body> {
    let body = match read_object(req, MAX_BODY).await {
        Ok(b) => b,
        Err(r) => return r.reply(),
    };
    let Some(before) = body.get("before").and_then(Value::as_str).filter(|b| is_month(b)) else { return bad() };
    let dropped = b.with_ledger(|l| {
        let r = l.drop_before(before);
        if r.is_ok() {
            cx.publish([json!({"what": format!("{}.dropped", B::NAME), "before": before})]);
        }
        r
    });
    match dropped {
        Ok(n) => {
            cx.log.emit(B::NAME, json!({"dropped": n}));
            reply(StatusCode::OK, json!({ "dropped": n }))
        }
        Err(e) => save_failed_of::<B>(cx, &e),
    }
}
