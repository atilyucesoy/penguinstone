// One simulation worker: owns a card DB and runs a shard of the trials.
//
// Every worker holds its own AllCardsService (~350 MB resolved), which is why
// the pool is small and why the parent never loads one — it only routes and
// pools.
//
// Messages in:  {jobId, shard, input, sims}
// Messages out: {jobId, shard, partial: RawResult} … then
//               {jobId, shard, result: RawResult}
//               {jobId, shard, error: "message"}
//
// RawResult carries COUNTS and damage SUMS, never percentages or averages:
// those cannot be pooled across shards without the denominators.

import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { parentPort, workerData } from 'node:worker_threads';

const require = createRequire(import.meta.url);
const { simulateBattle, assignCards } = require('@firestone-hs/simulate-bgs-battle');
const { CardsData } = require('@firestone-hs/simulate-bgs-battle/dist/cards/cards-data.js');
const { AllCardsService } = require('@firestone-hs/reference-data');

const cards = new AllCardsService();
cards.initializeCardsDbFromCards(JSON.parse(readFileSync(workerData.cardsFile, 'utf8')));
assignCards(cards);
const cardsData = new CardsData(cards);
cardsData.inititialize(); // [sic] — typo is in the upstream API

const raw = (r) => ({
    won: r.won,
    tied: r.tied,
    lost: r.lost,
    wonLethal: r.wonLethal,
    lostLethal: r.lostLethal,
    // Running totals, not averages — the parent divides once, at the end.
    damageWonSum: r.damageWon,
    damageLostSum: r.damageLost,
    damageWonRange: r.damageWonRange,
    damageLostRange: r.damageLostRange,
});

function run(jobId, shard, input, sims) {
    const battleInput = {
        ...input,
        options: { ...input.options, numberOfSimulations: sims },
    };
    const tribes = battleInput.gameState?.validTribes;
    const anomalies = battleInput.gameState?.anomalies;
    if (tribes?.length || anomalies?.length) {
        cardsData.inititialize(tribes, anomalies);
    }
    const gen = simulateBattle(battleInput, cards, cardsData);
    let step = gen.next();
    let lastPost = 0;
    while (!step.done) {
        const now = Date.now();
        if (step.value && now - lastPost >= 120) {
            lastPost = now;
            parentPort.postMessage({ jobId, shard, partial: raw(step.value) });
        }
        step = gen.next();
    }
    parentPort.postMessage({ jobId, shard, result: raw(step.value) });
}

parentPort.on('message', ({ jobId, shard, input, sims }) => {
    try {
        run(jobId, shard, input, sims);
    } catch (e) {
        parentPort.postMessage({ jobId, shard, error: String(e?.stack ?? e) });
    }
});

parentPort.postMessage({ ready: true });
