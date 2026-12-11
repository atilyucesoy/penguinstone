// BG combat simulator sidecar for Battlegrounds Tracker Linux.
//
// Protocol: one JSON object per line on stdin, one per line on stdout.
//   {"id": 1, "op": "ping"}  -> {"id": 1, "result": "pong"}
//   {"id": 2, "op": "simulate", "input": BgsBattleInfo, "sims": 8000}
//     -> {"id": 2, "partial": {...}}   (zero or more, throttled)
//     -> {"id": 2, "result": {won, tied, lost, wonPercent, tiedPercent,
//                             lostPercent, wonLethalPercent, lostLethalPercent,
//                             averageDamageWon, averageDamageLost,
//                             damageWonRange, damageLostRange}}
//   Errors: {"id": n, "error": "message"}. A {"ready": true, ...} line is
//   printed on startup once the worker pool has loaded.
//
// Trials are sharded across worker threads, each with its own card DB. This
// process deliberately never builds one: it only routes and pools, so the
// ~350 MB a card DB resolves to is paid once per worker and not once extra.
//
// Unknown cardIds are rejected before any trial runs: the simulator treats an
// unknown id as a zero-stat minion and silently returns wrong odds (verified
// in the spike), so validation must happen here where the card DB lives.

import { createRequire } from 'node:module';
import { existsSync, statSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { homedir, availableParallelism } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Worker } from 'node:worker_threads';

const require = createRequire(import.meta.url);

const CARDS_CACHE_DIR = process.env.XDG_CACHE_HOME
    ? join(process.env.XDG_CACHE_HOME, 'battlegrounds-tracker')
    : join(homedir(), '.cache', 'battlegrounds-tracker');
const CARDS_CACHE_FILE = join(CARDS_CACHE_DIR, 'firestone-cards.json');
const CARDS_MAX_AGE_MS = 7 * 24 * 3600 * 1000;

// Perf policy (wayfinder ticket 08): default 2 workers, hard cap at cores/2.
// A card DB costs ~350 MB of JS heap per worker, and past four workers the
// throughput gain flattens while memory keeps climbing.
const DEFAULT_WORKERS = 2;

// Partials exist to put a number on screen fast, not to animate a counter.
const PARTIAL_MIN_INTERVAL_MS = 120;

/** Locate a fresh-enough card DB; throw a clear error if there is none.
 *
 * Source order: a cards file bundled next to this script wins (AppImage
 * layout, put there at build time by `Containerfile.appimage`), then the
 * XDG cache copy seeded by the tracker. With a bundled file the process is
 * fully offline-first; the cache path stays for checkout / non-bundled runs.
 */
function findCardsFile() {
    const bundled = join(fileURLToPath(new URL('.', import.meta.url)), 'firestone-cards.json');
    const hasBundled = existsSync(bundled);
    const hasCache = existsSync(CARDS_CACHE_FILE);

    // If the tracker downloaded a newer cache copy (e.g. after a Hearthstone
    // patch on an AppImage), prefer it over an older bundled copy.
    if (hasBundled && hasCache) {
        try {
            const bundledMtime = statSync(bundled).mtimeMs;
            const cacheMtime = statSync(CARDS_CACHE_FILE).mtimeMs;
            if (cacheMtime > bundledMtime) {
                return { file: CARDS_CACHE_FILE, source: 'cache' };
            }
        } catch {
            // fall through to bundled
        }
        return { file: bundled, source: 'bundled' };
    }
    if (hasBundled) {
        return { file: bundled, source: 'bundled' };
    }
    let mtimeMs = 0;
    try {
        mtimeMs = statSync(CARDS_CACHE_FILE).mtimeMs;
    } catch {
        throw new Error(
            `card database not found at ${CARDS_CACHE_FILE} and no bundled copy ` +
                'next to server.mjs; it is downloaded on first run by the tracker',
        );
    }
    if (Date.now() - mtimeMs > CARDS_MAX_AGE_MS) {
        // A stale DB degrades gracefully (unknown ids on new cards only), so
        // warn on stderr rather than refusing to simulate.
        console.error(`[sidecar] card database is older than 7 days: ${CARDS_CACHE_FILE}`);
    }
    return { file: CARDS_CACHE_FILE, source: 'cache' };
}

function resolveWorkerCount() {
    const requested = Number(process.env.BG_SIM_WORKERS);
    const cap = Math.max(1, Math.floor(availableParallelism() / 2));
    if (!Number.isFinite(requested) || requested < 1) {
        return Math.min(DEFAULT_WORKERS, cap);
    }
    return Math.max(1, Math.min(requested, cap));
}

// Card-id index for request validation. The parent deliberately does not keep
// a full card DB (that is paid once per worker); it only needs to know which
// ids exist. Parsed lazily on the first simulate request, then the parsed
// objects are dropped and only the id set stays resident.
let knownCardIdsPromise = null;

function loadKnownCardIds() {
    if (!knownCardIdsPromise) {
        knownCardIdsPromise = import('node:fs')
            .then((fs) => JSON.parse(fs.readFileSync(cardsFile.file, 'utf8')))
            .then((allCards) => {
                const ids = new Set();
                for (const card of allCards) {
                    if (card?.id) ids.add(card.id);
                }
                return ids;
            });
    }
    return knownCardIdsPromise;
}

const WORKER_FILE = join(fileURLToPath(new URL('.', import.meta.url)), 'sim-worker.mjs');

const pool = [];
const inflight = new Map(); // jobId -> job bookkeeping
let nextJobId = 0;

function spawnWorker(index) {
    // stdout/stderr are captured rather than inherited: this process speaks a
    // JSON-lines protocol on stdout, and one stray console.log from inside the
    // simulator would corrupt it. Drained so nothing backs up.
    const worker = new Worker(WORKER_FILE, {
        workerData: { cardsFile: cardsFile.file },
        stdout: true,
        stderr: true,
    });
    worker.stdout.resume();
    worker.stderr.resume();
    const entry = { worker, retired: false };
    worker.on('message', (msg) => {
        if (msg.ready) {
            entry.ready = true;
            return;
        }
        onShardMessage(msg);
    });
    worker.on('error', (e) => {
        if (!entry.retired) failAllFor(entry, `worker error: ${String(e?.stack ?? e)}`);
    });
    worker.on('exit', (code) => {
        if (!entry.retired && code !== 0) failAllFor(entry, `worker exited with code ${code}`);
    });
    // Inserted at `index` rather than pushed so a mid-pool replacement lands
    // where the retired worker sat; shard dispatch indexes into the pool.
    pool.splice(index, 0, entry);
    return entry;
}

function findCardsFileOrExit() {
    try {
        return findCardsFile();
    } catch (e) {
        out({ ready: false, error: String(e.message ?? e) });
        process.exit(1);
    }
}

const cardsFile = findCardsFileOrExit();
const workerCount = resolveWorkerCount();
for (let i = 0; i < workerCount; i++) spawnWorker(i);
async function poolReady() {
    while (pool.some((w) => !w.ready)) {
        await new Promise((r) => setTimeout(r, 20));
    }
}

// ---- pooling ---------------------------------------------------------
// Sum counts and damage sums across shards, then derive percentages once.
// Averaging shards' percentages instead would weight a truncated shard as
// heavily as a full one and quietly bias the answer.

const ZERO = () => ({
    won: 0,
    tied: 0,
    lost: 0,
    wonLethal: 0,
    lostLethal: 0,
    damageWonSum: 0,
    damageLostSum: 0,
    damageWonRange: null,
    damageLostRange: null,
});

function addRange(acc, range, weight) {
    if (!range || !weight) return acc;
    if (!acc) return { min: range.min * weight, max: range.max * weight, w: weight };
    return { min: acc.min + range.min * weight, max: acc.max + range.max * weight, w: acc.w + weight };
}

function combine(shards) {
    const total = ZERO();
    let wonRange = null;
    let lostRange = null;
    for (const s of shards) {
        if (!s) continue;
        total.won += s.won;
        total.tied += s.tied;
        total.lost += s.lost;
        total.wonLethal += s.wonLethal;
        total.lostLethal += s.lostLethal;
        total.damageWonSum += s.damageWonSum;
        total.damageLostSum += s.damageLostSum;
        // The library clears its per-trial damage arrays before returning, so
        // an exact pooled percentile is not recoverable. A trial-weighted mean
        // of the shard bounds is the honest approximation.
        wonRange = addRange(wonRange, s.damageWonRange, s.won);
        lostRange = addRange(lostRange, s.damageLostRange, s.lost);
    }
    total.damageWonRange = wonRange
        ? { min: wonRange.min / wonRange.w, max: wonRange.max / wonRange.w }
        : null;
    total.damageLostRange = lostRange
        ? { min: lostRange.min / lostRange.w, max: lostRange.max / lostRange.w }
        : null;
    return total;
}

/** Mirrors the library's own rounding, including its never-quite-0/100 guard. */
function pct(n, total) {
    if (!total) return 0;
    const v = Math.round((10 * (100 * n)) / total) / 10;
    if (v === 0 && n !== 0) return 0.01;
    if (v === 100 && n !== total) return 99.9;
    return v;
}

function present(total) {
    const n = total.won + total.tied + total.lost;
    const wonPercent = pct(total.won, n);
    const lostPercent = pct(total.lost, n);
    return {
        won: total.won,
        tied: total.tied,
        lost: total.lost,
        wonPercent,
        lostPercent,
        // Derived from the other two so the three always sum to 100.
        tiedPercent: Math.max(0, Math.round(10 * (100 - lostPercent - wonPercent)) / 10),
        wonLethalPercent: pct(total.wonLethal, n),
        lostLethalPercent: pct(total.lostLethal, n),
        averageDamageWon: total.won ? total.damageWonSum / total.won : 0,
        averageDamageLost: total.lost ? total.damageLostSum / total.lost : 0,
        damageWonRange: total.damageWonRange,
        damageLostRange: total.damageLostRange,
    };
}

// ---- cardId validation -----------------------------------------------
// Unknown ids must never reach the simulator: it treats them as zero-stat
// minions and confidently returns wrong odds. Every minion and hero cardId in
// the input is checked against the card DB; anything unknown fails the request.

function collectCardIds(boardInfo, ids) {
    if (!boardInfo) return;
    if (boardInfo.player?.cardId) ids.add(String(boardInfo.player.cardId));
    for (const minion of boardInfo.board ?? []) {
        if (minion?.cardId) ids.add(String(minion.cardId));
        for (const ench of minion.enchantments ?? []) {
            if (ench?.cardId) ids.add(String(ench.cardId));
        }
    }
}

/**
 * Returns a list of unknown cardIds in the input, or an empty list when all
 * are known. A card is known when the DB has an entry with that id — the
 * simulator resolves unknown lookups to `{}`, so id presence is the check.
 */
async function unknownCardIds(input) {
    const ids = new Set();
    collectCardIds(input.playerBoard, ids);
    collectCardIds(input.opponentBoard, ids);
    collectCardIds(input.playerTeammateBoard, ids);
    collectCardIds(input.opponentTeammateBoard, ids);
    if (ids.size === 0) return [];
    const known = await loadKnownCardIds();
    const unknown = [];
    for (const id of ids) {
        if (!known.has(id)) unknown.push(id);
    }
    return unknown;
}

// ---- job dispatch ----------------------------------------------------

function onShardMessage(msg) {
    const job = inflight.get(msg.jobId);
    if (!job) return;
    if (msg.error) {
        clearTimeout(job.timer);
        inflight.delete(msg.jobId);
        out({ id: job.id, error: msg.error });
        maybeExit();
        return;
    }
    // Latest state per shard, keyed by shard index: a partial supersedes that
    // shard's previous partial, never another shard's. Summing arrivals
    // instead would double-count every trial already reported.
    if (msg.partial) {
        if (!job.done.has(msg.shard)) {
            job.shards[msg.shard] = msg.partial;
            maybeEmitPartial(job);
        }
        return;
    }
    job.shards[msg.shard] = msg.result;
    job.done.add(msg.shard);
    if (job.done.size === job.expected) {
        clearTimeout(job.timer);
        inflight.delete(msg.jobId);
        out({ id: job.id, result: present(combine(Object.values(job.shards))) });
        maybeExit();
    }
}

function maybeEmitPartial(job) {
    const now = Date.now();
    if (now - job.lastPartial < PARTIAL_MIN_INTERVAL_MS) return;
    const merged = combine(Object.values(job.shards));
    if (merged.won + merged.tied + merged.lost > 0) {
        job.lastPartial = now;
        out({ id: job.id, partial: present(merged) });
    }
}

function failAllFor(entry, message) {
    for (const [jobId, job] of [...inflight]) {
        clearTimeout(job.timer);
        inflight.delete(jobId);
        out({ id: job.id, error: message });
    }
    retireWorker(entry);
}

// Idempotent via the `retired` flag, which also tells the worker's own
// exit/error handler that the death was deliberate — terminating a hung
// worker must not cascade into failing the request about to run on its
// replacement.
function retireWorker(entry) {
    if (entry.retired) return;
    entry.retired = true;
    const i = pool.indexOf(entry);
    if (i >= 0) pool.splice(i, 1);
    entry.worker.terminate();
    if (pool.length < workerCount) spawnWorker(i >= 0 ? i : pool.length);
}

// Watchdog backstop: a trial stuck in a non-terminating loop never messages,
// errors or exits, so the crash path cannot see it. Answer with whatever the
// finished shards gathered (a partial from some trials beats nothing), then
// retire the workers that never reported so the next request lands on a
// healthy pool.
function onJobTimeout(jobId) {
    const job = inflight.get(jobId);
    if (!job) return;
    inflight.delete(jobId);
    maybeExit();
    const merged = combine(Object.values(job.shards));
    if (merged.won + merged.tied + merged.lost > 0) {
        out({ id: job.id, result: present(merged) });
    } else {
        out({ id: job.id, error: 'simulation timed out' });
    }
    for (let i = 0; i < job.expected; i++) {
        if (!job.done.has(i) && job.workers[i]) retireWorker(job.workers[i]);
    }
}

/**
 * Defensive request mapping: caller options are kept, but the managed ones
 * are forced — the library defaults `includeOutcomeSamples` to true (a full
 * replay per trial: huge heap, big throughput cost) and hero powers must be
 * `[]`, never bare ids (a bare id makes the sim misapply powers).
 * `maxAcceptableDuration` flows in from the request.
 */
function buildBattleInput(input, sims, maxDurationMs) {
    return {
        ...input,
        options: {
            ...input.options,
            numberOfSimulations: sims,
            maxAcceptableDuration: maxDurationMs,
            intermediateResults: 200,
            skipInfoLogs: true,
            includeOutcomeSamples: false,
            hideMaxSimulationDurationWarning: true,
        },
    };
}

async function simulate(id, msg) {
    await poolReady();
    const input = msg.input;
    const sims = Number.isFinite(msg.sims) && msg.sims > 0 ? Math.floor(msg.sims) : 8000;
    // maxAcceptableDuration is passed through from the request (defaults per
    // the perf policy): the library self-truncates to a valid partial count
    // instead of the client abandoning a mid-read.
    const maxDurationMs = msg.maxDurationMs ?? input?.options?.maxAcceptableDuration ?? 4000;
    const usable = Math.min(workerCount, sims);
    const shards = [];
    for (let i = 0; i < usable; i++) {
        // Spread the remainder so shards differ by at most one trial.
        shards.push(Math.floor(sims / usable) + (i < (sims % usable) ? 1 : 0));
    }
    const battleInput = buildBattleInput(input, shards[0], maxDurationMs);
    const unknown = await unknownCardIds(battleInput);
    if (unknown.length > 0) {
        out({ id, error: `unknown card: ${unknown.join(', ')}` });
        maybeExit();
        return;
    }
    const jobId = ++nextJobId;
    const job = {
        id,
        expected: usable,
        shards: {},
        done: new Set(),
        lastPartial: 0,
        // The worker entry each shard went to, so the watchdog can kill
        // exactly the ones that never report back.
        workers: pool.slice(0, usable),
        timer: null,
    };
    inflight.set(jobId, job);
    if (maxDurationMs > 0) {
        job.timer = setTimeout(() => onJobTimeout(jobId), maxDurationMs + 2000);
    }
    shards.forEach((count, i) => {
        pool[i].worker.postMessage({ jobId, shard: i, input: battleInput, sims: count });
    });
}

const out = (obj) => process.stdout.write(JSON.stringify(obj) + '\n');

await poolReady();
out({
    ready: true,
    simulator: require('@firestone-hs/simulate-bgs-battle/package.json').version,
    workers: pool.length,
    cardsFile: cardsFile.file,
    cardsSource: cardsFile.source,
});

let stdinClosed = false;

function maybeExit() {
    // Wait for in-flight jobs before exiting; killing mid-simulate would drop
    // a result the client is legitimately waiting for (the client keeps stdin
    // open while a request is outstanding).
    if (stdinClosed && inflight.size === 0) process.exit(0);
}

createInterface({ input: process.stdin })
    .on('line', (line) => {
    line = line.trim();
    if (!line) return;
    let msg;
    try {
        msg = JSON.parse(line);
    } catch (e) {
        out({ error: `bad json: ${e.message}` });
        return;
    }
    try {
        if (msg.op === 'ping') {
            out({ id: msg.id, result: 'pong' });
        } else if (msg.op === 'simulate') {
            // Deliberately not awaited: the readline handler must stay free to
            // take the next line, so the catch is mandatory — an unhandled
            // rejection would terminate the process mid-game.
            simulate(msg.id, msg).catch((e) =>
                out({ id: msg.id, error: String(e?.stack ?? e) }),
            );
        } else {
            out({ id: msg.id, error: `unknown op: ${msg.op}` });
        }
    } catch (e) {
        out({ id: msg.id, error: String(e?.stack ?? e) });
    }
})
    // Workers keep the event loop alive after stdin ends; the client owns our
    // lifecycle (kill on drop), but a clean EOF exit — after in-flight jobs
    // finish — is still correct.
    .on('close', () => {
        stdinClosed = true;
        maybeExit();
    });
